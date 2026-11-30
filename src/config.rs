use serde::Deserialize;
use std::{fs, io, path::Path};

/// Workspace launcher configuration. Unrecognized fields are ignored.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct Config {}

impl Config {
    /// Read a UTF-8 JSON object, using defaults when the file is absent.
    pub(crate) fn load(path: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        // Serde also accepts a positional array when deserializing a struct.
        if !text.trim_ascii_start().starts_with('{') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "expected a JSON object",
            ));
        }
        serde_json::from_str(text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_optional_json_object() {
        let dir = std::env::temp_dir().join(format!("hmcl-config-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("hmclauncher.json");
        Config::load(&path).unwrap();
        assert!(!path.exists());
        assert!(Config::load(&dir).is_err());

        for valid in ["{}", "\u{feff} { \"unknown\": [1, true] }"] {
            fs::write(&path, valid).unwrap();
            Config::load(&path).unwrap();
        }
        for invalid in [
            b"[]".as_slice(),
            b"null",
            b"{",
            b"{} extra",
            b"{\"unknown\":\"\xff\"}",
        ] {
            fs::write(&path, invalid).unwrap();
            assert_eq!(
                Config::load(&path).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
