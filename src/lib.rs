//! Locate Java runtimes and launch HMCL from the executable's directory.
#![allow(non_snake_case)]

#[cfg(not(any(windows, unix)))]
compile_error!("Unsupported launcher target OS");

mod config;
mod debug;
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

use crate::config::Config;
use crate::debug::{format_io_error, log};
use crate::java::{
    JavaOptions, find_java_in_home, find_java_runtimes, launch_jvm, validate_user_java,
};
use crate::metadata::Metadata;
use crate::platform::{Arch, env_path};
use crate::ui::JavaPrompt;

/// Dotted launcher version reported at startup.
pub(crate) const HMCL_LAUNCHER_VERSION: &str = env!("HMCL_LAUNCHER_VERSION");

/// Match Java's Character.isWhitespace() for HMCL environment variables.
fn is_java_whitespace(ch: char) -> bool {
    match ch {
        '\u{001C}'..='\u{001F}' => true,
        '\u{0085}' | '\u{00A0}' | '\u{2007}' | '\u{202F}' => false,
        _ => ch.is_whitespace(),
    }
}

/// Match Java's String.isBlank() when interpreting HMCL environment variables.
fn is_java_blank(value: &str) -> bool {
    value.chars().all(is_java_whitespace)
}

/// Start HMCL with the first Java candidate that can be launched.
/// On Unix, the JVM replaces the launcher. On Windows, return zero after starting the JVM.
/// Return one if startup fails.
pub fn run() -> i32 {
    debug::init_stdout();
    let arch = Arch::current();

    let self_path = match env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            log!(
                "Failed to get the executable path: {}",
                format_io_error(&error)
            );
            ui::show_error(messages::current().self_path_error);
            return 1;
        }
    };
    let Some(workdir) = self_path.parent() else {
        log!("Invalid executable path: {}", self_path.display());
        ui::show_error(messages::current().self_path_error);
        return 1;
    };
    #[cfg(windows)]
    let workdir = &win32::simplify_verbatim_path(workdir.to_owned());

    let local_home = env_path("HMCL_LOCAL_HOME")
        .filter(|path| !path.to_str().is_some_and(is_java_blank))
        .map(|path| workdir.join(path))
        .unwrap_or_else(|| {
            let path = workdir.join(".hmcl");
            #[cfg(windows)]
            win32::create_hidden_dir(&path);
            path
        });
    let log_path = debug::init_log_file(&local_home);
    log!("*** HMCL Launcher {} ***", HMCL_LAUNCHER_VERSION);
    if let Some(path) = log_path {
        log!("Log file: {}", path.display());
    }
    log!("System Architecture: {}", arch.display_name());
    log!("Working directory: {}", workdir.display());
    log!("EXE File: {}", self_path.display());
    let config_path = local_home.join("config").join("boot-launcher.json");
    let config = Config::load(&config_path).unwrap_or_else(|error| {
        log!(
            "Using default configuration after failing to load {}: {}",
            config_path.display(),
            format_io_error(&error)
        );
        Config::default()
    });
    let jvm_options = env::var_os("HMCL_JAVA_OPTS");
    if let Some(raw) = &jvm_options {
        log!("JVM Options: {}", raw.display());
    }
    let jar_path = cfg_select! {
        windows => &win32::simplify_verbatim_path(self_path.clone()),
        unix => &self_path,
    };
    let Some(options) = JavaOptions::new(workdir, jar_path, jvm_options) else {
        log!("Invalid HMCL_JAVA_OPTS: unmatched quote.");
        ui::show_error(messages::current().invalid_jvm_options);
        return 1;
    };
    let metadata = match File::open(&self_path).and_then(Metadata::from_jar) {
        Ok(metadata) => metadata,
        Err(error) => {
            log!(
                "Failed to read assets/hmcl.properties: {}",
                format_io_error(&error)
            );
            ui::show_error(messages::current().metadata_error);
            return 1;
        }
    };
    if let Some(version) = &metadata.version {
        log!("HMCL version: {version}");
    }
    if metadata.maximum_verified_java_version != u16::MAX {
        log!(
            "Maximum verified Java version: {}",
            metadata.maximum_verified_java_version
        );
    }

    if let Some(home) =
        env_path("HMCL_JAVA_HOME").filter(|path| !path.to_str().is_some_and(is_java_blank))
    {
        log!("HMCL_JAVA_HOME: {}", home.display());
        let Some(executable) = find_java_in_home(&home) else {
            log!("No Java executable found in HMCL_JAVA_HOME.");
            ui::show_error(messages::current().invalid_java_home);
            return 1;
        };
        if let Err(error) = launch_jvm(&executable, &options) {
            ui::show_error(&ui::launch_error_message(&executable, error));
            return 1;
        }
        return 0;
    }

    let mut candidates = find_java_runtimes(workdir, &local_home, arch, &config.user_java);
    if candidates.is_empty() {
        log!(
            "No Java runtime found. HMCL requires Java {} or later.",
            metadata.minimum_java_version
        );
    } else {
        let mut message = format!("Finished Java lookup, found {}", candidates.len());
        for runtime in &candidates {
            let _ = write!(
                message,
                "\n - Java {} [{}] (",
                runtime.version,
                runtime.arch.map_or("unknown", Arch::display_name)
            );
            for (index, source) in runtime.sources.iter().enumerate() {
                if index > 0 {
                    message.push_str(", ");
                }
                let _ = write!(message, "{source:?}");
            }
            let _ = write!(message, "): {}", runtime.executable_path.display());
        }
        log!("{message}");
    }

    // Keep discovery order when all preferences are equal.
    candidates.sort_by_cached_key(|runtime| {
        Reverse(runtime.launch_priority(
            arch,
            metadata.maximum_verified_java_version,
            Arch::is_supported,
        ))
    });
    let mut first_failure = None;
    for runtime in &candidates {
        if runtime
            .check_compatibility(metadata.minimum_java_version)
            .is_ok()
        {
            match launch_jvm(&runtime.executable_path, &options) {
                Ok(()) => return 0,
                Err(error) => {
                    first_failure.get_or_insert((&runtime.executable_path, error));
                }
            }
        }
    }
    let mut prompt = if let Some((executable, error)) = first_failure {
        JavaPrompt::LaunchFailed(ui::launch_error_message(executable, error))
    } else {
        if !candidates.is_empty() {
            log!(
                "No compatible Java runtime found. HMCL requires Java {} or later.",
                metadata.minimum_java_version
            );
        }
        JavaPrompt::Missing
    };
    let download_url = arch.download_link();
    while let Some(selected) = ui::select_java(download_url, metadata.minimum_java_version, prompt)
    {
        let executable = match validate_user_java(&selected, metadata.minimum_java_version) {
            Ok(path) => path,
            Err(error) => {
                log!(
                    "Incompatible Java executable: {} ({error:?})",
                    selected.display()
                );
                prompt = JavaPrompt::Invalid(error);
                continue;
            }
        };
        if let Err(error) = launch_selected_java(&config_path, &selected, &executable, &options) {
            prompt = JavaPrompt::LaunchFailed(ui::launch_error_message(&executable, error));
            continue;
        }
        return 0;
    }
    log!("No Java executable selected; exiting.");
    1
}

/// Remember a selection after startup on Windows, or before process replacement on Unix.
fn launch_selected_java(
    config_path: &Path,
    selected: &Path,
    executable: &Path,
    options: &JavaOptions<'_>,
) -> Result<(), java::LaunchError> {
    let remember = || {
        if let Err(error) = Config::remember_java(config_path, selected) {
            log!(
                "Failed to save {}: {}",
                config_path.display(),
                format_io_error(&error)
            );
        }
    };
    #[cfg(unix)]
    remember();
    launch_jvm(executable, options)?;
    #[cfg(windows)]
    remember();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_java_blank;

    #[cfg(windows)]
    #[test]
    fn failed_java_start_does_not_create_config() {
        use super::*;
        use std::fs;

        let dir = env::temp_dir().join(format!("hmcl-selected-java-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let config = dir.join("boot-launcher.json");
        let options = JavaOptions::new(&dir, Path::new("hmcl.jar"), None).unwrap();
        assert!(matches!(
            launch_selected_java(
                &config,
                &dir.join("java.exe"),
                &dir.join("missing.exe"),
                &options
            ),
            Err(java::LaunchError::Start(_))
        ));
        assert!(!config.exists());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn recognizes_blank_local_home_values_like_java() {
        for value in ["", " \t\n", "\u{3000}", "\u{001C}"] {
            assert!(is_java_blank(value));
        }
        for value in [" data ", "\u{0085}", "\u{00A0}", "\u{2007}", "\u{202F}"] {
            assert!(!is_java_blank(value));
        }
    }
}
