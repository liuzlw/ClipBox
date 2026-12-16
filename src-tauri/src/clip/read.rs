use crate::clip::hash::{hash_image, hash_rich, hash_text};

pub enum Content {
    Text(String),
    Rich {
        text: String,
        html: Option<Vec<u8>>,
        rtf: Option<Vec<u8>>,
    },
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
}

pub struct Payload {
    pub content: Content,
    /// Identity key used by the history table (plain text for text items).
    pub dedupe_hash: String,
    /// Hash of the exact clipboard payload, used for own-write suppression.
    pub own_write_hash: String,
}

pub const MAX_RICH_BYTES: usize = 16 * 1024 * 1024;

/// Largest plain-text payload accepted from the clipboard, in UTF-8 bytes.
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;

/// Chooses between a rich and a plain text payload. Empty or over-limit rich
/// formats degrade to plain text so the item is never lost.
pub fn text_content(text: String, html: Option<Vec<u8>>, rtf: Option<Vec<u8>>) -> Content {
    let html = html.filter(|bytes| !bytes.is_empty());
    let rtf = rtf.filter(|bytes| !bytes.is_empty());
    let rich_bytes = html.as_ref().map_or(0, Vec::len) + rtf.as_ref().map_or(0, Vec::len);
    if (html.is_some() || rtf.is_some()) && rich_bytes <= MAX_RICH_BYTES {
        Content::Rich { text, html, rtf }
    } else {
        Content::Text(text)
    }
}

fn payload_for(content: Content) -> Payload {
    let (dedupe_hash, own_write_hash) = match &content {
        Content::Text(text) => {
            let hash = hash_text(text);
            (hash.clone(), hash)
        }
        Content::Rich { text, html, rtf } => (
            hash_text(text),
            hash_rich(text, html.as_deref(), rtf.as_deref()),
        ),
        Content::Image {
            width,
            height,
            rgba,
        } => {
            let hash = hash_image(*width, *height, rgba);
            (hash.clone(), hash)
        }
    };
    Payload {
        content,
        dedupe_hash,
        own_write_hash,
    }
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

#[cfg(windows)]
fn image_payload(width: u32, height: u32, rgba: Vec<u8>) -> ReadOutcome {
    if width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return ReadOutcome::ImageTooLarge {
            width,
            height,
            limit: MAX_IMAGE_DIMENSION,
        };
    }
    ReadOutcome::Payload(payload_for(Content::Image {
        width,
        height,
        rgba,
    }))
}

pub fn read(max_text_bytes: usize) -> Result<ReadOutcome, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;
    let mut text_error = None;

    #[cfg(windows)]
    match crate::clip::rich::read() {
        Ok(snapshot) => {
            if let Some(text) = snapshot.text.filter(|text| !text.is_empty()) {
                if text.len() > max_text_bytes {
                    return Ok(ReadOutcome::TextTooLarge {
                        bytes: text.len(),
                        limit: max_text_bytes,
                    });
                }
                return Ok(ReadOutcome::Payload(payload_for(text_content(
                    text,
                    snapshot.html,
                    snapshot.rtf,
                ))));
            }
        }
        Err(error) => {
            crate::logging::line(&format!("rich clipboard read failed: {error}"));
            let (outcome, error) = arboard_text_outcome(&mut clipboard, max_text_bytes);
            text_error = error;
            if let Some(outcome) = outcome {
                return Ok(outcome);
            }
        }
    }

    #[cfg(not(windows))]
    {
        let (outcome, error) = arboard_text_outcome(&mut clipboard, max_text_bytes);
        text_error = error;
        if let Some(outcome) = outcome {
            return Ok(outcome);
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
        return Ok(ReadOutcome::Payload(payload_for(Content::Image {
            width,
            height,
            rgba,
        })));
    }

    // Arboard 3.7 cannot decode the CF_DIBV5 layout produced by PixPin (and
    // similar tools). Fall back to reading the raw format ourselves.
    #[cfg(windows)]
    {
        match crate::clip::dibv5::read() {
            Ok(Some(image)) => {
                return Ok(image_payload(image.width, image.height, image.rgba));
            }
            Ok(None) => {}
            Err(fallback_error) => {
                return Ok(ReadOutcome::Empty {
                    text_error,
                    image_error: Some(match image_error {
                        Some(error) => format!("{error}; dibv5 fallback: {fallback_error}"),
                        None => format!("dibv5 fallback: {fallback_error}"),
                    }),
                });
            }
        }
    }

    Ok(ReadOutcome::Empty {
        text_error,
        image_error,
    })
}

fn arboard_text_outcome(
    clipboard: &mut arboard::Clipboard,
    max_text_bytes: usize,
) -> (Option<ReadOutcome>, Option<String>) {
    let text_result = clipboard.get_text();
    let text_error = text_result.as_ref().err().map(|e| e.to_string());
    let outcome = match text_result {
        Ok(text) if !text.is_empty() => {
            if text.len() > max_text_bytes {
                Some(ReadOutcome::TextTooLarge {
                    bytes: text.len(),
                    limit: max_text_bytes,
                })
            } else {
                Some(ReadOutcome::Payload(payload_for(Content::Text(text))))
            }
        }
        _ => None,
    };
    (outcome, text_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn fallback_image_respects_dimension_limit() {
        let outcome = image_payload(MAX_IMAGE_DIMENSION + 1, 1, vec![0; 4]);

        assert!(matches!(outcome, ReadOutcome::ImageTooLarge { .. }));
    }

    #[test]
    fn text_content_uses_rich_within_limit() {
        let content = text_content(
            "hello".into(),
            Some(b"<b>hello</b>".to_vec()),
            Some(b"{\\rtf1 hello}".to_vec()),
        );
        assert!(matches!(content, Content::Rich { .. }));
    }

    #[test]
    fn text_content_falls_back_when_rich_too_large() {
        let content = text_content(
            "hello".into(),
            Some(vec![0u8; 16 * 1024 * 1024]),
            Some(vec![0u8; 1]),
        );
        assert!(matches!(content, Content::Text(text) if text == "hello"));
    }

    #[test]
    fn text_content_stays_plain_without_rich_formats() {
        assert!(matches!(
            text_content("hello".into(), None, None),
            Content::Text(_)
        ));
    }

    #[test]
    fn text_content_ignores_empty_rich_formats() {
        assert!(matches!(
            text_content("hello".into(), Some(Vec::new()), None),
            Content::Text(_)
        ));
        assert!(matches!(
            text_content("hello".into(), Some(Vec::new()), Some(Vec::new())),
            Content::Text(_)
        ));
    }

    #[test]
    fn text_content_accepts_rich_at_exact_limit() {
        let content = text_content("hello".into(), Some(vec![0u8; MAX_RICH_BYTES]), None);
        assert!(matches!(content, Content::Rich { .. }));
    }
}
