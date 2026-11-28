use core::ptr;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDOK, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE,
    MessageBoxW, SW_SHOW,
};

use super::wide::wide_null;
use crate::i18n::{EN, Messages, ZH_CN};
use crate::platform::Arch;

const LANGID_ZH_CN: u16 = 0x0804;

fn messages_for_langid(langid: u16) -> &'static Messages {
    match langid {
        LANGID_ZH_CN => &ZH_CN,
        _ => &EN,
    }
}

fn messages() -> &'static Messages {
    messages_for_langid(unsafe { GetUserDefaultUILanguage() })
}

fn message_box(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let Some(text) = wide_null(text.as_ref()) else {
        return 0;
    };
    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), ptr::null(), style) }
}

pub(crate) fn show_self_path_error() {
    message_box(messages().self_path_error, MB_OK | MB_ICONERROR);
}

pub(crate) fn show_invalid_java_home() {
    message_box(messages().invalid_java_home, MB_OK | MB_ICONERROR);
}

pub(crate) fn offer_java_download(arch: Arch) {
    let messages = messages();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_simplified_chinese_only_for_china() {
        assert_eq!(
            messages_for_langid(0x0804).java_required,
            ZH_CN.java_required
        );
        assert_eq!(messages_for_langid(0x0404).java_required, EN.java_required);
        assert_eq!(messages_for_langid(0x0409).java_required, EN.java_required);
    }
}
