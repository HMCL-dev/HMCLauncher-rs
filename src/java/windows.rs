use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::{JavaRuntime, JavaSource, JavaVersion, search_java_in_dir, try_add_java};
use crate::debug::log;
use crate::platform::{Arch, env_path};
use crate::win32::{read_file_version, visit_subkey_strings};

pub(super) fn read_java_version(path: &Path) -> JavaVersion {
    let [major, minor, build, revision] = read_file_version(path).unwrap_or_default();
    JavaVersion {
        major,
        minor,
        build,
        revision,
    }
}

pub(super) fn search_user_managed_java(
    result: &mut Vec<JavaRuntime>,
    managed_java_dir: &Path,
    java_executable_name: &str,
) {
    if let Some(app_data) = env_path("APPDATA") {
        search_java_in_dir(
            result,
            &app_data.join(managed_java_dir),
            java_executable_name,
            JavaSource::AppDataManagedDirectory,
        );
    }
}

pub(super) fn search_installed_java(
    result: &mut Vec<JavaRuntime>,
    arch: Arch,
    java_executable_name: &str,
) {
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

/// Return a Java candidate for a nonempty PATH entry outside Oracle's shared shim directory.
pub(super) fn java_from_path_entry(entry: &Path, java_executable_name: &str) -> Option<PathBuf> {
    const ORACLE_JAVA: &[u8] = b"\\Common Files\\Oracle\\Java\\";
    let directory = trim_path_entry(entry.as_os_str());
    if directory.as_os_str().is_empty() {
        return None;
    }
    let executable = directory.join(java_executable_name);
    if executable
        .as_os_str()
        .as_encoded_bytes()
        .windows(ORACLE_JAVA.len())
        .any(|part| part == ORACLE_JAVA)
    {
        log!("Ignore Oracle Java {}", executable.display());
        return None;
    }
    Some(executable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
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
