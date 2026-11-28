use core::fmt::Write;
use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::HMCL_LAUNCHER_VERSION;
use crate::java::{JavaList, JavaOptions};
use crate::win32::debug::{self, attach_console, log_fmt, log_verbose_fmt, set_verbose_output};
use crate::win32::java::{
    launch_jvm, search_java_in_dir, search_java_in_path, search_java_in_program_files,
    search_java_in_registry,
};
use crate::win32::platform::{Arch, get_self_path, is_regular_file};
use crate::win32::ui::{offer_java_download, show_invalid_java_home, show_self_path_error};

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Execute the launcher flow and return a WinMain-style exit code.
pub fn run() -> i32 {
    let verbose_output =
        env::var_os("HMCL_LAUNCHER_VERBOSE_OUTPUT").as_deref() != Some(OsStr::new("false"));
    set_verbose_output(verbose_output);

    let java_executable_name = if attach_console() {
        "java.exe"
    } else {
        "javaw.exe"
    };

    let arch = Arch::current();

    let Some(self_path) = get_self_path() else {
        log_fmt(format_args!("Failed to get self path"));
        show_self_path_error();
        return 1;
    };

    let options = JavaOptions {
        workdir: self_path.workdir,
        jar_path: self_path.jar_path,
        jvm_options: env::var_os("HMCL_JAVA_OPTS"),
    };

    log_fmt(format_args!(
        "*** HMCL Launcher {} ***",
        HMCL_LAUNCHER_VERSION
    ));
    log_fmt(format_args!("System Architecture: {}", arch.display_name()));
    log_fmt(format_args!(
        "Working directory: {}",
        options.workdir.display()
    ));
    log_fmt(format_args!(
        "Exe File: {}\\{}",
        options.workdir.display(),
        options.jar_path.display()
    ));
    if let Some(jvm_options) = options.jvm_options.as_ref() {
        log_fmt(format_args!("JVM Options: {}", jvm_options.display()));
    }

    // Search order intentionally matches the original launcher so bundled and
    // HMCL-managed runtimes win before wider system discovery.
    if let Some(hmcl_java_home) = env_path("HMCL_JAVA_HOME") {
        log_fmt(format_args!("HMCL_JAVA_HOME: {}", hmcl_java_home.display()));
        let java = hmcl_java_home.join("bin").join(java_executable_name);
        if is_regular_file(&java) {
            if launch_jvm(&java, &options) {
                return 0;
            }
        } else {
            log_fmt(format_args!(
                "Invalid HMCL_JAVA_HOME: {}",
                hmcl_java_home.display()
            ));
        }
        show_invalid_java_home();
        return 1;
    } else {
        log_verbose_fmt(format_args!("HMCL_JAVA_HOME: Not Found"));
    }

    let bundled_jre = options
        .workdir
        .join(arch.bundled_jre_dir())
        .join("bin")
        .join(java_executable_name);
    if is_regular_file(&bundled_jre) {
        log_fmt(format_args!("Bundled JRE: {}", bundled_jre.display()));
        if launch_jvm(&bundled_jre, &options) {
            return 0;
        }
    } else {
        log_verbose_fmt(format_args!("Bundled JRE: Not Found"));
    }

    let java_home = env_path("JAVA_HOME");
    if let Some(java_home) = &java_home {
        log_fmt(format_args!("JAVA_HOME: {}", java_home.display()));
    } else {
        log_verbose_fmt(format_args!("JAVA_HOME: Not Found"));
    }

    let mut java_runtimes = JavaList::new();
    let managed_java_dir = Path::new(".hmcl").join("java").join(arch.hmcl_java_dir());
    search_java_in_dir(
        &mut java_runtimes,
        &options.workdir.join(&managed_java_dir),
        java_executable_name,
    );

    if let Some(java_home) = java_home {
        log_verbose_fmt(format_args!("Checking JAVA_HOME"));
        let java = java_home.join("bin").join(java_executable_name);
        if is_regular_file(&java) {
            let _ = java_runtimes.try_add(java);
        } else {
            log_fmt(format_args!(
                "JAVA_HOME is set to {}, but the Java executable {} does not exist",
                java_home.display(),
                java.display()
            ));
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
        log_verbose_fmt(format_args!("Searching in PATH"));
        search_java_in_path(&mut java_runtimes, &path, java_executable_name);
    } else {
        log_fmt(format_args!("PATH: Not Found"));
    }

    let program_files = match arch {
        Arch::ARM64 | Arch::X86_64 => env_path("ProgramW6432"),
        Arch::X86 => env_path("ProgramFiles"),
    };
    if let Some(program_files) = program_files {
        search_java_in_program_files(&mut java_runtimes, &program_files, java_executable_name);
    } else {
        log_fmt(format_args!("Failed to obtain the path to Program Files"));
    }

    search_java_in_registry(&mut java_runtimes, java_executable_name);

    if java_runtimes.runtimes.is_empty() {
        log_fmt(format_args!("No Java runtime found."));
    } else {
        java_runtimes.sort_by_version();

        // Emit the full runtime list only in verbose mode because it can be
        // fairly noisy on machines with several JDKs installed.
        if debug::verbose_output() {
            let mut message = String::from("Found Java runtimes:");
            for item in &java_runtimes.runtimes {
                let _ = write!(
                    &mut message,
                    "\n  - {}, Version {}",
                    item.executable_path.display(),
                    item.version
                );
            }
            log_fmt(format_args!("{message}"));
        }

        let runtimes = java_runtimes.runtimes.as_slice();
        let mut index = runtimes.len();
        while index > 0 {
            // Try higher versions first after sorting ascending.
            index -= 1;
            if launch_jvm(&runtimes[index].executable_path, &options) {
                return 0;
            }
        }
    }

    offer_java_download(arch);
    1
}
