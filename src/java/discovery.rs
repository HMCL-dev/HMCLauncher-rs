use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{env, fs};

use super::{JavaRuntime, JavaSelectionError, JavaSource};
use crate::platform::{Arch, JAVA_EXECUTABLE_NAME, canonicalize, env_path, is_executable_file};

/// Collect saved Java candidates in configuration order, then merge installed runtimes.
/// Include older runtimes and executables with unknown versions.
pub(crate) fn find_java_runtimes(
    workdir: &Path,
    local_home: &Path,
    arch: Arch,
    user_java: &[PathBuf],
) -> Vec<JavaRuntime> {
    let mut java_runtimes = Vec::new();
    for path in user_java {
        if let Some(executable) = resolve_user_java(path) {
            add_java(&mut java_runtimes, executable, JavaSource::User);
        }
    }

    let user_home = env_path("HMCL_USER_HOME")
        .filter(|path| !path.to_str().is_some_and(crate::is_java_blank))
        .map(|home| workdir.join(home))
        .or_else(|| cfg_select! {
            windows => env_path("APPDATA").map(|path| path.join(".hmcl")),
            target_os = "macos" => env::home_dir().map(|home| home.join("Library/Application Support/hmcl")),
            unix => env_path("XDG_DATA_HOME")
                .filter(|path| path.is_absolute())
                .map(|path| path.join("hmcl"))
                .or_else(|| env::home_dir().map(|home| home.join(".local/share/hmcl"))),
        });
    let guest_arches: &[Arch] = cfg_select! {
        windows => &[Arch::X86_64, Arch::X86, Arch::ARM32, Arch::ARM64],
        target_os = "macos" => &[Arch::X86_64],
        _ => &[],
    };
    let guests = guest_arches
        .iter()
        .copied()
        .filter(|&guest| guest != arch && guest.is_supported());
    for candidate_arch in std::iter::once(arch).chain(guests) {
        try_add_java_home(
            &mut java_runtimes,
            &workdir.join(candidate_arch.bundled_jre_dir()),
            JavaSource::Bundled,
        );
        if let Some(name) = candidate_arch.hmcl_java_dir() {
            for home in std::iter::once(local_home).chain(user_home.as_deref()) {
                search_java_in_dir(
                    &mut java_runtimes,
                    &home.join("java").join(name),
                    JavaSource::Managed,
                );
            }
        }
    }

    if let Some(java_home) = env_path("JAVA_HOME") {
        try_add_java_home(&mut java_runtimes, &java_home, JavaSource::JavaHome);
    }

    if let Some(path) = env::var_os("PATH") {
        search_java_in_path(&mut java_runtimes, &path);
    }

    #[cfg(windows)]
    search_installed_java(&mut java_runtimes, arch);
    #[cfg(target_os = "linux")]
    for dir in ["/usr/lib/jvm", "/usr/lib64/jvm"] {
        search_java_in_dir(&mut java_runtimes, Path::new(dir), JavaSource::System);
    }
    #[cfg(target_os = "freebsd")]
    if let Ok(entries) = fs::read_dir("/usr/local") {
        for entry in entries.flatten() {
            if entry.file_name().as_encoded_bytes().starts_with(b"openjdk") {
                try_add_java_home(&mut java_runtimes, &entry.path(), JavaSource::System);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let jvms = Path::new("Library/Java/JavaVirtualMachines");
        for root in [Some(PathBuf::from("/")), env::home_dir()]
            .into_iter()
            .flatten()
        {
            search_java_in_dir(&mut java_runtimes, &root.join(jvms), JavaSource::System);
        }
        // Homebrew's keg-only JDKs are not registered with the system by default.
        for opt in ["/opt/homebrew/opt", "/usr/local/opt"] {
            let Ok(entries) = fs::read_dir(opt) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name();
                if (name == "openjdk" || name.as_encoded_bytes().starts_with(b"openjdk@"))
                    && let Some(executable) =
                        resolve_java_executable(entry.path().join("bin").join(JAVA_EXECUTABLE_NAME))
                {
                    add_java(&mut java_runtimes, executable, JavaSource::System);
                }
            }
        }
    }

    java_runtimes
}

/// Return the resolved executable if a selected Java meets the launch requirements.
pub(crate) fn validate_user_java(
    path: &Path,
    minimum_version: u16,
) -> Result<PathBuf, JavaSelectionError> {
    let executable = resolve_user_java(path).ok_or(JavaSelectionError::InvalidExecutable)?;
    let runtime = JavaRuntime::from_executable(executable, JavaSource::User)
        .ok_or(JavaSelectionError::InvalidExecutable)?;
    runtime.check_compatibility(minimum_version)?;
    Ok(runtime.executable_path)
}

/// Resolve the absolute path to a user-selected Java executable.
fn resolve_user_java(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    if !path.is_absolute() {
        return None;
    }
    let matches_name = if cfg!(windows) {
        name.eq_ignore_ascii_case(JAVA_EXECUTABLE_NAME)
    } else {
        name == JAVA_EXECUTABLE_NAME
    };
    if !matches_name {
        return None;
    }
    resolve_java_executable(path.to_owned())
}

/// Find the executable in a Java home, including macOS JDK and managed JRE bundles.
pub(crate) fn find_java_in_home(home: &Path) -> Option<PathBuf> {
    let bin_dirs: &[&str] = if cfg!(target_os = "macos") {
        &["bin", "Contents/Home/bin", "jre.bundle/Contents/Home/bin"]
    } else {
        &["bin"]
    };
    bin_dirs
        .iter()
        .find_map(|bin| resolve_java_executable(home.join(bin).join(JAVA_EXECUTABLE_NAME)))
}

/// Resolve a runnable Java executable, excluding the macOS system stub.
fn resolve_java_executable(executable: PathBuf) -> Option<PathBuf> {
    let resolved = canonicalize(&executable);
    #[cfg(windows)]
    let resolved = resolved.or_else(|_| {
        // Some virtual and network volumes cannot report a file's final path.
        std::path::absolute(&executable).map(crate::win32::simplify_verbatim_path)
    });
    let executable = resolved.ok()?;
    #[cfg(target_os = "macos")]
    {
        // /usr/bin/java is a system launcher even when no JVM is installed.
        static JAVA_STUB: std::sync::LazyLock<Option<PathBuf>> =
            std::sync::LazyLock::new(|| canonicalize(Path::new("/usr/bin/java")).ok());
        if JAVA_STUB.as_deref() == Some(executable.as_path()) {
            return None;
        }
    }
    is_executable_file(&executable).then_some(executable)
}

/// Record the first executable found in this Java home.
fn try_add_java_home(runtimes: &mut Vec<JavaRuntime>, home: &Path, source: JavaSource) {
    if let Some(executable) = find_java_in_home(home) {
        add_java(runtimes, executable, source);
    }
}

/// Merge discovery sources for the same resolved executable.
fn add_java(candidates: &mut Vec<JavaRuntime>, executable: PathBuf, source: JavaSource) {
    if let Some(runtime) = candidates
        .iter_mut()
        .find(|runtime| runtime.executable_path == executable)
    {
        runtime.sources.insert(source);
    } else if let Some(runtime) = JavaRuntime::from_executable(executable, source) {
        candidates.push(runtime);
    }
}

/// Search one directory for subdirectories that look like Java homes.
fn search_java_in_dir(result: &mut Vec<JavaRuntime>, basedir: &Path, source: JavaSource) {
    if let Ok(entries) = fs::read_dir(basedir) {
        for entry in entries.flatten() {
            try_add_java_home(result, &entry.path(), source);
        }
    }
}

/// Trim surrounding Unicode whitespace while preserving the path's original encoding.
#[cfg(windows)]
fn trim_path_entry(entry: &OsStr) -> &Path {
    let text = entry.to_string_lossy();
    let rest = text.trim_start();
    let leading = text.len() - rest.len();
    let trailing = rest.len() - rest.trim_end().len();
    let bytes = entry.as_encoded_bytes();
    // Whitespace is valid UTF-8. Both boundaries lie in the original encoding,
    // even when the intervening path contains unpaired surrogates.
    let trimmed =
        unsafe { OsStr::from_encoded_bytes_unchecked(&bytes[leading..bytes.len() - trailing]) };
    Path::new(trimmed)
}

/// Build the candidate Java executable path for a single PATH entry, skipping ignored entries.
fn path_entry_executable(entry: &Path) -> Option<PathBuf> {
    cfg_select! {
        windows => {
            let directory = trim_path_entry(entry.as_os_str());
            if directory.as_os_str().is_empty() {
                return None;
            }
            if directory.ancestors().any(|ancestor| {
                let mut parts = ancestor.iter().rev();
                ["Java", "Oracle", "Common Files"].iter().all(|name| {
                    parts.next().is_some_and(|part| part.eq_ignore_ascii_case(name))
                })
            }) {
                return None;
            }
            Some(directory.join(JAVA_EXECUTABLE_NAME))
        }
        unix => {
            if entry.as_os_str().is_empty() {
                return None;
            }
            Some(entry.join(JAVA_EXECUTABLE_NAME))
        }
    }
}

/// Probe PATH in order, skipping empty entries and Oracle's shared shim on Windows.
fn search_java_in_path(result: &mut Vec<JavaRuntime>, path: &OsStr) {
    for entry in env::split_paths(path) {
        if let Some(executable) = path_entry_executable(&entry).and_then(resolve_java_executable) {
            add_java(result, executable, JavaSource::Path);
        }
    }
}

/// Search vendor directories under Program Files and the machine-wide JavaSoft registry keys.
#[cfg(windows)]
fn search_installed_java(result: &mut Vec<JavaRuntime>, arch: Arch) {
    use crate::win32::visit_subkey_strings;
    use windows_sys::Win32::System::Registry::{KEY_WOW64_32KEY, KEY_WOW64_64KEY};

    const VENDORS: [&str; 9] = [
        "Java",
        "Microsoft",
        "BellSoft",
        "Zulu",
        "Eclipse Foundation",
        "AdoptOpenJDK",
        "Semeru",
        "Eclipse Adoptium",
        "Amazon Corretto",
    ];

    let mut scanned = Vec::new();
    for program_files in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(env_path)
    {
        if scanned.contains(&program_files) {
            continue;
        }
        for vendor in VENDORS {
            search_java_in_dir(result, &program_files.join(vendor), JavaSource::System);
        }
        scanned.push(program_files);
    }

    let views: &[u32] = if arch.is_64_bit() {
        &[KEY_WOW64_64KEY, KEY_WOW64_32KEY]
    } else {
        &[0]
    };
    for &view in views {
        for key in [
            r"SOFTWARE\JavaSoft\JDK",
            r"SOFTWARE\JavaSoft\JRE",
            r"SOFTWARE\JavaSoft\Java Development Kit",
            r"SOFTWARE\JavaSoft\Java Runtime Environment",
        ] {
            visit_subkey_strings(key, "JavaHome", view, |home| {
                try_add_java_home(result, Path::new(&home), JavaSource::System);
            });
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    /// A standalone PE named java.exe must not enter discovery or pass the file picker.
    #[test]
    fn rejects_standalone_java_executables() {
        let root = env::temp_dir().join(format!("hmcl-java-layout-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let standalone = root.join("java.exe");
        fs::copy(env::current_exe().unwrap(), &standalone).unwrap();
        let mut candidates = Vec::new();
        search_java_in_path(&mut candidates, root.as_os_str());
        assert!(candidates.is_empty());
        assert_eq!(
            validate_user_java(&standalone, 8),
            Err(JavaSelectionError::InvalidExecutable)
        );

        let bin = root.join("BIN");
        fs::create_dir(&bin).unwrap();
        let executable = bin.join("java.exe");
        fs::rename(standalone, &executable).unwrap();
        fs::write(root.join("release"), "JAVA_VERSION=\"1.8.0_462\"").unwrap();
        assert_eq!(
            validate_user_java(&executable, 8).unwrap(),
            canonicalize(&executable).unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// Whitespace-only entries become empty, and unpaired surrogates survive trimming.
    #[test]
    fn trim_path_entry_preserves_unpaired_surrogates() {
        let entry = OsString::from_wide(&[0x3000, 0xD800, 0x20]);
        assert_eq!(
            trim_path_entry(&entry).as_os_str(),
            OsString::from_wide(&[0xD800])
        );
        assert_eq!(trim_path_entry(OsStr::new("  ")), Path::new(""));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};

    /// JDK and managed JRE bundles supply real runtime metadata; the system stub does not.
    #[cfg(target_os = "macos")]
    #[test]
    fn discovers_macos_java_bundles_and_skips_the_system_stub() {
        let root = env::temp_dir().join(format!("hmcl-java-bundles-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        for layout in [
            "jdk.jdk/Contents/Home",
            "mojang-jre/jre.bundle/Contents/Home",
        ] {
            let home = root.join(layout);
            fs::create_dir_all(home.join("bin")).unwrap();
            fs::write(home.join("bin/java"), b"").unwrap();
            fs::set_permissions(home.join("bin/java"), fs::Permissions::from_mode(0o700)).unwrap();
            fs::write(
                home.join("release"),
                "JAVA_VERSION=\"21\"\nOS_ARCH=\"aarch64\"\n",
            )
            .unwrap();
        }
        assert!(find_java_in_home(Path::new("/usr")).is_none());
        let mut found = Vec::new();
        search_java_in_dir(&mut found, &root, JavaSource::System);
        fs::remove_dir_all(root).unwrap();

        assert_eq!(found.len(), 2);
        for runtime in found {
            assert_eq!(runtime.version.to_string(), "21.0.0.0");
            assert_eq!(runtime.arch, Some(Arch::ARM64));
        }
    }

    /// A PATH symlink and its target contribute sources to the same runtime.
    #[test]
    fn finds_executable_symlinks_once_and_skips_nonexecutable_files() {
        let root = env::temp_dir().join(format!("hmcl-java-discovery-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let home = root.join("jdk");
        let bin = home.join("bin");
        let shim = root.join("shim ");
        let blocked = root.join("blocked");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir(&shim).unwrap();
        fs::create_dir(&blocked).unwrap();
        let java = bin.join("java");
        fs::write(&java, b"#!/bin/sh\n: > \"$0.started\"\nexit 1\n").unwrap();
        fs::set_permissions(&java, fs::Permissions::from_mode(0o700)).unwrap();
        let arch = match Arch::target() {
            Arch::X86_64 => "x86_64",
            arch => arch.display_name(),
        };
        let mut release = b"JAVA_VERSION=\"21.0.7\"\r\nIMPLEMENTOR=\"Caf\xe9\"\r\n".to_vec();
        release.extend_from_slice(format!("OS_ARCH=\"{arch}\"\r\n").as_bytes());
        fs::write(home.join("release"), release).unwrap();
        symlink(&java, shim.join("java")).unwrap();
        fs::write(blocked.join("java"), b"").unwrap();
        fs::set_permissions(blocked.join("java"), fs::Permissions::from_mode(0o600)).unwrap();

        let expected_path = java.canonicalize().unwrap();
        assert_eq!(
            validate_user_java(&shim.join("java"), 21).unwrap(),
            expected_path
        );
        assert_eq!(
            validate_user_java(&java, 22),
            Err(JavaSelectionError::TooOld(21))
        );
        assert_eq!(
            validate_user_java(&blocked.join("java"), 21),
            Err(JavaSelectionError::InvalidExecutable)
        );
        assert_eq!(
            validate_user_java(&home, 21),
            Err(JavaSelectionError::InvalidExecutable)
        );
        let mut candidates = Vec::new();
        let path = env::join_paths([blocked, shim]).unwrap();
        search_java_in_path(&mut candidates, &path);
        try_add_java_home(&mut candidates, &home, JavaSource::JavaHome);

        assert_eq!(candidates.len(), 1);
        let runtime = &mut candidates[0];
        assert_eq!(
            runtime.sources,
            [JavaSource::Path, JavaSource::JavaHome].into()
        );
        assert_eq!(runtime.executable_path, expected_path);
        assert_eq!(runtime.version.to_string(), "21.0.7.0");
        assert_eq!(runtime.check_compatibility(21), Ok(()));
        runtime.arch = None;
        assert_eq!(
            runtime.check_compatibility(21),
            Err(JavaSelectionError::UnknownArch)
        );
        add_java(&mut candidates, expected_path, JavaSource::User);
        assert_eq!(candidates.len(), 1);
        let runtime = &candidates[0];
        assert_eq!(
            runtime.sources,
            [JavaSource::Path, JavaSource::JavaHome, JavaSource::User].into()
        );
        assert_eq!(
            runtime.check_compatibility(21),
            Err(JavaSelectionError::UnknownArch)
        );
        assert!(!bin.join("java.started").exists());
        fs::remove_dir_all(root).unwrap();
    }

    /// Empty PATH segments are ignored instead of resolving `./java` in the working directory.
    #[test]
    fn path_entry_executable_skips_empty_entries() {
        let candidates: Vec<PathBuf> = env::split_paths(OsStr::new(":/usr/bin::/opt/bin :"))
            .filter_map(|entry| path_entry_executable(&entry))
            .collect();
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/usr/bin/java"),
                PathBuf::from("/opt/bin /java"),
            ]
        );
        assert_eq!(path_entry_executable(Path::new("")), None);
    }
}
