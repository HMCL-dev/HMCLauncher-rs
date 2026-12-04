use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const SCHEMA_PREFIX: &str = "https://schemas.glavo.site/hmcl/boot-launcher/";
const SCHEMA_VERSION: [i32; 3] = [1, 0, 0];

/// Format the canonical marker written for a new or upgraded configuration.
fn schema_url([major, minor, patch]: [i32; 3]) -> String {
    format!("{SCHEMA_PREFIX}{major}.{minor}.{patch}")
}

/// Accept HMCL's canonical decimal components and optional zero patch.
fn schema_version(marker: &str) -> Option<[i32; 3]> {
    let (major, rest) = marker.strip_prefix(SCHEMA_PREFIX)?.split_once('.')?;
    let (minor, patch) = rest.split_once('.').unwrap_or((rest, "0"));
    let component = |part: &str| {
        if (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse::<i32>().ok()
    };
    Some([component(major)?, component(minor)?, component(patch)?])
}

/// Workspace launcher configuration.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Config {
    /// Schema marker preserved across compatible patch versions.
    #[serde(rename = "$schema")]
    schema: String,
    /// Java executables selected by the user.
    #[serde(default, rename = "userJava")]
    pub(crate) user_java: Vec<PathBuf>,
    /// Preserve settings from other launcher versions when updating the file.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
    /// A newer minor version may be read but cannot be saved by this launcher.
    #[serde(skip)]
    read_only: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema: schema_url(SCHEMA_VERSION),
            user_java: Vec::new(),
            extra: serde_json::Map::new(),
            read_only: false,
        }
    }
}

impl Config {
    /// Apply HMCL's schema compatibility rules before using or modifying the configuration.
    fn check_schema(&mut self, supported: [i32; 3]) -> io::Result<()> {
        let [major, minor, _] = schema_version(&self.schema).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Invalid HMCLauncher schema: {}", self.schema),
            )
        })?;
        if major != supported[0] {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Unsupported HMCLauncher schema: {}", self.schema),
            ));
        }
        self.read_only = minor > supported[1];
        if minor < supported[1] {
            self.schema = schema_url(supported);
        }
        Ok(())
    }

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
        let mut config: Self = serde_json::from_str(text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        config.check_schema(SCHEMA_VERSION)?;
        Ok(config)
    }

    /// Prepend a newly selected Java executable to the latest on-disk configuration.
    pub(crate) fn remember_java(path: &Path, executable: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut config = Self::load(path)?;
        if config.user_java.iter().any(|saved| saved == executable) {
            return Ok(());
        }
        if config.read_only {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "Cannot update configuration with newer schema: {}",
                    config.schema
                ),
            ));
        }
        config.user_java.insert(0, executable.to_owned());
        let mut json = serde_json::to_vec_pretty(&config)?;
        json.push(b'\n');

        let pid = std::process::id();
        let mut temp = path.with_added_extension(format!("{pid}.tmp"));
        let mut suffix = 0u64;
        let written = loop {
            match File::create_new(&temp) {
                Ok(mut file) => break file.write_all(&json),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    suffix += 1;
                    temp = path.with_added_extension(format!("{pid}.{suffix}.tmp"));
                }
                Err(error) => return Err(error),
            }
        };
        let result = written.and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_optional_json_object() {
        let dir = std::env::temp_dir().join(format!("hmcl-config-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("boot-launcher.json");
        assert!(Config::load(&path).unwrap().user_java.is_empty());
        assert!(!path.exists());
        assert!(Config::load(&dir).is_err());

        let valid = format!(r#"{{"$schema":"{SCHEMA_PREFIX}1.0.0","unknown":[1,true]}}"#);
        fs::write(&path, format!("\u{feff} {valid}")).unwrap();
        Config::load(&path).unwrap();
        for invalid in [
            b"[]".as_slice(),
            b"null",
            b"{",
            b"{}",
            b"{} extra",
            b"{\"unknown\":\"\xff\"}",
            br#"{"$schema":null}"#,
            br#"{"$schema":1}"#,
            br#"{"$schema":"https://schemas.glavo.site/hmcl/boot-launcher/1.0.0","userJava":[false]}"#,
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

    #[test]
    fn checks_hmcl_schema_versions() {
        let supported = [1, 2, 3];
        for (version, writable, saved) in [
            ("1.1.9", true, "1.2.3"),
            ("1.2", true, "1.2"),
            ("1.2.0", true, "1.2.0"),
            ("1.2.3", true, "1.2.3"),
            ("1.2.4", true, "1.2.4"),
            ("1.3.0", false, "1.3.0"),
        ] {
            let mut config = Config {
                schema: format!("{SCHEMA_PREFIX}{version}"),
                ..Config::default()
            };
            config.check_schema(supported).unwrap();
            assert_eq!(!config.read_only, writable);
            assert_eq!(config.schema, format!("{SCHEMA_PREFIX}{saved}"));
        }
        for version in [
            "0.2.3",
            "2.0.0",
            "1",
            "01.2.3",
            "1.02",
            "1.2.00",
            "+1.2",
            "1.-2",
            "1..3",
            "1.2.",
            "1.2.3.4",
            "1.2.2147483648",
            "1.2.3.json",
        ] {
            let mut config = Config {
                schema: format!("{SCHEMA_PREFIX}{version}"),
                ..Config::default()
            };
            assert!(config.check_schema(supported).is_err(), "{version}");
        }
    }

    #[test]
    fn remembers_java_without_losing_other_settings() {
        let dir = std::env::temp_dir().join(format!("hmcl-user-java-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("config/boot-launcher.json");
        let java = Path::new("/jdk/bin/java");
        Config::remember_java(&path, java).unwrap();
        assert_eq!(Config::load(&path).unwrap().user_java, [java]);
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            json["$schema"],
            "https://schemas.glavo.site/hmcl/boot-launcher/1.0.0"
        );

        let original =
            format!(r#"{{"$schema":"{SCHEMA_PREFIX}1.0.7","unknown":[1,true],"userJava":[]}}"#);
        fs::rename(&path, path.with_file_name("hmclauncher.json")).unwrap();
        assert!(Config::load(&path).unwrap().user_java.is_empty());
        fs::remove_file(path.with_file_name("hmclauncher.json")).unwrap();
        fs::write(&path, original).unwrap();
        let pid = std::process::id();
        let stale = [
            path.with_added_extension(format!("{pid}.tmp")),
            path.with_added_extension(format!("{pid}.1.tmp")),
        ];
        for temp in &stale {
            fs::write(temp, b"previous save").unwrap();
        }
        let other_java = Path::new("/new-jdk/bin/java");
        for binary in [java, other_java, java] {
            Config::remember_java(&path, binary).unwrap();
        }
        let saved = Config::load(&path).unwrap();
        assert_eq!(saved.user_java, [other_java, java]);
        assert_eq!(saved.schema, format!("{SCHEMA_PREFIX}1.0.7"));
        assert_eq!(saved.extra["unknown"], serde_json::json!([1, true]));
        for temp in stale {
            assert_eq!(fs::read(&temp).unwrap(), b"previous save");
            fs::remove_file(temp).unwrap();
        }
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);

        let newer = format!(r#"{{"$schema":"{SCHEMA_PREFIX}1.1","userJava":["/jdk/bin/java"]}}"#);
        fs::write(&path, &newer).unwrap();
        assert_eq!(Config::load(&path).unwrap().user_java, [java]);
        assert_eq!(
            Config::remember_java(&path, other_java).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), newer);

        for rejected in [
            "{",
            "{}",
            r#"{"$schema":"example.json"}"#,
            r#"{"$schema":"https://schemas.glavo.site/hmcl/launcher-settings/1.0.0"}"#,
            r#"{"$schema":"https://schemas.glavo.site/hmcl/hmclauncher/1.0.0"}"#,
            r#"{"$schema":"https://schemas.glavo.site/hmcl/boot-launcher/2.0.0"}"#,
        ] {
            fs::write(&path, rejected).unwrap();
            assert!(Config::load(&path).is_err());
            assert!(Config::remember_java(&path, java).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), rejected);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
