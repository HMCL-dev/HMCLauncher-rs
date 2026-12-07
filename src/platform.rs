#[cfg(any(windows, all(target_os = "macos", target_arch = "x86_64")))]
use std::sync::LazyLock;
use std::{env, path::PathBuf};

#[cfg(windows)]
pub(crate) use windows::read_executable_arch;

/// Resolve links to an absolute path, preferring ordinary DOS and UNC paths on Windows.
pub(crate) fn canonicalize(path: &std::path::Path) -> std::io::Result<PathBuf> {
    let resolved = path.canonicalize();
    cfg_select! {
        windows => resolved.map(crate::win32::simplify_verbatim_path),
        unix => resolved,
    }
}

/// Return true for a regular file whose final path component is not a symlink.
#[cfg(windows)]
pub fn is_regular_file(path: &std::path::Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// Return whether the current user may execute the regular file at this path.
#[cfg(unix)]
pub(crate) fn is_executable_file(path: &std::path::Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    path.is_file()
        && CString::new(path.as_os_str().as_bytes())
            .is_ok_and(|name| unsafe { libc::access(name.as_ptr(), libc::X_OK) == 0 })
}

/// Read a nonempty path from the environment.
pub(crate) fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Java executable used for both graphical and console launches.
pub const JAVA_EXECUTABLE_NAME: &str = if cfg!(windows) { "java.exe" } else { "java" };

/// Processor architecture of a host or a Java executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    /// 32-bit x86 (IA-32).
    X86,
    /// 64-bit x86 (AMD64).
    X86_64,
    /// 32-bit Arm (AArch32).
    ARM32,
    /// 64-bit Arm (AArch64).
    ARM64,
    /// 64-bit RISC-V.
    RISCV64,
    /// 64-bit LoongArch.
    LOONGARCH64,
    /// Little-endian 64-bit MIPS.
    MIPS64EL,
}

impl Arch {
    /// Whether the launcher should try executables of this architecture on the current host.
    pub(crate) fn is_supported(self) -> bool {
        if self == Self::target() || self == Self::current() {
            return true;
        }
        cfg_select! {
            windows => windows::is_arch_supported(self),
            all(target_os = "macos", target_arch = "aarch64") => self == Self::X86_64
                && std::path::Path::new("/usr/libexec/rosetta/runtime").is_file(),
            _ => false,
        }
    }

    /// Whether executables for this architecture use a 64-bit address space.
    pub(crate) const fn is_64_bit(self) -> bool {
        match self {
            Self::X86 | Self::ARM32 => false,
            Self::X86_64 | Self::ARM64 | Self::RISCV64 | Self::LOONGARCH64 | Self::MIPS64EL => true,
        }
    }

    /// Map architecture names used in JDK release files to launcher architectures.
    pub(crate) fn from_java_name(arch: &str) -> Option<Self> {
        const ALIASES: &[(Arch, &[&str])] = &[
            (Arch::X86, &["x86", "i386", "i486", "i586", "i686"]),
            (Arch::X86_64, &["x86_64", "amd64", "x64"]),
            (
                Arch::ARM32,
                &["arm", "arm32", "aarch32", "armhf", "armv6l", "armv7l"],
            ),
            (Arch::ARM64, &["aarch64", "arm64"]),
            (Arch::RISCV64, &["riscv64"]),
            (Arch::LOONGARCH64, &["loongarch64"]),
            (Arch::MIPS64EL, &["mips64el"]),
        ];
        ALIASES.iter().find_map(|&(architecture, names)| {
            names
                .iter()
                .any(|name| arch.eq_ignore_ascii_case(name))
                .then_some(architecture)
        })
    }

    /// Return the native host architecture, falling back to [`Self::target`] if unknown.
    pub fn current() -> Self {
        cfg_select! {
            windows => {
                static NATIVE_ARCH: LazyLock<Arch> = LazyLock::new(windows::detect_native_arch);
                *NATIVE_ARCH
            }
            all(target_os = "macos", target_arch = "x86_64") => {
                static NATIVE_ARCH: LazyLock<Arch> = LazyLock::new(|| {
                    let mut translated: libc::c_int = 0;
                    let mut size = std::mem::size_of_val(&translated);
                    // Rosetta sets this flag for x86-64 processes running on Apple silicon.
                    let status = unsafe {
                        libc::sysctlbyname(
                            c"sysctl.proc_translated".as_ptr(),
                            (&raw mut translated).cast(),
                            &mut size,
                            std::ptr::null_mut(),
                            0,
                        )
                    };
                    if status == 0 && translated == 1 { Arch::ARM64 } else { Arch::target() }
                });
                *NATIVE_ARCH
            }
            _ => Self::target(),
        }
    }

    /// Return the processor architecture this binary was compiled for.
    /// An i686 launcher returns [`Arch::X86`] even on a 64-bit host.
    pub const fn target() -> Self {
        cfg_select! {
            target_arch = "x86" => Self::X86,
            target_arch = "x86_64" => Self::X86_64,
            target_arch = "arm" => Self::ARM32,
            target_arch = "aarch64" => Self::ARM64,
            target_arch = "riscv64" => Self::RISCV64,
            target_arch = "loongarch64" => Self::LOONGARCH64,
            all(target_arch = "mips64", target_endian = "little") => Self::MIPS64EL,
            _ => compile_error!("Unsupported launcher target architecture"),
        }
    }

    /// Return the directory name for a JRE bundled alongside the launcher.
    pub fn bundled_jre_dir(self) -> &'static str {
        match self {
            Self::X86 => "jre-x86",
            Self::X86_64 => "jre-x64",
            Self::ARM32 => "jre-arm32",
            Self::ARM64 => "jre-arm64",
            Self::RISCV64 => "jre-riscv64",
            Self::LOONGARCH64 => "jre-loongarch64",
            Self::MIPS64EL => "jre-mips64el",
        }
    }

    /// Return the architecture label used in the launcher log.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::X86 => "x86",
            Self::X86_64 => "x86-64",
            Self::ARM32 => "arm32",
            Self::ARM64 => "arm64",
            Self::RISCV64 => "riscv64",
            Self::LOONGARCH64 => "loongarch64",
            Self::MIPS64EL => "mips64el",
        }
    }

    /// Return the HMCL-managed runtime directory name, if available for this platform.
    pub const fn hmcl_java_dir(self) -> Option<&'static str> {
        cfg_select! {
            windows => Some(match self {
                Self::X86 => "windows-x86",
                Self::X86_64 => "windows-x86_64",
                Self::ARM64 => "windows-arm64",
                _ => return None,
            }),
            target_os = "linux" => Some(match self {
                Self::X86 => "linux-x86",
                Self::X86_64 => "linux-x86_64",
                Self::ARM32 => "linux-arm32",
                Self::ARM64 => "linux-arm64",
                Self::RISCV64 => "linux-riscv64",
                Self::LOONGARCH64 => "linux-loongarch64",
                Self::MIPS64EL => "linux-mips64el",
            }),
            target_os = "macos" => match self {
                Self::X86_64 => Some("macos-x86_64"),
                Self::ARM64 => Some("macos-arm64"),
                _ => None,
            },
            target_os = "freebsd" => match self {
                Self::X86_64 => Some("freebsd-x86_64"),
                _ => None,
            },
            _ => None,
        }
    }

    /// Return the HMCL download page, if available for this platform.
    pub const fn download_link(self) -> Option<&'static str> {
        cfg_select! {
            windows => Some(match self {
                Self::X86 => "https://docs.hmcl.net/downloads/windows/x86.html",
                Self::X86_64 => "https://docs.hmcl.net/downloads/windows/x86_64.html",
                Self::ARM64 => "https://docs.hmcl.net/downloads/windows/arm64.html",
                _ => return None,
            }),
            target_os = "linux" => Some(match self {
                Self::X86 => "https://docs.hmcl.net/downloads/linux/x86.html",
                Self::X86_64 => "https://docs.hmcl.net/downloads/linux/x86_64.html",
                Self::ARM32 => "https://docs.hmcl.net/downloads/linux/arm32.html",
                Self::ARM64 => "https://docs.hmcl.net/downloads/linux/arm64.html",
                Self::RISCV64 => "https://docs.hmcl.net/downloads/linux/riscv64.html",
                Self::LOONGARCH64 => "https://docs.hmcl.net/downloads/linux/loongarch64.html",
                Self::MIPS64EL => return None,
            }),
            target_os = "macos" => match self {
                Self::X86_64 => Some("https://docs.hmcl.net/downloads/macos/x86_64.html"),
                Self::ARM64 => Some("https://docs.hmcl.net/downloads/macos/arm64.html"),
                _ => None,
            },
            _ => None,
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::Arch;
    use std::ffi::CStr;
    use std::fs::File;
    use std::io::{Read, Seek, SeekFrom};
    use std::path::Path;
    use windows_sys::Win32::Foundation::{FARPROC, HANDLE};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::SystemInformation::{
        IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM,
        IMAGE_FILE_MACHINE_ARM64, IMAGE_FILE_MACHINE_ARMNT, IMAGE_FILE_MACHINE_I386,
        IMAGE_FILE_MACHINE_THUMB,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    use windows_sys::core::{HRESULT, w};

    /// Look up an optional kernel32 export without requiring it on Windows 7.
    fn kernel32_proc(name: &CStr) -> FARPROC {
        let module = unsafe { GetModuleHandleW(w!("kernel32.dll")) };
        if module.is_null() {
            return None;
        }
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }
    }

    /// PE machine types, with the preferred identifier for each architecture first.
    const MACHINE_ARCHES: &[(IMAGE_FILE_MACHINE, Arch)] = &[
        (IMAGE_FILE_MACHINE_I386, Arch::X86),
        (IMAGE_FILE_MACHINE_AMD64, Arch::X86_64),
        (IMAGE_FILE_MACHINE_ARMNT, Arch::ARM32),
        (IMAGE_FILE_MACHINE_ARM64, Arch::ARM64),
        (0x5064, Arch::RISCV64),
        (0x6264, Arch::LOONGARCH64),
        (IMAGE_FILE_MACHINE_ARM, Arch::ARM32),
        (IMAGE_FILE_MACHINE_THUMB, Arch::ARM32),
    ];

    /// Check whether Windows can launch a guest executable of this architecture.
    pub(super) fn is_arch_supported(arch: Arch) -> bool {
        use windows_sys::Win32::System::Threading::{MACHINE_ATTRIBUTES, UserEnabled};

        let Some(&(machine, _)) = MACHINE_ARCHES
            .iter()
            .find(|(_, candidate)| *candidate == arch)
        else {
            return false;
        };
        if let Some(address) = kernel32_proc(c"GetMachineTypeAttributes") {
            let query: unsafe extern "system" fn(
                IMAGE_FILE_MACHINE,
                *mut MACHINE_ATTRIBUTES,
            ) -> HRESULT = unsafe { std::mem::transmute(address) };
            let mut attributes = 0;
            let result = unsafe { query(machine, &mut attributes) };
            if result == 0 {
                return attributes & UserEnabled != 0;
            }
        }
        // Older Windows versions can report support for 32-bit WOW64 guests.
        if !arch.is_64_bit()
            && let Some(address) = kernel32_proc(c"IsWow64GuestMachineSupported")
        {
            let query: unsafe extern "system" fn(IMAGE_FILE_MACHINE, *mut i32) -> HRESULT =
                unsafe { std::mem::transmute(address) };
            let mut supported = 0;
            let result = unsafe { query(machine, &mut supported) };
            if result == 0 {
                return supported != 0;
            }
        }
        // On older x64 Windows, let CreateProcess determine whether WOW64 is available.
        arch == Arch::X86 && Arch::current() == Arch::X86_64
    }

    /// Map a Windows machine identifier to a known launcher architecture.
    fn arch_from_machine(machine: IMAGE_FILE_MACHINE) -> Option<Arch> {
        MACHINE_ARCHES
            .iter()
            .find_map(|&(id, arch)| (id == machine).then_some(arch))
    }

    /// Return the native Windows architecture, falling back to the build target if unrecognized.
    pub(super) fn detect_native_arch() -> Arch {
        use windows_sys::Win32::System::SystemInformation::{
            GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64,
            SYSTEM_INFO,
        };

        // Resolve the newer API at runtime so the same executable loads on Windows 7.
        'wow64: {
            /// The ABI of the optional kernel32 export reporting process and native machine types.
            type IsWow64Process2 = unsafe extern "system" fn(HANDLE, *mut u16, *mut u16) -> i32;
            let Some(address) = kernel32_proc(c"IsWow64Process2") else {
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

        let mut info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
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

    #[cfg(test)]
    mod tests {
        use super::{Arch, read_pe_arch};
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
    }
}

#[cfg(test)]
mod tests {
    /// Both the native and the currently executing architecture are known to work.
    #[test]
    fn supports_native_and_running_architectures() {
        assert!(super::Arch::current().is_supported());
        assert!(super::Arch::target().is_supported());
    }

    /// Windows architectures without HMCL resources have neither a managed directory nor a download URL.
    #[cfg(windows)]
    #[test]
    fn windows_architectures_without_hmcl_resources_return_none() {
        use super::Arch;

        for arch in [
            Arch::ARM32,
            Arch::RISCV64,
            Arch::LOONGARCH64,
            Arch::MIPS64EL,
        ] {
            assert_eq!(arch.hmcl_java_dir(), None);
            assert_eq!(arch.download_link(), None);
        }
    }

    /// Each supported Mac architecture maps to its own HMCL Java resources.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_java_resources_match_each_architecture() {
        use super::Arch;

        for (arch, name) in [(Arch::X86_64, "x86_64"), (Arch::ARM64, "arm64")] {
            assert_eq!(arch.hmcl_java_dir().unwrap(), format!("macos-{name}"));
            assert_eq!(
                arch.download_link().unwrap(),
                format!("https://docs.hmcl.net/downloads/macos/{name}.html")
            );
        }
        assert_eq!(Arch::X86.hmcl_java_dir(), None);
        assert_eq!(Arch::X86.download_link(), None);
    }
}
