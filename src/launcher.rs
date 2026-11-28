use core::cmp::Reverse;
use core::fmt::Write;
use std::env;
use std::path::Path;

use crate::HMCL_LAUNCHER_VERSION;
use crate::debug::log;
use crate::java::{JavaOptions, JavaSource, find_java_runtimes, launch_jvm};
use crate::messages;
use crate::platform::{Arch, env_path, java_executable_name};
#[cfg(windows)]
use crate::win32::{self, show_error};

/// Report a startup failure on platforms that inherit their terminal.
#[cfg(unix)]
fn show_error(text: &str) {
    eprintln!("{text}");
}

/// Offer the architecture-specific download page, or show manual installation guidance.
fn offer_java_download(arch: Arch) {
    let messages = messages::current();
    let Some(url) = arch.download_link() else {
        show_error(messages.install_java_manually);
        return;
    };
    #[cfg(windows)]
    if win32::confirm(messages.download_java_prompt) {
        win32::open_url(url);
    }
    #[cfg(unix)]
    eprintln!("{}\n{url}", messages.install_java_manually);
}

/// Start HMCL with the first Java candidate that can be launched.
/// Return zero once the JVM process starts, or one if startup fails.
pub fn run() -> i32 {
    let has_stdout = cfg_select! {
        windows => win32::init_stdout(),
        unix => true,
    };
    let arch = Arch::current();

    let self_path = match env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            log!("Failed to get the executable path: {error}");
            show_error(messages::current().self_path_error);
            return 1;
        }
    };
    let (Some(workdir), Some(file_name)) = (self_path.parent(), self_path.file_name()) else {
        log!("Invalid executable path: {}", self_path.display());
        show_error(messages::current().self_path_error);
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
    let Some(options) = JavaOptions::new(workdir, Path::new(file_name), jvm_options) else {
        show_error(messages::current().invalid_jvm_options);
        return 1;
    };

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
        show_error(messages::current().invalid_java_home);
    } else {
        offer_java_download(arch);
    }
    1
}
