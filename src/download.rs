//! Synchronous file downloads using the Windows internet settings.

use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Networking::WinInet::{
    ERROR_HTTP_HEADER_NOT_FOUND, HTTP_QUERY_CONTENT_LENGTH, HTTP_QUERY_STATUS_CODE, HttpQueryInfoA,
    INTERNET_FLAG_IGNORE_REDIRECT_TO_HTTPS, INTERNET_FLAG_NO_CACHE_WRITE, INTERNET_FLAG_NO_COOKIES,
    INTERNET_FLAG_NO_UI, INTERNET_FLAG_RELOAD, INTERNET_OPEN_TYPE_PRECONFIG, InternetCloseHandle,
    InternetOpenUrlW, InternetOpenW, InternetReadFile,
};
use windows_sys::core::w;

/// Download an HTTP or HTTPS resource, replacing the destination only after a complete HTTP 200 response.
/// The destination's parent directory must already exist.
pub fn download_to_file(url: &str, destination: &Path) -> io::Result<()> {
    if !url.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    }) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected an HTTP or HTTPS URL",
        ));
    }
    let url = crate::win32::wide_null(url.as_ref())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "URL contains a NUL"))?;

    let session = InternetHandle::new(unsafe {
        InternetOpenW(
            w!("HMCLauncher"),
            INTERNET_OPEN_TYPE_PRECONFIG,
            ptr::null(),
            ptr::null(),
            0,
        )
    })?;
    let flags = INTERNET_FLAG_RELOAD
        | INTERNET_FLAG_NO_CACHE_WRITE
        | INTERNET_FLAG_NO_UI
        | INTERNET_FLAG_NO_COOKIES
        | INTERNET_FLAG_IGNORE_REDIRECT_TO_HTTPS;
    let request = InternetHandle::new(unsafe {
        InternetOpenUrlW(session.0, url.as_ptr(), ptr::null(), 0, flags, 0)
    })?;
    let status = request.numeric_header(HTTP_QUERY_STATUS_CODE)?;
    if status != 200 {
        return Err(io::Error::other(format!("Download returned HTTP {status}")));
    }
    let length = match request.numeric_header(HTTP_QUERY_CONTENT_LENGTH) {
        Ok(length) => Some(length),
        Err(error) if error.raw_os_error() == Some(ERROR_HTTP_HEADER_NOT_FOUND as i32) => None,
        Err(error) => return Err(error),
    };

    let (temporary, mut file) = create_temporary_file(destination)?;
    let result = request.write_body(&mut file, length);
    drop(file);
    let result = result.and_then(|()| fs::rename(&temporary, destination));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

/// A WinINet handle owned by a synchronous session or request.
struct InternetHandle(*mut c_void);

impl InternetHandle {
    /// Capture the Windows error immediately if WinINet returned a null handle.
    fn new(handle: *mut c_void) -> io::Result<Self> {
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(handle))
        }
    }

    /// Read a decimal HTTP header as ASCII, including lengths larger than 4 GiB.
    fn numeric_header(&self, query: u32) -> io::Result<u64> {
        let mut bytes = [0u8; 32];
        let mut size = bytes.len() as u32;
        if unsafe {
            HttpQueryInfoA(
                self.0,
                query,
                bytes.as_mut_ptr().cast(),
                &mut size,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        std::str::from_utf8(&bytes[..size as usize])
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "Invalid numeric HTTP header")
            })
    }

    /// Stream the response to disk and check its length when the server supplied one.
    fn write_body(&self, file: &mut File, length: Option<u64>) -> io::Result<()> {
        let mut buffer = [0u8; 32 * 1024];
        let mut total = 0u64;
        loop {
            let mut read = 0;
            if unsafe {
                InternetReadFile(
                    self.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut read,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read as usize])?;
            total += u64::from(read);
        }
        if length.is_some_and(|expected| expected != total) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Download length does not match Content-Length",
            ));
        }
        Ok(())
    }
}

impl Drop for InternetHandle {
    fn drop(&mut self) {
        unsafe { InternetCloseHandle(self.0) };
    }
}

/// Create a sibling file so publishing a completed download needs only a rename.
fn create_temporary_file(destination: &Path) -> io::Result<(PathBuf, File)> {
    static NEXT_ID: AtomicU32 = AtomicU32::new(0);
    let name = destination.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Missing destination file name")
    })?;
    loop {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let temporary = format!(".hmcl-download-{}-{id}.part", std::process::id());
        if name.eq_ignore_ascii_case(&temporary) {
            continue;
        }
        let path = destination.with_file_name(temporary);
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}
