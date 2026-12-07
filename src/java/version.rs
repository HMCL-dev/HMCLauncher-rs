use core::fmt::{self, Display, Formatter};

/// Numeric version of a Java runtime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct JavaVersion {
    /// Java major version. Zero denotes an unknown version in diagnostics.
    pub(super) major: u16,
    /// Second component of the executable's file version.
    minor: u16,
    /// Third component of the executable's file version.
    build: u16,
    /// Fourth component of the executable's file version.
    revision: u16,
}

impl JavaVersion {
    /// Order verified versions highest-first and unverified versions closest-to-verified first.
    /// Within the same major version, newer minor/build/revision components still win.
    pub(super) const fn priority_key(
        self,
        maximum_verified_major: u16,
    ) -> (bool, u16, u16, u16, u16) {
        let verified = self.major <= maximum_verified_major;
        let major_order = if verified {
            self.major
        } else {
            u16::MAX - self.major
        };
        (verified, major_order, self.minor, self.build, self.revision)
    }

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
        Some(components.into())
    }

    /// Normalize legacy PE versions, using release metadata to confirm a scaled Java 8 update.
    #[cfg(windows)]
    pub(super) fn normalize_legacy(self, executable: &std::path::Path) -> Self {
        if self.major == 1 && (1..=8).contains(&self.minor) {
            return [self.minor, self.build, self.revision, 0].into();
        }
        if self.major == 8
            && self.build != 0
            && self.build.is_multiple_of(10)
            && let Some(release) = super::read_release(executable)
        {
            let (version, _) = super::parse_release(&release);
            if version.major == self.major
                && version.minor == self.minor
                && version.build == self.build / 10
            {
                return Self {
                    build: version.build,
                    ..self
                };
            }
        }
        self
    }

    /// Read the four-part file version stored in a Windows executable's version resource.
    #[cfg(windows)]
    pub(super) fn from_windows_executable(path: &std::path::Path) -> Option<Self> {
        use std::ptr;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
        };
        use windows_sys::core::w;

        let path = crate::win32::wide_null(path.as_os_str())?;
        let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut()) };
        if size == 0 {
            return None;
        }

        let mut data = vec![0u8; size as usize];
        let result =
            unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) };
        if result == 0 {
            return None;
        }

        let mut info_ptr = ptr::null_mut();
        let mut info_len = 0u32;
        let result =
            unsafe { VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut info_ptr, &mut info_len) };
        if result == 0 || info_ptr.is_null() || info_len < size_of::<VS_FIXEDFILEINFO>() as u32 {
            return None;
        }

        // The root value points into the live resource buffer and its reported length covers the struct.
        let info = unsafe { info_ptr.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
        Some(Self::from([
            (info.dwFileVersionMS >> 16) as u16,
            info.dwFileVersionMS as u16,
            (info.dwFileVersionLS >> 16) as u16,
            info.dwFileVersionLS as u16,
        ]))
    }
}

impl From<[u16; 4]> for JavaVersion {
    /// Construct a version from its major, minor, build and revision components.
    fn from([major, minor, build, revision]: [u16; 4]) -> Self {
        Self {
            major,
            minor,
            build,
            revision,
        }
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
