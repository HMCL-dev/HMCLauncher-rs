/// The primary language, optional script and optional region of a language tag.
/// Languages are lowercase, scripts are titlecase and alphabetic regions are uppercase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    language: String,
    script: Option<String>,
    region: Option<String>,
}

impl Locale {
    /// Return the user's preferred UI locales, most preferred first.
    /// An empty list means the platform supplied no usable preference.
    pub fn preferred() -> Vec<Self> {
        cfg_select! {
            windows => {
                use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError};
                use windows_sys::Win32::Globalization::{
                    GetUserPreferredUILanguages, MUI_LANGUAGE_NAME,
                };

                let mut count = 0;
                let mut buffer = Vec::new();
                loop {
                    let mut size = 0;
                    if unsafe {
                        GetUserPreferredUILanguages(
                            MUI_LANGUAGE_NAME,
                            &mut count,
                            std::ptr::null_mut(),
                            &mut size,
                        )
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
                        return decode_preferred_locales(&buffer);
                    }
                    if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
                        return Vec::new();
                    }
                }
            }
            _ => Vec::new(),
        }
    }

    /// Read the language, script and region in BCP 47 order, ignoring other fields.
    /// The primary language must be two or three ASCII letters.
    pub fn parse(tag: impl AsRef<str>) -> Option<Self> {
        let mut subtags = tag.as_ref().split('-').peekable();
        let language = subtags.next()?;
        if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return None;
        }

        // Skip extended language subtags before reading the script and region.
        for _ in 0..3 {
            if subtags.next_if(|s| alpha_subtag(s, 3)).is_none() {
                break;
            }
        }
        let script = subtags.next_if(|s| alpha_subtag(s, 4)).map(|s| {
            let mut script = s.to_ascii_lowercase();
            script[..1].make_ascii_uppercase();
            script
        });
        let region = subtags.next_if(|s| {
            alpha_subtag(s, 2) || (s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
        });
        Some(Self {
            language: language.to_ascii_lowercase(),
            script,
            region: region.map(str::to_ascii_uppercase),
        })
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn script(&self) -> Option<&str> {
        self.script.as_deref()
    }

    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }
}

fn alpha_subtag(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|b| b.is_ascii_alphabetic())
}

#[cfg(any(windows, test))]
fn decode_preferred_locales(buffer: &[u16]) -> Vec<Locale> {
    buffer
        .split(|&unit| unit == 0)
        .take_while(|tag| !tag.is_empty())
        .filter_map(|tag| String::from_utf16(tag).ok())
        .filter_map(Locale::parse)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Locale, decode_preferred_locales};

    #[test]
    fn decodes_valid_locales_in_order_until_the_terminator() {
        let mut buffer: Vec<_> = "zh-TW\0!\0en-CA-".encode_utf16().collect();
        buffer.extend([0xD800, 0]);
        buffer.extend("en-US\0zh-CN\0\0fr-FR\0".encode_utf16());
        assert_eq!(
            decode_preferred_locales(&buffer),
            ["zh-TW", "en-US", "zh-CN"].map(|tag| Locale::parse(tag).unwrap())
        );
    }

    #[test]
    fn extracts_fields_in_order() {
        for (tag, language, script, region) in [
            ("zh-TW", "zh", None, Some("TW")),
            ("es-419", "es", None, Some("419")),
            ("ZH-cmn-hAnS-cn", "zh", Some("Hans"), Some("CN")),
            ("zh-x-TW", "zh", None, None),
            ("de-1901-x-Latn", "de", None, None),
            ("en-US-u-rg-cnzzzz", "en", None, Some("US")),
            ("fIL-LATN-419", "fil", Some("Latn"), Some("419")),
        ] {
            let locale = Locale::parse(tag).unwrap();
            assert_eq!(locale.language(), language, "{tag}");
            assert_eq!(locale.script(), script, "{tag}");
            assert_eq!(locale.region(), region, "{tag}");
        }
    }

    #[test]
    fn normalizes_case_for_equality() {
        let expected = Locale::parse("zh-Hant-TW").unwrap();
        assert_eq!(Locale::parse("ZH-hANT-tw").unwrap(), expected);
    }

    #[test]
    fn ignores_extensions_when_comparing_locales() {
        assert_eq!(Locale::parse("en-US-u-ca-gregory"), Locale::parse("en-US"));
    }

    #[test]
    fn requires_two_or_three_ascii_letters_for_the_language() {
        for tag in ["", "x-TW", "abcd-US", "abcdefgh", "123-US", "e1", "é"] {
            assert_eq!(Locale::parse(tag), None, "{tag}");
        }
    }
}
