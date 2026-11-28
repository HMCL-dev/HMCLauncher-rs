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

/// Read a nonempty path from the environment.
pub(crate) fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Select `java.exe` when stdout is available, or `javaw.exe` for a windowed launch.
#[cfg(windows)]
pub const fn java_executable_name(has_stdout: bool) -> &'static str {
    cfg_select! {
        windows => {
            if has_stdout { "java.exe" } else { "javaw.exe" }
        }
        _ => "java",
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

#[cfg(windows)]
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
            _ => None,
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
