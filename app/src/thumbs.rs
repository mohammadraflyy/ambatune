//! Thumbnails: original bytes on disk, decoded + downscaled pixels in a byte-capped LRU.
//! Pixels are `SharedPixelBuffer` (Send) so decoding runs off the UI thread; the UI thread
//! wraps them in `slint::Image`.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use slint::{Rgba8Pixel, SharedPixelBuffer};

pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// Byte-capped least-recently-used map.
pub struct Lru<V> {
    cap: usize,
    used: usize,
    entries: HashMap<String, (V, usize)>,
    order: VecDeque<String>,
}

impl<V: Clone> Lru<V> {
    pub fn new(cap_bytes: usize) -> Lru<V> {
        Lru { cap: cap_bytes, used: 0, entries: HashMap::new(), order: VecDeque::new() }
    }

    #[cfg(test)]
    pub fn used(&self) -> usize {
        self.used
    }

    pub fn get(&mut self, key: &str) -> Option<V> {
        let v = self.entries.get(key)?.0.clone();
        // ponytail: O(n) reorder over ~100 entries; a linked map if the cache grows to thousands.
        self.order.retain(|k| k != key);
        self.order.push_back(key.to_string());
        Some(v)
    }

    pub fn put(&mut self, key: &str, value: V, bytes: usize) {
        if let Some((_, old)) = self.entries.remove(key) {
            self.used -= old;
            self.order.retain(|k| k != key);
        }
        while self.used + bytes > self.cap {
            let Some(oldest) = self.order.pop_front() else { break };
            if let Some((_, b)) = self.entries.remove(&oldest) {
                self.used -= b;
            }
        }
        self.entries.insert(key.to_string(), (value, bytes));
        self.order.push_back(key.to_string());
        self.used += bytes;
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used = 0;
    }
}

/// Decodes JPEG/PNG/WebP bytes and center-crops them to `px` x `px`.
pub fn decode_scaled(bytes: &[u8], px: u32) -> Result<Pixels, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let rgba = img.resize_to_fill(px, px, image::imageops::FilterType::Triangle).to_rgba8();
    Ok(SharedPixelBuffer::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height()))
}

/// Original bytes for `url`, from `dir` when cached there, else downloaded and stored.
pub fn fetch(client: &reqwest::blocking::Client, dir: &Path, id: &str, url: &str) -> Result<Vec<u8>, String> {
    let path: PathBuf = dir.join(format!("{id}.jpg"));
    if let Ok(b) = std::fs::read(&path) {
        return Ok(b);
    }
    let bytes = client.get(url).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recent_to_stay_under_cap() {
        let mut c = Lru::new(100);
        c.put("a", 1, 40);
        c.put("b", 2, 40);
        assert_eq!(c.get("a"), Some(1));
        c.put("c", 3, 40);
        assert_eq!(c.get("b"), None, "b was least recently used");
        assert_eq!(c.get("a"), Some(1));
        assert_eq!(c.get("c"), Some(3));
        assert_eq!(c.used(), 80);
    }

    #[test]
    fn replacing_a_key_does_not_double_count() {
        let mut c = Lru::new(100);
        c.put("a", 1, 60);
        c.put("a", 2, 60);
        assert_eq!(c.used(), 60);
        assert_eq!(c.get("a"), Some(2));
        c.clear();
        assert_eq!(c.used(), 0);
    }

    #[test]
    fn downscales_to_the_display_size() {
        let src = image::RgbImage::from_pixel(480, 360, image::Rgb([200, 30, 30]));
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgb8(src)
            .write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        let px = decode_scaled(&jpeg, 128).unwrap();
        assert_eq!((px.width(), px.height()), (128, 128));
        assert_eq!(px.as_bytes().len(), 128 * 128 * 4);
    }
}
