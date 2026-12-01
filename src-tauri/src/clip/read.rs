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

/// Why a clipboard event produced no payload, kept so the watcher can log a
/// precise diagnostic line instead of silently dropping the event.
pub enum ReadOutcome {
    Payload(Payload),
    Empty {
        text_error: Option<String>,
        image_error: Option<String>,
    },
    TextTooLarge {
        bytes: usize,
        limit: usize,
    },
    ImageTooLarge {
        width: u32,
        height: u32,
        limit: u32,
    },
}

pub const MAX_IMAGE_DIMENSION: u32 = 8192;

pub fn read(max_text_bytes: usize) -> Result<ReadOutcome, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;

    // Keep the probe errors: when neither text nor an image can be read they
    // are the only clue to why the clipboard event produced nothing (for
    // example an image stored in a format arboard does not decode).
    let text_result = clipboard.get_text();
    let text_error = text_result.as_ref().err().map(|e| e.to_string());
    if let Ok(text) = text_result {
        if !text.is_empty() {
            if text.len() > max_text_bytes {
                return Ok(ReadOutcome::TextTooLarge {
                    bytes: text.len(),
                    limit: max_text_bytes,
                });
            }
            let hash = hash_text(&text);
            return Ok(ReadOutcome::Payload(Payload {
                content: Content::Text(text),
                hash,
            }));
        }
    }

    let image_result = clipboard.get_image();
    let image_error = image_result.as_ref().err().map(|e| e.to_string());
    if let Ok(image) = image_result {
        let (Ok(width), Ok(height)) = (u32::try_from(image.width), u32::try_from(image.height))
        else {
            return Ok(ReadOutcome::Empty {
                text_error,
                image_error: Some(format!(
                    "image dimensions out of range: {}x{}",
                    image.width, image.height
                )),
            });
        };
        if width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
            return Ok(ReadOutcome::ImageTooLarge {
                width,
                height,
                limit: MAX_IMAGE_DIMENSION,
            });
        }
        let rgba = image.bytes.to_vec();
        let hash = hash_image(width, height, &rgba);
        return Ok(ReadOutcome::Payload(Payload {
            content: Content::Image {
                width,
                height,
                rgba,
            },
            hash,
        }));
    }

    Ok(ReadOutcome::Empty {
        text_error,
        image_error,
    })
}
