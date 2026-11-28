use std::fmt;

use crate::platform::Console;
use crate::time::LocalTime;

pub(crate) fn log_fmt(args: fmt::Arguments<'_>) {
    let Some(console) = Console::current() else {
        return;
    };
    console.write(format_args!(
        "[{}] [HMCLauncher] {args}\r\n",
        LocalTime::now()
    ));
}

macro_rules! log {
    ($($arg:tt)*) => {
        $crate::debug::log_fmt(format_args!($($arg)*))
    };
}

pub(crate) use log;
