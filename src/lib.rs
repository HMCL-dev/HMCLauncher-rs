//! Locate Java runtimes and launch HMCL from the executable's directory.
#![allow(non_snake_case)]

#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "freebsd",
    target_os = "macos"
)))]
compile_error!("Unsupported launcher target OS");

mod debug;
#[cfg(windows)]
pub mod download;
mod java;
/// Language tags and the user's preferred UI locales.
pub mod locale;
mod messages;
mod metadata;
/// Host architectures and platform-specific Java locations.
pub mod platform;
/// Local time for launcher log timestamps.
pub mod time;
mod ui;
#[cfg(windows)]
mod win32;

use core::cmp::Reverse;
use core::fmt::Write;
use std::env;
use std::fs::File;
use std::path::Path;

use crate::debug::log;
use crate::java::{JavaOptions, JavaSource, find_java_runtimes, launch_jvm};
use crate::metadata::Metadata;
use crate::platform::{Arch, env_path, java_executable_name};

/// Minimum Java major version for launching with an installation outside the bundle or `HMCL_JAVA_HOME`.
pub(crate) const HMCL_EXPECTED_JAVA_MAJOR_VERSION: u16 =
    match u16::from_str_radix(env!("HMCL_EXPECTED_JAVA_MAJOR_VERSION"), 10) {
        Ok(version) if version > 0 => version,
        _ => panic!("HMCL_EXPECTED_JAVA_MAJOR_VERSION must be an integer between 1 and 65535"),
    };

/// Expose the build-script-generated launcher version string to the runtime.
pub(crate) const HMCL_LAUNCHER_VERSION: &str = env!("HMCL_LAUNCHER_VERSION");

/// Start HMCL with the first Java candidate that can be launched.
/// On Unix, the JVM replaces the launcher. On Windows, return zero after starting the JVM.
/// Return one if startup fails.
pub fn run() -> i32 {
    let has_stdout = init_stdout();
    let arch = Arch::current();

    let self_path = match env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            log!("Failed to get the executable path: {error}");
            ui::show_error(messages::current().self_path_error);
            return 1;
        }
    };
    let (Some(workdir), Some(file_name)) = (self_path.parent(), self_path.file_name()) else {
        log!("Invalid executable path: {}", self_path.display());
        ui::show_error(messages::current().self_path_error);
        return 1;
    };

    log!("*** HMCL Launcher {} ***", HMCL_LAUNCHER_VERSION);
    log!("System Architecture: {}", arch.display_name());
    log!("Working directory: {}", workdir.display());
    log!("EXE File: {}", self_path.display());
    let jvm_options = env::var_os("HMCL_JAVA_OPTS");
    if let Some(raw) = &jvm_options {
        log!("JVM Options: {}", raw.display());
    }
    let jar_path = if cfg!(target_os = "macos") {
        Path::new("HMCL.jar")
    } else {
        Path::new(file_name)
    };
    #[cfg(target_os = "macos")]
    if !workdir.join(jar_path).is_file() {
        ui::show_error(messages::current().missing_jar);
        return 1;
    }
    let Some(options) = JavaOptions::new(workdir, jar_path, jvm_options) else {
        ui::show_error(messages::current().invalid_jvm_options);
        return 1;
    };
    let metadata = File::open(workdir.join(jar_path))
        .and_then(Metadata::from_jar)
        .unwrap_or_else(|error| {
            log!("Failed to read assets/hmcl.properties: {error}");
            Metadata::default()
        });
    if let Some(version) = &metadata.version {
        log!("HMCL version: {version}");
    }

    let hmcl_java_home = env_path("HMCL_JAVA_HOME");
    let mut candidates = find_java_runtimes(
        workdir,
        arch,
        java_executable_name(has_stdout),
        hmcl_java_home.as_deref(),
    );
    if candidates.is_empty() {
        log!("No Java runtime found.");
    } else {
        let mut message = format!("Finished Java lookup, found {}", candidates.len());
        for runtime in &candidates {
            let _ = write!(
                message,
                "\n - Java {} [{}] ({:?}): {}",
                runtime.version,
                runtime.arch.map_or("unknown", Arch::display_name),
                runtime.source,
                runtime.executable_path.display()
            );
        }
        log!("{message}");
    }

    if hmcl_java_home.is_some() {
        // An explicit Java home is exclusive at launch time.
        candidates.retain(|runtime| runtime.source == JavaSource::HmclJavaHome);
    } else {
        candidates.retain(|runtime| {
            runtime.source == JavaSource::Bundled || runtime.version.is_acceptable()
        });
        // Try the bundled JVM first, then newer versions, keeping discovery order for ties.
        candidates.sort_by_key(|runtime| {
            Reverse((runtime.source == JavaSource::Bundled, runtime.version))
        });
    }
    for runtime in candidates {
        if launch_jvm(&runtime, &options) {
            return 0;
        }
    }

    if hmcl_java_home.is_some() {
        ui::show_error(messages::current().invalid_java_home);
    } else {
        ui::offer_java_download(arch.download_link());
    }
    1
}

/// Keep inherited stdout or try the parent console on Windows.
fn init_stdout() -> bool {
    cfg_select! {
        windows => {
            use std::io::{self, IsTerminal, Write};
            use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
            };
            use windows_sys::Win32::System::Console::{
                ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
            };

            let has_stdout = || {
                let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
                !handle.is_null()
                    && handle != INVALID_HANDLE_VALUE
                    && matches!(
                        unsafe { GetFileType(handle) },
                        FILE_TYPE_CHAR | FILE_TYPE_DISK | FILE_TYPE_PIPE
                    )
            };
            if has_stdout() {
                return true;
            }
            if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 && io::stdout().is_terminal() {
                let _ = writeln!(io::stdout().lock());
            }
            has_stdout()
        }
        unix => true,
    }
}
