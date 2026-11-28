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
    ARM64,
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
            target_arch = "aarch64" => Self::ARM64,
            _ => compile_error!("Unsupported launcher target architecture"),
        }
    }

    pub fn bundled_jre_dir(self) -> &'static str {
        match self {
            Self::X86 => "jre-x86",
            Self::X86_64 => "jre-x64",
            Self::ARM64 => "jre-arm64",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::X86 => "x86",
            Self::X86_64 => "x86-64",
            Self::ARM64 => "arm64",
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

    /// Return the HMCL-managed runtime directory name for this platform.
    pub const fn hmcl_java_dir(self) -> &'static str {
        match (self.os, self.arch) {
            (OS::Windows, Arch::X86) => "windows-x86",
            (OS::Windows, Arch::X86_64) => "windows-x86_64",
            (OS::Windows, Arch::ARM64) => "windows-arm64",
        }
    }

    /// Return the HMCL download page for this platform.
    pub const fn download_link(self) -> &'static str {
        match (self.os, self.arch) {
            (OS::Windows, Arch::X86) => "https://docs.hmcl.net/downloads/windows/x86.html",
            (OS::Windows, Arch::X86_64) => "https://docs.hmcl.net/downloads/windows/x86_64.html",
            (OS::Windows, Arch::ARM64) => "https://docs.hmcl.net/downloads/windows/arm64.html",
        }
    }
}
