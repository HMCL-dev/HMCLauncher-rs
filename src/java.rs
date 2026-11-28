use core::fmt::{self, Display, Formatter};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::HMCL_EXPECTED_JAVA_MAJOR_VERSION;
use crate::debug::log;
use crate::platform::Arch;

mod discovery;

pub(crate) use discovery::find_java_runtimes;

/// Collect the filesystem and JVM options needed to launch HMCL.
pub struct JavaOptions<'a> {
    /// Working directory of the new JVM.
    pub workdir: &'a Path,
    /// Path passed to `-jar`. Relative paths resolve against `workdir`.
    pub jar_path: &'a Path,
    /// JVM arguments passed before `-jar`.
    jvm_options: Vec<OsString>,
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

/// Start HMCL in a new JVM and report whether the process was created.
pub(crate) fn launch_jvm(runtime: &JavaRuntime, options: &JavaOptions<'_>) -> bool {
    let mut command = Command::new(&runtime.executable_path);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Console::GetConsoleCP;
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, NORMAL_PRIORITY_CLASS};

        let mut flags = NORMAL_PRIORITY_CLASS;
        if unsafe { GetConsoleCP() } == 0 {
            flags |= CREATE_NO_WINDOW;
        }
        command.creation_flags(flags);
    }

    let launched = command
        .args(&options.jvm_options)
        .arg("-jar")
        .arg(options.jar_path)
        .current_dir(options.workdir)
        .spawn()
        .is_ok();
    if launched {
        log!(
            "Successfully launched HMCL with {}",
            runtime.executable_path.display()
        );
    } else {
        log!(
            "Failed to launch HMCL with {}",
            runtime.executable_path.display()
        );
    }
    launched
}

/// Numeric version of a Java runtime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct JavaVersion {
    /// Java major version. Zero denotes an unknown version in diagnostics.
    pub major: u16,
    /// Second component of the executable's file version.
    pub minor: u16,
    /// Third component of the executable's file version.
    pub build: u16,
    /// Fourth component of the executable's file version.
    pub revision: u16,
}

impl JavaVersion {
    /// Parse the numeric components of a modern or legacy JDK release version.
    fn parse(version: &str) -> Option<Self> {
        let version = version.strip_prefix("1.").unwrap_or(version);
        let numbers = version.split(['-', '+']).next()?;
        let mut components = [0; 4];
        for (i, number) in numbers.split(['.', '_']).enumerate() {
            let number = number.parse::<u16>().ok()?;
            if let Some(component) = components.get_mut(i) {
                *component = number;
            }
        }
        let [major, minor, build, revision] = components;
        Some(Self {
            major,
            minor,
            build,
            revision,
        })
    }

    /// Check whether the discovered runtime meets HMCL's minimum Java level.
    pub fn is_acceptable(self) -> bool {
        self.major >= HMCL_EXPECTED_JAVA_MAJOR_VERSION
    }
}

impl Display for JavaVersion {
    /// Format the Java version for logs.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        if self.major == 0 {
            formatter.write_str("Unknown")
        } else {
            write!(
                formatter,
                "{}.{}.{}.{}",
                self.major, self.minor, self.build, self.revision
            )
        }
    }
}

/// Where a Java executable was first accepted during discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JavaSource {
    /// Runtime explicitly selected by `HMCL_JAVA_HOME`.
    HmclJavaHome,
    /// Architecture-specific JRE shipped beside the launcher.
    Bundled,
    /// Runtime in the launcher's local `.hmcl/java` directory.
    LauncherManagedDirectory,
    /// Installation selected by `JAVA_HOME`.
    JavaHome,
    /// Runtime in the user's `%APPDATA%/.hmcl/java` directory.
    #[cfg(windows)]
    AppDataManagedDirectory,
    /// Runtime in the user's HMCL data directory.
    #[cfg(unix)]
    UserManagedDirectory,
    /// Executable found on `PATH`.
    Path,
    /// Vendor installation under Program Files.
    #[cfg(windows)]
    ProgramFiles,
    /// Installation listed in the JavaSoft JDK or JRE registry keys.
    #[cfg(windows)]
    Registry,
    /// Installation in a system JVM directory.
    #[cfg(unix)]
    SystemDirectory,
}

/// A discovered Java executable and its metadata.
pub struct JavaRuntime {
    /// Source that supplied this executable path.
    pub(crate) source: JavaSource,
    /// Runtime version, with all components zero when unavailable.
    pub version: JavaVersion,
    /// Architecture reported by the runtime metadata, if recognized.
    pub arch: Option<Arch>,
    /// Path used to start the JVM.
    pub executable_path: PathBuf,
}

impl JavaRuntime {
    /// Read the version and architecture of an existing Java executable.
    fn from_executable(executable_path: PathBuf, source: JavaSource) -> Self {
        let mut runtime = Self {
            executable_path,
            source,
            version: JavaVersion::default(),
            arch: None,
        };
        #[cfg(windows)]
        {
            use crate::win32::{read_executable_arch, read_file_version};

            if let Some([major, minor, build, revision]) =
                read_file_version(&runtime.executable_path)
            {
                runtime.version = JavaVersion {
                    major,
                    minor,
                    build,
                    revision,
                };
            }
            runtime.arch = read_executable_arch(&runtime.executable_path);
        }
        if cfg!(unix)
            && let Some(release) = read_release(&runtime.executable_path)
        {
            (runtime.version, runtime.arch) = parse_release(&release);
        }
        runtime
    }
}

/// Look for the release file in the runtime home or the enclosing legacy JDK.
fn read_release(executable: &Path) -> Option<String> {
    let bin = executable.parent()?;
    if bin.file_name()? != "bin" {
        return None;
    }
    let home = bin.parent()?;
    std::fs::read_to_string(home.join("release"))
        .ok()
        .or_else(|| {
            if home.file_name()? == "jre" {
                std::fs::read_to_string(home.parent()?.join("release")).ok()
            } else {
                None
            }
        })
}

/// Keep known fields even when other release metadata is absent or malformed.
fn parse_release(release: &str) -> (JavaVersion, Option<Arch>) {
    let mut version = JavaVersion::default();
    let mut arch = None;
    for line in release.lines() {
        if let Some((key, value)) = line.split_once('=') {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(value);
            match key.trim() {
                "JAVA_VERSION" => version = JavaVersion::parse(value).unwrap_or_default(),
                "OS_ARCH" => arch = Arch::from_java_name(value),
                _ => {}
            }
        }
    }
    (version, arch)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Legacy update numbers and modern version suffixes produce comparable versions.
    #[test]
    fn reads_modern_and_legacy_release_versions() {
        for (text, expected) in [
            ("21.0.1+12-LTS", "21.0.1.0"),
            ("17.0.12.1", "17.0.12.1"),
            ("26-ea+5", "26.0.0.0"),
            ("1.8.0_402-b06", "8.0.402.0"),
        ] {
            let release = format!("OS_ARCH=\"amd64\"\nJAVA_VERSION=\"{text}\"\n");
            let (version, arch) = parse_release(&release);
            assert_eq!(version.to_string(), expected);
            assert_eq!(arch, Some(Arch::X86_64));
        }
        let (version, arch) = parse_release("JAVA_VERSION=\"17.0.bad\"\nOS_ARCH=\"aarch64\"");
        assert_eq!(version, JavaVersion::default());
        assert_eq!(arch, Some(Arch::ARM64));
    }

    /// Read the options that the launcher would pass to Java.
    fn jvm_options(value: Option<OsString>) -> Option<Vec<OsString>> {
        JavaOptions::new(Path::new("."), Path::new("HMCL.jar"), value)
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
