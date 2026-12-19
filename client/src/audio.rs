use std::io::{self, Read, Seek, SeekFrom};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use reqwest::header::{CONTENT_RANGE, RANGE};
use rodio::{Decoder, DeviceSinkBuilder, Player};

pub enum Command {
    Play(String),
    Pause,
    Resume,
    Seek(Duration),
    Volume(f32),
}

/// Written by the audio thread, read (and the one-shot fields taken) by the UI.
#[derive(Default)]
pub struct Status {
    pub position: Duration,
    /// A track is loaded (playing or paused).
    pub active: bool,
    pub playing: bool,
    pub loading: bool,
    pub finished: bool,
    /// The current track failed to open or stream; the UI skips it.
    pub error: Option<String>,
    /// Non-fatal problem worth showing, e.g. a failed seek.
    pub notice: Option<String>,
}

pub fn spawn(ctx: eframe::egui::Context) -> (Sender<Command>, Arc<Mutex<Status>>) {
    let (tx, rx) = mpsc::channel();
    let status = Arc::new(Mutex::new(Status::default()));
    let shared = status.clone();
    thread::spawn(move || run(&rx, &shared, &ctx));
    (tx, status)
}

fn run(rx: &Receiver<Command>, status: &Mutex<Status>, ctx: &eframe::egui::Context) {
    let mut sink = match DeviceSinkBuilder::open_default_sink() {
        Ok(sink) => sink,
        Err(e) => {
            status.lock().unwrap().error = Some(format!("no audio output device: {e}"));
            ctx.request_repaint();
            return;
        }
    };
    sink.log_on_drop(false);
    // The default client gives up after 30 s, which would cut every song short.
    let http = match Client::builder().timeout(None).build() {
        Ok(http) => http,
        Err(e) => {
            status.lock().unwrap().error = Some(format!("can't create HTTP client: {e}"));
            ctx.request_repaint();
            return;
        }
    };
    let mut volume = 1.0;
    let mut current: Option<(Player, Shared)> = None;

    loop {
        let cmd = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(cmd) => Some(cmd),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match cmd {
            Some(Command::Play(url)) => {
                current = None;
                *status.lock().unwrap() = Status {
                    loading: true,
                    ..Status::default()
                };
                ctx.request_repaint();
                match open(&http, &url) {
                    Ok((decoder, shared)) => {
                        let player = Player::connect_new(sink.mixer());
                        player.set_volume(volume);
                        player.append(decoder);
                        current = Some((player, shared));
                    }
                    Err(e) => status.lock().unwrap().error = Some(e),
                }
                status.lock().unwrap().loading = false;
            }
            Some(Command::Pause) => {
                if let Some((player, _)) = &current {
                    player.pause();
                }
            }
            Some(Command::Resume) => {
                if let Some((player, _)) = &current {
                    player.play();
                }
            }
            Some(Command::Seek(pos)) => {
                if let Some((player, _)) = &current
                    && let Err(e) = player.try_seek(pos)
                {
                    status.lock().unwrap().notice = Some(format!("seek failed: {e}"));
                }
            }
            Some(Command::Volume(v)) => {
                volume = v;
                if let Some((player, _)) = &current {
                    player.set_volume(v);
                }
            }
            None => {}
        }

        let mut s = status.lock().unwrap();
        match &current {
            Some((player, shared)) if player.empty() => {
                // The decoder ends early when the download fails, so tell that apart from a real end.
                match shared.0.lock().unwrap().error.clone() {
                    Some(e) => s.error = Some(e),
                    None => s.finished = true,
                }
                s.active = false;
                s.playing = false;
                current = None;
                ctx.request_repaint();
            }
            Some((player, _)) => {
                s.active = true;
                s.position = player.get_pos();
                s.playing = !player.is_paused();
            }
            None => {
                s.active = false;
                s.playing = false;
            }
        }
    }
}

// Upstream (googlevideo) can stall or reset one long GET midway; 2 MiB range requests stay reliable.
const CHUNK: u64 = 2 * 1024 * 1024;

fn fetch(http: &Client, url: &str, start: u64, end: u64) -> Result<Response, String> {
    crate::api::send(http.get(url).header(RANGE, format!("bytes={start}-{end}")))
}

fn open(http: &Client, url: &str) -> Result<(Decoder<StreamReader>, Shared), String> {
    let first = fetch(http, url, 0, CHUNK - 1)?;
    let partial = first.status() == StatusCode::PARTIAL_CONTENT;
    let len = if partial {
        first
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|total| total.parse().ok())
    } else {
        first.content_length()
    }
    .ok_or("server sent neither Content-Range nor Content-Length")?;
    // A 200 reply ignored the range and carries the whole file.
    let first_end = if partial { CHUNK.min(len) } else { len };

    let shared: Shared = Arc::default();
    let writer = shared.clone();
    let (http, url) = (http.clone(), url.to_owned());
    thread::spawn(move || {
        let next = |start, end| {
            let resp = fetch(&http, &url, start, end)?;
            if resp.status() == StatusCode::PARTIAL_CONTENT {
                Ok(resp)
            } else {
                Err(format!("server answered a range request with {}", resp.status()))
            }
        };
        download(first, first_end, next, &writer, len);
    });
    let reader = StreamReader {
        shared: shared.clone(),
        pos: 0,
        len,
    };
    let decoder = Decoder::builder()
        .with_data(reader)
        .with_byte_len(len)
        .with_hint("m4a")
        .with_seekable(true)
        .build()
        .map_err(|e| format!("can't decode audio: {e}"))?;
    Ok((decoder, shared))
}

#[derive(Default)]
struct Buffer {
    data: Vec<u8>,
    done: bool,
    error: Option<String>,
}

type Shared = Arc<(Mutex<Buffer>, Condvar)>;

/// Reads `body` (bytes up to `end`), then asks `next(start, last_byte)` for each following chunk until `len`.
// ponytail: whole track held in memory, fetch only the ranges being played if multi-hour mixes matter.
fn download<R: Read>(
    mut body: R,
    mut end: u64,
    mut next: impl FnMut(u64, u64) -> Result<R, String>,
    shared: &Shared,
    len: u64,
) {
    let (lock, cvar) = &**shared;
    let mut chunk = vec![0; 64 * 1024];
    let mut got = 0;
    let error = loop {
        // Only this thread holds the buffer once the player and its reader are gone: stop downloading.
        if Arc::strong_count(shared) == 1 {
            return;
        }
        match body.read(&mut chunk) {
            Ok(0) if got >= len => break None,
            Ok(0) if got < end => break Some(format!("stream ended after {got} of {len} bytes")),
            Ok(0) => {
                end = (got + CHUNK).min(len);
                match next(got, end - 1) {
                    Ok(b) => body = b,
                    Err(e) => break Some(e),
                }
            }
            Ok(n) => {
                lock.lock().unwrap().data.extend_from_slice(&chunk[..n]);
                got += n as u64;
                cvar.notify_all();
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => break Some(format!("stream interrupted: {e}")),
        }
    };
    let mut buf = lock.lock().unwrap();
    buf.done = true;
    buf.error = error;
    cvar.notify_all();
}

/// `Read + Seek` over the growing download. Reads block until the bytes arrive, because the
/// decoder treats a short read as end of stream and fails to probe a partial file.
pub struct StreamReader {
    shared: Shared,
    pos: u64,
    len: u64,
}

impl Read for StreamReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.pos >= self.len {
            return Ok(0);
        }
        let (lock, cvar) = &*self.shared;
        let mut buf = lock.lock().unwrap();
        loop {
            let have = buf.data.len() as u64;
            if have > self.pos {
                let start = self.pos as usize;
                let n = out.len().min(buf.data.len() - start);
                out[..n].copy_from_slice(&buf.data[start..start + n]);
                self.pos += n as u64;
                return Ok(n);
            }
            if let Some(e) = &buf.error {
                return Err(io::Error::other(e.clone()));
            }
            if buf.done {
                return Ok(0);
            }
            buf = cvar.wait(buf).unwrap();
        }
    }
}

impl Seek for StreamReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => self.len.checked_add_signed(d),
        };
        self.pos = target.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before start"))?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Hands out `chunk` bytes per read with a pause before each, like a slow network.
    struct Slow {
        data: Vec<u8>,
        pos: usize,
        chunk: usize,
    }

    impl Read for Slow {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            thread::sleep(Duration::from_millis(20));
            let n = self.chunk.min(out.len()).min(self.data.len() - self.pos);
            out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    #[test]
    fn reader_blocks_until_bytes_arrive() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let len = data.len() as u64;
        let shared: Shared = Arc::default();
        let writer = shared.clone();
        let src = Slow {
            data: data.clone(),
            pos: 0,
            chunk: 100,
        };
        let started = Instant::now();
        thread::spawn(move || download(src, len, |_, _| Err("no further chunks".to_owned()), &writer, len));
        let mut r = StreamReader {
            shared,
            pos: 0,
            len,
        };

        // Starts while only the first chunk can have landed and spans the 100 and 200 boundaries.
        r.seek(SeekFrom::Start(95)).unwrap();
        let mut mid = [0; 120];
        r.read_exact(&mut mid).unwrap();
        assert_eq!(mid, data[95..215]);

        // The tail only exists after all 10 chunks (~200 ms); an early Ok(0) would fail read_exact.
        assert_eq!(r.seek(SeekFrom::End(-10)).unwrap(), 990);
        let mut tail = [0; 10];
        r.read_exact(&mut tail).unwrap();
        assert_eq!(tail, data[990..]);
        assert!(started.elapsed() >= Duration::from_millis(180));

        r.seek(SeekFrom::Current(-20)).unwrap();
        let mut rest = Vec::new();
        r.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, data[980..]);
        assert!(r.seek(SeekFrom::Current(-2000)).is_err());
    }
}
