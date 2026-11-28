use core::ptr;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDOK, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE,
    MessageBoxW, SW_SHOW,
};

use super::wide::wide_null;
use crate::messages;
use crate::platform::Arch;

fn message_box(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let Some(text) = wide_null(text.as_ref()) else {
        return 0;
    };
    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), ptr::null(), style) }
}

pub(crate) fn show_self_path_error() {
    message_box(messages::current().self_path_error, MB_OK | MB_ICONERROR);
}

pub(crate) fn show_invalid_java_home() {
    message_box(messages::current().invalid_java_home, MB_OK | MB_ICONERROR);
}

pub(crate) fn offer_java_download(arch: Arch) {
    let messages = messages::current();
    let text = format!(
        "{}\n{}",
        messages.java_required, messages.download_java_prompt
    );
    if message_box(&text, MB_ICONWARNING | MB_OKCANCEL) == IDOK {
        unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                ptr::null(),
                arch.download_link(),
                ptr::null(),
                ptr::null(),
                SW_SHOW,
            );
        }
    }
}
