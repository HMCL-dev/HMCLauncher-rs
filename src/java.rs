use core::fmt::{self, Display, Formatter};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::{env, fs};

use self::windows::{java_from_path_entry, read_java_version};
use crate::HMCL_EXPECTED_JAVA_MAJOR_VERSION;
use crate::debug::{log, verbose};
use crate::platform::is_regular_file;
use crate::platform::process::{self, Argument};

#[cfg(windows)]
pub(crate) mod windows;

/// Collect the filesystem and JVM options needed to launch HMCL.
pub struct JavaOptions {
    pub workdir: PathBuf,
    pub jar_path: PathBuf,
    pub jvm_options: Option<OsString>,
}

/// Start HMCL in a new JVM and report whether the process was created.
pub(crate) fn launch_jvm(java_executable: &Path, options: &JavaOptions) -> bool {
    const DEFAULT_JVM_OPTIONS: &str = "-Xmx1G -XX:MinHeapFreeRatio=5 -XX:MaxHeapFreeRatio=15";
    let jvm_options = options
        .jvm_options
        .as_deref()
        .unwrap_or(OsStr::new(DEFAULT_JVM_OPTIONS));
    let arguments = [
        Argument::Raw(jvm_options),
        Argument::Raw(OsStr::new("-jar")),
        Argument::File(&options.jar_path),
    ];
    let launched = process::spawn(java_executable, &arguments, &options.workdir);
    if launched {
        log!(
            "Successfully launched HMCL with {}",
            java_executable.display()
        );
    } else {
        log!("Failed to launch HMCL with {}", java_executable.display());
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
    pub fn try_add(&mut self, java_executable: PathBuf) {
        if is_regular_file(&java_executable) {
            self.try_add_existing(java_executable);
        }
    }

    /// Consider a candidate whose path has already been checked.
    pub fn try_add_existing(&mut self, java_executable: PathBuf) {
        if self
            .runtimes
            .iter()
            .any(|item| item.executable_path.as_os_str() == java_executable.as_os_str())
        {
            verbose!("Ignore duplicate Java {}", java_executable.display());
            return;
        }

        let version = read_java_version(&java_executable);
        let acceptable = version.is_acceptable();
        let ignored = if acceptable { "" } else { ", Ignored" };
        verbose!(
            "Found Java {}, Version {version}{ignored}",
            java_executable.display()
        );

        if acceptable {
            self.runtimes.push(JavaRuntime {
                version,
                executable_path: java_executable,
            });
        }
    }

    /// Sort runtimes from lowest to highest version so callers can try the best
    /// match last-to-first.
    pub fn sort_by_version(&mut self) {
        self.runtimes.sort_by_key(|runtime| runtime.version);
    }
}

/// Search one directory for subdirectories that look like Java homes.
pub(crate) fn search_java_in_dir(
    result: &mut JavaList,
    basedir: &Path,
    java_executable_name: &str,
) {
    verbose!("Searching in directory: {}", basedir.display());
    if let Ok(entries) = fs::read_dir(basedir) {
        for entry in entries.flatten() {
            result.try_add(entry.path().join("bin").join(java_executable_name));
        }
    }
}

/// Probe each PATH entry for a Java executable.
pub(crate) fn search_java_in_path(result: &mut JavaList, path: &OsStr, java_executable_name: &str) {
    for entry in env::split_paths(path) {
        if let Some(executable) = java_from_path_entry(&entry, java_executable_name) {
            verbose!("Checking {}", executable.display());
            result.try_add(executable);
        }
    }
}
