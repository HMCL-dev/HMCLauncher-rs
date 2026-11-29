#![cfg(windows)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use HMCLauncher::download::download_to_file;

/// A response larger than the download buffer.
const STREAM_BODY: &[u8] = &[0x5A; 65_537];

/// Serve the test responses until an empty connection signals shutdown.
fn serve(listener: TcpListener) {
    for stream in listener.incoming() {
        let mut stream = stream.unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut headers = BufReader::new(&stream).lines();
        let Some(request) = headers.next() else {
            break;
        };
        let request = request.unwrap();
        for header in headers {
            if header.unwrap().is_empty() {
                break;
            }
        }

        let response: &[u8] = match request.split_ascii_whitespace().nth(1).unwrap() {
            "/redirect" => b"HTTP/1.0 302 Found\r\nLocation: /file\r\nContent-Length: 0\r\n\r\n",
            "/file" => b"HTTP/1.0 200 OK\r\nContent-Length: 4\r\n\r\n\0\xff\x80!",
            "/stream" => {
                stream.write_all(b"HTTP/1.0 200 OK\r\n\r\n").unwrap();
                STREAM_BODY
            }
            "/truncated" => b"HTTP/1.0 200 OK\r\nContent-Length: 8\r\n\r\nshort",
            _ => b"HTTP/1.0 404 Not Found\r\nContent-Length: 7\r\n\r\nmissing",
        };
        stream.write_all(response).unwrap();
    }
}

/// Only a complete response may replace the destination.
#[test]
fn downloads_and_replaces_files_only_after_success() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || serve(listener));
    let root = std::env::temp_dir().join(format!(
        "hmcl-download-{}-{}",
        std::process::id(),
        addr.port()
    ));
    fs::create_dir(&root).unwrap();
    let destination = root.join("runtime.zip");
    let download = |path: &str| download_to_file(&format!("http://{addr}/{path}"), &destination);

    download("stream").unwrap();
    assert_eq!(fs::read(&destination).unwrap(), STREAM_BODY);
    download("redirect").unwrap();
    assert_eq!(fs::read(&destination).unwrap(), b"\0\xff\x80!");
    assert!(download("missing").is_err());
    assert_eq!(fs::read(&destination).unwrap(), b"\0\xff\x80!");
    fs::remove_file(&destination).unwrap();
    assert!(download("truncated").is_err());
    assert!(fs::read_dir(&root).unwrap().next().is_none());

    drop(TcpStream::connect(addr).unwrap());
    server.join().unwrap();
    fs::remove_dir(&root).unwrap();
}
