//! Rich clipboard formats (CF_HTML + RTF) for Windows.
//!
//! The canonical form stored in the database and hashed for own-write
//! suppression is the payload up to the format's logical end: `EndHTML` for
//! CF_HTML (falling back to the first NUL), and the first NUL for RTF. Writing
//! appends a single NUL so reading the same clipboard back yields identical
//! canonical bytes.

pub struct RichSnapshot {
    pub text: Option<String>,
    pub html: Option<Vec<u8>>,
    pub rtf: Option<Vec<u8>>,
}

pub fn canonical_html(raw: &[u8]) -> Vec<u8> {
    match end_html(raw) {
        Some((end, digits_end)) if end >= digits_end && end <= raw.len() => raw[..end].to_vec(),
        _ => truncate_at_nul(raw),
    }
}

pub fn canonical_rtf(raw: &[u8]) -> Vec<u8> {
    truncate_at_nul(raw)
}

fn truncate_at_nul(raw: &[u8]) -> Vec<u8> {
    match raw.iter().position(|byte| *byte == 0) {
        Some(end) => raw[..end].to_vec(),
        None => raw.to_vec(),
    }
}

/// Parses the `EndHTML:` offset from the ASCII CF_HTML header. Only the first
/// kilobyte is scanned; the fragment after it may contain arbitrary bytes.
/// Returns the offset and the position just past its digits, so callers can
/// reject values that point inside the header (for example a `0` sentinel).
fn end_html(raw: &[u8]) -> Option<(usize, usize)> {
    let window = &raw[..raw.len().min(1024)];
    let key = b"EndHTML:";
    let start = window.windows(key.len()).position(|part| part == key)?;
    let digits_start = start + key.len();
    let digits = &window[digits_start..];
    let mut value = 0usize;
    let mut count = 0usize;
    for byte in digits {
        if byte.is_ascii_digit() {
            value = value.checked_mul(10)?.checked_add((byte - b'0') as usize)?;
            count += 1;
        } else {
            break;
        }
    }
    (count > 0).then_some((value, digits_start + count))
}

#[cfg(windows)]
mod platform {
    use std::time::Duration;

    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
        OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
    };
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::core::{PCWSTR, w};

    use super::{RichSnapshot, canonical_html, canonical_rtf};

    pub fn read() -> Result<RichSnapshot, String> {
        // SAFETY: every successful OpenClipboard is balanced by CloseClipboard,
        // and every successful GlobalLock is released with GlobalUnlock while
        // the clipboard stays open.
        open_clipboard()?;
        let result = (|| -> Result<RichSnapshot, String> {
            let text = read_text()?;
            let html = read_format(w!("HTML Format"))
                .map(|raw| canonical_html(&raw))
                .filter(|bytes| !bytes.is_empty());
            let rtf = read_format(w!("Rich Text Format"))
                .map(|raw| canonical_rtf(&raw))
                .filter(|bytes| !bytes.is_empty());
            Ok(RichSnapshot { text, html, rtf })
        })();
        // SAFETY: the clipboard was opened above.
        let _ = unsafe { CloseClipboard() };
        result
    }

    pub fn write(text: &str, html: Option<&[u8]>, rtf: Option<&[u8]>) -> Result<(), String> {
        let text_bytes: Vec<u8> = text
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        // SAFETY: allocate every block first, then open the clipboard; each
        // successful SetClipboardData transfers ownership to the system.
        unsafe {
            let text_handle = alloc_copy(&text_bytes)?;
            let html_handle = match html {
                Some(bytes) => match alloc_copy(&with_nul(bytes)) {
                    Ok(handle) => Some(handle),
                    Err(error) => {
                        let _ = GlobalFree(Some(text_handle));
                        return Err(error);
                    }
                },
                None => None,
            };
            let rtf_handle = match rtf {
                Some(bytes) => match alloc_copy(&with_nul(bytes)) {
                    Ok(handle) => Some(handle),
                    Err(error) => {
                        let _ = GlobalFree(Some(text_handle));
                        if let Some(handle) = html_handle {
                            let _ = GlobalFree(Some(handle));
                        }
                        return Err(error);
                    }
                },
                None => None,
            };

            if let Err(error) = open_clipboard() {
                let _ = GlobalFree(Some(text_handle));
                if let Some(handle) = html_handle {
                    let _ = GlobalFree(Some(handle));
                }
                if let Some(handle) = rtf_handle {
                    let _ = GlobalFree(Some(handle));
                }
                return Err(error);
            }

            if let Err(error) = EmptyClipboard() {
                let _ = CloseClipboard();
                let _ = GlobalFree(Some(text_handle));
                if let Some(handle) = html_handle {
                    let _ = GlobalFree(Some(handle));
                }
                if let Some(handle) = rtf_handle {
                    let _ = GlobalFree(Some(handle));
                }
                return Err(format!("清空剪贴板失败: {error}"));
            }

            let mut result = Ok(());
            if SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(text_handle.0))).is_err() {
                let _ = GlobalFree(Some(text_handle));
                result = Err("写入剪贴板文本失败".to_string());
            }
            if let Some(handle) = html_handle {
                if SetClipboardData(register_format(w!("HTML Format")), Some(HANDLE(handle.0)))
                    .is_err()
                {
                    let _ = GlobalFree(Some(handle));
                    result = Err("写入剪贴板 HTML 失败".to_string());
                }
            }
            if let Some(handle) = rtf_handle {
                if SetClipboardData(
                    register_format(w!("Rich Text Format")),
                    Some(HANDLE(handle.0)),
                )
                .is_err()
                {
                    let _ = GlobalFree(Some(handle));
                    result = Err("写入剪贴板 RTF 失败".to_string());
                }
            }
            let _ = CloseClipboard();
            result
        }
    }

    fn with_nul(bytes: &[u8]) -> Vec<u8> {
        let mut data = bytes.to_vec();
        data.push(0);
        data
    }

    fn open_clipboard() -> Result<(), String> {
        // SAFETY: OpenClipboard with no owner window is safe to call; a null
        // result just means another process owns the clipboard right now.
        unsafe {
            for _ in 0..5 {
                if OpenClipboard(None).is_ok() {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        Err("打开剪贴板失败".to_string())
    }

    fn register_format(name: PCWSTR) -> u32 {
        // SAFETY: `name` is a static wide string.
        unsafe { RegisterClipboardFormatW(name) }
    }

    fn read_text() -> Result<Option<String>, String> {
        // SAFETY: the caller opened the clipboard; the returned global memory
        // is locked only while it is being copied.
        unsafe {
            let format = CF_UNICODETEXT.0 as u32;
            if IsClipboardFormatAvailable(format).is_err() {
                return Ok(None);
            }
            let handle =
                GetClipboardData(format).map_err(|e| format!("读取剪贴板文本失败: {e}"))?;
            let memory = HGLOBAL(handle.0);
            let size = GlobalSize(memory);
            if size < 2 {
                return Ok(None);
            }
            let pointer = GlobalLock(memory);
            if pointer.is_null() {
                return Err("锁定剪贴板文本失败".to_string());
            }
            // SAFETY: GlobalSize reported `size` readable bytes and the pointer
            // stays valid until GlobalUnlock.
            let units = std::slice::from_raw_parts(pointer as *const u16, size / 2);
            let end = units
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(units.len());
            let text = String::from_utf16_lossy(&units[..end]);
            let _ = GlobalUnlock(memory);
            Ok(Some(text))
        }
    }

    fn read_format(name: PCWSTR) -> Option<Vec<u8>> {
        // SAFETY: the caller opened the clipboard; the returned global memory
        // is locked only while it is being copied.
        unsafe {
            let format = register_format(name);
            if format == 0 || IsClipboardFormatAvailable(format).is_err() {
                return None;
            }
            let handle = GetClipboardData(format).ok()?;
            let memory = HGLOBAL(handle.0);
            let size = GlobalSize(memory);
            if size == 0 {
                return None;
            }
            let pointer = GlobalLock(memory);
            if pointer.is_null() {
                return None;
            }
            // SAFETY: GlobalSize reported `size` readable bytes and the pointer
            // stays valid until GlobalUnlock.
            let bytes = std::slice::from_raw_parts(pointer as *const u8, size).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    fn alloc_copy(bytes: &[u8]) -> Result<HGLOBAL, String> {
        // SAFETY: the handle is allocated moveable, locked for the copy, and
        // unlocked before it is returned to the caller.
        unsafe {
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len())
                .map_err(|e| format!("分配剪贴板内存失败: {e}"))?;
            let pointer = GlobalLock(handle);
            if pointer.is_null() {
                let _ = GlobalFree(Some(handle));
                return Err("锁定剪贴板内存失败".to_string());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer as *mut u8, bytes.len());
            let _ = GlobalUnlock(handle);
            Ok(handle)
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::RichSnapshot;

    pub fn read() -> Result<RichSnapshot, String> {
        Ok(RichSnapshot {
            text: None,
            html: None,
            rtf: None,
        })
    }

    pub fn write(text: &str, _html: Option<&[u8]>, _rtf: Option<&[u8]>) -> Result<(), String> {
        let mut clipboard =
            arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;
        clipboard
            .set_text(text.to_string())
            .map_err(|e| format!("写入剪贴板失败: {e}"))
    }
}

pub use platform::{read, write};

#[cfg(test)]
mod tests {
    use super::*;

    fn patch_number(data: &mut [u8], key: &str, value: usize) {
        let text = String::from_utf8_lossy(data).to_string();
        let start = text.find(&format!("{key}:")).unwrap() + key.len() + 1;
        data[start..start + 10].copy_from_slice(format!("{value:010}").as_bytes());
    }

    #[test]
    fn canonical_html_uses_endhtml_and_drops_padding() {
        let fragment = "<html><body><b>x</b></body></html>";
        let mut raw = Vec::new();
        raw.extend_from_slice(
            b"Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n",
        );
        let frag_start = raw.len();
        raw.extend_from_slice(fragment.as_bytes());
        let end = raw.len();
        raw.push(0);
        raw.extend_from_slice(b"padding");
        patch_number(&mut raw, "StartHTML", 0);
        patch_number(&mut raw, "EndHTML", end);
        patch_number(&mut raw, "StartFragment", frag_start);
        patch_number(&mut raw, "EndFragment", end);

        let canonical = canonical_html(&raw);

        assert_eq!(canonical, &raw[..end]);
        assert!(canonical.len() < raw.len());
    }

    #[test]
    fn canonical_html_falls_back_to_first_nul() {
        let raw = b"no-header<b>x</b>\0padding";
        assert_eq!(canonical_html(raw), b"no-header<b>x</b>");
    }

    #[test]
    fn canonical_html_rejects_placeholder_endhtml() {
        let raw = b"Version:0.9\r\nEndHTML:0000000000\r\n<html>x</html>\0padding";
        assert_eq!(
            canonical_html(raw),
            b"Version:0.9\r\nEndHTML:0000000000\r\n<html>x</html>"
        );
    }

    #[test]
    fn canonical_html_rejects_endhtml_inside_header() {
        let raw = b"Version:0.9\r\nEndHTML:0000000008\r\n<html>x</html>\0padding";
        assert_eq!(
            canonical_html(raw),
            b"Version:0.9\r\nEndHTML:0000000008\r\n<html>x</html>"
        );
    }

    #[test]
    fn canonical_html_rejects_out_of_range_endhtml() {
        let raw = b"Version:0.9\r\nEndHTML:0000009999\r\n<html>x</html>\0padding";
        assert_eq!(
            canonical_html(raw),
            b"Version:0.9\r\nEndHTML:0000009999\r\n<html>x</html>"
        );
    }

    #[test]
    fn canonical_html_is_stable_across_write_and_read() {
        for raw in [
            &b"no-header<b>x</b>\0padding"[..],
            &b"Version:0.9\r\nEndHTML:0000000030\r\n<b>x</b>\0padding"[..],
        ] {
            let canonical = canonical_html(raw);
            let mut written = canonical.clone();
            written.push(0);
            assert_eq!(canonical_html(&written), canonical);
        }
    }

    #[test]
    fn canonical_rtf_is_stable_across_write_and_read() {
        let canonical = canonical_rtf(b"{\\rtf1 x}\0padding");
        let mut written = canonical.clone();
        written.push(0);
        assert_eq!(canonical_rtf(&written), canonical);
    }

    #[test]
    fn canonical_rtf_stops_at_first_nul() {
        assert_eq!(canonical_rtf(b"{\\rtf1 x}\0\0"), b"{\\rtf1 x}");
        assert_eq!(canonical_rtf(b"{\\rtf1 x}"), b"{\\rtf1 x}");
    }
}
