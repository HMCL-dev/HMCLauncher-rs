use core::mem::size_of;
use core::ptr;
use std::path::Path;
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::core::w;

use super::wide::wide_null;

/// Read the four components of the file version from a PE version resource.
pub(crate) fn read(path: &Path) -> Option<[u16; 4]> {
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
