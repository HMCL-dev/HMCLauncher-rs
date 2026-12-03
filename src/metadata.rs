use std::io::{self, BufReader, Read, Seek};
use zip::ZipArchive;

/// Build metadata supplied by the bundled HMCL application.
#[derive(Debug)]
pub(crate) struct Metadata {
    /// HMCL's version string, if present in the JAR.
    pub(crate) version: Option<String>,
    /// Minimum Java major version, or 8 if the property is absent or invalid.
    pub(crate) minimum_java_version: u16,
    /// Maximum verified Java major version, or `u16::MAX` if absent or invalid.
    pub(crate) maximum_verified_java_version: u16,
}

impl Metadata {
    /// Load metadata from a standalone JAR or a launcher with an appended JAR.
    /// The JAR must contain a readable UTF-8 `assets/hmcl.properties` resource.
    pub(crate) fn from_jar(reader: impl Read + Seek) -> io::Result<Self> {
        const MAX_PROPERTIES_SIZE: usize = 1024 * 1024;

        let mut jar = ZipArchive::new(BufReader::new(reader))?;
        let entry = jar.by_name("assets/hmcl.properties")?;
        let mut text = String::new();
        entry
            .take(MAX_PROPERTIES_SIZE as u64 + 1)
            .read_to_string(&mut text)?;
        if text.len() > MAX_PROPERTIES_SIZE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HMCL properties exceed 1 MiB",
            ));
        }
        let mut properties = jprop::parse_str_to_map(text)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid properties syntax"))?;
        let minimum_java_version = properties
            .get("hmcl.java.version.minimum")
            .and_then(|value| value.trim().parse::<u16>().ok())
            .filter(|&version| version > 0)
            .unwrap_or(8);
        let maximum_verified_java_version = properties
            .get("hmcl.java.version.verified.maximum")
            .and_then(|value| value.trim().parse::<u16>().ok())
            .filter(|&version| version >= minimum_java_version)
            .unwrap_or(u16::MAX);
        Ok(Self {
            version: properties.remove("hmcl.version"),
            minimum_java_version,
            maximum_verified_java_version,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    /// Build an ordinary JAR so that adding a launcher prefix leaves its ZIP offsets unchanged.
    fn jar(name: &str, contents: &[u8], method: CompressionMethod) -> Vec<u8> {
        let mut jar = ZipWriter::new(Cursor::new(Vec::new()));
        jar.start_file(
            name,
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        jar.write_all(contents).unwrap();
        jar.finish().unwrap().into_inner()
    }

    #[test]
    fn reads_metadata_from_plain_and_prefixed_jars() {
        let properties = b"# Build properties\nhmcl.version=old\nhmcl.version: 3.17.\\\n  3\nhmcl.java.version.minimum=21\nhmcl.java.version.verified.maximum=25\n";
        for (prefix, method) in [
            (&b""[..], CompressionMethod::Stored),
            (&b"MZ launcher"[..], CompressionMethod::Deflated),
            (&b"\x7fELF launcher"[..], CompressionMethod::Stored),
        ] {
            let archive = jar("assets/hmcl.properties", properties, method);
            let metadata = Metadata::from_jar(Cursor::new([prefix, &archive].concat())).unwrap();
            assert_eq!(metadata.version.as_deref(), Some("3.17.3"));
            assert_eq!(metadata.minimum_java_version, 21);
            assert_eq!(metadata.maximum_verified_java_version, 25);
        }
    }

    #[test]
    fn distinguishes_a_missing_resource_from_invalid_properties() {
        let misplaced = jar(
            "hmcl.properties",
            b"hmcl.version=1",
            CompressionMethod::Stored,
        );
        assert_eq!(
            Metadata::from_jar(Cursor::new(misplaced))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        let malformed = jar(
            "assets/hmcl.properties",
            br"key=\u00XZ",
            CompressionMethod::Stored,
        );
        assert_eq!(
            Metadata::from_jar(Cursor::new(malformed))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn accepts_metadata_without_a_version() {
        let archive = jar(
            "assets/hmcl.properties",
            b"hmcl.official=true",
            CompressionMethod::Stored,
        );
        let metadata = Metadata::from_jar(Cursor::new(archive)).unwrap();
        assert!(metadata.version.is_none());
        assert_eq!(metadata.minimum_java_version, 8);
        assert_eq!(metadata.maximum_verified_java_version, u16::MAX);
    }

    #[test]
    fn defaults_to_java_8_for_invalid_minimum_versions() {
        for value in ["", "0", "invalid", "65536"] {
            let properties = format!("hmcl.java.version.minimum={value}");
            let archive = jar(
                "assets/hmcl.properties",
                properties.as_bytes(),
                CompressionMethod::Stored,
            );
            let metadata = Metadata::from_jar(Cursor::new(archive)).unwrap();
            assert_eq!(metadata.minimum_java_version, 8);
        }
    }

    #[test]
    fn validates_maximum_verified_java_version() {
        let equal = jar(
            "assets/hmcl.properties",
            b"hmcl.java.version.minimum=21\nhmcl.java.version.verified.maximum=21\n",
            CompressionMethod::Stored,
        );
        assert_eq!(
            Metadata::from_jar(Cursor::new(equal))
                .unwrap()
                .maximum_verified_java_version,
            21
        );

        for value in ["", "0", "20", "invalid", "65536"] {
            let properties =
                format!("hmcl.java.version.minimum=21\nhmcl.java.version.verified.maximum={value}");
            let archive = jar(
                "assets/hmcl.properties",
                properties.as_bytes(),
                CompressionMethod::Stored,
            );
            let metadata = Metadata::from_jar(Cursor::new(archive)).unwrap();
            assert_eq!(metadata.maximum_verified_java_version, u16::MAX, "{value}");
        }
    }
}
