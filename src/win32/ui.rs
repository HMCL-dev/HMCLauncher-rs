use core::ptr;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDOK, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MessageBoxW, SW_SHOW,
};
use windows_sys::core::{PCWSTR, w};

use crate::platform::Arch;

struct I18n {
    error_self_path: PCWSTR,
    error_invalid_hmcl_java_home: PCWSTR,
    error_java_not_found: PCWSTR,
}

fn current() -> I18n {
    if unsafe { GetUserDefaultUILanguage() } == 2052 {
        I18n {
            error_self_path: w!("获取程序路径失败。"),
            error_invalid_hmcl_java_home: w!(
                "HMCL_JAVA_HOME 所指向的 Java 路径无效，请更新或删除该变量。\n"
            ),
            error_java_not_found: w!(
                "HMCL 需要 Java 17 或更高版本才能运行，点击“确定”开始下载 Java。\n请在安装 Java 完成后重新启动 HMCL。"
            ),
        }
    } else {
        I18n {
            error_self_path: w!("Failed to get the exe path."),
            error_invalid_hmcl_java_home: w!(
                "The Java path specified by HMCL_JAVA_HOME is invalid. Please update it to a valid Java installation path or remove this environment variable."
            ),
            error_java_not_found: w!(
                "HMCL requires Java 17 or later to run,\nClick 'OK' to start downloading java.\nPlease restart HMCL after installing Java."
            ),
        }
    }
}

pub(crate) fn show_self_path_error() {
    show_error(current().error_self_path);
}

pub(crate) fn show_invalid_java_home() {
    show_error(current().error_invalid_hmcl_java_home);
}

fn show_error(message: PCWSTR) {
    unsafe {
        MessageBoxW(ptr::null_mut(), message, ptr::null(), MB_OK | MB_ICONERROR);
    }
}

pub(crate) fn offer_java_download(arch: Arch) {
    unsafe {
        if MessageBoxW(
            ptr::null_mut(),
            current().error_java_not_found,
            ptr::null(),
            MB_ICONWARNING | MB_OKCANCEL,
        ) == IDOK
        {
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
