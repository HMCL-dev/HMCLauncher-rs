use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::platform::{Console, local_time};

static VERBOSE_OUTPUT: AtomicBool = AtomicBool::new(false);

/// Start console diagnostics on a fresh line when a parent console is available.
pub(crate) fn attach_console() -> bool {
    let Some(console) = Console::attach_parent() else {
        return false;
    };
    console.write(format_args!("\n"));
    true
}

pub(crate) fn log_fmt(args: fmt::Arguments<'_>) {
    let Some(console) = Console::current() else {
        return;
    };
    let (hour, minute, second, millis) = local_time();
    console.write(format_args!(
        "[{hour:02}:{minute:02}:{second:02}.{millis:03}] [HMCLauncher] {args}\r\n"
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
