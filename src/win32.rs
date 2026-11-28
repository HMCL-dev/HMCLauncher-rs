//! Windows system services and PE executable metadata used by the launcher.
use crate::platform::Arch;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, IsTerminal, Read, Seek, SeekFrom, Write};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::ptr;
use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType, GetFileVersionInfoSizeW,
    GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
    RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};
use windows_sys::Win32::System::SystemInformation::IMAGE_FILE_MACHINE;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDOK, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE,
    MessageBoxW, SW_SHOW,
};
use windows_sys::core::{s, w};

/// Preserve Windows code units and append a terminator, rejecting embedded NULs.
fn wide_null(value: &OsStr) -> Option<Vec<u16>> {
    let mut units: Vec<u16> = value.encode_wide().collect();
    if units.contains(&0) {
        return None;
    }
    units.push(0);
    Some(units)
}

/// Yield the user's UI language names in preference order, or none on failure.
pub(crate) fn preferred_ui_languages() -> impl Iterator<Item = String> {
    let mut count = 0;
    let mut buffer = Vec::new();
    loop {
        let mut size = 0;
        if unsafe {
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, ptr::null_mut(), &mut size)
        } == 0
            || size == 0
        {
            break;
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
            return decode_ui_languages(buffer);
        }
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
            break;
        }
    }
    decode_ui_languages(Vec::new())
}

/// Decode names up to the first empty entry, skipping malformed UTF-16.
fn decode_ui_languages(buffer: Vec<u16>) -> impl Iterator<Item = String> {
    let mut offset = 0;
    std::iter::from_fn(move || {
        let tag = buffer.get(offset..)?.split(|&unit| unit == 0).next()?;
        if tag.is_empty() {
            return None;
        }
        offset += tag.len() + 1;
        Some(String::from_utf16(tag))
    })
    .filter_map(Result::ok)
}

/// Return whether stdout refers to a character device, file, or pipe.
fn has_stdout() -> bool {
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    !handle.is_null()
        && handle != INVALID_HANDLE_VALUE
        && matches!(
            unsafe { GetFileType(handle) },
            FILE_TYPE_CHAR | FILE_TYPE_DISK | FILE_TYPE_PIPE
        )
}

/// Keep inherited stdout or try the parent console, returning whether stdout is available.
pub(crate) fn init_stdout() -> bool {
    if has_stdout() {
        return true;
    }
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 && io::stdout().is_terminal() {
        let _ = writeln!(io::stdout().lock());
    }
    has_stdout()
}

/// Map a Windows machine identifier to a known launcher architecture.
const fn arch_from_machine(machine: IMAGE_FILE_MACHINE) -> Option<Arch> {
    use windows_sys::Win32::System::SystemInformation::{
        IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM, IMAGE_FILE_MACHINE_ARM64,
        IMAGE_FILE_MACHINE_ARMNT, IMAGE_FILE_MACHINE_I386, IMAGE_FILE_MACHINE_THUMB,
    };

    const IMAGE_FILE_MACHINE_RISCV64: IMAGE_FILE_MACHINE = 0x5064;
    const IMAGE_FILE_MACHINE_LOONGARCH64: IMAGE_FILE_MACHINE = 0x6264;

    match machine {
        IMAGE_FILE_MACHINE_I386 => Some(Arch::X86),
        IMAGE_FILE_MACHINE_AMD64 => Some(Arch::X86_64),
        IMAGE_FILE_MACHINE_ARM | IMAGE_FILE_MACHINE_ARMNT | IMAGE_FILE_MACHINE_THUMB => {
            Some(Arch::ARM32)
        }
        IMAGE_FILE_MACHINE_ARM64 => Some(Arch::ARM64),
        IMAGE_FILE_MACHINE_RISCV64 => Some(Arch::RISCV64),
        IMAGE_FILE_MACHINE_LOONGARCH64 => Some(Arch::LOONGARCH64),
        _ => None,
    }
}

/// Return the native Windows architecture, falling back to the build target if unrecognized.
pub(crate) fn detect_native_arch() -> Arch {
    use windows_sys::Win32::System::SystemInformation::{
        GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64,
        SYSTEM_INFO,
    };

    // Resolve the newer API at runtime so the same executable loads on Windows 7.
    'wow64: {
        /// The ABI of the optional kernel32 export reporting process and native machine types.
        type IsWow64Process2 = unsafe extern "system" fn(HANDLE, *mut u16, *mut u16) -> i32;
        let kernel32 = unsafe { GetModuleHandleW(w!("kernel32.dll")) };
        if kernel32.is_null() {
            break 'wow64;
        }
        let Some(address) = (unsafe { GetProcAddress(kernel32, s!("IsWow64Process2")) }) else {
            break 'wow64;
        };
        // GetProcAddress returned the kernel32 export with the ABI declared above.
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
            break 'wow64;
        }
        return arch_from_machine(native_machine).unwrap_or_else(Arch::target);
    }

    let mut info: SYSTEM_INFO = unsafe { zeroed() };
    unsafe { GetNativeSystemInfo(&mut info) };
    match unsafe { info.Anonymous.Anonymous.wProcessorArchitecture } {
        PROCESSOR_ARCHITECTURE_AMD64 => Arch::X86_64,
        PROCESSOR_ARCHITECTURE_ARM64 => Arch::ARM64,
        _ => Arch::target(),
    }
}

/// Read the target architecture from an executable's PE header.
pub(crate) fn read_executable_arch(path: &Path) -> Option<Arch> {
    read_pe_arch(File::open(path).ok()?)
}

/// Read the architecture of a PE stream positioned at the start of the image.
fn read_pe_arch(mut file: impl Read + Seek) -> Option<Arch> {
    let mut dos_header = [0; 64];
    file.read_exact(&mut dos_header).ok()?;
    if &dos_header[..2] != b"MZ" {
        return None;
    }
    let pe_offset = i32::from_le_bytes(dos_header[0x3c..].try_into().ok()?);
    if pe_offset < dos_header.len() as i32 {
        return None;
    }
    file.seek(SeekFrom::Start(pe_offset as u64)).ok()?;
    let mut pe_header = [0; 24];
    file.read_exact(&mut pe_header).ok()?;
    if &pe_header[..4] != b"PE\0\0" {
        return None;
    }
    arch_from_machine(u16::from_le_bytes([pe_header[4], pe_header[5]]))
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

    // The root value points into the live resource buffer and its reported length covers the struct.
    let info = unsafe { info_ptr.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    Some([
        (info.dwFileVersionMS >> 16) as u16,
        info.dwFileVersionMS as u16,
        (info.dwFileVersionLS >> 16) as u16,
        info.dwFileVersionLS as u16,
    ])
}

/// Return the selected button, or zero if the dialog could not be shown.
fn message_box(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let Some(text) = wide_null(text.as_ref()) else {
        return 0;
    };
    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), ptr::null(), style) }
}

/// Show an error dialog with an OK button.
pub(crate) fn show_error(text: &str) {
    message_box(text, MB_OK | MB_ICONERROR);
}

/// Show a warning dialog and return true only when the user selects OK.
pub(crate) fn confirm(text: &str) -> bool {
    message_box(text, MB_OKCANCEL | MB_ICONWARNING) == IDOK
}

/// Ask the Windows shell to open a URL in its registered handler.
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
    use std::io::Cursor;

    /// Known machine types need only the headers, while malformed headers yield no architecture.
    #[test]
    fn reads_pe_machine_without_version_resources() {
        let mut image = [0; 0x80 + 24];
        image[..2].copy_from_slice(b"MZ");
        image[0x3c..0x40].copy_from_slice(&0x80_i32.to_le_bytes());
        image[0x80..0x84].copy_from_slice(b"PE\0\0");
        for (machine, arch) in [
            (0x014c_u16, Some(Arch::X86)),
            (0x8664, Some(Arch::X86_64)),
            (0x01c4, Some(Arch::ARM32)),
            (0xaa64, Some(Arch::ARM64)),
            (0x5064, Some(Arch::RISCV64)),
            (0x6264, Some(Arch::LOONGARCH64)),
            (0, None),
        ] {
            image[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
            assert_eq!(read_pe_arch(Cursor::new(&image)), arch);
        }

        image[0x84..0x86].copy_from_slice(&0x014c_u16.to_le_bytes());
        for size in [0, 0x3f, 0x80, 0x85] {
            assert_eq!(read_pe_arch(Cursor::new(&image[..size])), None);
        }
        image[0x80] = 0;
        assert_eq!(read_pe_arch(Cursor::new(&image)), None);
        image[0x80] = b'P';
        image[0] = 0;
        assert_eq!(read_pe_arch(Cursor::new(&image)), None);
    }

    /// Invalid UTF-16 is skipped without disturbing preference order or reading past the terminator.
    #[test]
    fn decodes_ui_languages_in_order_until_the_terminator() {
        let mut buffer: Vec<_> = "zh-TW\0!\0en-CA-".encode_utf16().collect();
        buffer.extend([0xD800, 0]);
        buffer.extend("en-US\0zh-CN\0\0fr-FR\0".encode_utf16());
        let mut languages = decode_ui_languages(buffer);
        assert!(languages.by_ref().eq(["zh-TW", "!", "en-US", "zh-CN"]));
        assert_eq!(languages.next(), None);
        assert_eq!(decode_ui_languages(Vec::new()).next(), None);
    }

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
