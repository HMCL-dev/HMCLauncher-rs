use core::mem::zeroed;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::SystemInformation::{
    GetNativeSystemInfo, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64,
    PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::core::{PCWSTR, s, w};

use crate::platform::Arch;

impl Arch {
    /// Detect the native system architecture while staying compatible with
    /// Windows 7.
    pub fn current() -> Self {
        unsafe {
            let kernel32: HMODULE = GetModuleHandleW(w!("Kernel32.dll"));
            if !kernel32.is_null() {
                let proc = GetProcAddress(kernel32, s!("IsWow64Process2"));
                if let Some(raw_proc) = proc {
                    // Resolve the newer API dynamically so the launcher still
                    // runs on Windows 7 where the symbol does not exist.
                    type IsWow64Process2Fn = unsafe extern "system" fn(
                        *mut core::ffi::c_void,
                        *mut u16,
                        *mut u16,
                    ) -> i32;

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
                            IMAGE_FILE_MACHINE_ARM64 => Self::ARM64,
                            IMAGE_FILE_MACHINE_AMD64 => Self::X86_64,
                            _ => Self::X86,
                        };
                    }
                }
            }

            // Fall back to the older system-info path when the modern API is
            // unavailable or fails.
            let mut system_info: SYSTEM_INFO = zeroed();
            GetNativeSystemInfo(&mut system_info);
            match system_info.Anonymous.Anonymous.wProcessorArchitecture {
                PROCESSOR_ARCHITECTURE_ARM64 => Self::ARM64,
                PROCESSOR_ARCHITECTURE_AMD64 => Self::X86_64,
                _ => Self::X86,
            }
        }
    }

    /// Return the HMCL-managed runtime directory name for this architecture.
    pub fn hmcl_java_dir(self) -> &'static str {
        match self {
            Self::ARM64 => "windows-arm64",
            Self::X86_64 => "windows-x86_64",
            Self::X86 => "windows-x86",
        }
    }

    /// Return the HMCL download page for this architecture.
    pub fn download_link(self) -> PCWSTR {
        match self {
            Self::ARM64 => w!("https://docs.hmcl.net/downloads/windows/arm64.html"),
            Self::X86_64 => w!("https://docs.hmcl.net/downloads/windows/x86_64.html"),
            Self::X86 => w!("https://docs.hmcl.net/downloads/windows/x86.html"),
        }
    }
}

/// Treat only ordinary filesystem files as valid launcher targets.
pub fn is_regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.is_file() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    })
}
