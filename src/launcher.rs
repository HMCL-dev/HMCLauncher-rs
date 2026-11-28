use core::fmt::Write;
use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::HMCL_LAUNCHER_VERSION;
use crate::debug::{is_verbose, log, set_verbose_output, verbose};
use crate::java::{JavaList, JavaOptions, launch_jvm, search_java_in_dir, search_java_in_path};
use crate::messages;
use crate::platform::{Arch, Platform, is_regular_file, ui};
use crate::win32::console::Console;
use crate::win32::java::{search_java_in_program_files, search_java_in_registry};

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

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

    // Search order intentionally matches the original launcher so bundled and
    // HMCL-managed runtimes win before wider system discovery.
    if let Some(hmcl_java_home) = env_path("HMCL_JAVA_HOME") {
        log!("HMCL_JAVA_HOME: {}", hmcl_java_home.display());
        let java = hmcl_java_home.join("bin").join(java_executable_name);
        if is_regular_file(&java) {
            if launch_jvm(&java, &options) {
                return 0;
            }
        } else {
            log!("Invalid HMCL_JAVA_HOME: {}", hmcl_java_home.display());
        }
        ui::show_error(messages::current().invalid_java_home);
        return 1;
    } else {
        verbose!("HMCL_JAVA_HOME: Not Found");
    }

    let bundled_jre = options
        .workdir
        .join(platform.arch.bundled_jre_dir())
        .join("bin")
        .join(java_executable_name);
    if is_regular_file(&bundled_jre) {
        log!("Bundled JRE: {}", bundled_jre.display());
        if launch_jvm(&bundled_jre, &options) {
            return 0;
        }
    } else {
        verbose!("Bundled JRE: Not Found");
    }

    let java_home = env_path("JAVA_HOME");
    if let Some(java_home) = &java_home {
        log!("JAVA_HOME: {}", java_home.display());
    } else {
        verbose!("JAVA_HOME: Not Found");
    }

    let mut java_runtimes = JavaList::new();
    let managed_java_dir = Path::new(".hmcl")
        .join("java")
        .join(platform.hmcl_java_dir());
    search_java_in_dir(
        &mut java_runtimes,
        &options.workdir.join(&managed_java_dir),
        java_executable_name,
    );

    if let Some(java_home) = java_home {
        verbose!("Checking JAVA_HOME");
        let java = java_home.join("bin").join(java_executable_name);
        if is_regular_file(&java) {
            java_runtimes.try_add_existing(java);
        } else {
            log!(
                "JAVA_HOME is set to {}, but the Java executable {} does not exist",
                java_home.display(),
                java.display()
            );
        }
    }

    if let Some(app_data) = env_path("APPDATA") {
        search_java_in_dir(
            &mut java_runtimes,
            &app_data.join(&managed_java_dir),
            java_executable_name,
        );
    }

    if let Some(path) = env::var_os("PATH") {
        verbose!("Searching in PATH");
        search_java_in_path(&mut java_runtimes, &path, java_executable_name);
    } else {
        log!("PATH: Not Found");
    }

    let program_files = match platform.arch {
        Arch::X86 => env_path("ProgramFiles"),
        Arch::X86_64 | Arch::ARM64 => env_path("ProgramW6432"),
    };
    if let Some(program_files) = program_files {
        search_java_in_program_files(&mut java_runtimes, &program_files, java_executable_name);
    } else {
        log!("Failed to obtain the path to Program Files");
    }

    search_java_in_registry(&mut java_runtimes, java_executable_name);

    if java_runtimes.runtimes.is_empty() {
        log!("No Java runtime found.");
    } else {
        java_runtimes.sort_by_version();

        // Emit the full runtime list only in verbose mode because it can be
        // fairly noisy on machines with several JDKs installed.
        if is_verbose() {
            let mut message = String::from("Found Java runtimes:");
            for item in &java_runtimes.runtimes {
                let _ = write!(
                    &mut message,
                    "\n  - {}, Version {}",
                    item.executable_path.display(),
                    item.version
                );
            }
            log!("{message}");
        }

        for runtime in java_runtimes.runtimes.iter().rev() {
            if launch_jvm(&runtime.executable_path, &options) {
                return 0;
            }
        }
    }

    offer_java_download(platform);
    1
}
