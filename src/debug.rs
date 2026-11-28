use std::fmt;
use std::io::{self, Write};

use crate::time::LocalTime;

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
