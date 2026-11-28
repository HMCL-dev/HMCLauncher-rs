use core::fmt::{self, Display, Formatter};

use crate::HMCL_EXPECTED_JAVA_MAJOR_VERSION;
use crate::win32::debug::log_verbose_fmt;
use crate::win32::java::read_java_version;
use crate::win32::platform::is_regular_file;
use crate::win32::wide::{WideDisplay, WideString};
use crate::win32::wide_path::WidePathBuf;

/// Collect the filesystem and JVM options needed to launch HMCL.
pub struct JavaOptions {
    pub workdir: WidePathBuf,
    pub jar_path: WidePathBuf,
    pub jvm_options: Option<WideString>,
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
    #[cfg(test)]
    /// Parse a UTF-16 Java version string for unit tests.
    pub fn from_utf16(value: &[u16]) -> Self {
        let mut parts = [0u16; 4];
        let mut index = 0usize;

        for unit in value.iter().copied() {
            if index >= parts.len() {
                break;
            }

            match unit {
                46 | 95 => {
                    if index == 0 && parts[0] == 1 {
                        parts[0] = 0;
                    } else {
                        index += 1;
                    }
                }
                48..=57 => {
                    parts[index] = parts[index]
                        .saturating_mul(10)
                        .saturating_add((unit - 48) as u16);
                }
                _ => {}
            }
        }

        Self {
            major: parts[0],
            minor: parts[1],
            build: parts[2],
            revision: parts[3],
        }
    }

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
    pub executable_path: WidePathBuf,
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
    pub fn try_add(&mut self, java_executable: WidePathBuf) -> bool {
        if !is_regular_file(&java_executable) {
            return false;
        }

        if self
            .runtimes
            .iter()
            .any(|item| item.executable_path.as_slice() == java_executable.as_slice())
        {
            log_verbose_fmt(format_args!(
                "Ignore duplicate Java {}",
                WideDisplay(java_executable.as_slice())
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
            WideDisplay(java_executable.as_slice()),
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

#[cfg(test)]
mod tests {
    use super::JavaVersion;

    #[test]
    /// Parse a modern feature-release Java version string.
    fn parse_java_version() {
        let version =
            JavaVersion::from_utf16(&"17.0.15_9".encode_utf16().collect::<std::vec::Vec<_>>());
        assert_eq!(version.major, 17);
        assert_eq!(version.minor, 0);
        assert_eq!(version.build, 15);
        assert_eq!(version.revision, 9);
    }

    #[test]
    /// Normalize a legacy `1.x` Java version to its effective major release.
    fn parse_legacy_java_version() {
        let version =
            JavaVersion::from_utf16(&"1.8.0_321".encode_utf16().collect::<std::vec::Vec<_>>());
        assert_eq!(version.major, 8);
        assert_eq!(version.minor, 0);
        assert_eq!(version.build, 321);
    }
}
