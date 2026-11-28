use std::ffi::{OsStr, OsString};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows_sys::Win32::System::Console::GetConsoleCP;
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, NORMAL_PRIORITY_CLASS};

pub(crate) enum Argument<'a> {
    Raw(&'a OsStr),
    File(&'a Path),
}

/// Start a process in the given directory and return without waiting for it.
pub(crate) fn spawn(executable: &Path, arguments: &[Argument<'_>], workdir: &Path) -> bool {
    let mut flags = NORMAL_PRIORITY_CLASS;
    if unsafe { GetConsoleCP() } == 0 {
        flags |= CREATE_NO_WINDOW;
    }
    Command::new(executable)
        .raw_arg(command_arguments(arguments))
        .current_dir(workdir)
        .creation_flags(flags)
        .spawn()
        .is_ok()
}

/// Joins raw option strings and quoted file paths for the Windows command line.
fn command_arguments(arguments: &[Argument<'_>]) -> OsString {
    let mut command = OsString::new();
    for (index, argument) in arguments.iter().enumerate() {
        if index != 0 {
            command.push(" ");
        }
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
        let file = OsString::from_wide(&[0xD800, 0x20, 0x61]);
        for options in ["", r#"-Dkey="two words""#] {
            let arguments = [
                Argument::Raw(OsStr::new(options)),
                Argument::Raw(OsStr::new("-f")),
                Argument::File(Path::new(&file)),
            ];
            let command = command_arguments(&arguments);
            let mut expected = OsString::from(format!("{options} -f \""));
            expected.push(&file);
            expected.push("\"");
            assert_eq!(command, expected);
        }
    }
}
