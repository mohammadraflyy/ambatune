//! A single-resource HTTP server that answers `bytes=a-b` ranges like the Ambatune server
//! (206, capped at 2 MiB, 416 past the end). Used by unit tests and by `audio-probe --file`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;

const CAP: usize = 2 * 1024 * 1024;

/// Serves `body` on a free 127.0.0.1 port until the process exits; returns its URL.
pub fn serve_bytes(body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
    let url = format!("http://{}/file", listener.local_addr().expect("local addr"));
    let body = Arc::new(body);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let body = body.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut range = (0usize, None);
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        let (a, b) = v.trim().split_once('-').unwrap_or(("0", ""));
                        range = (a.parse().unwrap_or(0), b.parse::<usize>().ok());
                    }
                    line.clear();
                }
                let (start, end) = range;
                let mut out = stream;
                if start >= body.len() {
                    let head = format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    out.write_all(head.as_bytes()).ok();
                    return;
                }
                let end = end.unwrap_or(usize::MAX).min(start + CAP - 1).min(body.len() - 1);
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len(),
                    end - start + 1
                );
                out.write_all(head.as_bytes()).ok();
                out.write_all(&body[start..=end]).ok();
            });
        }
    });
    url
}
