/// The primary language, optional script and optional region of a language tag.
/// Equality compares these three fields after case normalization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    /// Two or three lowercase ASCII letters.
    language: String,
    /// Four ASCII letters in title case, when the tag specifies a script.
    script: Option<String>,
    /// Two uppercase ASCII letters or three digits, when the tag specifies a region.
    region: Option<String>,
}

impl Locale {
    /// Use a nonblank HMCL_LANGUAGE as the sole preference, or query the system in preference order.
    /// An unparseable override yields an empty list.
    pub fn preferred() -> Vec<Self> {
        if let Some(value) = std::env::var_os("HMCL_LANGUAGE")
            && let Some(locales) = parse_language_override(&value.to_string_lossy())
        {
            return locales;
        }
        cfg_select! {
            windows => {
                use std::ptr;
                use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError};
                use windows_sys::Win32::Globalization::{
                    GetUserPreferredUILanguages, MUI_LANGUAGE_NAME,
                };

                let mut count = 0;
                let mut buffer = Vec::new();
                loop {
                    let mut size = 0;
                    let ok = unsafe {
                        GetUserPreferredUILanguages(
                            MUI_LANGUAGE_NAME, &mut count, ptr::null_mut(), &mut size,
                        )
                    };
                    if ok == 0 || size == 0 {
                        return Vec::new();
                    }

                    buffer.resize(size as usize, 0);
                    let ok = unsafe {
                        GetUserPreferredUILanguages(
                            MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut size,
                        )
                    };
                    if ok != 0 {
                        return parse_windows_ui_locales(&buffer[..size as usize]);
                    }
                    if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
                        return Vec::new();
                    }
                }
            }
            target_os = "macos" => sys_locale::get_locales().filter_map(Self::parse).collect(),
            unix => {
                let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter()
                    .filter_map(|name| std::env::var(name).ok())
                    .find(|value| !value.is_empty());
                unix_ui_locales(locale.as_deref(), std::env::var("LANGUAGE").ok().as_deref())
            }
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

    /// Return the lowercase primary language, such as `zh` or `fil`.
    pub fn language(&self) -> &str {
        &self.language
    }

    /// Return the explicit script, such as `Hans` or `Hant`.
    pub fn script(&self) -> Option<&str> {
        self.script.as_deref()
    }

    /// Return the explicit region, such as `TW` or `419`.
    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }
}

/// A blank tag defers to the system. Any other value overrides the system list.
fn parse_language_override(tag: &str) -> Option<Vec<Locale>> {
    let tag = tag.trim_matches(crate::is_java_whitespace);
    (!tag.is_empty()).then(|| Locale::parse(tag).into_iter().collect())
}

/// Check whether a subtag contains exactly the given number of ASCII letters.
fn alpha_subtag(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Parse the valid UTF-16 language tags up to the first empty entry, in preference order.
#[cfg(any(windows, test))]
fn parse_windows_ui_locales(buffer: &[u16]) -> Vec<Locale> {
    buffer
        .split(|&unit| unit == 0)
        .take_while(|tag| !tag.is_empty())
        .filter_map(|tag| String::from_utf16(tag).ok())
        .filter_map(Locale::parse)
        .collect()
}

/// Read gettext language preferences followed by the active POSIX message locale.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn unix_ui_locales(locale: Option<&str>, languages: Option<&str>) -> Vec<Locale> {
    /// Strip the encoding and modifier from a POSIX locale such as `zh_TW.UTF-8`.
    fn base_name(name: &str) -> &str {
        name.split_once(['.', '@']).map_or(name, |(base, _)| base)
    }
    let locale = base_name(locale.unwrap_or("C"));
    if matches!(locale, "C" | "POSIX") {
        return Vec::new();
    }
    languages
        .into_iter()
        .flat_map(|names| names.split(':'))
        .chain(std::iter::once(locale))
        .map(base_name)
        .take_while(|&name| !matches!(name, "C" | "POSIX"))
        .filter_map(|name| Locale::parse(name.replace('_', "-")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Locale;

    #[test]
    fn honors_explicit_language_overrides() {
        use super::parse_language_override;

        for tag in ["zh-Hans", "zh-Hant", "zh-TW", "lzh", "en-US", "fr"] {
            assert_eq!(
                parse_language_override(tag).unwrap(),
                [Locale::parse(tag).unwrap()]
            );
        }
        assert_eq!(parse_language_override("zh_TW"), Some(Vec::new()));
        assert_eq!(
            parse_language_override(" \tzh-CN\u{3000}"),
            parse_language_override("zh-CN")
        );
        for blank in ["", " \t", "\u{3000}"] {
            assert_eq!(parse_language_override(blank), None);
        }
    }

    /// Invalid entries are skipped and the first empty entry ends the list.
    #[test]
    fn parses_windows_ui_locales_in_order_until_the_terminator() {
        use super::parse_windows_ui_locales;

        let mut buffer: Vec<_> = "zh-TW\0!\0en-CA-".encode_utf16().collect();
        buffer.extend([0xD800, 0]);
        buffer.extend("en-US\0zh-CN\0\0fr-FR\0".encode_utf16());
        assert_eq!(
            parse_windows_ui_locales(&buffer),
            ["zh-TW", "en-US", "zh-CN"].map(|tag| Locale::parse(tag).unwrap())
        );
        assert!(parse_windows_ui_locales(&[]).is_empty());
    }

    /// GNU preferences precede the normalized POSIX locale, except in the C locale.
    #[test]
    fn reads_unix_ui_locales() {
        let locales = super::unix_ui_locales(Some("en_US.UTF-8"), Some("zh_TW:zh_CN"));
        assert_eq!(
            locales,
            ["zh-TW", "zh-CN", "en-US"].map(|tag| Locale::parse(tag).unwrap())
        );
        assert!(super::unix_ui_locales(Some("C.UTF-8"), Some("zh_TW")).is_empty());
    }

    /// Script and region are recognized only in their BCP 47 positions.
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

    /// Case differences in any of the three fields preserve locale identity.
    #[test]
    fn normalizes_case_for_equality() {
        let expected = Locale::parse("zh-Hant-TW").unwrap();
        assert_eq!(Locale::parse("ZH-hANT-tw").unwrap(), expected);
    }

    /// A calendar extension leaves language, script and region unchanged.
    #[test]
    fn ignores_extensions_when_comparing_locales() {
        assert_eq!(Locale::parse("en-US-u-ca-gregory"), Locale::parse("en-US"));
    }

    /// Empty, nonalphabetic and out-of-range primary subtags are rejected.
    #[test]
    fn requires_two_or_three_ascii_letters_for_the_language() {
        for tag in ["", "x-TW", "abcd-US", "abcdefgh", "123-US", "e1", "é"] {
            assert_eq!(Locale::parse(tag), None, "{tag}");
        }
    }
}
