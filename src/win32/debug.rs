use core::fmt::{self, Write};
use core::mem::zeroed;
use core::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE, WriteConsoleW,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

static CONSOLE_OUTPUT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(ptr::null_mut());

struct ConsoleLine(Vec<u16>);

impl Write for ConsoleLine {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.extend(text.encode_utf16());
        Ok(())
    }
}

/// Attach to the parent console and enable launcher diagnostics.
pub(crate) fn attach_console() -> bool {
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
        return false;
    }
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return false;
    }
    CONSOLE_OUTPUT.store(handle, Ordering::Relaxed);
    write_console(handle, &[b'\n' as u16]);
    true
}

pub(crate) fn log_fmt(args: fmt::Arguments<'_>) {
    let handle = CONSOLE_OUTPUT.load(Ordering::Relaxed);
    if handle.is_null() {
        return;
    }

    let mut time: SYSTEMTIME = unsafe { zeroed() };
    unsafe { GetLocalTime(&mut time) };

    let mut line = ConsoleLine(Vec::new());
    if write!(
        &mut line,
        "[{:02}:{:02}:{:02}.{:03}] [HMCLauncher] {args}\r\n",
        time.wHour, time.wMinute, time.wSecond, time.wMilliseconds
    )
    .is_ok()
    {
        write_console(handle, &line.0);
    }
}

fn write_console(handle: HANDLE, message: &[u16]) {
    let mut written = 0;
    unsafe {
        WriteConsoleW(
            handle,
            message.as_ptr(),
            message.len() as u32,
            &mut written,
            ptr::null(),
        );
    }
}
