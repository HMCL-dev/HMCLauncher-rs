//! Local time of day.

use std::fmt;

/// A time of day with millisecond precision, without a date or time zone.
/// Its display format is `HH:mm:ss.SSS` using a 24-hour clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub(crate) hour: u16,
    pub(crate) minute: u16,
    pub(crate) second: u16,
    pub(crate) millisecond: u16,
}

impl LocalTime {
    /// Read the current time of day in the system's local time zone.
    pub fn now() -> Self {
        cfg_select! {
            windows => crate::win32::platform::local_time(),
            _ => compile_error!("Unsupported platform for LocalTime::now()"),
        }
    }
}

impl fmt::Display for LocalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:02}:{:02}:{:02}.{:03}",
            self.hour, self.minute, self.second, self.millisecond
        )
    }
}
