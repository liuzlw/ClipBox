use std::path::Path;

pub fn save_image(
    data_dir: &Path,
    hash: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(String, String), String> {
    let images = data_dir.join("images");
    let thumbs = data_dir.join("thumbs");
    std::fs::create_dir_all(&images).map_err(|e| format!("创建图片目录失败: {e}"))?;
    std::fs::create_dir_all(&thumbs).map_err(|e| format!("创建缩略图目录失败: {e}"))?;

    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| "图片数据无效".to_string())?;
    let image_name = format!("{hash}.png");
    image
        .save(images.join(&image_name))
        .map_err(|e| format!("保存图片失败: {e}"))?;

    let thumb = image::imageops::thumbnail(&image, 256, 256);
    let thumb_name = format!("{hash}.png");
    thumb
        .save(thumbs.join(&thumb_name))
        .map_err(|e| format!("保存缩略图失败: {e}"))?;

    Ok((
        format!("images/{image_name}"),
        format!("thumbs/{thumb_name}"),
    ))
}

pub fn load_rgba(data_dir: &Path, relative: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let image = image::open(data_dir.join(relative))
        .map_err(|e| format!("读取图片失败: {e}"))?
        .to_rgba8();
    Ok((image.width(), image.height(), image.into_raw()))
}

pub fn remove(data_dir: &Path, relative: Option<&str>) {
    if let Some(relative) = relative {
        let _ = std::fs::remove_file(data_dir.join(relative));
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
            if entry_path.is_dir() {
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
        assert!(thumb.width() <= 256 && thumb.height() <= 256);

        let (width, height, bytes) = load_rgba(dir.path(), &image_rel).unwrap();
        assert_eq!((width, height), (8, 4));
        assert_eq!(bytes.len(), rgba.len());

        remove(dir.path(), Some(&image_rel));
        assert!(!dir.path().join(image_rel).exists());
    }

    #[test]
    fn disk_usage_walks_directories() {
        let dir = tempfile::tempdir().unwrap();
        save_image(dir.path(), "x", 2, 2, &[9u8; 16]).unwrap();
        assert!(disk_usage(dir.path()) > 0);
    }
}
