use std::collections::HashMap;

use base64::Engine;
use drawcraft_core::BinaryFileData;
use tiny_skia::{ColorU8, Pixmap};

#[derive(Default)]
pub struct ImageCache {
    cache: HashMap<String, Option<CachedImage>>,
}

pub struct CachedImage {
    pub data_len: usize,
    pub created: i64,
    pub mime_type: String,
    pub pixmap: Pixmap,
}

impl ImageCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }

    pub fn get_or_decode(
        &mut self,
        file_id: &str,
        files: &HashMap<String, BinaryFileData>,
    ) -> Option<&CachedImage> {
        let file = files.get(file_id)?;
        let data_len = file.data_url.len();
        let created = file.created;
        let needs_decode = match self.cache.get(file_id) {
            Some(Some(entry)) => entry.data_len != data_len || entry.created != created,
            Some(None) => false,
            None => true,
        };
        if needs_decode {
            let decoded = decode_binary_file(file).map(|pixmap| CachedImage {
                data_len,
                created,
                mime_type: file.mime_type.clone(),
                pixmap,
            });
            self.cache.insert(file_id.to_string(), decoded);
        }
        self.cache.get(file_id).and_then(|opt| opt.as_ref())
    }
}

pub fn decode_binary_file(file: &BinaryFileData) -> Option<Pixmap> {
    let bytes = decode_data_url_bytes(&file.data_url)?;
    decode_raster_bytes(&bytes)
}

pub fn decode_data_url_bytes(data_url: &str) -> Option<Vec<u8>> {
    let rest = data_url.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    if meta.ends_with(";base64") {
        let cleaned: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(cleaned)
            .ok()
    } else {
        Some(payload.as_bytes().to_vec())
    }
}

pub fn encode_data_url(mime_type: &str, bytes: &[u8]) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{mime_type};base64,{encoded}")
}

pub fn decode_raster_bytes(bytes: &[u8]) -> Option<Pixmap> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let rgba = img.to_rgba8();
    let w = rgba.width();
    let h = rgba.height();
    let mut pixmap = Pixmap::new(w, h)?;
    for (dst, src) in pixmap.pixels_mut().iter_mut().zip(rgba.pixels()) {
        *dst = ColorU8::from_rgba(src[0], src[1], src[2], src[3]).premultiply();
    }
    Some(pixmap)
}
