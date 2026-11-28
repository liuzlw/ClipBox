use crate::clip::hash::{hash_image, hash_text};

pub enum Content {
    Text(String),
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
}

pub struct Payload {
    pub content: Content,
    pub hash: String,
}

pub fn read(max_image_mb: u64, max_text_bytes: usize) -> Result<Option<Payload>, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;

    if let Ok(text) = clipboard.get_text() {
        if !text.is_empty() {
            if text.len() > max_text_bytes {
                return Ok(None);
            }
            let hash = hash_text(&text);
            return Ok(Some(Payload {
                content: Content::Text(text),
                hash,
            }));
        }
    }

    if let Ok(image) = clipboard.get_image() {
        let width = image.width as u32;
        let height = image.height as u32;
        if width > 8192 || height > 8192 {
            return Ok(None);
        }
        if image.bytes.len() as u64 > max_image_mb * 1024 * 1024 {
            return Ok(None);
        }
        let rgba = image.bytes.to_vec();
        let hash = hash_image(width, height, &rgba);
        return Ok(Some(Payload {
            content: Content::Image {
                width,
                height,
                rgba,
            },
            hash,
        }));
    }

    Ok(None)
}
