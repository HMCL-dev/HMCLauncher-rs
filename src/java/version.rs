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

    /// Interpret a legacy PE file version such as 1.8.0.412 as Java 8.0.412.
    #[cfg(windows)]
    fn normalize_legacy(self) -> Self {
        if self.major == 1 && (1..=8).contains(&self.minor) {
            [self.minor, self.build, self.revision, 0].into()
        } else {
            self
        }
    }

    /// Read the Java version from the executable when the release file supplies none.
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
        if result == 0 || info_len < size_of::<VS_FIXEDFILEINFO>() as u32 {
            return None;
        }

        let bytes = resource_bytes(&data, info_ptr, info_len as usize)?;
        // The checked slice contains the full struct, which need not be aligned.
        let info = unsafe { bytes.as_ptr().cast::<VS_FIXEDFILEINFO>().read_unaligned() };
        let mut version = Self::from([
            (info.dwFileVersionMS >> 16) as u16,
            info.dwFileVersionMS as u16,
            (info.dwFileVersionLS >> 16) as u16,
            info.dwFileVersionLS as u16,
        ])
        .normalize_legacy();
        // Java 8 launchers can encode 8u321 as 8.0.3210.7 in the fixed resource.
        if version.major == 8
            && let Some(update) = Self::java8_update(&data)
        {
            version.build = update;
        }
        Some(version)
    }

    /// Read the Java 8 launcher's language-neutral full version (e.g. 1.8.0_321-b07).
    #[cfg(windows)]
    fn java8_update(data: &[u8]) -> Option<u16> {
        use windows_sys::Win32::Storage::FileSystem::VerQueryValueW;
        use windows_sys::core::w;

        let mut value = std::ptr::null_mut();
        let mut len = 0;
        let ok = unsafe {
            VerQueryValueW(
                data.as_ptr().cast(),
                w!("\\StringFileInfo\\000004b0\\Full Version"),
                &mut value,
                &mut len,
            )
        };
        if ok == 0 {
            return None;
        }
        // The string length includes the terminator and is measured in UTF-16 units.
        let bytes = resource_bytes(data, value, (len as usize).checked_mul(size_of::<u16>())?)?;
        // Every bit pattern is valid for u16; require the entire value to be aligned.
        let ([], text, []) = (unsafe { bytes.align_to::<u16>() }) else {
            return None;
        };
        let text = String::from_utf16(text.strip_suffix(&[0])?).ok()?;
        text.strip_prefix("1.8.0_")?
            .split(['-', '+'])
            .next()?
            .parse()
            .ok()
    }
}

/// Borrow a queried version value only if its full byte range lies inside the resource.
#[cfg(windows)]
fn resource_bytes(data: &[u8], value: *const std::ffi::c_void, len: usize) -> Option<&[u8]> {
    let offset = value.addr().checked_sub(data.as_ptr().addr())?;
    data.get(offset..)?.get(..len)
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

#[cfg(all(test, windows))]
mod tests {
    use super::resource_bytes;

    #[test]
    fn version_value_must_fit_inside_its_resource() {
        let data = b"resource";
        let value = data[4..].as_ptr().cast();
        assert_eq!(resource_bytes(data, value, 4), Some(&data[4..]));
        assert_eq!(resource_bytes(data, value, 5), None);
        assert_eq!(resource_bytes(data, value, usize::MAX), None);
        assert_eq!(resource_bytes(data, std::ptr::null(), 1), None);
        assert_eq!(
            resource_bytes(data, data.as_ptr_range().end.cast(), 1),
            None
        );
    }
}
