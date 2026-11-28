use std::{env, path::PathBuf};

/// Treat only ordinary filesystem files as valid launcher targets.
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

/// An operating system supported by the launcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OS {
    /// Microsoft Windows.
    Windows,
}

impl OS {
    /// Return the operating system targeted by this build.
    pub const fn current() -> Self {
        cfg_select! {
            windows => Self::Windows,
            _ => compile_error!("Unsupported launcher target OS"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86,
    X86_64,
    ARM32,
    ARM64,
    RISCV64,
    LOONGARCH64,
    MIPS64EL,
}

impl Arch {
    /// Return the native processor architecture of the host system.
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

/// An operating system and its native processor architecture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    /// The operating system on which the launcher runs.
    pub os: OS,
    /// The system architecture used to select a Java runtime.
    pub arch: Arch,
}

impl Platform {
    /// Detect the host platform, including when the launcher runs under emulation.
    pub fn current() -> Self {
        Self {
            os: OS::current(),
            arch: Arch::current(),
        }
    }

    /// Return the Java launcher file name for the available standard output.
    pub const fn java_executable_name(self, has_stdout: bool) -> &'static str {
        match (self.os, has_stdout) {
            (OS::Windows, true) => "java.exe",
            (OS::Windows, false) => "javaw.exe",
        }
    }

    /// Return the HMCL-managed runtime directory name, if available for this platform.
    pub const fn hmcl_java_dir(self) -> Option<&'static str> {
        match (self.os, self.arch) {
            (OS::Windows, Arch::X86) => Some("windows-x86"),
            (OS::Windows, Arch::X86_64) => Some("windows-x86_64"),
            (OS::Windows, Arch::ARM64) => Some("windows-arm64"),
            _ => None,
        }
    }

    /// Return the HMCL download page, if available for this platform.
    pub const fn download_link(self) -> Option<&'static str> {
        match (self.os, self.arch) {
            (OS::Windows, Arch::X86) => Some("https://docs.hmcl.net/downloads/windows/x86.html"),
            (OS::Windows, Arch::X86_64) => {
                Some("https://docs.hmcl.net/downloads/windows/x86_64.html")
            }
            (OS::Windows, Arch::ARM64) => {
                Some("https://docs.hmcl.net/downloads/windows/arm64.html")
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Arch, OS, Platform};

    #[test]
    fn windows_architectures_without_hmcl_resources_return_none() {
        for arch in [
            Arch::ARM32,
            Arch::RISCV64,
            Arch::LOONGARCH64,
            Arch::MIPS64EL,
        ] {
            let platform = Platform {
                os: OS::Windows,
                arch,
            };
            assert_eq!(platform.hmcl_java_dir(), None);
            assert_eq!(platform.download_link(), None);
        }
    }
}
