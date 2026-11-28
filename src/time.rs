//! Local time of day.

use std::fmt;

/// A time of day with millisecond precision, without a date or time zone.
/// Its display format is `HH:mm:ss.SSS` using a 24-hour clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalTime {
    /// Hour on a 24-hour clock.
    hour: u16,
    /// Whole minutes within the hour.
    minute: u16,
    /// Whole seconds within the minute.
    second: u16,
    /// Milliseconds within the second.
    millisecond: u16,
}

impl LocalTime {
    /// Read the current local time of day, or midnight if the clock is unavailable.
    pub fn now() -> Self {
        cfg_select! {
            windows => {
                use windows_sys::Win32::System::SystemInformation::GetLocalTime;

                // GetLocalTime always initializes the output SYSTEMTIME.
                let time = unsafe {
                    let mut time = std::mem::MaybeUninit::uninit();
                    GetLocalTime(time.as_mut_ptr());
                    time.assume_init()
                };
                Self {
                    hour: time.wHour,
                    minute: time.wMinute,
                    second: time.wSecond,
                    millisecond: time.wMilliseconds,
                }
            }
            unix => {
                use std::mem::MaybeUninit;

                let mut now = MaybeUninit::uninit();
                if unsafe { libc::gettimeofday(now.as_mut_ptr(), std::ptr::null_mut()) } != 0 {
                    return Self::default();
                }
                // gettimeofday filled the timeval on success.
                let now = unsafe { now.assume_init() };
                let mut local = MaybeUninit::uninit();
                if unsafe { libc::localtime_r(&now.tv_sec, local.as_mut_ptr()) }.is_null() {
                    return Self::default();
                }
                // localtime_r returned the initialized caller-owned buffer.
                let local = unsafe { local.assume_init() };
                Self {
                    hour: local.tm_hour as u16,
                    minute: local.tm_min as u16,
                    second: local.tm_sec as u16,
                    millisecond: (now.tv_usec / 1000) as u16,
                }
            }
        }
    }
}

impl fmt::Display for LocalTime {
    /// Format each component with leading zeroes for the launcher's log timestamp.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:02}:{:02}:{:02}.{:03}",
            self.hour, self.minute, self.second, self.millisecond
        )
    }
}
