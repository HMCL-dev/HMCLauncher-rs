use core::mem::{size_of, zeroed};
use core::ptr;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, FILETIME};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, REG_VALUE_TYPE, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, NORMAL_PRIORITY_CLASS, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows_sys::core::w;

use super::debug::{log_fmt, log_verbose_fmt};
use super::wide::wide_null;
use crate::java::{JavaList, JavaOptions, JavaVersion};

/// Read the PE version resource from a Java executable.
pub(crate) fn read_java_version(path: &Path) -> JavaVersion {
    let Some(path) = wide_null(path.as_os_str()) else {
        return JavaVersion::default();
    };
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut()) };
    if size == 0 {
        return JavaVersion::default();
    }

    let mut data = vec![0u8; size as usize];
    let result = unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) };
    if result == 0 {
        return JavaVersion::default();
    }

    // Query the root `VS_FIXEDFILEINFO` block to extract the four numeric
    // version components in the same format as the upstream launcher.
    let mut info_ptr = ptr::null_mut();
    let mut info_len = 0u32;
    let result =
        unsafe { VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut info_ptr, &mut info_len) };
    if result == 0 || info_ptr.is_null() || info_len < size_of::<VS_FIXEDFILEINFO>() as u32 {
        return JavaVersion::default();
    }

    let info = unsafe { &*(info_ptr as *const VS_FIXEDFILEINFO) };
    JavaVersion {
        major: ((info.dwFileVersionMS >> 16) & 0xFFFF) as u16,
        minor: (info.dwFileVersionMS & 0xFFFF) as u16,
        build: ((info.dwFileVersionLS >> 16) & 0xFFFF) as u16,
        revision: (info.dwFileVersionLS & 0xFFFF) as u16,
    }
}

/// Launch HMCL with a specific Java executable.
pub(crate) fn launch_jvm(java_executable_path: &Path, options: &JavaOptions) -> bool {
    const DEFAULT_JVM_OPTIONS: &str = "-Xmx1G -XX:MinHeapFreeRatio=5 -XX:MaxHeapFreeRatio=15";
    let jvm_options = options
        .jvm_options
        .as_deref()
        .unwrap_or(OsStr::new(DEFAULT_JVM_OPTIONS));
    let mut command = OsString::from("\"");
    command.push(java_executable_path);
    command.push("\" ");
    command.push(jvm_options);
    command.push(" -jar \"");
    command.push(&options.jar_path);
    command.push("\"");

    let Some(mut command) = wide_null(&command) else {
        return false;
    };
    let Some(workdir) = wide_null(options.workdir.as_os_str()) else {
        return false;
    };

    let mut startup_info: STARTUPINFOW = unsafe { zeroed() };
    startup_info.cb = size_of::<STARTUPINFOW>() as u32;

    let mut process_info: PROCESS_INFORMATION = unsafe { zeroed() };
    // Let CreateProcessW mutate the command line in-place, which is why the
    // buffer is owned and writable.
    let result = unsafe {
        CreateProcessW(
            ptr::null(),
            command.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            NORMAL_PRIORITY_CLASS,
            ptr::null(),
            workdir.as_ptr(),
            &startup_info,
            &mut process_info,
        )
    };

    if result != 0 {
        log_fmt(format_args!(
            "Successfully launched HMCL with {}",
            java_executable_path.display()
        ));
        unsafe {
            CloseHandle(process_info.hProcess);
            CloseHandle(process_info.hThread);
        }
        true
    } else {
        log_fmt(format_args!(
            "Failed to launch HMCL with {}",
            java_executable_path.display()
        ));
        false
    }
}

/// Search one directory for subdirectories that look like Java homes.
pub(crate) fn search_java_in_dir(
    result: &mut JavaList,
    basedir: &Path,
    java_executable_name: &str,
) {
    log_verbose_fmt(format_args!(
        "Searching in directory: {}",
        basedir.display()
    ));
    if let Ok(entries) = fs::read_dir(basedir) {
        for entry in entries.flatten() {
            result.try_add(entry.path().join("bin").join(java_executable_name));
        }
    }
}

pub(crate) fn search_java_in_registry(result: &mut JavaList, java_executable_name: &str) {
    for key in ["SOFTWARE\\JavaSoft\\JDK", "SOFTWARE\\JavaSoft\\JRE"] {
        search_java_in_registry_key(result, key, java_executable_name);
    }
}

/// Enumerate Java installations registered under a specific JavaSoft key.
fn search_java_in_registry_key(result: &mut JavaList, sub_key: &str, java_executable_name: &str) {
    log_verbose_fmt(format_args!(
        "Searching in registry key: HKEY_LOCAL_MACHINE\\{sub_key}"
    ));
    let Some(sub_key) = wide_null(OsStr::new(sub_key)) else {
        return;
    };

    let mut key: HKEY = ptr::null_mut();
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            sub_key.as_ptr(),
            0,
            KEY_WOW64_64KEY | KEY_READ,
            &mut key,
        )
    } != ERROR_SUCCESS
    {
        return;
    }

    let mut sub_keys = 0u32;
    let result_code = unsafe {
        RegQueryInfoKeyW(
            key,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
            &mut sub_keys,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    if result_code != ERROR_SUCCESS || sub_keys == 0 {
        unsafe {
            RegCloseKey(key);
        }
        return;
    }

    // JavaSoft version subkeys are short, so a fixed stack buffer is enough.
    const MAX_KEY_LENGTH: usize = 256;
    let mut java_version = [0u16; MAX_KEY_LENGTH];
    let mut java_home = [0u16; 260];

    for index in 0..sub_keys {
        let mut name_len = (MAX_KEY_LENGTH - 1) as u32;
        let enum_result = unsafe {
            RegEnumKeyExW(
                key,
                index,
                java_version.as_mut_ptr(),
                &mut name_len,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut::<FILETIME>(),
            )
        };
        if enum_result != ERROR_SUCCESS {
            continue;
        }
        java_version[name_len as usize] = 0;

        // Each subkey is a version label whose `JavaHome` value points at the
        // installation root.
        let mut value_len = (java_home.len() * size_of::<u16>()) as u32;
        let get_result = unsafe {
            RegGetValueW(
                key,
                java_version.as_ptr(),
                w!("JavaHome"),
                RRF_RT_REG_SZ,
                ptr::null_mut::<REG_VALUE_TYPE>(),
                java_home.as_mut_ptr().cast(),
                &mut value_len,
            )
        };
        if get_result != ERROR_SUCCESS {
            continue;
        }

        let mut units = (value_len as usize) / size_of::<u16>();
        if units > 0 && java_home[units - 1] == 0 {
            units -= 1;
        }

        let home = PathBuf::from(OsString::from_wide(&java_home[..units]));
        result.try_add(home.join("bin").join(java_executable_name));
    }

    unsafe {
        RegCloseKey(key);
    }
}

/// Probe the common vendor directories under Program Files.
pub(crate) fn search_java_in_program_files(
    result: &mut JavaList,
    program_files: &Path,
    java_executable_name: &str,
) {
    // Search the same vendor folders as the upstream launcher.
    const VENDORS: [&str; 7] = [
        "Java",
        "Microsoft",
        "BellSoft",
        "Zulu",
        "Eclipse Foundation",
        "AdoptOpenJDK",
        "Semeru",
    ];

    for vendor in VENDORS {
        search_java_in_dir(result, &program_files.join(vendor), java_executable_name);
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

/// Parse `%PATH%` and test each directory for a directly accessible Java
/// executable.
pub(crate) fn search_java_in_path(result: &mut JavaList, path: &OsStr, java_executable_name: &str) {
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
            log_verbose_fmt(format_args!("Ignore Oracle Java {}", executable.display()));
        } else {
            log_verbose_fmt(format_args!("Checking {}", executable.display()));
            result.try_add(executable);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
