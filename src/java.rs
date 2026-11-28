use core::fmt::{self, Display, Formatter};
use std::ffi::OsString;
use std::path::PathBuf;

use crate::HMCL_EXPECTED_JAVA_MAJOR_VERSION;
use crate::win32::debug::log_verbose_fmt;
use crate::win32::java::read_java_version;
use crate::win32::platform::is_regular_file;

/// Collect the filesystem and JVM options needed to launch HMCL.
pub struct JavaOptions {
    pub workdir: PathBuf,
    pub jar_path: PathBuf,
    pub jvm_options: Option<OsString>,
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

/// Pair a Java executable path with the version discovered from its metadata.
pub struct JavaRuntime {
    pub version: JavaVersion,
    pub executable_path: PathBuf,
}

/// Own the set of discovered Java runtimes before launch selection.
pub struct JavaList {
    pub runtimes: Vec<JavaRuntime>,
}

impl JavaList {
    /// Create an empty runtime list.
    pub fn new() -> Self {
        Self {
            runtimes: Vec::new(),
        }
    }

    /// Add one candidate runtime when it exists, is unique, and is new enough.
    pub fn try_add(&mut self, java_executable: PathBuf) -> bool {
        if !is_regular_file(&java_executable) {
            return false;
        }

        if self
            .runtimes
            .iter()
            .any(|item| item.executable_path.as_os_str() == java_executable.as_os_str())
        {
            log_verbose_fmt(format_args!(
                "Ignore duplicate Java {}",
                java_executable.display()
            ));
            return false;
        }

        let version = read_java_version(&java_executable);
        let ignored = if version.is_acceptable() {
            ""
        } else {
            ", Ignored"
        };
        log_verbose_fmt(format_args!(
            "Found Java {}, Version {}{}",
            java_executable.display(),
            version,
            ignored
        ));

        if !version.is_acceptable() {
            return false;
        }

        self.runtimes.push(JavaRuntime {
            version,
            executable_path: java_executable,
        });
        true
    }

    /// Sort runtimes from lowest to highest version so callers can try the best
    /// match last-to-first.
    pub fn sort_by_version(&mut self) {
        self.runtimes
            .sort_by(|left, right| left.version.cmp(&right.version));
    }
}
