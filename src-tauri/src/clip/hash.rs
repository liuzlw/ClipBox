use sha2::{Digest, Sha256};

pub fn hash_text(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hex(hasher.finalize())
}

pub fn hash_image(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(width.to_le_bytes());
    hasher.update(height.to_le_bytes());
    hasher.update(rgba);
    hex(hasher.finalize())
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_text_to_known_sha256() {
        assert_eq!(
            hash_text("hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn image_hash_depends_on_pixels_and_size() {
        let pixels = vec![0u8; 4 * 2 * 2];
        assert_eq!(hash_image(2, 2, &pixels), hash_image(2, 2, &pixels));
        assert_ne!(hash_image(2, 2, &pixels), hash_image(2, 1, &pixels[..8]));
        let mut changed = pixels.clone();
        changed[0] = 255;
        assert_ne!(hash_image(2, 2, &pixels), hash_image(2, 2, &changed));
    }
}
