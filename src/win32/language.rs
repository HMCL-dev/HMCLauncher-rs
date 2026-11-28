use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError};
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

use crate::locale::Locale;

/// Return the user's display locales in preference order.
pub(crate) fn preferred_locales() -> Vec<Locale> {
    let mut count = 0;
    let mut buffer = Vec::new();
    loop {
        let mut size = 0;
        if unsafe {
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, ptr::null_mut(), &mut size)
        } == 0
            || size == 0
        {
            return Vec::new();
        }
        buffer.resize(size as usize, 0);
        if unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                buffer.as_mut_ptr(),
                &mut size,
            )
        } != 0
        {
            buffer.truncate(size as usize);
            return decode_locales(&buffer);
        }
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
            return Vec::new();
        }
    }
}

fn decode_locales(buffer: &[u16]) -> Vec<Locale> {
    buffer
        .split(|&unit| unit == 0)
        .take_while(|language| !language.is_empty())
        .filter_map(|language| String::from_utf16(language).ok())
        .filter_map(Locale::parse)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Locale, decode_locales};

    #[test]
    fn decodes_valid_display_locales_in_order() {
        let mut buffer: Vec<_> = "zh-TW\0!\0abcd-US\0en-CA-".encode_utf16().collect();
        buffer.extend([0xD800, 0]);
        buffer.extend("en-US\0zh-CN\0\0".encode_utf16());
        assert_eq!(
            decode_locales(&buffer),
            ["zh-TW", "en-US", "zh-CN"].map(|tag| Locale::parse(tag).unwrap())
        );
    }
}
