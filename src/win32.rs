//! Windows command line, string conversion, standard handles, and registry access.
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::ptr;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
    RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};

/// Return the raw argument tail so Java can distinguish quoted and unquoted wildcards.
pub(crate) fn raw_command_line_args() -> Option<OsString> {
    use windows_sys::Win32::Globalization::lstrlenW;
    use windows_sys::Win32::System::Environment::GetCommandLineW;

    // SAFETY: GetCommandLineW returns a process-owned, NUL-terminated UTF-16 string.
    let units = unsafe {
        let command_line = GetCommandLineW();
        std::slice::from_raw_parts(command_line, lstrlenW(command_line) as usize)
    };
    // In argv[0], quotes toggle quoting even after a backslash.
    let mut quoted = false;
    for (index, &unit) in units.iter().enumerate() {
        if unit == u16::from(b'"') {
            quoted = !quoted;
        } else if !quoted && (unit == u16::from(b' ') || unit == u16::from(b'\t')) {
            return Some(OsString::from_wide(&units[index + 1..]));
        }
    }
    None
}

/// Return whether a standard stream refers to a character device, file, or pipe.
pub(crate) fn has_standard_stream(id: windows_sys::Win32::System::Console::STD_HANDLE) -> bool {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
    };
    use windows_sys::Win32::System::Console::GetStdHandle;

    let handle = unsafe { GetStdHandle(id) };
    !handle.is_null()
        && handle != INVALID_HANDLE_VALUE
        && matches!(
            unsafe { GetFileType(handle) },
            FILE_TYPE_CHAR | FILE_TYPE_DISK | FILE_TYPE_PIPE
        )
}

/// Preserve Windows code units and append a terminator, rejecting embedded NULs.
pub(crate) fn wide_null(value: &OsStr) -> Option<Vec<u16>> {
    let mut units: Vec<u16> = value.encode_wide().collect();
    if units.contains(&0) {
        return None;
    }
    units.push(0);
    Some(units)
}

/// An owned registry key that closes on drop.
struct Key(
    /// A handle obtained from a successful registry key open.
    HKEY,
);

impl Drop for Key {
    /// Release the owned registry handle.
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

/// Visit readable `REG_SZ` values with the given name in immediate subkeys of the 64-bit HKLM view.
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

    /// Win32 arguments retain unpaired surrogates and end in NUL.
    #[test]
    fn preserves_unpaired_surrogates_and_appends_terminator() {
        let value = OsString::from_wide(&[0xD800]);
        assert_eq!(wide_null(&value).unwrap(), [0xD800, 0]);
    }

    /// An embedded NUL would truncate the argument passed to Windows.
    #[test]
    fn rejects_embedded_nul() {
        assert!(wide_null(OsStr::new("a\0b")).is_none());
    }
}
