use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) use crate::win32::debug::log_fmt;

static VERBOSE_OUTPUT: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_verbose_output(value: bool) {
    VERBOSE_OUTPUT.store(value, Ordering::Relaxed);
}

pub(crate) fn verbose_output() -> bool {
    VERBOSE_OUTPUT.load(Ordering::Relaxed)
}

pub(crate) fn log_verbose_fmt(args: fmt::Arguments<'_>) {
    if verbose_output() {
        log_fmt(args);
    }
}
