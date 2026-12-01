//! CF_DIBV5 fallback for screenshots that `arboard` cannot decode.
//!
//! Some producers (PixPin, for example) store the colour masks inside the
//! 124-byte BITMAPV5HEADER and write no extra post-header mask block. Arboard
//! normalizes such images to `BI_BITFIELDS`, but `image`'s BMP decoder then
//! skips 12 bytes it assumes follow the header, shifting the pixel data and
//! failing with `UnexpectedEof`. This module reads the raw CF_DIBV5 payload
//! and re-lays it out the way the decoder expects, without changing pixels.

use std::io::Cursor;
use std::time::Duration;

use image::ImageDecoder;
use image::codecs::bmp::BmpDecoder;
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

pub const CF_DIBV5: u32 = 17;
const DIBV5_HEADER_SIZE: usize = 124;
const BITFIELDS_MASK_BYTES: usize = 12;
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn read() -> Result<Option<Image>, String> {
    let Some(data) = read_clipboard_dibv5()? else {
        return Ok(None);
    };
    let normalized = normalize_dibv5(&data)?;
    decode_dibv5(&normalized).map(Some)
}

fn read_clipboard_dibv5() -> Result<Option<Vec<u8>>, String> {
    // SAFETY: the clipboard is opened at most once and every successful
    // OpenClipboard is balanced by CloseClipboard before returning. Every
    // successful GlobalLock is released with GlobalUnlock while the clipboard
    // stays open, so the copied bytes cannot change underneath us.
    unsafe {
        if IsClipboardFormatAvailable(CF_DIBV5).is_err() {
            return Ok(None);
        }

        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !opened {
            return Err("打开剪贴板失败".into());
        }

        let result = (|| -> Result<Vec<u8>, String> {
            let handle =
                GetClipboardData(CF_DIBV5).map_err(|e| format!("读取 CF_DIBV5 失败: {e}"))?;
            let memory = HGLOBAL(handle.0);
            let size = GlobalSize(memory);
            if size == 0 {
                return Err("CF_DIBV5 数据为空".into());
            }
            let pointer = GlobalLock(memory);
            if pointer.is_null() {
                return Err("锁定 CF_DIBV5 数据失败".into());
            }
            // SAFETY: GlobalSize reported `size` readable bytes and GlobalLock
            // returned a non-null pointer that stays valid until GlobalUnlock.
            let bytes = std::slice::from_raw_parts(pointer as *const u8, size).to_vec();
            let _ = GlobalUnlock(memory);
            Ok(bytes)
        })();

        let _ = CloseClipboard();
        result.map(Some)
    }
}

fn read_u16(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(data[offset..offset + 2].try_into().expect("checked length"))
}

fn read_u32(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().expect("checked length"))
}

fn read_i32(data: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(data[offset..offset + 4].try_into().expect("checked length"))
}

/// Rewrites a CF_DIBV5 payload into the layout `image`'s BMP decoder expects:
/// a `BI_BITFIELDS` header with a 12-byte mask block after it. Pixels keep
/// their original offset, so the decoded image is not shifted.
pub(crate) fn normalize_dibv5(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < DIBV5_HEADER_SIZE {
        return Err(format!("DIBV5 数据过短: {} 字节", data.len()));
    }
    let header_size = read_u32(data, 0) as usize;
    if header_size != DIBV5_HEADER_SIZE {
        return Err(format!("不支持的 DIBV5 头大小: {header_size}"));
    }
    let width = read_i32(data, 4);
    let height = read_i32(data, 8);
    let bit_count = read_u16(data, 14);
    let compression = read_u32(data, 16);

    if width <= 0 || height == 0 {
        return Err(format!("无效的图片尺寸: {width}x{height}"));
    }
    if bit_count != 32 {
        return Err(format!("暂不支持的位深: {bit_count}"));
    }

    let pixel_bytes = (width as usize)
        .checked_mul(height.unsigned_abs() as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "图片尺寸溢出".to_string())?;
    let without_masks = DIBV5_HEADER_SIZE + pixel_bytes;
    let with_masks = without_masks + BITFIELDS_MASK_BYTES;

    if data.len() < without_masks {
        return Err(format!(
            "DIBV5 像素数据不完整: {} < {without_masks}",
            data.len()
        ));
    }

    let mut out = Vec::with_capacity(with_masks);
    out.extend_from_slice(&data[..DIBV5_HEADER_SIZE]);

    match compression {
        BI_RGB => out[16..20].copy_from_slice(&BI_BITFIELDS.to_le_bytes()),
        BI_BITFIELDS => {}
        other => return Err(format!("不支持的 DIBV5 压缩方式: {other}")),
    }

    // V5 masks live in the 124-byte header. PixPin leaves the RGB masks zero
    // and only sets the alpha mask, so fill the defaults when needed.
    if read_u32(data, 40) == 0 && read_u32(data, 44) == 0 && read_u32(data, 48) == 0 {
        out[40..44].copy_from_slice(&0x00ff_0000u32.to_le_bytes());
        out[44..48].copy_from_slice(&0x0000_ff00u32.to_le_bytes());
        out[48..52].copy_from_slice(&0x0000_00ffu32.to_le_bytes());
    }

    // `image`'s BMP decoder always skips 12 bytes after a V5 BITFIELDS header.
    // V5 producers do not write that block, so insert it here; pixels keep
    // their original offset. Any bytes after the pixels are allocator padding.
    out.extend_from_slice(&[0u8; BITFIELDS_MASK_BYTES]);
    out.extend_from_slice(&data[DIBV5_HEADER_SIZE..without_masks]);
    Ok(out)
}

fn decode_dibv5(data: &[u8]) -> Result<Image, String> {
    let decoder = BmpDecoder::new_without_file_header(Cursor::new(data))
        .map_err(|e| format!("DIBV5 解码失败: {e}"))?;
    let (width, height) = decoder.dimensions();
    let rgba = image::DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("DIBV5 解码失败: {e}"))?
        .into_rgba8()
        .into_raw();
    Ok(Image {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dibv5(
        width: i32,
        height: i32,
        compression: u32,
        rgb_masks: (u32, u32, u32),
        alpha_mask: u32,
        with_mask_block: bool,
        pixels: &[[u8; 4]],
    ) -> Vec<u8> {
        let mut data = vec![0u8; DIBV5_HEADER_SIZE];
        data[0..4].copy_from_slice(&(DIBV5_HEADER_SIZE as u32).to_le_bytes());
        data[4..8].copy_from_slice(&width.to_le_bytes());
        data[8..12].copy_from_slice(&height.to_le_bytes());
        data[12..14].copy_from_slice(&1u16.to_le_bytes());
        data[14..16].copy_from_slice(&32u16.to_le_bytes());
        data[16..20].copy_from_slice(&compression.to_le_bytes());
        data[40..44].copy_from_slice(&rgb_masks.0.to_le_bytes());
        data[44..48].copy_from_slice(&rgb_masks.1.to_le_bytes());
        data[48..52].copy_from_slice(&rgb_masks.2.to_le_bytes());
        data[52..56].copy_from_slice(&alpha_mask.to_le_bytes());
        data[56..60].copy_from_slice(&0x5769_6e20u32.to_le_bytes());
        if with_mask_block {
            data.extend_from_slice(&[0u8; BITFIELDS_MASK_BYTES]);
        }
        for pixel in pixels {
            data.extend_from_slice(pixel);
        }
        data
    }

    fn two_pixels() -> [[u8; 4]; 2] {
        // BMP stores BGRA; the decoder must return RGBA.
        [[10, 20, 30, 40], [50, 60, 70, 80]]
    }

    #[test]
    fn pixpin_bi_rgb_without_mask_block_decodes() {
        let data = dibv5(2, -1, BI_RGB, (0, 0, 0), 0xff00_0000, false, &two_pixels());

        let normalized = normalize_dibv5(&data).unwrap();
        assert_eq!(
            u32::from_le_bytes(normalized[16..20].try_into().unwrap()),
            BI_BITFIELDS
        );
        assert_eq!(normalized.len(), DIBV5_HEADER_SIZE + 12 + 2 * 4);

        let image = decode_dibv5(&normalized).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.rgba, vec![30, 20, 10, 40, 70, 60, 50, 80]);
    }

    #[test]
    fn bitfields_without_mask_block_gets_padding() {
        let data = dibv5(
            2,
            -1,
            BI_BITFIELDS,
            (0x00ff_0000, 0x0000_ff00, 0x0000_00ff),
            0xff00_0000,
            false,
            &two_pixels(),
        );

        let normalized = normalize_dibv5(&data).unwrap();
        assert_eq!(normalized.len(), DIBV5_HEADER_SIZE + 12 + 2 * 4);

        let image = decode_dibv5(&normalized).unwrap();
        assert_eq!(image.rgba, vec![30, 20, 10, 40, 70, 60, 50, 80]);
    }

    #[test]
    fn trailing_allocation_padding_is_ignored() {
        // GlobalSize may report allocator padding after the pixels. V5 masks
        // live in the header, so trailing bytes must never be mistaken for a
        // post-header mask block.
        let mut data = dibv5(
            2,
            -1,
            BI_BITFIELDS,
            (0x00ff_0000, 0x0000_ff00, 0x0000_00ff),
            0xff00_0000,
            false,
            &two_pixels(),
        );
        data.extend_from_slice(&[0xaa; 12]);

        let normalized = normalize_dibv5(&data).unwrap();
        assert_eq!(normalized.len(), DIBV5_HEADER_SIZE + 12 + 2 * 4);
        assert_eq!(
            &normalized[DIBV5_HEADER_SIZE + 12..],
            &data[DIBV5_HEADER_SIZE..DIBV5_HEADER_SIZE + 8]
        );
    }

    #[test]
    fn unexpected_header_size_is_rejected() {
        let mut data = dibv5(2, -1, BI_RGB, (0, 0, 0), 0xff00_0000, false, &two_pixels());
        data[0..4].copy_from_slice(&40u32.to_le_bytes());

        assert!(normalize_dibv5(&data).is_err());
    }

    #[test]
    fn truncated_pixels_are_rejected() {
        let mut data = dibv5(2, -1, BI_RGB, (0, 0, 0), 0xff00_0000, false, &two_pixels());
        data.truncate(data.len() - 1);

        assert!(normalize_dibv5(&data).is_err());
    }

    #[test]
    fn unsupported_bit_depth_is_rejected() {
        let mut data = dibv5(2, -1, BI_RGB, (0, 0, 0), 0xff00_0000, false, &two_pixels());
        data[14..16].copy_from_slice(&24u16.to_le_bytes());

        assert!(normalize_dibv5(&data).is_err());
    }
}
