#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{MESSAGEBOX_RESULT, MESSAGEBOX_STYLE};

/// Report a startup error in a dialog or on stderr.
pub(crate) fn show_error(text: &str) {
    cfg_select! {
        windows => {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
            message_box(text, MB_OK | MB_ICONERROR);
        }
        target_os = "macos" => {
            use std::process::{Command, Stdio};

            let status = Command::new("/usr/bin/osascript")
                .args([
                    "-e", "on run argv",
                    "-e", r#"display alert "HMCL" message (item 1 of argv) as critical"#,
                    "-e", "end run",
                ])
                .arg(text)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if !status.is_ok_and(|status| status.success()) {
                eprintln!("{text}");
            }
        }
        unix => {
            use std::env;
            use std::process::{Command, Stdio};

            let has_display = ["DISPLAY", "WAYLAND_DISPLAY"]
                .iter()
                .any(|name| env::var_os(name).is_some_and(|value| !value.is_empty()));
            if has_display {
                let mut zenity = Command::new("zenity");
                zenity.args(["--title", "HMCL", "--error", "--no-markup", "--text", text]);
                let mut kdialog = Command::new("kdialog");
                kdialog.args(["--title", "HMCL", "--error", text]);

                let kde = env::var("XDG_CURRENT_DESKTOP")
                    .is_ok_and(|desktops| desktops.split(':').any(|d| d.eq_ignore_ascii_case("KDE")));
                let dialogs = if kde { [kdialog, zenity] } else { [zenity, kdialog] };
                // Only try the next tool if the first could not start.
                let status = dialogs.into_iter()
                    .find_map(|mut dialog| dialog.stderr(Stdio::null()).status().ok());
                if status.is_some_and(|status| status.success()) {
                    return;
                }
            }
            eprintln!("{text}");
        }
    }
}

/// Offer the Java download page on Windows or display manual installation instructions.
pub(crate) fn offer_java_download(url: Option<&str>) {
    let messages = crate::messages::current();
    let Some(url) = url else {
        show_error(messages.install_java_manually);
        return;
    };
    cfg_select! {
        windows => {
            use windows_sys::Win32::UI::WindowsAndMessaging::{IDOK, MB_ICONWARNING, MB_OKCANCEL};
            let button = message_box(messages.download_java_prompt, MB_OKCANCEL | MB_ICONWARNING);
            if button == IDOK {
                open_url(url);
            }
        }
        unix => show_error(&format!("{}\n{url}", messages.install_java_manually)),
    }
}

/// Return the selected button, or zero if the dialog could not be shown.
#[cfg(windows)]
fn message_box(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    use std::ptr;
    use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;

    let Some(text) = crate::win32::wide_null(text.as_ref()) else {
        return 0;
    };
    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), ptr::null(), style) }
}

/// Ask the Windows shell to open a URL in its registered handler.
#[cfg(windows)]
fn open_url(url: &str) {
    use std::ptr;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

    let Some(url) = crate::win32::wide_null(url.as_ref()) else {
        return;
    };
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            ptr::null(),
            url.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOW,
        );
    }
}
