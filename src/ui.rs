use std::path::{Path, PathBuf};

use crate::java::{JavaSelectionError, LaunchError};

/// The launcher icon resource in resources/HMCL.rc.
#[cfg(windows)]
const IDI_HMCL: u16 = 107;

/// Format the launch failure with the executable path.
pub(crate) fn launch_error_message(executable: &Path, error: LaunchError) -> String {
    let messages = crate::messages::current();
    let reason = match error {
        LaunchError::Start(error) => format!("{}\n{error}", messages.java_start_error),
        LaunchError::EarlyExit(code) => {
            let code = if code >= 0x8000_0000 {
                format!("{code} (0x{code:08X})")
            } else {
                code.to_string()
            };
            (messages.java_early_exit)(&code)
        }
    };
    format!("{reason}\n{}", executable.display())
}

/// Report a startup error in a dialog or on stderr.
pub(crate) fn show_error(text: &str) {
    cfg_select! {
        windows => {
            task_dialog(text, &[]);
        }
        target_os = "macos" => {
            use std::process::{Command, Stdio};

            let status = Command::new("/usr/bin/osascript")
                .args([
                    "-e",
                    "on run argv",
                    "-e",
                    r#"display alert "HMCL" message (item 1 of argv) as critical"#,
                    "-e",
                    "end run",
                    "--",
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
            let output = desktop_dialog(
                "HMCL",
                &["--error", "--no-markup", &format!("--text={text}")],
                &[&format!("--error={}", kdialog_text(text))],
            );
            if output.is_none() {
                eprintln!("{text}");
            }
        }
    }
}

/// Reason for offering the Java file picker.
pub(crate) enum JavaPrompt {
    Missing,
    Invalid(JavaSelectionError),
    LaunchFailed(String),
}

/// Offer another Java after a launch failure, or installation guidance when Java is missing.
pub(crate) fn select_java(
    url: Option<&str>,
    minimum_java_version: u16,
    reason: JavaPrompt,
) -> Option<PathBuf> {
    let messages = crate::messages::current();
    #[cfg(unix)]
    let show_install_hint = !matches!(reason, JavaPrompt::LaunchFailed(_));
    let prompt = match reason {
        JavaPrompt::Missing => (messages.select_java_prompt)(minimum_java_version),
        JavaPrompt::Invalid(error) => (messages.invalid_selected_java)(error, minimum_java_version),
        JavaPrompt::LaunchFailed(message) => message,
    };
    cfg_select! {
        windows => {
            let actions = [messages.select_java, messages.open_java_download_page];
            match task_dialog(
                &prompt,
                if url.is_some() {
                    &actions
                } else {
                    &actions[..1]
                },
            ) {
                Some(0) => choose_java_exe(messages.select_java_executable),
                Some(1) => {
                    open_url(url?);
                    None
                }
                _ => None,
            }
        }
        unix => {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;

            let mut prompt = prompt;
            if show_install_hint {
                prompt.push('\n');
                prompt.push_str(messages.java_install_hint);
            }
            if let Some(url) = url {
                prompt.push('\n');
                prompt.push_str(url);
            }
            let title = messages.select_java_executable;
            cfg_select! {
                target_os = "macos" => {
                    let output = std::process::Command::new("/usr/bin/osascript")
                        .args([
                            "-e", "on run argv",
                            "-e", r#"display dialog (item 1 of argv) with title "HMCL""#,
                            "-e", "return POSIX path of (choose file with prompt (item 2 of argv) with showing package contents)",
                            "-e", "end run",
                            "--", &prompt, title,
                        ])
                        .output()
                        .ok();
                }
                _ => {
                    let answer = desktop_dialog(
                        "HMCL",
                        &[
                            "--question",
                            "--no-markup",
                            &format!("--text={prompt}"),
                            &format!("--ok-label={title}"),
                        ],
                        &[
                            &format!("--yesno={}", kdialog_text(&prompt)),
                            &format!("--yes-label={title}"),
                        ],
                    );
                    let output = match answer {
                        Some(answer) if answer.status.success() => desktop_dialog(
                            title,
                            &["--file-selection", "--file-filter=Java | java"],
                            &["--getopenfilename", ".", "Java (java)"],
                        ),
                        answer => answer,
                    };
                }
            }
            let Some(output) = output else {
                eprintln!("{prompt}");
                return None;
            };
            if !output.status.success() {
                #[cfg(target_os = "macos")]
                if !output.stderr.is_empty() {
                    eprintln!("{prompt}");
                }
                return None;
            }
            let path = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
            (!path.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(path)))
        }
    }
}


/// Encode literal message text for KDialog's escape processing and Qt rich text.
#[cfg(all(unix, not(target_os = "macos")))]
fn kdialog_text(text: &str) -> String {
    let mut html = String::from("<span style=\"white-space: pre-wrap\">");
    for ch in text.chars() {
        match ch {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '\\' => html.push_str("&#92;"),
            '\n' => html.push_str("<br/>"),
            _ => html.push(ch),
        }
    }
    html.push_str("</span>");
    html
}

/// Return the tool's answer, including cancellation, or None if the dialog failed.
#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_dialog(title: &str, zenity: &[&str], kdialog: &[&str]) -> Option<std::process::Output> {
    use std::env;
    use std::process::Command;

    if !["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| env::var_os(name).is_some_and(|value| !value.is_empty()))
    {
        return None;
    }
    let kde = env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktops| {
        desktops
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("KDE"))
    });
    let mut dialogs = [("zenity", zenity), ("kdialog", kdialog)];
    if kde {
        dialogs.reverse();
    }
    let (tool, output) = dialogs.into_iter().find_map(|(tool, args)| {
        let output = Command::new(tool)
            .arg(format!("--title={title}"))
            .args(args)
            .output()
            .ok()?;
        Some((tool, output))
    })?;
    match output.status.code() {
        // No and Cancel return 1. KDialog can also return 2 when the window is closed.
        Some(0 | 1) => Some(output),
        Some(2) if tool == "kdialog" => Some(output),
        _ => None,
    }
}

/// Select an existing java.exe using the Windows common file dialog.
#[cfg(windows)]
fn choose_java_exe(title: &str) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
        OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::core::w;

    let title = crate::win32::wide_null(title.as_ref())?;
    let mut path = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: w!("Java (java.exe)\0java.exe\0"),
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let end = path.iter().position(|unit| *unit == 0)?;
    Some(OsString::from_wide(&path[..end]).into())
}

/// Return the selected action index, or None if the dialog closes.
#[cfg(windows)]
fn task_dialog(text: &str, actions: &[&str]) -> Option<usize> {
    #[cfg(hmcl_winxp)]
    if !has_modern_task_dialog() {
        return classic_dialog(text, actions);
    }

    modern_task_dialog(text, actions).unwrap_or_else(|()| classic_dialog(text, actions))
}

/// Check the delay-loaded Common Controls exports before entering the modern dialog path.
#[cfg(hmcl_winxp)]
fn has_modern_task_dialog() -> bool {
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::core::w;

    // Use the same DLL name and manifest activation context as the delay-load helper.
    let module = unsafe { LoadLibraryW(w!("comctl32.dll")) };
    if module.is_null() {
        return false;
    }
    unsafe {
        let available = GetProcAddress(module, c"TaskDialogIndirect".as_ptr().cast()).is_some()
            && GetProcAddress(module, c"LoadIconMetric".as_ptr().cast()).is_some();
        FreeLibrary(module);
        available
    }
}

/// Show the first line as the main instruction and the rest as the body.
/// A dismissed dialog returns Ok(None); Err indicates the dialog could not be displayed.
#[cfg(windows)]
fn modern_task_dialog(text: &str, actions: &[&str]) -> Result<Option<usize>, ()> {
    use std::ptr;
    use windows_sys::Win32::Foundation::{HWND, S_OK};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::{
        LIM_LARGE, LIM_SMALL, LoadIconMetric, TASKDIALOG_BUTTON, TASKDIALOGCONFIG,
        TASKDIALOGCONFIG_0, TD_ERROR_ICON, TD_WARNING_ICON, TDCBF_CANCEL_BUTTON,
        TDCBF_CLOSE_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION, TDF_USE_COMMAND_LINKS, TDN_CREATED,
        TaskDialogIndirect,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, HICON, ICON_BIG, ICON_SMALL, SendMessageW, WM_SETICON,
    };
    use windows_sys::core::w;

    const ACTION_ID: i32 = 100;

    /// Set the caption and taskbar icons when the dialog window is created.
    unsafe extern "system" fn set_window_icons(
        hwnd: HWND,
        message: u32,
        _: usize,
        _: isize,
        data: isize,
    ) -> i32 {
        if message == TDN_CREATED as u32 {
            // The caller keeps both handles and the array alive throughout TaskDialogIndirect.
            let icons = unsafe { &*(data as *const [HICON; 2]) };
            for (kind, &icon) in [ICON_SMALL, ICON_BIG].into_iter().zip(icons) {
                if !icon.is_null() {
                    unsafe { SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize) };
                }
            }
        }
        S_OK
    }

    let to_wide = |s: &str| crate::win32::wide_null(s.as_ref());
    let mut lines = text.splitn(2, '\n');
    let heading = lines.next().and_then(to_wide).ok_or(())?;
    let body = lines
        .next()
        .map(|line| to_wide(line).ok_or(()))
        .transpose()?;
    let labels = actions
        .iter()
        .map(|s| to_wide(s))
        .collect::<Option<Vec<_>>>()
        .ok_or(())?;
    let buttons: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| TASKDIALOG_BUTTON {
            nButtonID: ACTION_ID + index as i32,
            pszButtonText: label.as_ptr(),
        })
        .collect();
    let mut config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION,
        dwCommonButtons: TDCBF_CLOSE_BUTTON,
        pszWindowTitle: w!("Hello Minecraft! Launcher"),
        pszMainInstruction: heading.as_ptr(),
        pszContent: body.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
        Anonymous1: TASKDIALOGCONFIG_0 {
            pszMainIcon: TD_ERROR_ICON,
        },
        ..Default::default()
    };
    if !buttons.is_empty() {
        config.dwFlags |= TDF_USE_COMMAND_LINKS;
        config.pButtons = buttons.as_ptr();
        config.cButtons = buttons.len() as u32;
        config.nDefaultButton = ACTION_ID;
        config.dwCommonButtons = TDCBF_CANCEL_BUTTON;
        config.Anonymous1.pszMainIcon = TD_WARNING_ICON;
    }

    let mut icons = [ptr::null_mut(); 2];
    let module = unsafe { GetModuleHandleW(ptr::null()) };
    if !module.is_null() {
        for (metric, slot) in [LIM_SMALL, LIM_LARGE].into_iter().zip(&mut icons) {
            let mut icon = ptr::null_mut();
            if unsafe { LoadIconMetric(module, IDI_HMCL as _, metric, &mut icon) } == S_OK {
                *slot = icon;
            }
        }
        config.pfCallback = Some(set_window_icons);
        config.lpCallbackData = (&raw const icons) as isize;
    }
    let mut selected = 0;
    // The strings and buttons remain valid until the modal call returns.
    let result =
        unsafe { TaskDialogIndirect(&config, &mut selected, ptr::null_mut(), ptr::null_mut()) };
    for icon in icons {
        if !icon.is_null() {
            unsafe { DestroyIcon(icon) };
        }
    }
    if result != S_OK {
        return Err(());
    }
    Ok(buttons
        .iter()
        .position(|button| button.nButtonID == selected))
}

/// Show an error or a Java selection prompt using classic Windows dialogs.
#[cfg(windows)]
fn classic_dialog(text: &str, actions: &[&str]) -> Option<usize> {
    use std::ptr;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BN_CLICKED, DialogBoxParamW, EndDialog, GetDlgItem, ICON_BIG, ICON_SMALL, IDCANCEL, IDOK,
        LoadIconW, MB_ICONERROR, MessageBoxW, SW_HIDE, SendMessageW, SetDlgItemTextW, ShowWindow,
        WM_CLOSE, WM_COMMAND, WM_INITDIALOG, WM_SETICON,
    };
    use windows_sys::core::w;

    // Dialog and control IDs in resources/HMCL.rc.
    const IDD_JAVA: usize = 110;
    const IDC_PROMPT: i32 = 111;
    const IDC_DOWNLOAD: i32 = 112;

    struct Labels {
        prompt: Vec<u16>,
        select: Vec<u16>,
        download: Option<Vec<u16>>,
    }

    unsafe extern "system" fn dialog_proc(
        hwnd: HWND,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match message {
            WM_INITDIALOG => {
                // DialogBoxParamW keeps the caller's labels alive throughout this modal call.
                let labels = unsafe { &*(lparam as *const Labels) };
                unsafe {
                    // LoadIconW returns a shared icon that does not need to be destroyed.
                    let icon = LoadIconW(GetModuleHandleW(ptr::null()), IDI_HMCL as _);
                    if !icon.is_null() {
                        for kind in [ICON_SMALL, ICON_BIG] {
                            SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
                        }
                    }
                    SetDlgItemTextW(hwnd, IDC_PROMPT, labels.prompt.as_ptr());
                    SetDlgItemTextW(hwnd, IDOK, labels.select.as_ptr());
                    if let Some(download) = &labels.download {
                        SetDlgItemTextW(hwnd, IDC_DOWNLOAD, download.as_ptr());
                    } else {
                        ShowWindow(GetDlgItem(hwnd, IDC_DOWNLOAD), SW_HIDE);
                    }
                }
            }
            WM_COMMAND => {
                let id = (wparam as u16) as i32;
                let notification = ((wparam >> 16) as u16) as u32;
                if notification != BN_CLICKED || !matches!(id, IDOK | IDC_DOWNLOAD | IDCANCEL) {
                    return 0;
                }
                unsafe { EndDialog(hwnd, id as isize) };
            }
            WM_CLOSE => {
                unsafe { EndDialog(hwnd, IDCANCEL as isize) };
            }
            _ => return 0,
        }
        1
    }

    let wide = |s: &str| -> Vec<u16> {
        s.replace('\0', "\u{fffd}")
            .replace("\r\n", "\n")
            .replace('\n', "\r\n")
            .encode_utf16()
            .chain([0])
            .collect()
    };
    if let Some(select) = actions.first() {
        let labels = Labels {
            prompt: wide(text),
            select: wide(select),
            download: actions.get(1).map(|s| wide(s)),
        };
        let result = unsafe {
            DialogBoxParamW(
                GetModuleHandleW(ptr::null()),
                IDD_JAVA as _,
                ptr::null_mut(),
                Some(dialog_proc),
                (&raw const labels) as isize,
            )
        };
        match result as i32 {
            IDOK => return Some(0),
            IDC_DOWNLOAD => return Some(1),
            -1 => {}
            _ => return None,
        }
    }
    if unsafe {
        MessageBoxW(
            ptr::null_mut(),
            wide(text).as_ptr(),
            w!("Hello Minecraft! Launcher"),
            MB_ICONERROR,
        )
    } == 0
    {
        eprintln!("{text}");
    }
    None
}

/// Ask the Windows shell to open a URL in its registered handler.
#[cfg(windows)]
fn open_url(url: &str) {
    use crate::debug::log;
    use std::ptr;
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

    let Some(wide_url) = crate::win32::wide_null(url.as_ref()) else {
        log!("Cannot open URL containing a NUL character: {url:?}");
        return;
    };
    let flags = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
    let hr = unsafe { CoInitializeEx(ptr::null(), flags) };
    if hr < 0 {
        log!("Could not initialize STA COM for {url}: HRESULT {hr:#010X}");
    }
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            ptr::null(),
            wide_url.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOW,
        ) as isize
    };
    if hr >= 0 {
        unsafe { CoUninitialize() };
    }
    if result <= 32 {
        log!("Could not open {url}: ShellExecuteW returned {result}");
    }
}
