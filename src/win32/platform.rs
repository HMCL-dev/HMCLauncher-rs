use core::mem::zeroed;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{HMODULE, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GetNativeSystemInfo, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64,
    PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::core::{s, w};

use crate::platform::Arch;
use crate::time::LocalTime;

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

/// Detect the native system architecture while staying compatible with Windows 7.
pub(crate) fn detect_native_arch() -> Arch {
    unsafe {
        let kernel32: HMODULE = GetModuleHandleW(w!("Kernel32.dll"));
        if !kernel32.is_null() {
            let proc = GetProcAddress(kernel32, s!("IsWow64Process2"));
            if let Some(raw_proc) = proc {
                // Resolve the newer API dynamically so the launcher still
                // runs on Windows 7 where the symbol does not exist.
                type IsWow64Process2Fn =
                    unsafe extern "system" fn(*mut core::ffi::c_void, *mut u16, *mut u16) -> i32;

                // Use the native machine type instead of the process type
                // so a 32-bit build still sees a 64-bit host correctly.
                let mut process_machine = 0u16;
                let mut native_machine = 0u16;
                let func: IsWow64Process2Fn = core::mem::transmute(raw_proc);
                if func(
                    GetCurrentProcess(),
                    &mut process_machine,
                    &mut native_machine,
                ) != 0
                {
                    return match native_machine {
                        IMAGE_FILE_MACHINE_AMD64 => Arch::X86_64,
                        IMAGE_FILE_MACHINE_ARM64 => Arch::ARM64,
                        _ => Arch::target(),
                    };
                }
            }
        }

        // Fall back to the older system-info path when the modern API is
        // unavailable or fails.
        let mut system_info: SYSTEM_INFO = zeroed();
        GetNativeSystemInfo(&mut system_info);
        match system_info.Anonymous.Anonymous.wProcessorArchitecture {
            PROCESSOR_ARCHITECTURE_AMD64 => Arch::X86_64,
            PROCESSOR_ARCHITECTURE_ARM64 => Arch::ARM64,
            _ => Arch::target(),
        }
    }
}

/// Treat only ordinary filesystem files as valid launcher targets.
pub fn is_regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.is_file() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    })
}
