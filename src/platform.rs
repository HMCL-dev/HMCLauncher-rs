use std::path::PathBuf;

#[cfg(windows)]
pub use crate::win32::platform::{get_env_path, get_env_var, is_regular_file};

/// The launcher's working directory and the file name passed to `java -jar`.
pub struct SelfPath {
    pub workdir: PathBuf,
    pub jar_path: PathBuf,
}

pub fn get_self_path() -> Option<SelfPath> {
    let path = std::env::current_exe().ok()?;
    Some(SelfPath {
        workdir: path.parent()?.to_owned(),
        jar_path: PathBuf::from(path.file_name()?),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86,
    X86_64,
    ARM64,
}

impl Arch {
    pub fn bundled_jre_dir(self) -> &'static str {
        match self {
            Self::ARM64 => "jre-arm64",
            Self::X86_64 => "jre-x64",
            Self::X86 => "jre-x86",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::ARM64 => "arm64",
            Self::X86_64 => "x86-64",
            Self::X86 => "x86",
        }
    }
}
