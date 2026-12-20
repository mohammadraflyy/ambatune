//! Read + Seek over an HTTP resource fetched in fixed-size Range blocks, so a seek only
//! downloads the block it lands on.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};

use reqwest::StatusCode;
use reqwest::blocking::Client;
use reqwest::header::{CONTENT_RANGE, RANGE};
use symphonia::core::io::MediaSource;

/// The server caps one upstream fetch at 2 MiB; 512 KiB keeps the first fetch after a seek short.
pub const BLOCK: u64 = 512 * 1024;

pub struct HttpRangeSource {
    client: Client,
    url: String,
    len: u64,
    pos: u64,
    blocks: HashMap<u64, Vec<u8>>,
    /// Bytes downloaded so far, for the probe's report.
    pub fetched: u64,
}

/// `bytes 0-524287/3018772` -> 3018772.
pub fn total_len(content_range: &str) -> Option<u64> {
    content_range.rsplit_once('/')?.1.trim().parse().ok()
}

impl HttpRangeSource {
    /// Fetches the first block, whose Content-Range carries the total length.
    pub fn open(url: &str) -> io::Result<Self> {
        let mut s = HttpRangeSource {
            client: Client::new(),
            url: url.to_string(),
            len: u64::MAX,
            pos: 0,
            blocks: HashMap::new(),
            fetched: 0,
        };
        s.fetch(0)?;
        Ok(s)
    }

    fn fetch(&mut self, index: u64) -> io::Result<()> {
        let start = index * BLOCK;
        let end = start + BLOCK - 1;
        let resp = self
            .client
            .get(&self.url)
            .header(RANGE, format!("bytes={start}-{end}"))
            .send()
            .map_err(io::Error::other)?;
        let status = resp.status();
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            self.blocks.insert(index, Vec::new());
            return Ok(());
        }
        if status != StatusCode::PARTIAL_CONTENT {
            return Err(io::Error::other(format!("GET {} returned {status}", self.url)));
        }
        self.len = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(total_len)
            .ok_or_else(|| io::Error::other("206 without a total length in Content-Range"))?;
        let bytes = resp.bytes().map_err(io::Error::other)?;
        self.fetched += bytes.len() as u64;
        self.blocks.insert(index, bytes.to_vec());
        Ok(())
    }
}

impl Read for HttpRangeSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let index = self.pos / BLOCK;
        if !self.blocks.contains_key(&index) {
            self.fetch(index)?;
        }
        let block = &self.blocks[&index];
        let offset = (self.pos - index * BLOCK) as usize;
        if offset >= block.len() {
            return Ok(0);
        }
        let n = buf.len().min(block.len() - offset);
        buf[..n].copy_from_slice(&block[offset..offset + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for HttpRangeSource {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.len.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = pos.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before start"))?;
        Ok(self.pos)
    }
}

impl MediaSource for HttpRangeSource {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::serve_bytes;

    fn data(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 7 % 251) as u8).collect()
    }

    #[test]
    fn parses_total_length() {
        assert_eq!(total_len("bytes 0-524287/3018772"), Some(3018772));
        assert_eq!(total_len("bytes */99"), Some(99));
        assert_eq!(total_len("garbage"), None);
    }

    #[test]
    fn reads_whole_resource_across_blocks() {
        let body = data(BLOCK as usize * 2 + 1234);
        let url = serve_bytes(body.clone());
        let mut s = HttpRangeSource::open(&url).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        assert_eq!(out, body);
        assert_eq!(s.byte_len(), Some(body.len() as u64));
    }

    #[test]
    fn seek_fetches_only_the_landing_block() {
        let body = data(BLOCK as usize * 4);
        let url = serve_bytes(body.clone());
        let mut s = HttpRangeSource::open(&url).unwrap();
        let at = BLOCK * 3 + 10;
        s.seek(SeekFrom::Start(at)).unwrap();
        let mut buf = [0u8; 16];
        s.read_exact(&mut buf).unwrap();
        assert_eq!(&buf[..], &body[at as usize..at as usize + 16]);
        // The block open() fetched plus the one the seek landed on.
        assert_eq!(s.fetched, BLOCK * 2);
        s.seek(SeekFrom::End(-4)).unwrap();
        let mut tail = Vec::new();
        s.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, &body[body.len() - 4..]);
    }
}
