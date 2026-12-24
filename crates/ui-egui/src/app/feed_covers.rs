//! Feed cover textures, decoded once per cover address.

use std::collections::HashMap;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use mareader_engine::library::State as LibraryState;

/// Decoded feed covers, keyed by cover address and change text.
#[derive(Default)]
pub(super) struct FeedCovers {
    slots: HashMap<(String, String), Option<TextureHandle>>,
    made: u64,
}

impl FeedCovers {
    /// The texture for one cover, reading its art on first sight.
    pub(super) fn texture(
        &mut self,
        ctx: &Context,
        library: &LibraryState,
        url: &str,
        updated: &str,
    ) -> Option<TextureHandle> {
        let key = (url.to_owned(), updated.to_owned());
        if let Some(slot) = self.slots.get(&key) {
            return slot.clone();
        }
        let (art, cacheable) = read_cover(library, url, updated);
        let texture = art.map(|(pixels, width, height)| {
            self.made += 1;
            let size = [width as usize, height as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, &pixels);
            let name = format!("feed-cover-{}", self.made);
            let texture = ctx.load_texture(name, image, TextureOptions::LINEAR);
            ctx.request_repaint();
            texture
        });
        if cacheable {
            if self.slots.len() > 200 {
                self.slots.clear();
            }
            self.slots.insert(key, texture.clone());
        }
        texture
    }
}

/// One cover's pixels and whether that answer may be remembered.
///
/// A waiting file that has not landed yet is no answer at all: the fetch
/// is still going, so the next frame must look again.
fn read_cover(
    library: &LibraryState,
    url: &str,
    updated: &str,
) -> (Option<(Vec<u8>, u32, u32)>, bool) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (library, url, updated);
        (None, true)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(data) = url.strip_prefix("data:") {
            let bytes = data
                .split_once(',')
                .map(|(_, body)| base64_bytes(body))
                .unwrap_or_default();
            let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .ok();
            return (reader.and_then(decode), true);
        }
        let path = library.opds.cover_path(url, updated);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                    .with_guessed_format()
                    .ok();
                (reader.and_then(decode), true)
            }
            Err(_) => (None, false),
        }
    }
}

/// Decodes an image into bounded RGBA pixels.
#[cfg(not(target_arch = "wasm32"))]
fn decode<R: std::io::BufRead + std::io::Seek>(
    reader: image::ImageReader<R>,
) -> Option<(Vec<u8>, u32, u32)> {
    let image = reader.decode().ok()?;
    let image = image.thumbnail(512, 512);
    let (width, height) = (image.width(), image.height());
    Some((image.to_rgba8().into_raw(), width, height))
}

/// Decodes standard base64, ignoring padding and stray whitespace.
#[cfg(not(target_arch = "wasm32"))]
fn base64_bytes(text: &str) -> Vec<u8> {
    fn val(byte: u8) -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some(u32::from(byte - b'A')),
            b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for byte in text.bytes() {
        let Some(value) = val(byte) else {
            continue;
        };
        acc = (acc << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from(acc >> bits).unwrap_or_default());
        }
    }
    out
}
