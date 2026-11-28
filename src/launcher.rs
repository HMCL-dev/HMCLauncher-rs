use core::fmt::Write;
use std::env;
use std::ffi::OsStr;
use std::path::Path;

use crate::HMCL_LAUNCHER_VERSION;
use crate::debug::{is_verbose, log, set_verbose_output};
use crate::java::{JavaOptions, find_java_runtimes, launch_jvm};
use crate::messages;
use crate::platform::{Platform, env_path, ui};
use crate::win32::console::Console;

fn offer_java_download(platform: Platform) {
    let messages = messages::current();
    if ui::confirm(messages.download_java_prompt) {
        ui::open_url(platform.download_link());
    }
}

/// Execute the launcher flow and return a WinMain-style exit code.
pub fn run() -> i32 {
    let console_attached = Console::attach_parent();
    set_verbose_output(
        console_attached
            && env::var_os("HMCL_LAUNCHER_VERBOSE_OUTPUT").as_deref() != Some(OsStr::new("false")),
    );
    let java_executable_name = if console_attached {
        "java.exe"
    } else {
        "javaw.exe"
    };

    let platform = Platform::current();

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

    let options = JavaOptions {
        workdir,
        jar_path: Path::new(file_name),
        jvm_options: env::var_os("HMCL_JAVA_OPTS"),
    };

    log!("*** HMCL Launcher {} ***", HMCL_LAUNCHER_VERSION);
    log!("System Architecture: {}", platform.arch.display_name());
    log!("Working directory: {}", options.workdir.display());
    log!("EXE File: {}", self_path.display());
    if let Some(jvm_options) = options.jvm_options.as_ref() {
        log!("JVM Options: {}", jvm_options.display());
    }

    let hmcl_java_home = env_path("HMCL_JAVA_HOME");
    let candidates = find_java_runtimes(
        workdir,
        platform,
        java_executable_name,
        hmcl_java_home.as_deref(),
    );
    if candidates.is_empty() {
        log!("No Java runtime found.");
    } else if is_verbose() {
        let mut message = format!("Finished Java lookup, found {}", candidates.len());
        for runtime in &candidates {
            let _ = write!(
                message,
                "\n - Java {} ({:?}): {}",
                runtime.version,
                runtime.source,
                runtime.executable_path.display()
            );
        }
        log!("{message}");
    }

    for runtime in candidates {
        if launch_jvm(&runtime, &options) {
            return 0;
        }
    }

    if hmcl_java_home.is_some() {
        ui::show_error(messages::current().invalid_java_home);
    } else {
        offer_java_download(platform);
    }
    1
}
