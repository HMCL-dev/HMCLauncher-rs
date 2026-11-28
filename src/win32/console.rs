use core::fmt::{self, Write};
use core::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE, WriteConsoleW,
};

static CONSOLE_OUTPUT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(ptr::null_mut());

struct ConsoleBuffer(Vec<u16>);

impl Write for ConsoleBuffer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.extend(text.encode_utf16());
        Ok(())
    }
}

pub(crate) struct Console(HANDLE);

impl Console {
    /// Attach to the parent console and start diagnostics on a fresh line.
    /// Returns true if attachment succeeds and a valid output handle is obtained.
    pub(crate) fn attach_parent() -> bool {
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
            return false;
        }
        let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return false;
        }
        CONSOLE_OUTPUT.store(handle, Ordering::Relaxed);
        Self(handle).write(format_args!("\n"));
        true
    }

    pub(crate) fn current() -> Option<Self> {
        let handle = CONSOLE_OUTPUT.load(Ordering::Relaxed);
        (!handle.is_null()).then_some(Self(handle))
    }

    pub(crate) fn write(&self, args: fmt::Arguments<'_>) {
        let mut buffer = ConsoleBuffer(Vec::new());
        if buffer.write_fmt(args).is_err() {
            return;
        }
        let mut written = 0;
        unsafe {
            WriteConsoleW(
                self.0,
                buffer.0.as_ptr(),
                buffer.0.len() as u32,
                &mut written,
                ptr::null(),
            );
        }
    }
}
