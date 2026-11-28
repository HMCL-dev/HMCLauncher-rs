use core::fmt::{self, Display, Formatter};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::{env, fs};

use crate::HMCL_EXPECTED_JAVA_MAJOR_VERSION;
use crate::debug::{log, verbose};
use crate::platform::process::{self, Argument};
use crate::platform::{Arch, Platform, env_path, is_regular_file};
use crate::win32::java::{
    java_from_path_entry, read_java_version, search_java_in_program_files, search_java_in_registry,
};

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
    let arguments = [
        Argument::Raw(jvm_options),
        Argument::Raw(OsStr::new("-jar")),
        Argument::File(options.jar_path),
    ];
    let launched = process::spawn(&runtime.executable_path, &arguments, options.workdir);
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
        Self {
            source,
            version: read_java_version(&executable_path),
            executable_path,
        }
    }
}

/// Add a discovered executable if it is a regular file with an acceptable version.
pub(crate) fn try_add_java(
    runtimes: &mut Vec<JavaRuntime>,
    executable: PathBuf,
    source: JavaSource,
) {
    if is_regular_file(&executable) {
        try_add_existing_java(runtimes, executable, source);
    }
}

fn try_add_existing_java(runtimes: &mut Vec<JavaRuntime>, executable: PathBuf, source: JavaSource) {
    if runtimes
        .iter()
        .any(|item| item.executable_path.as_os_str() == executable.as_os_str())
    {
        verbose!("Ignore duplicate Java {}", executable.display());
        return;
    }

    let runtime = JavaRuntime::from_executable(executable, source);
    let acceptable = runtime.version.is_acceptable();
    let ignored = if acceptable { "" } else { ", Ignored" };
    verbose!(
        "Found Java {}, Version {}{ignored}",
        runtime.executable_path.display(),
        runtime.version
    );

    if acceptable {
        runtimes.push(runtime);
    }
}

/// Search one directory for subdirectories that look like Java homes.
pub(crate) fn search_java_in_dir(
    result: &mut Vec<JavaRuntime>,
    basedir: &Path,
    java_executable_name: &str,
    source: JavaSource,
) {
    verbose!("Searching in directory: {}", basedir.display());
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

/// Probe each PATH entry for a Java executable.
fn search_java_in_path(result: &mut Vec<JavaRuntime>, path: &OsStr, java_executable_name: &str) {
    for entry in env::split_paths(path) {
        if let Some(executable) = java_from_path_entry(&entry, java_executable_name) {
            verbose!("Checking {}", executable.display());
            try_add_java(result, executable, JavaSource::Path);
        }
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
    verbose!("HMCL_JAVA_HOME: Not Found");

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
        verbose!("Bundled JRE: Not Found");
    }

    let java_home = env_path("JAVA_HOME");
    if let Some(java_home) = &java_home {
        log!("JAVA_HOME: {}", java_home.display());
    } else {
        verbose!("JAVA_HOME: Not Found");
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
        verbose!("Checking JAVA_HOME");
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
        verbose!("Searching in PATH");
        search_java_in_path(&mut java_runtimes, &path, java_executable_name);
    } else {
        log!("PATH: Not Found");
    }

    let program_files = match platform.arch {
        Arch::X86 => env_path("ProgramFiles"),
        Arch::X86_64 | Arch::ARM64 => env_path("ProgramW6432"),
    };
    if let Some(program_files) = program_files {
        search_java_in_program_files(&mut java_runtimes, &program_files, java_executable_name);
    } else {
        log!("Failed to obtain the path to Program Files");
    }

    search_java_in_registry(&mut java_runtimes, java_executable_name);

    let discovered = &mut java_runtimes[first_discovered..];
    discovered.sort_by_key(|runtime| runtime.version);
    discovered.reverse();

    java_runtimes
}
