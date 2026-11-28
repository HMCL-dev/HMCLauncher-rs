use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError};
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

/// Return the user's display language tags in preference order.
pub(crate) fn preferred_languages() -> Vec<String> {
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
            return decode_languages(&buffer);
        }
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
            return Vec::new();
        }
    }
}

fn decode_languages(buffer: &[u16]) -> Vec<String> {
    buffer
        .split(|&unit| unit == 0)
        .take_while(|language| !language.is_empty())
        .filter_map(|language| String::from_utf16(language).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::decode_languages;

    #[test]
    fn decodes_display_languages_in_order() {
        let buffer: Vec<_> = "zh-TW\0en-US\0zh-CN\0\0".encode_utf16().collect();
        assert_eq!(decode_languages(&buffer), ["zh-TW", "en-US", "zh-CN"]);
    }
}
