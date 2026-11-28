use std::path::{Component, Path, PathBuf};

use crate::logging;

pub fn save_image(
    data_dir: &Path,
    hash: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(String, String), String> {
    if hash.is_empty() || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("无效的图片 hash".to_string());
    }
    let expected_len = width as usize * height as usize * 4;
    if rgba.len() != expected_len {
        return Err("图片数据长度不匹配".to_string());
    }
    if width == 0 || height == 0 {
        return Err("图片尺寸无效".to_string());
    }

    let images = data_dir.join("images");
    let thumbs = data_dir.join("thumbs");
    std::fs::create_dir_all(&images).map_err(|e| format!("创建图片目录失败: {e}"))?;
    std::fs::create_dir_all(&thumbs).map_err(|e| format!("创建缩略图目录失败: {e}"))?;

    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| "图片数据无效".to_string())?;
    let image_name = format!("{hash}.png");
    let image_path = images.join(&image_name);
    image
        .save(&image_path)
        .map_err(|e| format!("保存图片失败: {e}"))?;

    let thumb = image::DynamicImage::ImageRgba8(image).thumbnail(256, 256);
    let thumb_name = format!("{hash}.png");
    if let Err(e) = thumb.save(thumbs.join(&thumb_name)) {
        let _ = std::fs::remove_file(&image_path);
        return Err(format!("保存缩略图失败: {e}"));
    }

    Ok((
        format!("images/{image_name}"),
        format!("thumbs/{thumb_name}"),
    ))
}

fn safe_join(data_dir: &Path, relative: &str) -> Option<PathBuf> {
    let mut path = data_dir.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => path.push(part),
            _ => return None,
        }
    }
    Some(path)
}

pub fn load_rgba(data_dir: &Path, relative: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let path = safe_join(data_dir, relative).ok_or_else(|| "非法路径".to_string())?;
    let image = image::open(path)
        .map_err(|e| format!("读取图片失败: {e}"))?
        .to_rgba8();
    Ok((image.width(), image.height(), image.into_raw()))
}

pub fn remove(data_dir: &Path, relative: Option<&str>) {
    if let Some(relative) = relative {
        if let Some(path) = safe_join(data_dir, relative) {
            if let Err(error) = std::fs::remove_file(&path) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    logging::line(&format!("remove {} failed: {error}", path.display()));
                }
            }
        }
    }
}

pub fn disk_usage(data_dir: &Path) -> u64 {
    fn walk(path: &Path) -> u64 {
        let mut total = 0;
        let Ok(entries) = std::fs::read_dir(path) else {
            return 0;
        };
        for entry in entries.flatten() {
            let entry_path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            } else if file_type.is_dir() {
                total += walk(&entry_path);
            } else if let Ok(metadata) = entry.metadata() {
                total += metadata.len();
            }
        }
        total
    }
    walk(data_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_original_and_thumbnail_and_loads_back() {
        let dir = tempfile::tempdir().unwrap();
        let rgba = vec![255u8; 4 * 8 * 4];
        let (image_rel, thumb_rel) = save_image(dir.path(), "abc123", 8, 4, &rgba).unwrap();

        assert!(dir.path().join(&image_rel).exists());
        assert!(dir.path().join(&thumb_rel).exists());

        let thumb = image::open(dir.path().join(&thumb_rel)).unwrap();
        let ratio = thumb.width() as f32 / thumb.height() as f32;
        assert!(
            (ratio - 2.0).abs() < 0.01,
            "thumbnail aspect ratio should be 2:1, got {ratio}"
        );
        assert!(thumb.width().max(thumb.height()) <= 256);

        let (width, height, bytes) = load_rgba(dir.path(), &image_rel).unwrap();
        assert_eq!((width, height), (8, 4));
        assert_eq!(bytes.len(), rgba.len());

        remove(dir.path(), Some(&image_rel));
        assert!(!dir.path().join(image_rel).exists());
    }

    #[test]
    fn disk_usage_walks_directories() {
        let dir = tempfile::tempdir().unwrap();
        save_image(dir.path(), "ab", 2, 2, &[9u8; 16]).unwrap();
        assert!(disk_usage(dir.path()) > 0);
    }

    #[test]
    fn rejects_invalid_rgba_buffers_and_dims() {
        let dir = tempfile::tempdir().unwrap();
        // Short buffer.
        assert!(save_image(dir.path(), "ab", 4, 4, &[0u8; 10]).is_err());
        // Over-long buffer would otherwise be silently truncated by from_raw.
        assert!(save_image(dir.path(), "ab", 4, 4, &[0u8; 4 * 4 * 4 + 4]).is_err());
        // Zero dimensions.
        assert!(save_image(dir.path(), "ab", 0, 0, &[]).is_err());
        assert!(save_image(dir.path(), "ab", 0, 4, &[]).is_err());
    }

    #[test]
    fn rejects_invalid_hash() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save_image(dir.path(), "", 2, 2, &[0u8; 16]).is_err());
        assert!(save_image(dir.path(), "not-hex", 2, 2, &[0u8; 16]).is_err());
        assert!(save_image(dir.path(), "中文", 2, 2, &[0u8; 16]).is_err());
    }

    #[test]
    fn load_rgba_missing_file_errors() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_rgba(dir.path(), "images/missing.png").is_err());
    }

    #[test]
    fn remove_handles_none_and_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        remove(dir.path(), None);
        remove(dir.path(), Some("images/missing.png"));
        remove(dir.path(), Some("../outside.png"));
    }

    #[test]
    fn safe_join_rejects_unsafe_paths() {
        let dir = tempfile::tempdir().unwrap();
        assert!(safe_join(dir.path(), "../x").is_none());
        assert!(safe_join(dir.path(), "/etc/passwd").is_none());
        assert_eq!(
            safe_join(dir.path(), "images/a.png"),
            Some(dir.path().join("images/a.png"))
        );
    }

    #[test]
    fn disk_usage_empty_dir_is_zero() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(disk_usage(dir.path()), 0);
    }
}
