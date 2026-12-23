//! Pictures in the preview. Only files next to the document are ever read: a document
//! must not be able to make the app contact a server or open a network share.

use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use nsp_core::storage::is_network_path;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

const MAX_FILE: u64 = 40 * 1024 * 1024;
const MAX_SIDE: u32 = 2048;

pub enum Picture<'a> {
    Loading,
    Ready(&'a TextureHandle),
    Unavailable,
}

struct Entry {
    modified: Option<SystemTime>,
    texture: Option<TextureHandle>,
    done: bool,
}

type Loaded = (PathBuf, Option<ColorImage>);

pub struct Images {
    entries: HashMap<PathBuf, Entry>,
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
}

impl Default for Images {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            entries: HashMap::new(),
            tx,
            rx,
        }
    }
}

/// The local file an image address refers to, if it is one we may read.
pub fn local_path(src: &str, folder: &Path) -> Option<PathBuf> {
    let src = src.split(['?', '#']).next()?.trim();
    let decoded = percent_decode(src)?;
    // `C:\x` and `file:` both contain a colon, and `\\server\share` starts with one.
    if decoded.is_empty() || decoded.contains(':') || decoded.starts_with(['/', '\\']) {
        return None;
    }
    let path = Path::new(&decoded);
    let relative = path.components().all(|c| {
        matches!(
            c,
            Component::Normal(_) | Component::CurDir | Component::ParentDir
        )
    });
    let full = folder.join(path);
    (relative && !is_network_path(&full)).then_some(full)
}

fn percent_decode(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            let hex = std::str::from_utf8(&hex).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok().filter(|s| !s.contains('\0'))
}

fn decode(path: &Path) -> Option<ColorImage> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    // A tiny file can claim to be enormous. Refuse before any memory is set aside.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    if img.width() > MAX_SIDE || img.height() > MAX_SIDE {
        img = img.thumbnail(MAX_SIDE, MAX_SIDE);
    }
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, &rgba))
}

impl Images {
    pub fn get(&mut self, ctx: &Context, path: &Path) -> Picture<'_> {
        while let Ok((path, image)) = self.rx.try_recv() {
            if let Some(e) = self.entries.get_mut(&path) {
                e.done = true;
                e.texture = image
                    .map(|i| ctx.load_texture(path.to_string_lossy(), i, TextureOptions::LINEAR));
            }
        }
        if !self.entries.contains_key(path) {
            self.load(ctx, path.to_owned());
        }
        match &self.entries[path] {
            Entry {
                texture: Some(t), ..
            } => Picture::Ready(t),
            Entry { done: false, .. } => Picture::Loading,
            _ => Picture::Unavailable,
        }
    }

    fn load(&mut self, ctx: &Context, path: PathBuf) {
        let old = self.entries.remove(&path).and_then(|e| e.texture);
        self.entries.insert(
            path.clone(),
            Entry {
                modified: modified(&path),
                texture: old,
                done: false,
            },
        );
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let started = std::thread::Builder::new()
            .name("image".into())
            .spawn(move || {
                let image = decode(&path);
                // The receiver only disappears when the app is closing.
                let _ = tx.send((path, image));
                ctx.request_repaint();
            });
        if let Err(e) = started {
            tracing::warn!("couldn't start loading an image: {e}");
        }
    }

    /// Loads pictures again whose files changed, after the document was rendered anew.
    pub fn refresh(&mut self, ctx: &Context) {
        let stale: Vec<_> = self
            .entries
            .iter()
            .filter(|(p, e)| e.done && modified(p) != e.modified)
            .map(|(p, _)| p.clone())
            .collect();
        for p in stale {
            self.load(ctx, p);
        }
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_relative_paths_are_read() {
        let dir = Path::new("/docs");
        for ok in ["a.png", "./img/a%20b.png", "../assets/x.png?raw=true"] {
            assert!(local_path(ok, dir).is_some(), "{ok}");
        }
        assert_eq!(local_path("a%20b.png", dir), Some("/docs/a b.png".into()));
        for bad in [
            "",
            "https://example.com/a.png",
            "//example.com/a.png",
            "/etc/passwd",
            "file:///etc/passwd",
            "C:\\x.png",
            "\\\\server\\share\\x.png",
            "%5C%5Cserver%5Cshare%5Cx.png",
            "%2Fetc%2Fpasswd",
            "data:image/png;base64,AAAA",
            "a%00.png",
        ] {
            assert_eq!(local_path(bad, dir), None, "{bad}");
        }
    }
}
