use std::ffi::{OsStr, OsString};
use std::path::Path;

/// Collect the filesystem and JVM options needed to launch HMCL.
pub(crate) struct JavaOptions<'a> {
    /// Working directory of the new JVM.
    pub(super) workdir: &'a Path,
    /// Path passed to `-jar`. Relative paths resolve against `workdir`.
    pub(super) jar_path: &'a Path,
    /// JVM arguments passed before `-jar`.
    pub(super) jvm_options: Vec<OsString>,
}

impl<'a> JavaOptions<'a> {
    /// An empty override disables the defaults. An unmatched quote returns `None`.
    pub(crate) fn new(
        workdir: &'a Path,
        jar_path: &'a Path,
        jvm_options: Option<OsString>,
    ) -> Option<Self> {
        let jvm_options = match jvm_options {
            Some(raw) => parse_jvm_options(&raw)?,
            None => [
                "-Xmx1G",
                "-XX:MinHeapFreeRatio=5",
                "-XX:MaxHeapFreeRatio=15",
            ]
            .map(OsString::from)
            .into(),
        };
        Some(Self {
            workdir,
            jar_path,
            jvm_options,
        })
    }
}

/// Split options using the JVM TI `JAVA_TOOL_OPTIONS` whitespace and quoting rules.
fn parse_jvm_options(raw: &OsStr) -> Option<Vec<OsString>> {
    let is_space = |byte| matches!(byte, b' ' | b'\t'..=b'\r');
    let is_quote = |byte| matches!(byte, b'\'' | b'"');
    let mut input = raw.as_encoded_bytes();
    let mut options = Vec::new();

    while let Some(start) = input.iter().position(|&byte| !is_space(byte)) {
        input = &input[start..];
        let mut option = OsString::new();
        while let Some((&first, rest)) = input.split_first() {
            if is_space(first) {
                break;
            }
            let fragment = if is_quote(first) {
                let end = rest.iter().position(|&byte| byte == first)?;
                input = &rest[end + 1..];
                &rest[..end]
            } else {
                let end = input
                    .iter()
                    .position(|&byte| is_space(byte) || is_quote(byte))
                    .unwrap_or(input.len());
                let (fragment, rest) = input.split_at(end);
                input = rest;
                fragment
            };
            // SAFETY: Each fragment is cut from the original OsStr at ASCII delimiters.
            option.push(unsafe { OsStr::from_encoded_bytes_unchecked(fragment) });
        }
        options.push(option);
    }
    Some(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read the options that the launcher would pass to Java.
    fn jvm_options(value: Option<OsString>) -> Option<Vec<OsString>> {
        JavaOptions::new(Path::new("."), Path::new("launcher"), value)
            .map(|options| options.jvm_options)
    }

    /// Only unquoted whitespace separates options; backslashes and shell expressions are literal.
    #[test]
    fn parses_java_tool_options_syntax() {
        let parse = |s: &str| jvm_options(Some(s.into())).unwrap();
        assert_eq!(
            parse(" a\tb\nc\x0bd\x0ce\rf "),
            ["a", "b", "c", "d", "e", "f"].map(OsString::from)
        );
        assert_eq!(
            parse(r#"a'b c'"d e" '' "" 'a"b' "c'd""#),
            ["ab cd e", "", "", "a\"b", "c'd"].map(OsString::from)
        );
        assert_eq!(
            parse(r#"-Dpath="C:\Program Files\Java\" a\ b $HOME #comment"#),
            [
                r"-Dpath=C:\Program Files\Java\",
                r"a\",
                "b",
                "$HOME",
                "#comment"
            ]
            .map(OsString::from)
        );
    }

    /// Empty overrides disable defaults; an unmatched quote rejects the entire override.
    #[test]
    fn handles_missing_empty_and_malformed_jvm_options() {
        assert_eq!(
            jvm_options(None).unwrap(),
            [
                "-Xmx1G",
                "-XX:MinHeapFreeRatio=5",
                "-XX:MaxHeapFreeRatio=15"
            ]
            .map(OsString::from)
        );
        for empty in ["", " \t\n"] {
            assert!(jvm_options(Some(empty.into())).unwrap().is_empty());
        }
        for malformed in ["-Xmx1G 'bad", "bad\""] {
            assert!(jvm_options(Some(malformed.into())).is_none());
        }
    }

    /// Quoted fragments preserve native strings, including unpaired Windows surrogates.
    #[test]
    fn preserves_non_unicode_jvm_options() {
        cfg_select! {
            windows => {
                use std::os::windows::ffi::OsStringExt;
                let first = OsString::from_wide(&[0xd800]);
                let second = OsString::from_wide(&[0xdc00]);
            }
            unix => {
                use std::os::unix::ffi::OsStringExt;
                let first = OsString::from_vec(vec![0xff]);
                let second = OsString::from_vec(vec![0xfe]);
            }
        }
        let mut raw = OsString::from("'");
        raw.push(&first);
        raw.push("' ");
        raw.push(&first);
        raw.push("''");
        raw.push(&second);
        let mut joined = first.clone();
        joined.push(second);
        assert_eq!(jvm_options(Some(raw)).unwrap(), [first, joined]);
    }
}
