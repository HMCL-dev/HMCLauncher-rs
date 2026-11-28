use std::fmt;
use std::io::{self, Write};

use crate::time::LocalTime;

pub(crate) fn log_fmt(args: fmt::Arguments<'_>) {
    let _ = write!(
        io::stdout().lock(),
        "[{}] [HMCLauncher] {args}\r\n",
        LocalTime::now()
    );
}

macro_rules! log {
    ($($arg:tt)*) => {
        $crate::debug::log_fmt(format_args!($($arg)*))
    };
}

pub(crate) use log;
