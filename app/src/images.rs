//! Thumbnails for the UI: `want` answers from the decoded-pixel LRU or queues a fetch+decode on a
//! small worker pool; finished work comes back to the UI thread, which then refreshes the models.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};

use slint::Image;

use crate::thumbs::{self, Lru, Pixels};

/// Rows, tiles, sidebar and queue thumbnails (40-56 px at up to 175 %).
pub const SMALL: u32 = 96;
/// Mosaic quadrants on cards and list headers.
pub const MEDIUM: u32 = 144;
/// Single covers on cards and headers; mqdefault is 180 px tall, so more would only upscale.
pub const LARGE: u32 = 180;
const CACHE_BYTES: usize = 16 * 1024 * 1024;
const WORKERS: usize = 3;

struct Job {
    url: String,
    px: u32,
}

pub struct Done {
    key: String,
    url: String,
    pixels: Option<(Pixels, [u8; 3])>,
}

pub struct Images {
    cache: Lru<Pixels>,
    pending: HashSet<String>,
    tints: HashMap<String, [u8; 3]>,
    tx: mpsc::Sender<Job>,
}

pub fn key(url: &str, px: u32) -> String {
    format!("{px}:{url}")
}

/// mqdefault is 16:9 without the letterbox bars hqdefault has, so a square crop stays clean.
pub fn yt(id: &str) -> String {
    format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")
}

impl Images {
    /// `deliver` runs on a worker thread with each finished image; it must hand it to the UI thread.
    pub fn new(dir: PathBuf, deliver: impl Fn(Done) + Send + Sync + 'static) -> Images {
        let (tx, rx) = mpsc::channel::<Job>();
        let jobs = Arc::new(Mutex::new(rx));
        let deliver = Arc::new(deliver);
        let client = reqwest::blocking::Client::new();
        for _ in 0..WORKERS {
            let (jobs, deliver, client, dir) = (jobs.clone(), deliver.clone(), client.clone(), dir.clone());
            std::thread::spawn(move || {
                loop {
                    let job = match jobs.lock().expect("image queue").recv() {
                        Ok(j) => j,
                        Err(_) => return,
                    };
                    let pixels = thumbs::fetch(&client, &dir, &job.url)
                        .and_then(|b| thumbs::decode_scaled(&b, job.px))
                        .map_err(|e| eprintln!("thumbnail {}: {e}", job.url))
                        .ok();
                    deliver(Done { key: key(&job.url, job.px), url: job.url, pixels });
                }
            });
        }
        Images { cache: Lru::new(CACHE_BYTES), pending: HashSet::new(), tints: HashMap::new(), tx }
    }

    /// The image when decoded already; otherwise queues it and returns an empty image for now.
    pub fn want(&mut self, url: &str, px: u32) -> Image {
        if url.is_empty() {
            return Image::default();
        }
        let k = key(url, px);
        if let Some(p) = self.cache.get(&k) {
            return Image::from_rgba8(p);
        }
        if self.pending.insert(k) {
            self.tx.send(Job { url: url.to_string(), px }).ok();
        }
        Image::default()
    }

    /// The image if it is decoded already, without queueing anything.
    pub fn peek(&mut self, url: &str, px: u32) -> Option<Image> {
        self.cache.get(&key(url, px)).map(Image::from_rgba8)
    }

    /// Average colour of a decoded image, once any size of it has been decoded.
    pub fn tint(&self, url: &str) -> Option<[u8; 3]> {
        self.tints.get(url).copied()
    }

    pub fn finish(&mut self, done: Done) {
        self.pending.remove(&done.key);
        if let Some((px, avg)) = done.pixels {
            let bytes = px.as_bytes().len();
            self.cache.put(&done.key, px, bytes);
            self.tints.insert(done.url, avg);
        }
    }

    /// Drops every decoded image (window hidden); the original bytes stay in the disk cache.
    pub fn clear(&mut self) {
        self.cache.clear();
        self.pending.clear();
    }
}
