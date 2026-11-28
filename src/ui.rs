/// Report a startup error in a dialog or on stderr.
pub(crate) fn show_error(text: &str) {
    cfg_select! {
        windows => {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
            crate::win32::message_box(text, MB_OK | MB_ICONERROR);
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
            let button = crate::win32::message_box(
                messages.download_java_prompt,
                MB_OKCANCEL | MB_ICONWARNING,
            );
            if button == IDOK {
                crate::win32::open_url(url);
            }
        }
        unix => show_error(&format!("{}\n{url}", messages.install_java_manually)),
    }
}
