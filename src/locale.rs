#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Locale<'a> {
    pub(crate) language: &'a str,
    pub(crate) script: Option<&'a str>,
    pub(crate) region: Option<&'a str>,
}

impl<'a> Locale<'a> {
    /// Read the language, script and region from a BCP 47 tag, preserving their
    /// original spelling. Variants, extensions and private-use suffixes are ignored.
    pub(crate) fn parse(tag: &'a str) -> Option<Self> {
        let mut subtags = tag.split('-').peekable();
        let language = subtags.next()?;
        if !(2..=8).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return None;
        }

        // A two- or three-letter primary language may precede up to three extlangs.
        if language.len() <= 3 {
            for _ in 0..3 {
                if subtags.next_if(|s| alpha_subtag(s, 3)).is_none() {
                    break;
                }
            }
        }
        let script = subtags.next_if(|s| alpha_subtag(s, 4));
        let region = subtags.next_if(|s| {
            alpha_subtag(s, 2) || (s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
        });
        Some(Self {
            language,
            script,
            region,
        })
    }
}

fn alpha_subtag(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|b| b.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::Locale;

    #[test]
    fn extracts_fields_in_order() {
        for (tag, language, script, region) in [
            ("zh-TW", "zh", None, Some("TW")),
            ("es-419", "es", None, Some("419")),
            ("zh-cmn-hAnS-CN", "zh", Some("hAnS"), Some("CN")),
            ("zh-x-TW", "zh", None, None),
            ("de-1901-x-Latn", "de", None, None),
            ("en-US-u-rg-cnzzzz", "en", None, Some("US")),
        ] {
            assert_eq!(
                Locale::parse(tag),
                Some(Locale {
                    language,
                    script,
                    region
                }),
                "{tag}"
            );
        }
    }

    #[test]
    fn requires_a_primary_language() {
        for tag in ["", "x-TW", "123-US"] {
            assert_eq!(Locale::parse(tag), None);
        }
    }
}
