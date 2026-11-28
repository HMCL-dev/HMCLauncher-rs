use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::platform::Console;
use crate::time::LocalTime;

static VERBOSE_OUTPUT: AtomicBool = AtomicBool::new(false);

pub(crate) fn log_fmt(args: fmt::Arguments<'_>) {
    let Some(console) = Console::current() else {
        return;
    };
    console.write(format_args!(
        "[{}] [HMCLauncher] {args}\r\n",
        LocalTime::now()
    ));
}

pub(crate) fn set_verbose_output(value: bool) {
    VERBOSE_OUTPUT.store(value, Ordering::Relaxed);
}

pub(crate) fn is_verbose() -> bool {
    VERBOSE_OUTPUT.load(Ordering::Relaxed)
}

macro_rules! log {
    ($($arg:tt)*) => {
        $crate::debug::log_fmt(format_args!($($arg)*))
    };
}

macro_rules! verbose {
    ($($arg:tt)*) => {
        if $crate::debug::is_verbose() {
            $crate::debug::log!($($arg)*);
        }
    };
}

pub(crate) use {log, verbose};

#[cfg(test)]
mod tests {
    use super::set_verbose_output;

    #[test]
    fn verbose_skips_arguments_when_disabled() {
        set_verbose_output(false);
        let mut evaluated = false;
        verbose!("{}", {
            evaluated = true;
            evaluated
        });
        assert!(!evaluated);
    }
}
