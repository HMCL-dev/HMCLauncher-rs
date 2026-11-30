use std::fmt;
use std::io::{self, Write};

use crate::time::LocalTime;

/// Attach to the parent console on Windows when stdout is unavailable.
pub(crate) fn init_stdout() {
    #[cfg(windows)]
    {
        use std::io::IsTerminal;
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
        };
        use windows_sys::Win32::System::Console::{
            ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
        };

        let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        if !handle.is_null()
            && handle != INVALID_HANDLE_VALUE
            && matches!(
                unsafe { GetFileType(handle) },
                FILE_TYPE_CHAR | FILE_TYPE_DISK | FILE_TYPE_PIPE
            )
        {
            return;
        }
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 && io::stdout().is_terminal() {
            let _ = writeln!(io::stdout().lock());
        }
    }
}

/// Write a timestamped launcher message to stdout, ignoring write failures.
pub(crate) fn log_fmt(args: fmt::Arguments<'_>) {
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };
    let _ = write!(
        io::stdout().lock(),
        "[{}] [HMCLauncher] {args}{newline}",
        LocalTime::now()
    );
}

/// Format a launcher log message using the standard formatting syntax.
macro_rules! log {
    ($($arg:tt)*) => {
        $crate::debug::log_fmt(format_args!($($arg)*))
    };
}

pub(crate) use log;
