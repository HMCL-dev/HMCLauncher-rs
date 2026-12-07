use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::debug::{format_io_error, log};
use crate::platform::Arch;

mod discovery;
mod options;
mod version;

pub(crate) use discovery::{find_java_in_home, find_java_runtimes, validate_user_java};
pub(crate) use options::JavaOptions;
pub(crate) use version::JavaVersion;

/// Failure observed while starting HMCL with a Java executable.
pub(crate) enum LaunchError {
    /// The operating system could not start Java.
    Start(std::io::Error),
    /// Java exited unsuccessfully during the startup observation window.
    #[cfg_attr(unix, expect(dead_code, reason = "exec replaces the launcher on Unix"))]
    EarlyExit(u32),
}

/// Launch HMCL, replacing the current process on Unix. On Windows, an early nonzero exit is a failure.
pub(crate) fn launch_jvm(executable: &Path, options: &JavaOptions<'_>) -> Result<(), LaunchError> {
    let mut command = Command::new(executable);
    command
        .args(&options.jvm_options)
        .arg("-jar")
        .arg(options.jar_path)
        .current_dir(options.workdir);

    #[cfg(unix)]
    command.args(std::env::args_os().skip(1));

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;
        use windows_sys::Win32::System::Console::{
            GetConsoleCP, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, NORMAL_PRIORITY_CLASS};

        if let Some(args) = crate::win32::raw_command_line_args() {
            command.raw_arg(args);
        }

        let mut flags = NORMAL_PRIORITY_CLASS;
        if unsafe { GetConsoleCP() } == 0 {
            flags |= CREATE_NO_WINDOW;
        }
        command.creation_flags(flags);

        // A GUI launcher can have missing or stale standard handles when started from Explorer.
        let stdio = |id| {
            if crate::win32::has_standard_stream(id) {
                Stdio::inherit()
            } else {
                Stdio::null()
            }
        };
        command
            .stdin(stdio(STD_INPUT_HANDLE))
            .stdout(stdio(STD_OUTPUT_HANDLE))
            .stderr(stdio(STD_ERROR_HANDLE));
    }

    let path = executable.display();
    cfg_select! {
        windows => {
            let error = match command.spawn() {
                Ok(mut child) => {
                    match early_exit_status(&mut child) {
                        Ok(Some(status)) if let Some(code) = status.code() && code != 0 => {
                            log!("Java exited during startup with {status}: {path}");
                            return Err(LaunchError::EarlyExit(code as u32));
                        }
                        Err(error) => log!(
                            "Could not check Java process status for {path}: {}",
                            format_io_error(&error)
                        ),
                        _ => {}
                    }
                    log!("Started Java process: {path}");
                    return Ok(());
                }
                Err(error) => error,
            };
        }
        unix => {
            use std::os::unix::process::CommandExt;

            log!("Launching HMCL with {path}");
            let error = command.exec();
        }
    }
    log!(
        "Failed to launch HMCL with {path}: {}",
        format_io_error(&error)
    );
    Err(LaunchError::Start(error))
}

/// Return the exit status if Java terminates within the startup observation window.
#[cfg(windows)]
fn early_exit_status(
    child: &mut std::process::Child,
) -> std::io::Result<Option<std::process::ExitStatus>> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;

    const STARTUP_WAIT_MS: u32 = 1_000;
    // The child owns the process handle throughout the wait.
    match unsafe { WaitForSingleObject(child.as_raw_handle(), STARTUP_WAIT_MS) } {
        WAIT_OBJECT_0 => child.wait().map(Some),
        WAIT_TIMEOUT => Ok(None),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// A source that supplied a Java executable during discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum JavaSource {
    /// Architecture-specific JRE shipped beside the launcher.
    Bundled,
    /// Installation selected by `JAVA_HOME`.
    JavaHome,
    /// Executable selected by the user.
    User,
    /// Runtime found in an HMCL-managed local or user directory.
    Managed,
    /// Executable found on `PATH`.
    Path,
    /// Installation found through platform-specific directories or the Windows registry.
    System,
}

/// A discovered Java executable and its metadata.
pub struct JavaRuntime {
    /// All discovery sources that supplied this executable path.
    pub(crate) sources: BTreeSet<JavaSource>,
    /// Runtime version, with all components zero when unavailable.
    pub version: JavaVersion,
    /// Architecture reported by the runtime metadata, if recognized.
    pub arch: Option<Arch>,
    /// Path used to start the JVM.
    pub executable_path: PathBuf,
}

/// Reason a Java executable cannot be used to launch HMCL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JavaSelectionError {
    /// The selected path does not resolve to a runnable Java executable.
    InvalidExecutable,
    /// The runtime metadata does not identify a Java version.
    UnknownVersion,
    /// The detected major version is below HMCL's minimum.
    TooOld(u16),
    /// The runtime metadata does not identify a recognized architecture.
    UnknownArch,
    /// The host cannot run the detected architecture.
    UnsupportedArch(Arch),
}

impl JavaRuntime {
    /// Require the minimum Java version and a known, supported architecture.
    pub(crate) fn check_compatibility(
        &self,
        minimum_version: u16,
    ) -> Result<(), JavaSelectionError> {
        let major = self.version.major;
        if major == 0 {
            return Err(JavaSelectionError::UnknownVersion);
        }
        if major < minimum_version {
            return Err(JavaSelectionError::TooOld(major));
        }
        let arch = self.arch.ok_or(JavaSelectionError::UnknownArch)?;
        if !arch.is_supported() {
            return Err(JavaSelectionError::UnsupportedArch(arch));
        }
        Ok(())
    }

    /// Prefer user selections, native bundles, and JAVA_HOME, then architecture, bundle, and version.
    pub(crate) fn launch_priority(
        &self,
        native_arch: Arch,
        maximum_verified_version: u16,
        is_arch_supported: impl Fn(Arch) -> bool,
    ) -> (u8, u8, bool, (bool, u16, u16, u16, u16)) {
        let bundled = self.sources.contains(&JavaSource::Bundled);
        let source = if self.sources.contains(&JavaSource::User) {
            3
        } else if bundled && self.arch == Some(native_arch) {
            2
        } else if self.sources.contains(&JavaSource::JavaHome) {
            1
        } else {
            0
        };
        let architecture = match self.arch {
            Some(arch) if arch == native_arch => 2,
            Some(arch) if arch.is_64_bit() && is_arch_supported(arch) => 1,
            _ => 0,
        };
        (
            source,
            architecture,
            source == 0 && bundled,
            self.version.priority_key(maximum_verified_version),
        )
    }

    /// Read runtime metadata. Windows candidates must resolve to an installation's bin directory.
    fn from_executable(executable_path: PathBuf, source: JavaSource) -> Option<Self> {
        let home = executable_path
            .parent()
            .filter(|bin| path_name_is(bin, "bin"))
            .and_then(Path::parent);
        if cfg!(windows) && home.is_none() {
            return None;
        }
        let release = home.and_then(read_release);
        let mut runtime = Self {
            executable_path,
            sources: BTreeSet::from([source]),
            version: JavaVersion::default(),
            arch: None,
        };
        if let Some(release) = release {
            let (version, arch) = parse_release(&release);
            runtime.version = version;
            if cfg!(unix) {
                runtime.arch = arch;
            }
        }
        #[cfg(windows)]
        {
            runtime.arch = Arch::from_windows_executable(&runtime.executable_path);
            if runtime.version.major == 0
                && let Some(version) = JavaVersion::from_windows_executable(&runtime.executable_path)
            {
                runtime.version = version;
            }
        }
        Some(runtime)
    }
}

/// Match a Java installation directory name using the platform's case convention.
fn path_name_is(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|part| {
        if cfg!(windows) {
            part.eq_ignore_ascii_case(name)
        } else {
            part == name
        }
    })
}

/// Look for release metadata in the runtime home or its enclosing legacy JDK.
fn read_release(home: &Path) -> Option<Vec<u8>> {
    std::fs::read(home.join("release"))
        .ok()
        .or_else(|| {
            if path_name_is(home, "jre") {
                std::fs::read(home.parent()?.join("release")).ok()
            } else {
                None
            }
        })
}

/// Keep known fields even when other release metadata is absent or malformed.
fn parse_release(release: &[u8]) -> (JavaVersion, Option<Arch>) {
    let release = release.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(release);
    let mut version = JavaVersion::default();
    let mut arch = None;
    for line in release.split(|&byte| byte == b'\n') {
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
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

    /// Report a detected old version separately from unreadable runtime metadata.
    #[test]
    fn explains_java_selection_failures() {
        for (major, arch, expected) in [
            (0, None, Err(JavaSelectionError::UnknownVersion)),
            (8, None, Err(JavaSelectionError::TooOld(8))),
            (21, None, Err(JavaSelectionError::UnknownArch)),
            (21, Some(Arch::current()), Ok(())),
        ] {
            let runtime = JavaRuntime {
                version: JavaVersion::from([major, 0, 0, 0]),
                arch,
                sources: BTreeSet::new(),
                executable_path: PathBuf::new(),
            };
            assert_eq!(runtime.check_compatibility(21), expected);
        }
    }

    /// Native automatic candidates outrank guest bundles, which win within their architecture.
    #[test]
    fn ranks_java_candidates_on_arm64() {
        use Arch::{ARM64, RISCV64, X86, X86_64};
        use JavaSource::{Bundled, JavaHome, Path};

        let candidates = [
            ([Path, JavaHome, Bundled].into(), Some(ARM64), 17),
            ([Path, JavaHome].into(), Some(X86), 17),
            ([Path].into(), Some(ARM64), 17),
            ([Bundled].into(), Some(X86_64), 8),
            ([Path].into(), Some(X86_64), 17),
            ([Path].into(), Some(RISCV64), 25),
            ([Path].into(), None, 21),
        ]
        .map(|(sources, arch, major)| JavaRuntime {
            sources,
            arch,
            version: JavaVersion::from([major, 0, 0, 0]),
            executable_path: PathBuf::new(),
        });

        let priorities = candidates
            .each_ref()
            .map(|jre| jre.launch_priority(ARM64, u16::MAX, |arch| matches!(arch, X86 | X86_64)));
        assert!(priorities.is_sorted_by(|a, b| a > b));
        assert_eq!(priorities[1].1, 0);
        let priorities = candidates
            .each_ref()
            .map(|jre| jre.launch_priority(ARM64, u16::MAX, |arch| arch == RISCV64));
        assert!(priorities[3] < priorities[5]);
        assert_eq!(priorities[5].1, 1);
    }

    /// Verified versions outrank unverified ones, and unverified majors prefer the closest version.
    #[test]
    fn deprioritizes_versions_above_maximum_verified_version() {
        use Arch::{X86, X86_64};
        use JavaSource::{Bundled, JavaHome, Path, User};

        let candidates = [
            ([Path, User].into(), Some(X86_64), [17, 0, 0, 0]),
            ([Bundled].into(), Some(X86_64), [21, 0, 0, 0]),
            ([JavaHome].into(), Some(X86_64), [25, 0, 0, 0]),
            ([Path].into(), Some(X86_64), [25, 0, 2, 0]),
            ([Path].into(), Some(X86_64), [25, 0, 1, 0]),
            ([Path].into(), Some(X86_64), [21, 0, 5, 0]),
            ([Path].into(), Some(X86_64), [26, 0, 2, 0]),
            ([Path].into(), Some(X86_64), [26, 0, 1, 0]),
            ([Path].into(), Some(X86_64), [28, 0, 0, 0]),
            ([Path].into(), Some(X86_64), [u16::MAX, 0, 0, 0]),
            ([Path].into(), Some(X86), [25, 0, 2, 0]),
        ]
        .map(|(sources, arch, version)| JavaRuntime {
            sources,
            arch,
            version: JavaVersion::from(version),
            executable_path: PathBuf::new(),
        });

        let priorities = candidates
            .each_ref()
            .map(|jre| jre.launch_priority(X86_64, 25, |arch| matches!(arch, X86 | X86_64)));
        assert!(priorities.is_sorted_by(|a, b| a > b));
    }

    /// Legacy update numbers and modern version suffixes produce comparable versions.
    #[test]
    fn reads_modern_and_legacy_release_versions() {
        for (text, expected) in [
            ("21.0.1+12-LTS", "21.0.1.0"),
            ("17.0.12.1", "17.0.12.1"),
            ("26-ea+5", "26.0.0.0"),
            ("1.8.0_402-b06", "8.0.402.0"),
        ] {
            let release = format!("\u{feff}JAVA_VERSION=\"{text}\"\nOS_ARCH=\"amd64\"\n");
            let (version, arch) = parse_release(release.as_bytes());
            assert_eq!(version.to_string(), expected);
            assert_eq!(arch, Some(Arch::X86_64));
        }
        let (version, arch) = parse_release(b"JAVA_VERSION=\"17.0.bad\"\nOS_ARCH=\"aarch64\"");
        assert_eq!(version, JavaVersion::default());
        assert_eq!(arch, Some(Arch::ARM64));
        assert_eq!(
            parse_release(b"\xEF\xBB\xBFOS_ARCH=\"AArch32\"").1,
            Some(Arch::ARM32)
        );
    }
}
