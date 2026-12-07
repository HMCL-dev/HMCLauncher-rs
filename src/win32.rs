//! Windows command line, string conversion, standard handles, and registry access.
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SAM_FLAGS, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegQueryValueExW,
};

/// Return the raw argument tail so Java can distinguish quoted and unquoted wildcards.
pub(crate) fn raw_command_line_args() -> Option<OsString> {
    use windows_sys::Win32::Globalization::lstrlenW;
    use windows_sys::Win32::System::Environment::GetCommandLineW;

    // SAFETY: GetCommandLineW returns a process-owned, NUL-terminated UTF-16 string.
    let units = unsafe {
        let command_line = GetCommandLineW();
        std::slice::from_raw_parts(command_line, lstrlenW(command_line) as usize)
    };
    command_line_args(units).map(OsString::from_wide)
}

/// Skip argv[0] and its separators using Microsoft's CRT argument parsing rules.
/// Leading spaces or tabs produce an empty argv[0]; no remaining arguments yields None.
/// The returned argument tail retains its original quotes and code units.
/// The input excludes the terminating NUL.
///
/// See <https://learn.microsoft.com/en-us/cpp/c-language/parsing-c-command-line-arguments>.
fn command_line_args(units: &[u16]) -> Option<&[u16]> {
    // In argv[0], quotes toggle quoting even after a backslash.
    let mut quoted = false;
    let end = units.iter().position(|&unit| {
        if unit == u16::from(b'"') {
            quoted = !quoted;
        }
        !quoted && (unit == u16::from(b' ') || unit == u16::from(b'\t'))
    })?;
    let tail = &units[end..];
    let start = tail
        .iter()
        .position(|&unit| unit != u16::from(b' ') && unit != u16::from(b'\t'))?;
    Some(&tail[start..])
}

/// Return whether a standard stream refers to a character device, file, or pipe.
pub(crate) fn has_standard_stream(id: windows_sys::Win32::System::Console::STD_HANDLE) -> bool {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
    };
    use windows_sys::Win32::System::Console::GetStdHandle;

    let handle = unsafe { GetStdHandle(id) };
    !handle.is_null()
        && handle != INVALID_HANDLE_VALUE
        && matches!(
            unsafe { GetFileType(handle) },
            FILE_TYPE_CHAR | FILE_TYPE_DISK | FILE_TYPE_PIPE
        )
}

/// Preserve Windows code units and append a terminator, rejecting embedded NULs.
pub(crate) fn wide_null(value: &OsStr) -> Option<Vec<u16>> {
    let mut units: Vec<u16> = value.encode_wide().collect();
    if units.contains(&0) {
        return None;
    }
    units.push(0);
    Some(units)
}

/// Prefer an ordinary DOS or UNC path for Java's argv[0] when it names the same executable.
pub(crate) fn java_launch_path(executable: &Path) -> PathBuf {
    use std::path::{Component, Prefix};

    let path = short_java_path(executable).unwrap_or_else(|| executable.to_owned());
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return path;
    };
    let mut wide: Vec<_> = path.as_os_str().encode_wide().collect();
    let plain = match prefix.kind() {
        Prefix::VerbatimDisk(_) => &wide[4..],
        Prefix::VerbatimUNC(server, _) if server != "." && server != "?" => {
            // Replace the C in UNC\ with a backslash to retain the UNC root.
            wide[6] = u16::from(b'\\');
            &wide[6..]
        }
        _ => return path,
    };
    // Command may reintroduce a verbatim prefix at 248 UTF-16 units including NUL.
    if plain.len() + 1 >= 248 {
        return path;
    }
    let plain = OsString::from_wide(plain);
    if std::path::absolute(&plain).is_ok_and(|full| full.as_os_str() == plain) {
        PathBuf::from(plain)
    } else {
        path
    }
}

/// Shorten long Java executable paths so the JVM can locate libraries below its install directory.
fn short_java_path(executable: &Path) -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::MAX_PATH;
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

    // Leave room for JVM library names, which can be longer than bin\java.exe.
    const THRESHOLD: usize = MAX_PATH as usize - 32;
    let path = executable.as_os_str();
    if path.len() < THRESHOLD {
        return None;
    }
    let path = wide_null(path)?;
    let mut short = [0; MAX_PATH as usize];
    let len = unsafe { GetShortPathNameW(path.as_ptr(), short.as_mut_ptr(), short.len() as u32) }
        as usize;
    (len > 0 && len < short.len() && len < path.len() - 1)
        .then(|| PathBuf::from(OsString::from_wide(&short[..len])))
}

/// An owned registry key that closes on drop.
struct Key(
    /// A handle obtained from a successful registry key open.
    HKEY,
);

impl Drop for Key {
    /// Release the owned registry handle.
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    /// Open a NUL-terminated subkey name in the requested registry view.
    fn open(parent: HKEY, name: &[u16], view: REG_SAM_FLAGS) -> Option<Self> {
        let mut key = ptr::null_mut();
        let status = unsafe { RegOpenKeyExW(parent, name.as_ptr(), 0, KEY_READ | view, &mut key) };
        (status == ERROR_SUCCESS).then(|| Self(key))
    }
}

/// Visit nonempty registry strings, expanding environment variables in `REG_EXPAND_SZ` values.
pub(crate) fn visit_subkey_strings(
    path: &str,
    value_name: &str,
    view: REG_SAM_FLAGS,
    mut visit: impl FnMut(OsString),
) {
    let Some(path) = wide_null(OsStr::new(path)) else {
        return;
    };
    let Some(value_name) = wide_null(OsStr::new(value_name)) else {
        return;
    };

    let Some(key) = Key::open(HKEY_LOCAL_MACHINE, &path, view) else {
        return;
    };

    const MAX_KEY_LENGTH: usize = 256;
    let mut subkey_name = [0u16; MAX_KEY_LENGTH];
    let mut value = vec![0u16; 260];

    for index in 0.. {
        let mut name_len = subkey_name.len() as u32;
        let enum_result = unsafe {
            RegEnumKeyExW(
                key.0,
                index,
                subkey_name.as_mut_ptr(),
                &mut name_len,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if enum_result != ERROR_SUCCESS {
            break;
        }
        let Some(child) = Key::open(key.0, &subkey_name, view) else {
            continue;
        };
        let mut expand = false;
        loop {
            let mut bytes = size_of_val(value.as_slice()) as u32;
            let mut kind = REG_SZ;
            let status = unsafe {
                if expand {
                    RegGetValueW(
                        child.0,
                        ptr::null(),
                        value_name.as_ptr(),
                        RRF_RT_REG_SZ,
                        &mut kind,
                        value.as_mut_ptr().cast(),
                        &mut bytes,
                    )
                } else {
                    // RegGetValueW can repair a malformed size before returning it.
                    RegQueryValueExW(
                        child.0,
                        value_name.as_ptr(),
                        ptr::null(),
                        &mut kind,
                        value.as_mut_ptr().cast(),
                        &mut bytes,
                    )
                }
            };
            if !matches!(status, ERROR_SUCCESS | ERROR_MORE_DATA)
                || !bytes.is_multiple_of(size_of::<u16>() as u32)
            {
                break;
            }
            if !expand && kind == REG_EXPAND_SZ {
                expand = true;
                continue;
            }
            if kind != REG_SZ {
                break;
            }
            let units = bytes as usize / size_of::<u16>();
            if status == ERROR_MORE_DATA && units > value.len() {
                value.resize(units, 0);
                continue;
            }
            if status == ERROR_SUCCESS {
                let text = &value[..units];
                let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
                if end != 0 && text[end..].iter().all(|&c| c == 0) {
                    visit(OsString::from_wide(&text[..end]));
                }
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ordinary drive and share paths lose the prefix; verbatim-only names keep their meaning.
    #[test]
    fn prepares_java_program_names() {
        for (input, expected) in [
            (
                r"\\?\C:\Program Files\JDK\bin\java.exe",
                r"C:\Program Files\JDK\bin\java.exe",
            ),
            (
                r"\\?\UNC\server\share\bin\java.exe",
                r"\\server\share\bin\java.exe",
            ),
            (
                r"\\?\Volume{guid}\bin\java.exe",
                r"\\?\Volume{guid}\bin\java.exe",
            ),
            (r"\\?\C:\jdk\bin\java.exe.", r"\\?\C:\jdk\bin\java.exe."),
        ] {
            assert_eq!(java_launch_path(Path::new(input)).as_os_str(), expected);
        }
    }

    /// Separators alone add no argument, while an explicitly quoted empty argument survives.
    #[test]
    fn extracts_raw_argument_tail() {
        for (command, expected) in [
            ("", None),
            ("HMCL.exe", None),
            ("HMCL.exe \t ", None),
            (" \t ", None),
            ("HMCL.exe \t --foo", Some("--foo")),
            ("HMCL.exe \"\"", Some("\"\"")),
            (" \t\"HMCL.exe\" --foo", Some("\"HMCL.exe\" --foo")),
            (
                r#""C:\Program Files\HMCL.exe" *.txt "*.txt" "a b"  "#,
                Some(r#"*.txt "*.txt" "a b"  "#),
            ),
        ] {
            let units: Vec<_> = command.encode_utf16().collect();
            let expected = expected.map(|tail| tail.encode_utf16().collect::<Vec<_>>());
            assert_eq!(
                command_line_args(&units),
                expected.as_deref(),
                "{command:?}"
            );
        }
    }

    /// Only unquoted spaces and tabs end argv[0]; backslashes do not escape its quotes.
    #[test]
    fn follows_crt_program_name_boundaries() {
        for (command, expected) in [
            (r#"C:\Program" Files"\HMCL.exe --foo"#, Some("--foo")),
            (r#""C:\odd\" --foo"#, Some("--foo")),
            (r#"""HMCL.exe"" --foo"#, Some("--foo")),
            (r#""HMCL.exe --foo"#, None),
            (r#""" --foo"#, Some("--foo")),
            ("HMCL\n.exe --foo", Some("--foo")),
            ("HMCL.exe \n--foo", Some("\n--foo")),
            ("HMCL.exe \r--foo", Some("\r--foo")),
        ] {
            let units: Vec<_> = command.encode_utf16().collect();
            let expected = expected.map(|tail| tail.encode_utf16().collect::<Vec<_>>());
            assert_eq!(
                command_line_args(&units),
                expected.as_deref(),
                "{command:?}"
            );
        }
    }

    /// Forward raw argument code units, including unpaired UTF-16 surrogates.
    #[test]
    fn preserves_raw_argument_code_units() {
        let units = [b'x' as u16, b' ' as u16, 0xD800, b' ' as u16];
        assert_eq!(command_line_args(&units), Some(&units[2..]));
    }

    /// Win32 arguments retain unpaired surrogates and end in NUL.
    #[test]
    fn preserves_unpaired_surrogates_and_appends_terminator() {
        let value = OsString::from_wide(&[0xD800]);
        assert_eq!(wide_null(&value).unwrap(), [0xD800, 0]);
    }

    /// An embedded NUL would truncate the argument passed to Windows.
    #[test]
    fn rejects_embedded_nul() {
        assert!(wide_null(OsStr::new("a\0b")).is_none());
    }
}
