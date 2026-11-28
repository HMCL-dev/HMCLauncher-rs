//! Windows system calls used by the launcher.
use std::ffi::{OsStr, OsString};
use std::io::{self, IsTerminal, Write};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::ptr;
use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    SYSTEMTIME,
};
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetConsoleCP, GetStdHandle, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
    RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GetNativeSystemInfo, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64,
    PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetCurrentProcess, NORMAL_PRIORITY_CLASS,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDOK, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE,
    MessageBoxW, SW_SHOW,
};
use windows_sys::core::{s, w};

use crate::platform::Arch;
use crate::time::LocalTime;

/// Encode an OS string for a Win32 API that takes a NUL-terminated argument.
fn wide_null(value: &OsStr) -> Option<Vec<u16>> {
    let mut units: Vec<u16> = value.encode_wide().collect();
    if units.contains(&0) {
        return None;
    }
    units.push(0);
    Some(units)
}

/// Returns whether stdout refers to a character device, file, or pipe.
fn has_stdout() -> bool {
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    !handle.is_null()
        && handle != INVALID_HANDLE_VALUE
        && matches!(
            unsafe { GetFileType(handle) },
            FILE_TYPE_CHAR | FILE_TYPE_DISK | FILE_TYPE_PIPE
        )
}

/// Keeps inherited stdout or tries the parent console, and reports whether stdout is available.
pub(crate) fn init_stdout() -> bool {
    if has_stdout() {
        return true;
    }
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 && io::stdout().is_terminal() {
        let _ = writeln!(io::stdout().lock());
    }
    has_stdout()
}

/// Configure a child command with a verbatim Windows command-line fragment.
pub(crate) fn command_with_raw_options(executable: &Path, options: &OsStr) -> Command {
    let mut flags = NORMAL_PRIORITY_CLASS;
    if unsafe { GetConsoleCP() } == 0 {
        flags |= CREATE_NO_WINDOW;
    }
    let mut command = Command::new(executable);
    command.raw_arg(options).creation_flags(flags);
    command
}

pub(crate) fn local_time() -> LocalTime {
    let mut time: SYSTEMTIME = unsafe { zeroed() };
    unsafe { GetLocalTime(&mut time) };
    LocalTime {
        hour: time.wHour,
        minute: time.wMinute,
        second: time.wSecond,
        millisecond: time.wMilliseconds,
    }
}

pub(crate) fn detect_native_arch() -> Arch {
    if let Some(arch) = wow64_native_arch() {
        return arch;
    }
    let mut info: SYSTEM_INFO = unsafe { zeroed() };
    unsafe { GetNativeSystemInfo(&mut info) };
    match unsafe { info.Anonymous.Anonymous.wProcessorArchitecture } {
        PROCESSOR_ARCHITECTURE_AMD64 => Arch::X86_64,
        PROCESSOR_ARCHITECTURE_ARM64 => Arch::ARM64,
        _ => Arch::target(),
    }
}

fn wow64_native_arch() -> Option<Arch> {
    type IsWow64Process2 = unsafe extern "system" fn(HANDLE, *mut u16, *mut u16) -> i32;
    // Resolve the newer API at runtime so the same executable loads on Windows 7.
    let kernel32 = unsafe { GetModuleHandleW(w!("kernel32.dll")) };
    if kernel32.is_null() {
        return None;
    }
    let address = unsafe { GetProcAddress(kernel32, s!("IsWow64Process2")) }?;
    // The exported function has the IsWow64Process2 signature declared above.
    let query: IsWow64Process2 = unsafe { std::mem::transmute(address) };
    let mut process_machine = 0;
    let mut native_machine = 0;
    if unsafe {
        query(
            GetCurrentProcess(),
            &mut process_machine,
            &mut native_machine,
        )
    } == 0
    {
        return None;
    }
    Some(match native_machine {
        IMAGE_FILE_MACHINE_AMD64 => Arch::X86_64,
        IMAGE_FILE_MACHINE_ARM64 => Arch::ARM64,
        _ => Arch::target(),
    })
}

/// Treat only ordinary filesystem files as valid launcher targets.
pub fn is_regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.is_file() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    })
}

/// Read the four components of the file version from a PE version resource.
pub(crate) fn read_file_version(path: &Path) -> Option<[u16; 4]> {
    let path = wide_null(path.as_os_str())?;
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut()) };
    if size == 0 {
        return None;
    }

    let mut data = vec![0u8; size as usize];
    let result = unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) };
    if result == 0 {
        return None;
    }

    let mut info_ptr = ptr::null_mut();
    let mut info_len = 0u32;
    let result =
        unsafe { VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut info_ptr, &mut info_len) };
    if result == 0 || info_ptr.is_null() || info_len < size_of::<VS_FIXEDFILEINFO>() as u32 {
        return None;
    }

    let info = unsafe { info_ptr.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    Some([
        (info.dwFileVersionMS >> 16) as u16,
        info.dwFileVersionMS as u16,
        (info.dwFileVersionLS >> 16) as u16,
        info.dwFileVersionLS as u16,
    ])
}

/// Return the user's UI language tags in preference order.
pub(crate) fn preferred_language_tags() -> Vec<String> {
    let mut count = 0;
    let mut buffer = Vec::new();
    loop {
        let mut size = 0;
        if unsafe {
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, ptr::null_mut(), &mut size)
        } == 0
            || size == 0
        {
            return Vec::new();
        }
        buffer.resize(size as usize, 0);
        if unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                buffer.as_mut_ptr(),
                &mut size,
            )
        } != 0
        {
            buffer.truncate(size as usize);
            return decode_language_tags(&buffer);
        }
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
            return Vec::new();
        }
    }
}

fn decode_language_tags(buffer: &[u16]) -> Vec<String> {
    buffer
        .split(|&unit| unit == 0)
        .take_while(|language| !language.is_empty())
        .filter_map(|language| String::from_utf16(language).ok())
        .collect()
}

fn message_box(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let Some(text) = wide_null(text.as_ref()) else {
        return 0;
    };
    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), ptr::null(), style) }
}

pub(crate) fn show_error(text: &str) {
    message_box(text, MB_OK | MB_ICONERROR);
}

pub(crate) fn confirm(text: &str) -> bool {
    message_box(text, MB_OKCANCEL | MB_ICONWARNING) == IDOK
}

pub(crate) fn open_url(url: &str) {
    let Some(url) = wide_null(url.as_ref()) else {
        return;
    };
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            ptr::null(),
            url.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOW,
        );
    }
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

/// Visit each immediate subkey's named string value in the 64-bit view of HKLM.
pub(crate) fn visit_subkey_strings(path: &str, value_name: &str, mut visit: impl FnMut(OsString)) {
    let Some(path) = wide_null(OsStr::new(path)) else {
        return;
    };
    let Some(value_name) = wide_null(OsStr::new(value_name)) else {
        return;
    };

    let mut key: HKEY = ptr::null_mut();
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            path.as_ptr(),
            0,
            KEY_WOW64_64KEY | KEY_READ,
            &mut key,
        )
    } != ERROR_SUCCESS
    {
        return;
    }
    let key = Key(key);
    let mut sub_keys = 0u32;
    let result_code = unsafe {
        RegQueryInfoKeyW(
            key.0,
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
    if result_code != ERROR_SUCCESS {
        return;
    }

    const MAX_KEY_LENGTH: usize = 256;
    let mut subkey_name = [0u16; MAX_KEY_LENGTH];
    let mut value = [0u16; 260];

    for index in 0..sub_keys {
        let mut name_len = (MAX_KEY_LENGTH - 1) as u32;
        let enum_result = unsafe {
            RegEnumKeyExW(
                key.0,
                index,
                subkey_name.as_mut_ptr(),
                &mut name_len,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if enum_result != ERROR_SUCCESS {
            continue;
        }
        subkey_name[name_len as usize] = 0;

        let mut value_len = (value.len() * size_of::<u16>()) as u32;
        let get_result = unsafe {
            RegGetValueW(
                key.0,
                subkey_name.as_ptr(),
                value_name.as_ptr(),
                RRF_RT_REG_SZ,
                ptr::null_mut(),
                value.as_mut_ptr().cast(),
                &mut value_len,
            )
        };
        if get_result != ERROR_SUCCESS {
            continue;
        }

        let mut units = (value_len as usize) / size_of::<u16>();
        if units > 0 && value[units - 1] == 0 {
            units -= 1;
        }

        visit(OsString::from_wide(&value[..units]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_unpaired_surrogates_and_appends_terminator() {
        let value = OsString::from_wide(&[0xD800]);
        assert_eq!(wide_null(&value).unwrap(), [0xD800, 0]);
    }

    #[test]
    fn rejects_embedded_nul() {
        assert!(wide_null(OsStr::new("a\0b")).is_none());
    }

    #[test]
    fn decodes_language_tags_in_order() {
        let mut buffer: Vec<_> = "zh-TW\0en-CA-".encode_utf16().collect();
        buffer.extend([0xD800, 0]);
        buffer.extend("en-US\0zh-CN\0\0".encode_utf16());
        assert_eq!(decode_language_tags(&buffer), ["zh-TW", "en-US", "zh-CN"]);
    }
}
