use core::fmt::{self, Display, Formatter};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use crate::HMCL_EXPECTED_JAVA_MAJOR_VERSION;
use crate::debug::log;
use crate::platform::{Arch, Platform, env_path, is_regular_file};
use crate::win32::{read_file_version, visit_subkey_strings};

/// Collect the filesystem and JVM options needed to launch HMCL.
pub struct JavaOptions<'a> {
    pub workdir: &'a Path,
    pub jar_path: &'a Path,
    pub jvm_options: Option<OsString>,
}

/// Start HMCL in a new JVM and report whether the process was created.
pub(crate) fn launch_jvm(runtime: &JavaRuntime, options: &JavaOptions<'_>) -> bool {
    const DEFAULT_JVM_OPTIONS: &str = "-Xmx1G -XX:MinHeapFreeRatio=5 -XX:MaxHeapFreeRatio=15";
    let jvm_options = options
        .jvm_options
        .as_deref()
        .unwrap_or(OsStr::new(DEFAULT_JVM_OPTIONS));
    let mut command = Command::new(&runtime.executable_path);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Console::GetConsoleCP;
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, NORMAL_PRIORITY_CLASS};

        let mut flags = NORMAL_PRIORITY_CLASS;
        if unsafe { GetConsoleCP() } == 0 {
            flags |= CREATE_NO_WINDOW;
        }
        command.raw_arg(jvm_options).creation_flags(flags);
    }

    let launched = command
        .arg("-jar")
        .arg(options.jar_path)
        .current_dir(options.workdir)
        .spawn()
        .is_ok();
    if launched {
        log!(
            "Successfully launched HMCL with {}",
            runtime.executable_path.display()
        );
    } else {
        log!(
            "Failed to launch HMCL with {}",
            runtime.executable_path.display()
        );
    }
    launched
}

/// Represent a four-part Java executable version extracted from PE metadata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct JavaVersion {
    pub major: u16,
    pub minor: u16,
    pub build: u16,
    pub revision: u16,
}

impl JavaVersion {
    /// Check whether the discovered runtime meets HMCL's minimum Java level.
    pub fn is_acceptable(self) -> bool {
        self.major >= HMCL_EXPECTED_JAVA_MAJOR_VERSION
    }
}

impl Display for JavaVersion {
    /// Format the Java version for logs.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        if self.major == 0 {
            formatter.write_str("Unknown")
        } else {
            write!(
                formatter,
                "{}.{}.{}.{}",
                self.major, self.minor, self.build, self.revision
            )
        }
    }
}

/// Where a Java executable was first accepted during discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JavaSource {
    HmclJavaHome,
    Bundled,
    LauncherManagedDirectory,
    JavaHome,
    AppDataManagedDirectory,
    Path,
    ProgramFiles,
    Registry,
}

/// A Java executable, its file version, and its discovery source.
pub struct JavaRuntime {
    pub(crate) source: JavaSource,
    pub version: JavaVersion,
    pub executable_path: PathBuf,
}

impl JavaRuntime {
    /// Read the version metadata for an existing Java executable.
    fn from_executable(executable_path: PathBuf, source: JavaSource) -> Self {
        let [major, minor, build, revision] =
            read_file_version(&executable_path).unwrap_or_default();
        Self {
            source,
            version: JavaVersion {
                major,
                minor,
                build,
                revision,
            },
            executable_path,
        }
    }
}

/// Add a discovered executable if it is a regular file with an acceptable version.
fn try_add_java(runtimes: &mut Vec<JavaRuntime>, executable: PathBuf, source: JavaSource) {
    if is_regular_file(&executable) {
        try_add_existing_java(runtimes, executable, source);
    }
}

fn try_add_existing_java(runtimes: &mut Vec<JavaRuntime>, executable: PathBuf, source: JavaSource) {
    if runtimes
        .iter()
        .any(|item| item.executable_path.as_os_str() == executable.as_os_str())
    {
        log!("Ignore duplicate Java {}", executable.display());
        return;
    }

    let runtime = JavaRuntime::from_executable(executable, source);
    let acceptable = runtime.version.is_acceptable();
    let ignored = if acceptable { "" } else { ", Ignored" };
    log!(
        "Found Java {}, Version {}{ignored}",
        runtime.executable_path.display(),
        runtime.version
    );

    if acceptable {
        runtimes.push(runtime);
    }
}

/// Search one directory for subdirectories that look like Java homes.
fn search_java_in_dir(
    result: &mut Vec<JavaRuntime>,
    basedir: &Path,
    java_executable_name: &str,
    source: JavaSource,
) {
    log!("Searching in directory: {}", basedir.display());
    if let Ok(entries) = fs::read_dir(basedir) {
        for entry in entries.flatten() {
            try_add_java(
                result,
                entry.path().join("bin").join(java_executable_name),
                source,
            );
        }
    }
}

fn trim_path_entry(entry: &OsStr) -> &Path {
    let text = entry.to_string_lossy();
    let rest = text.trim_start();
    let leading = text.len() - rest.len();
    let trailing = rest.len() - rest.trim_end().len();
    let bytes = entry.as_encoded_bytes();
    // Whitespace is valid UTF-8. Both boundaries lie in the original encoding,
    // even when the intervening path contains unpaired surrogates.
    let trimmed =
        unsafe { OsStr::from_encoded_bytes_unchecked(&bytes[leading..bytes.len() - trailing]) };
    Path::new(trimmed)
}

/// Probe nonempty PATH entries outside Oracle's shared shim directory.
fn search_java_in_path(result: &mut Vec<JavaRuntime>, path: &OsStr, java_executable_name: &str) {
    const ORACLE_JAVA: &[u8] = b"\\Common Files\\Oracle\\Java\\";
    for entry in env::split_paths(path) {
        let directory = trim_path_entry(entry.as_os_str());
        if directory.as_os_str().is_empty() {
            continue;
        }
        let executable = directory.join(java_executable_name);
        if executable
            .as_os_str()
            .as_encoded_bytes()
            .windows(ORACLE_JAVA.len())
            .any(|part| part == ORACLE_JAVA)
        {
            log!("Ignore Oracle Java {}", executable.display());
            continue;
        }
        log!("Checking {}", executable.display());
        try_add_java(result, executable, JavaSource::Path);
    }
}

fn search_installed_java(result: &mut Vec<JavaRuntime>, arch: Arch, java_executable_name: &str) {
    const VENDORS: [&str; 7] = [
        "Java",
        "Microsoft",
        "BellSoft",
        "Zulu",
        "Eclipse Foundation",
        "AdoptOpenJDK",
        "Semeru",
    ];

    let program_files = match arch {
        Arch::X86 => env_path("ProgramFiles"),
        Arch::X86_64 | Arch::ARM64 => env_path("ProgramW6432"),
    };
    if let Some(program_files) = program_files {
        for vendor in VENDORS {
            search_java_in_dir(
                result,
                &program_files.join(vendor),
                java_executable_name,
                JavaSource::ProgramFiles,
            );
        }
    } else {
        log!("Failed to obtain the path to Program Files");
    }

    for key in ["SOFTWARE\\JavaSoft\\JDK", "SOFTWARE\\JavaSoft\\JRE"] {
        log!("Searching in registry key: HKEY_LOCAL_MACHINE\\{key}");
        visit_subkey_strings(key, "JavaHome", |home| {
            try_add_java(
                result,
                PathBuf::from(home).join("bin").join(java_executable_name),
                JavaSource::Registry,
            );
        });
    }
}

/// Collect Java candidates in launch order. A nonempty HMCL_JAVA_HOME is exclusive.
/// Otherwise the bundled runtime comes first, followed by acceptable installations
/// in descending version order.
pub(crate) fn find_java_runtimes(
    workdir: &Path,
    platform: Platform,
    java_executable_name: &str,
    hmcl_java_home: Option<&Path>,
) -> Vec<JavaRuntime> {
    let mut java_runtimes = Vec::new();
    if let Some(hmcl_java_home) = hmcl_java_home {
        log!("HMCL_JAVA_HOME: {}", hmcl_java_home.display());
        let java = hmcl_java_home.join("bin").join(java_executable_name);
        if is_regular_file(&java) {
            java_runtimes.push(JavaRuntime::from_executable(java, JavaSource::HmclJavaHome));
        } else {
            log!("Invalid HMCL_JAVA_HOME: {}", hmcl_java_home.display());
        }
        return java_runtimes;
    }
    log!("HMCL_JAVA_HOME: Not Found");

    let bundled_jre = workdir
        .join(platform.arch.bundled_jre_dir())
        .join("bin")
        .join(java_executable_name);
    if is_regular_file(&bundled_jre) {
        log!("Bundled JRE: {}", bundled_jre.display());
        java_runtimes.push(JavaRuntime::from_executable(
            bundled_jre,
            JavaSource::Bundled,
        ));
    } else {
        log!("Bundled JRE: Not Found");
    }

    let java_home = env_path("JAVA_HOME");
    if let Some(java_home) = &java_home {
        log!("JAVA_HOME: {}", java_home.display());
    } else {
        log!("JAVA_HOME: Not Found");
    }

    let first_discovered = java_runtimes.len();
    let managed_java_dir = Path::new(".hmcl")
        .join("java")
        .join(platform.hmcl_java_dir());
    search_java_in_dir(
        &mut java_runtimes,
        &workdir.join(&managed_java_dir),
        java_executable_name,
        JavaSource::LauncherManagedDirectory,
    );

    if let Some(java_home) = java_home {
        log!("Checking JAVA_HOME");
        let java = java_home.join("bin").join(java_executable_name);
        if is_regular_file(&java) {
            try_add_existing_java(&mut java_runtimes, java, JavaSource::JavaHome);
        } else {
            log!(
                "JAVA_HOME is set to {}, but the Java executable {} does not exist",
                java_home.display(),
                java.display()
            );
        }
    }

    if let Some(app_data) = env_path("APPDATA") {
        search_java_in_dir(
            &mut java_runtimes,
            &app_data.join(&managed_java_dir),
            java_executable_name,
            JavaSource::AppDataManagedDirectory,
        );
    }

    if let Some(path) = env::var_os("PATH") {
        log!("Searching in PATH");
        search_java_in_path(&mut java_runtimes, &path, java_executable_name);
    } else {
        log!("PATH: Not Found");
    }

    search_installed_java(&mut java_runtimes, platform.arch, java_executable_name);

    let discovered = &mut java_runtimes[first_discovered..];
    discovered.sort_by_key(|runtime| runtime.version);
    discovered.reverse();

    java_runtimes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStringExt;

    #[test]
    fn trim_path_entry_preserves_unpaired_surrogates() {
        let entry = OsString::from_wide(&[0x3000, 0xD800, 0x20]);
        assert_eq!(
            trim_path_entry(&entry).as_os_str(),
            OsString::from_wide(&[0xD800])
        );
        assert_eq!(trim_path_entry(OsStr::new("  ")), Path::new(""));
    }
}
