use core::fmt::{self, Display, Formatter};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::HMCL_EXPECTED_JAVA_MAJOR_VERSION;
use crate::debug::log;
use crate::platform::Arch;
use crate::win32::{read_executable_arch, read_file_version};

mod discovery;

pub(crate) use discovery::find_java_runtimes;

/// Collect the filesystem and JVM options needed to launch HMCL.
pub struct JavaOptions<'a> {
    pub workdir: &'a Path,
    pub jar_path: &'a Path,
    pub jvm_options: Option<OsString>,
}

/// Start HMCL in a new JVM and report whether the process was created.
pub(crate) fn launch_jvm(runtime: &JavaRuntime, options: &JavaOptions<'_>) -> bool {
    const DEFAULT_JVM_OPTIONS: &str = "-Xmx1G -XX:MinHeapFreeRatio=5 -XX:MaxHeapFreeRatio=15";
    let jvm_options = options
        .jvm_options
        .as_deref()
        .unwrap_or(OsStr::new(DEFAULT_JVM_OPTIONS));
    let mut command = Command::new(&runtime.executable_path);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Console::GetConsoleCP;
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, NORMAL_PRIORITY_CLASS};

        let mut flags = NORMAL_PRIORITY_CLASS;
        if unsafe { GetConsoleCP() } == 0 {
            flags |= CREATE_NO_WINDOW;
        }
        command.raw_arg(jvm_options).creation_flags(flags);
    }

    let launched = command
        .arg("-jar")
        .arg(options.jar_path)
        .current_dir(options.workdir)
        .spawn()
        .is_ok();
    if launched {
        log!(
            "Successfully launched HMCL with {}",
            runtime.executable_path.display()
        );
    } else {
        log!(
            "Failed to launch HMCL with {}",
            runtime.executable_path.display()
        );
    }
    launched
}

/// Represent a four-part Java executable version extracted from PE metadata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct JavaVersion {
    pub major: u16,
    pub minor: u16,
    pub build: u16,
    pub revision: u16,
}

impl JavaVersion {
    /// Check whether the discovered runtime meets HMCL's minimum Java level.
    pub fn is_acceptable(self) -> bool {
        self.major >= HMCL_EXPECTED_JAVA_MAJOR_VERSION
    }
}

impl Display for JavaVersion {
    /// Format the Java version for logs.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        if self.major == 0 {
            formatter.write_str("Unknown")
        } else {
            write!(
                formatter,
                "{}.{}.{}.{}",
                self.major, self.minor, self.build, self.revision
            )
        }
    }
}

/// Where a Java executable was first accepted during discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JavaSource {
    HmclJavaHome,
    Bundled,
    LauncherManagedDirectory,
    JavaHome,
    AppDataManagedDirectory,
    Path,
    ProgramFiles,
    Registry,
}

/// A discovered Java executable and its metadata.
pub struct JavaRuntime {
    pub(crate) source: JavaSource,
    pub version: JavaVersion,
    pub arch: Option<Arch>,
    pub executable_path: PathBuf,
}

impl JavaRuntime {
    /// Read the version and architecture of an existing Java executable.
    fn from_executable(executable_path: PathBuf, source: JavaSource) -> Self {
        let [major, minor, build, revision] =
            read_file_version(&executable_path).unwrap_or_default();
        Self {
            source,
            version: JavaVersion {
                major,
                minor,
                build,
                revision,
            },
            arch: read_executable_arch(&executable_path),
            executable_path,
        }
    }
}
