use std::{env, path::PathBuf};

/// Return true for a regular file whose final path component is not a reparse point.
#[cfg(windows)]
pub fn is_regular_file(path: &std::path::Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

    std::fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.is_file() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    })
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

/// Return the Java executable name, selecting the windowed variant on Windows without stdout.
pub const fn java_executable_name(has_stdout: bool) -> &'static str {
    cfg_select! {
        windows => {
            if has_stdout { "java.exe" } else { "javaw.exe" }
        }
        unix => {
            let _ = has_stdout;
            "java"
        }
    }
}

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
    /// Map architecture names used in JDK release files to launcher architectures.
    pub(crate) fn from_java_name(arch: &str) -> Option<Self> {
        match arch {
            "x86" | "i386" | "i486" | "i586" | "i686" => Some(Self::X86),
            "x86_64" | "amd64" | "x64" => Some(Self::X86_64),
            "arm" | "arm32" | "armhf" | "armv6l" | "armv7l" => Some(Self::ARM32),
            "aarch64" | "arm64" => Some(Self::ARM64),
            "riscv64" => Some(Self::RISCV64),
            "loongarch64" => Some(Self::LOONGARCH64),
            "mips64el" => Some(Self::MIPS64EL),
            _ => None,
        }
    }

    /// Return the native host architecture, falling back to [`Self::target`] if unknown.
    pub fn current() -> Self {
        cfg_select! {
            windows => crate::win32::detect_native_arch(),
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
}

impl Arch {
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
            target_os = "freebsd" => match self {
                Self::X86_64 => Some("freebsd-x86_64"),
                _ => None,
            },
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
            target_os = "freebsd" => None,
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::Arch;

    /// Windows architectures without HMCL resources have neither a managed directory nor a download URL.
    #[test]
    fn windows_architectures_without_hmcl_resources_return_none() {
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
}
