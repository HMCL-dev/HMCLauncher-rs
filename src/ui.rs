/// Report a startup error in a dialog or on stderr.
pub(crate) fn show_error(text: &str) {
    cfg_select! {
        windows => {
            task_dialog(text, None);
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
pub(crate) fn offer_java_download(url: Option<&str>, minimum_java_version: u16) {
    let messages = crate::messages::current();
    let Some(url) = url else {
        show_error(&(messages.install_java_manually)(minimum_java_version));
        return;
    };
    cfg_select! {
        windows => {
            let prompt = (messages.download_java_prompt)(minimum_java_version);
            if task_dialog(&prompt, Some(messages.open_java_download_page)) {
                open_url(url);
            }
        }
        unix => show_error(&format!(
            "{}\n{url}",
            (messages.install_java_manually)(minimum_java_version)
        )),
    }
}

/// Show the first line as the main instruction and the remaining text as the body.
/// Return true only if the user selects the optional action.
#[cfg(windows)]
fn task_dialog(text: &str, action: Option<&str>) -> bool {
    use std::ptr;
    use windows_sys::Win32::Foundation::S_OK;
    use windows_sys::Win32::UI::Controls::{
        TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_ERROR_ICON, TD_WARNING_ICON,
        TDCBF_CANCEL_BUTTON, TDCBF_CLOSE_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION, TaskDialogIndirect,
    };
    use windows_sys::core::w;

    const ACTION_ID: i32 = 100;

    let to_wide = |s: &str| crate::win32::wide_null(s.as_ref());
    let mut lines = text.splitn(2, '\n');
    let Some(heading) = lines.next().and_then(to_wide) else {
        return false;
    };
    let body = lines.next().and_then(to_wide);
    let label = action.and_then(to_wide);
    let mut config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION,
        dwCommonButtons: TDCBF_CLOSE_BUTTON,
        pszWindowTitle: w!("HMCL"),
        pszMainInstruction: heading.as_ptr(),
        pszContent: body.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
        Anonymous1: TASKDIALOGCONFIG_0 {
            pszMainIcon: TD_ERROR_ICON,
        },
        ..Default::default()
    };
    let button;
    if let Some(label) = &label {
        button = TASKDIALOG_BUTTON {
            nButtonID: ACTION_ID,
            pszButtonText: label.as_ptr(),
        };
        config.pButtons = &button;
        config.cButtons = 1;
        config.nDefaultButton = ACTION_ID;
        config.dwCommonButtons = TDCBF_CANCEL_BUTTON;
        config.Anonymous1.pszMainIcon = TD_WARNING_ICON;
    }

    let mut selected = 0;
    // The strings and custom button remain valid until the modal call returns.
    let result =
        unsafe { TaskDialogIndirect(&config, &mut selected, ptr::null_mut(), ptr::null_mut()) };
    if result != S_OK {
        eprintln!("{text}");
        return false;
    }
    selected == ACTION_ID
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
