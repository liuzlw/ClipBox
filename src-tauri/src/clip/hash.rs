use sha2::{Digest, Sha256};

pub fn hash_text(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"clipbox:text\0");
    hasher.update(text.as_bytes());
    hex(hasher.finalize())
}

pub fn hash_image(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"clipbox:image\0");
    hasher.update(width.to_le_bytes());
    hasher.update(height.to_le_bytes());
    hasher.update(rgba);
    hex(hasher.finalize())
}

pub fn hash_rich(text: &str, html: Option<&[u8]>, rtf: Option<&[u8]>) -> String {
    fn part(hasher: &mut Sha256, value: Option<&[u8]>) {
        match value {
            Some(bytes) => {
                hasher.update([1u8]);
                hasher.update((bytes.len() as u64).to_le_bytes());
                hasher.update(bytes);
            }
            None => hasher.update([0u8]),
        }
    }

    let mut hasher = Sha256::new();
    hasher.update(b"clipbox:rich\0");
    part(&mut hasher, Some(text.as_bytes()));
    part(&mut hasher, html);
    part(&mut hasher, rtf);
    hex(hasher.finalize())
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    use std::fmt::Write;

    let bytes = bytes.as_ref();
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").expect("writing to a String cannot fail");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_text_to_known_sha256() {
        assert_eq!(
            hash_text("hello"),
            "cc5a6375c61784ef72b5f14b9850f99bc2dea70d27a8ed1dea38894206fc27d5"
        );
    }

    #[test]
    fn image_hash_depends_on_pixels_and_size() {
        let pixels = vec![0u8; 4 * 2 * 2];
        assert_eq!(hash_image(2, 2, &pixels), hash_image(2, 2, &pixels));

        // 48 bytes fits both a 2x6 and a 3x4 RGBA image, so only the recorded
        // dimensions can tell the two hashes apart.
        let buf48 = vec![0u8; 48];
        assert_ne!(hash_image(2, 6, &buf48), hash_image(3, 4, &buf48));

        let mut changed = buf48.clone();
        changed[0] = 255;
        assert_ne!(hash_image(2, 6, &buf48), hash_image(2, 6, &changed));
    }

    #[test]
    fn rich_hash_is_deterministic_and_format_sensitive() {
        let html = b"<b>x</b>";
        let rtf = b"{\\rtf1 x}";
        let base = hash_rich("hello", Some(html), Some(rtf));

        assert_eq!(base, hash_rich("hello", Some(html), Some(rtf)));
        assert_ne!(base, hash_rich("hello", Some(b"<b>y</b>"), Some(rtf)));
        assert_ne!(base, hash_rich("hello", Some(html), None));
        assert_ne!(
            hash_rich("hello", None, None),
            hash_rich("hello", Some(b""), None)
        );
        assert_ne!(hash_rich("a", None, None), hash_rich("b", None, None));
    }
}
