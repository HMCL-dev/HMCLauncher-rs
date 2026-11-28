//! Locate Java runtimes and launch HMCL from the executable's directory.
#![allow(non_snake_case)]

#[cfg(not(target_os = "windows"))]
compile_error!("This crate only works on Windows");

#[cfg(windows)]
mod debug;
#[cfg(windows)]
mod java;
#[cfg(windows)]
mod launcher;
/// Language tags and the user's preferred UI locales.
pub mod locale;
mod messages;
/// Host architectures and platform-specific Java locations.
pub mod platform;
/// Local time for launcher log timestamps.
pub mod time;
#[cfg(windows)]
mod win32;

/// Minimum Java major version for launching with an installation outside the bundle or `HMCL_JAVA_HOME`.
pub(crate) const HMCL_EXPECTED_JAVA_MAJOR_VERSION: u16 =
    match u16::from_str_radix(env!("HMCL_EXPECTED_JAVA_MAJOR_VERSION"), 10) {
        Ok(version) if version > 0 => version,
        _ => panic!("HMCL_EXPECTED_JAVA_MAJOR_VERSION must be an integer between 1 and 65535"),
    };

/// Expose the build-script-generated launcher version string to the runtime.
pub(crate) const HMCL_LAUNCHER_VERSION: &str = env!("HMCL_LAUNCHER_VERSION");

/// Return 0 once a JVM starts, or 1 if the launcher cannot start HMCL.
#[cfg(windows)]
pub fn run() -> i32 {
    launcher::run()
}
