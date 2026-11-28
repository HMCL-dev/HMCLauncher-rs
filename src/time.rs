//! Local time of day.

use std::fmt;

/// A time of day with millisecond precision, without a date or time zone.
/// Its display format is `HH:mm:ss.SSS` using a 24-hour clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    hour: u16,
    minute: u16,
    second: u16,
    millisecond: u16,
}

impl LocalTime {
    /// Read the current time of day in the system's local time zone.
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
