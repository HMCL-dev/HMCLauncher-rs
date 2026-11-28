use core::mem::size_of;
use core::ptr;
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStringExt;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
    RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};

use super::wide::wide_null;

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
