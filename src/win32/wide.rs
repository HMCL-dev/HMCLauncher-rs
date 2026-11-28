use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

/// Encode an OS string for a Win32 API that takes a NUL-terminated argument.
pub(super) fn wide_null(value: &OsStr) -> Option<Vec<u16>> {
    let mut units: Vec<u16> = value.encode_wide().collect();
    if units.contains(&0) {
        return None;
    }
    units.push(0);
    Some(units)
}

#[cfg(test)]
mod tests {
    use super::wide_null;
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::OsStringExt;

    #[test]
    fn preserves_unpaired_surrogates_and_appends_terminator() {
        let value = OsString::from_wide(&[0xD800]);
        assert_eq!(wide_null(&value).unwrap(), [0xD800, 0]);
    }

    #[test]
    fn rejects_embedded_nul() {
        assert!(wide_null(OsStr::new("a\0b")).is_none());
    }
}
