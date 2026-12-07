use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::OnceLock;
#[cfg(windows)]
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;

use crate::time::LocalTime;

/// The open handle reserves the log for this launcher until it exits or execs Java.
static LOG_FILE: OnceLock<io::Result<File>> = OnceLock::new();

/// Use the shared log if this process can become its writer immediately.
pub(crate) fn init_log_file(local_home: &Path) {
    let dir = local_home.join("logs");
    let path = dir.join("boot-launcher.log");
    let result = LOG_FILE.get_or_init(|| {
        fs::create_dir_all(dir)?;
        open_log_file(&path)
    });
    let path = path.display();
    match result {
        Ok(_) => log_fmt(format_args!("Writing launcher log to {path}")),
        Err(err) if cfg_select! {
            windows => err.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32),
            unix => err.kind() == io::ErrorKind::WouldBlock,
        } => {
            log_fmt(format_args!("Log file is in use: {path}. Using console only."))
        }
        Err(err) => write_message(
            io::stderr().lock(),
            &format!(
                "Could not initialize log file {path}: {}",
                format_io_error(err)
            ),
        ),
    }
}

/// Reserve the file for writing before truncating it, allowing readers throughout startup.
fn open_log_file(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

        options.share_mode(FILE_SHARE_READ);
    }
    let file = options.open(path)?;
    #[cfg(unix)]
    file.try_lock()?;
    file.set_len(0)?;
    Ok(file)
}

/// Attach to the parent console on Windows when stdout is unavailable.
pub(crate) fn init_stdout() {
    #[cfg(windows)]
    {
        use std::io::IsTerminal;
        use windows_sys::Win32::System::Console::{
            ATTACH_PARENT_PROCESS, AttachConsole, STD_OUTPUT_HANDLE,
        };

        if crate::win32::has_standard_stream(STD_OUTPUT_HANDLE) {
            return;
        }
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 && io::stdout().is_terminal() {
            let _ = writeln!(io::stdout().lock());
        }
    }
}

/// Write a timestamped launcher message to stdout and the current log file.
pub(crate) fn log_fmt(args: fmt::Arguments<'_>) {
    let time = LocalTime::now();
    let message = format!("[{time}] [HMCLauncher] {args}");
    write_message(io::stdout().lock(), &message);
}

/// Use the portable error kind and native code for OS errors in diagnostic logs.
pub(crate) fn format_io_error(error: &io::Error) -> String {
    match error.raw_os_error() {
        Some(code) => format!("{} (OS error {code})", error.kind()),
        None => error.to_string(),
    }
}

/// Write the same message to both destinations using native line endings.
fn write_message(mut console: impl Write, text: &str) {
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };
    let mut message = String::with_capacity(text.len() + newline.len());
    for line in text.split('\n') {
        message.push_str(line.strip_suffix('\r').unwrap_or(line));
        message.push_str(newline);
    }
    let _ = console.write_all(message.as_bytes());
    if let Some(mut file) = LOG_FILE.get().and_then(|result| result.as_ref().ok()) {
        let _ = file.write_all(message.as_bytes());
    }
}

/// Format a launcher log message using the standard formatting syntax.
macro_rules! log {
    ($($arg:tt)*) => {
        $crate::debug::log_fmt(format_args!($($arg)*))
    };
}

pub(crate) use log;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiline_messages_use_native_line_endings() {
        let mut output = Vec::new();
        write_message(&mut output, "first\r\n\nthird\nfourth\n");
        let expected = if cfg!(windows) {
            "first\r\n\r\nthird\r\nfourth\r\n\r\n"
        } else {
            "first\n\nthird\nfourth\n\n"
        };
        assert_eq!(output, expected.as_bytes());
    }

    /// Readers can see a live log while a competing launcher cannot truncate it.
    #[test]
    fn allows_readers_while_reserving_the_log_for_one_writer() {
        let path = std::env::temp_dir().join(format!("hmcl-boot-log-{}.log", std::process::id()));
        File::create_new(&path).unwrap();
        let mut writer = open_log_file(&path).unwrap();
        writer.write_all(b"current launch").unwrap();
        assert!(open_log_file(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"current launch");
        drop(writer);
        let next_writer = open_log_file(&path).unwrap();
        assert_eq!(next_writer.metadata().unwrap().len(), 0);
        drop(next_writer);
        fs::remove_file(path).unwrap();
    }
}
