use core::mem::{size_of, zeroed};
use core::ptr;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, NORMAL_PRIORITY_CLASS, PROCESS_INFORMATION, STARTUPINFOW,
};

use super::wide::wide_null;

pub(crate) enum Argument<'a> {
    Raw(&'a OsStr),
    File(&'a Path),
}

/// Start a process in the given directory and return without waiting for it.
pub(crate) fn spawn(executable: &Path, arguments: &[Argument<'_>], workdir: &Path) -> bool {
    let Some(mut command) = wide_null(&command_line(executable, arguments)) else {
        return false;
    };
    let Some(workdir) = wide_null(workdir.as_os_str()) else {
        return false;
    };

    let mut startup_info: STARTUPINFOW = unsafe { zeroed() };
    startup_info.cb = size_of::<STARTUPINFOW>() as u32;

    let mut process_info: PROCESS_INFORMATION = unsafe { zeroed() };
    let result = unsafe {
        CreateProcessW(
            ptr::null(),
            command.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            NORMAL_PRIORITY_CLASS,
            ptr::null(),
            workdir.as_ptr(),
            &startup_info,
            &mut process_info,
        )
    };

    if result == 0 {
        return false;
    }

    unsafe {
        CloseHandle(process_info.hProcess);
        CloseHandle(process_info.hThread);
    }
    true
}

fn command_line(executable: &Path, arguments: &[Argument<'_>]) -> OsString {
    let mut command = OsString::new();
    push_file(&mut command, executable);
    for argument in arguments {
        command.push(" ");
        match argument {
            Argument::Raw(text) => command.push(text),
            Argument::File(path) => push_file(&mut command, path),
        }
    }
    command
}

fn push_file(command: &mut OsString, path: &Path) {
    command.push("\"");
    command.push(path);
    command.push("\"");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStringExt;

    #[test]
    fn preserves_raw_options_and_quotes_file_paths() {
        let executable = Path::new(r"C:\Program Files\tool.exe");
        let file = OsString::from_wide(&[0xD800, 0x20, 0x61]);
        for options in ["", r#"-Dkey="two words""#] {
            let arguments = [
                Argument::Raw(OsStr::new(options)),
                Argument::Raw(OsStr::new("-f")),
                Argument::File(Path::new(&file)),
            ];
            let command = command_line(executable, &arguments);
            let mut expected =
                OsString::from(format!("\"C:\\Program Files\\tool.exe\" {options} -f \""));
            expected.push(&file);
            expected.push("\"");
            assert_eq!(command, expected);
        }
    }
}
