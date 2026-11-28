use core::fmt::{self, Display, Formatter};

use crate::HMCL_EXPECTED_JAVA_MAJOR_VERSION;

/// Numeric version of a Java runtime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct JavaVersion {
    /// Java major version. Zero denotes an unknown version in diagnostics.
    pub(super) major: u16,
    /// Second component of the executable's file version.
    pub(super) minor: u16,
    /// Third component of the executable's file version.
    pub(super) build: u16,
    /// Fourth component of the executable's file version.
    pub(super) revision: u16,
}

impl JavaVersion {
    /// Parse the numeric components of a modern or legacy JDK release version.
    pub(super) fn parse(version: &str) -> Option<Self> {
        let version = version.strip_prefix("1.").unwrap_or(version);
        let numbers = version.split(['-', '+']).next()?;
        let mut components = [0; 4];
        for (i, number) in numbers.split(['.', '_']).enumerate() {
            let number = number.parse::<u16>().ok()?;
            if let Some(component) = components.get_mut(i) {
                *component = number;
            }
        }
        let [major, minor, build, revision] = components;
        Some(Self {
            major,
            minor,
            build,
            revision,
        })
    }

    /// Check whether the discovered runtime meets HMCL's minimum Java level.
    pub(crate) fn is_acceptable(self) -> bool {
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
