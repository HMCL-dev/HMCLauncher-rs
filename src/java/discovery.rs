use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{env, fs};

use super::{JavaRuntime, JavaSource};
use crate::platform::{Arch, env_path, is_regular_file};
use crate::win32::visit_subkey_strings;

/// Collect Java candidates in launch order. A nonempty `HMCL_JAVA_HOME` is exclusive.
/// Otherwise the bundled runtime comes first, followed by acceptable installations
/// in descending version order. The minimum version applies only to those
/// additional installations.
pub(crate) fn find_java_runtimes(
    workdir: &Path,
    arch: Arch,
    java_executable_name: &str,
    hmcl_java_home: Option<&Path>,
) -> Vec<JavaRuntime> {
    let mut java_runtimes = Vec::new();
    if let Some(hmcl_java_home) = hmcl_java_home {
        let java = hmcl_java_home.join("bin").join(java_executable_name);
        if is_regular_file(&java) {
            java_runtimes.push(JavaRuntime::from_executable(java, JavaSource::HmclJavaHome));
        }
        return java_runtimes;
    }

    let bundled_jre = workdir
        .join(arch.bundled_jre_dir())
        .join("bin")
        .join(java_executable_name);
    if is_regular_file(&bundled_jre) {
        java_runtimes.push(JavaRuntime::from_executable(
            bundled_jre,
            JavaSource::Bundled,
        ));
    }

    let first_discovered = java_runtimes.len();
    let managed_java_dir = arch
        .hmcl_java_dir()
        .map(|name| Path::new(".hmcl").join("java").join(name));
    if let Some(dir) = &managed_java_dir {
        search_java_in_dir(
            &mut java_runtimes,
            &workdir.join(dir),
            java_executable_name,
            JavaSource::LauncherManagedDirectory,
        );
    }

    if let Some(java_home) = env_path("JAVA_HOME") {
        try_add_java(
            &mut java_runtimes,
            java_home.join("bin").join(java_executable_name),
            JavaSource::JavaHome,
        );
    }

    if let Some(dir) = managed_java_dir
        && let Some(app_data) = env_path("APPDATA")
    {
        search_java_in_dir(
            &mut java_runtimes,
            &app_data.join(dir),
            java_executable_name,
            JavaSource::AppDataManagedDirectory,
        );
    }

    if let Some(path) = env::var_os("PATH") {
        search_java_in_path(&mut java_runtimes, &path, java_executable_name);
    }

    search_installed_java(&mut java_runtimes, arch, java_executable_name);

    let discovered = &mut java_runtimes[first_discovered..];
    discovered.sort_by_key(|runtime| runtime.version);
    discovered.reverse();

    java_runtimes
}

/// Add a regular file with an acceptable version unless its exact path is already listed.
fn try_add_java(runtimes: &mut Vec<JavaRuntime>, executable: PathBuf, source: JavaSource) {
    if !is_regular_file(&executable)
        || runtimes
            .iter()
            .any(|item| item.executable_path.as_os_str() == executable.as_os_str())
    {
        return;
    }

    let runtime = JavaRuntime::from_executable(executable, source);
    if runtime.version.is_acceptable() {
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

/// Trim surrounding Unicode whitespace while preserving the path's original encoding.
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
            continue;
        }
        try_add_java(result, executable, JavaSource::Path);
    }
}

/// Search vendor directories under Program Files and the machine-wide JavaSoft registry keys.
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
        _ => None,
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
    }

    for key in ["SOFTWARE\\JavaSoft\\JDK", "SOFTWARE\\JavaSoft\\JRE"] {
        visit_subkey_strings(key, "JavaHome", |home| {
            try_add_java(
                result,
                PathBuf::from(home).join("bin").join(java_executable_name),
                JavaSource::Registry,
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    /// Whitespace-only entries become empty, and unpaired surrogates survive trimming.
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
