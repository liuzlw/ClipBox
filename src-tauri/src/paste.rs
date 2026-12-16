use std::path::Path;

use crate::clip::hash::{hash_image, hash_rich, hash_text};
use crate::db::model::{ItemDetail, ItemRich};
use crate::storage;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteResult {
    pub pasted: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Prepared {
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

#[derive(Debug, Clone)]
pub struct PreparedClipboard {
    pub payload: Prepared,
    pub hash: String,
}

/// Validates an item and computes its content hash without touching the
/// clipboard, so callers can remember the own-write hash before mutating it.
pub fn prepare(
    data_dir: &Path,
    detail: &ItemDetail,
    rich: &ItemRich,
) -> Result<PreparedClipboard, String> {
    if detail.base.kind == "text" {
        let text = detail
            .content
            .clone()
            .ok_or_else(|| "文本内容缺失".to_string())?;
        let html = rich.html.clone().filter(|bytes| !bytes.is_empty());
        let rtf = rich.rtf.clone().filter(|bytes| !bytes.is_empty());
        if html.is_some() || rtf.is_some() {
            let hash = hash_rich(&text, html.as_deref(), rtf.as_deref());
            return Ok(PreparedClipboard {
                payload: Prepared::Rich { text, html, rtf },
                hash,
            });
        }
        let hash = hash_text(&text);
        return Ok(PreparedClipboard {
            payload: Prepared::Text(text),
            hash,
        });
    }

    let relative = detail
        .image_path
        .as_deref()
        .ok_or_else(|| "图片文件缺失".to_string())?;
    let (width, height, rgba) = storage::load_rgba(data_dir, relative)?;
    let hash = hash_image(width, height, &rgba);
    Ok(PreparedClipboard {
        payload: Prepared::Image {
            width,
            height,
            rgba,
        },
        hash,
    })
}

/// Builds a text payload whose hash is recorded for own-write suppression.
pub fn prepare_text(text: String) -> PreparedClipboard {
    let hash = hash_text(&text);
    PreparedClipboard {
        payload: Prepared::Text(text),
        hash,
    }
}

pub fn write(prepared: PreparedClipboard) -> Result<(), String> {
    #[cfg(windows)]
    if let Prepared::Rich { text, html, rtf } = &prepared.payload {
        return crate::clip::rich::write(text, html.as_deref(), rtf.as_deref());
    }

    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;
    match prepared.payload {
        Prepared::Text(text) => {
            clipboard
                .set_text(text)
                .map_err(|e| format!("写入剪贴板失败: {e}"))?;
        }
        Prepared::Rich { text, .. } => {
            clipboard
                .set_text(text)
                .map_err(|e| format!("写入剪贴板失败: {e}"))?;
        }
        Prepared::Image {
            width,
            height,
            rgba,
        } => {
            clipboard
                .set_image(arboard::ImageData {
                    width: width as usize,
                    height: height as usize,
                    bytes: std::borrow::Cow::Owned(rgba),
                })
                .map_err(|e| format!("写入剪贴板失败: {e}"))?;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn current_foreground() -> isize {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe { GetForegroundWindow().0 as isize }
}

#[cfg(not(windows))]
pub fn current_foreground() -> isize {
    0
}

#[cfg(windows)]
pub fn restore_foreground(hwnd: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if hwnd == 0 {
        return false;
    }
    unsafe { SetForegroundWindow(HWND(hwnd as *mut _)).as_bool() }
}

#[cfg(not(windows))]
pub fn restore_foreground(_hwnd: isize) -> bool {
    false
}

#[cfg(windows)]
pub fn send_paste() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
        KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
        VK_V,
    };

    // Bail out if the user is mid-chord: injecting now would combine with the
    // physical modifier and may trigger an unintended shortcut.
    const MODIFIERS: [VIRTUAL_KEY; 5] = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];
    for vk in MODIFIERS {
        if unsafe { GetAsyncKeyState(vk.0 as i32) } < 0 {
            return false;
        }
    }

    fn key(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    let inputs = [
        key(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        key(VK_V, KEYBD_EVENT_FLAGS(0)),
        key(VK_V, KEYEVENTF_KEYUP),
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    // `== 4` means all four events were inserted into the input stream; it does
    // not mean the target application handled the paste.
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == 4 }
}

#[cfg(target_os = "macos")]
pub fn send_paste() -> bool {
    use std::process::{Command, Stdio};

    Command::new("/usr/bin/osascript")
        .args([
            "-e",
            r#"tell application "System Events" to key code 9 using command down"#,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn send_paste() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::model::ItemPreview;

    fn detail(kind: &str, content: Option<&str>, image_path: Option<&str>) -> ItemDetail {
        ItemDetail {
            base: ItemPreview {
                id: 1,
                kind: kind.to_string(),
                preview: String::new(),
                thumb_path: None,
                source_app: None,
                source_title: None,
                width: None,
                height: None,
                size_bytes: None,
                pinned: false,
                topped: false,
                created_at: 0,
                updated_at: 0,
            },
            content: content.map(str::to_string),
            image_path: image_path.map(str::to_string),
        }
    }

    #[test]
    fn prepares_text_with_matching_hash() {
        let dir = tempfile::tempdir().unwrap();
        let prepared = prepare(
            dir.path(),
            &detail("text", Some("hello"), None),
            &ItemRich::default(),
        )
        .unwrap();

        match prepared.payload {
            Prepared::Text(text) => assert_eq!(text, "hello"),
            _ => panic!("expected text payload"),
        }
        assert_eq!(prepared.hash, hash_text("hello"));
    }

    #[test]
    fn rejects_text_without_content() {
        let dir = tempfile::tempdir().unwrap();
        let err = prepare(
            dir.path(),
            &detail("text", None, None),
            &ItemRich::default(),
        )
        .unwrap_err();
        assert_eq!(err, "文本内容缺失");
    }

    #[test]
    fn prepares_image_with_dims_and_hash() {
        let dir = tempfile::tempdir().unwrap();
        let rgba = vec![7u8; 8 * 4 * 4];
        let (image_rel, thumb_rel) = storage::save_image(dir.path(), "abcd", 8, 4, &rgba).unwrap();
        let mut item = detail("image", None, Some(&image_rel));
        item.base.thumb_path = Some(thumb_rel);

        let prepared = prepare(dir.path(), &item, &ItemRich::default()).unwrap();
        match prepared.payload {
            Prepared::Image {
                width,
                height,
                rgba,
            } => {
                assert_eq!((width, height), (8, 4));
                assert_eq!(rgba, vec![7u8; 8 * 4 * 4]);
            }
            _ => panic!("expected image payload"),
        }
        assert_eq!(prepared.hash, hash_image(8, 4, &rgba));
    }

    #[test]
    fn rejects_image_without_path() {
        let dir = tempfile::tempdir().unwrap();
        let err = prepare(
            dir.path(),
            &detail("image", None, None),
            &ItemRich::default(),
        )
        .unwrap_err();
        assert_eq!(err, "图片文件缺失");
    }

    #[test]
    fn prepare_text_hashes_the_merged_payload() {
        let prepared = prepare_text("A\nB".to_string());
        match prepared.payload {
            Prepared::Text(text) => assert_eq!(text, "A\nB"),
            _ => panic!("expected text payload"),
        }
        assert_eq!(prepared.hash, hash_text("A\nB"));
    }

    #[test]
    fn prepare_rich_text_uses_hash_rich() {
        let dir = tempfile::tempdir().unwrap();
        let detail = detail("text", Some("hello"), None);
        let html = b"<b>hello</b>".to_vec();
        let rtf = b"{\\rtf1 hello}".to_vec();
        let rich = ItemRich {
            html: Some(html.clone()),
            rtf: Some(rtf.clone()),
        };

        let prepared = prepare(dir.path(), &detail, &rich).unwrap();

        match &prepared.payload {
            Prepared::Rich {
                text,
                html: h,
                rtf: r,
            } => {
                assert_eq!(text, "hello");
                assert_eq!(h.as_ref(), Some(&html));
                assert_eq!(r.as_ref(), Some(&rtf));
            }
            _ => panic!("expected rich payload"),
        }
        assert_eq!(prepared.hash, hash_rich("hello", Some(&html), Some(&rtf)));
    }

    #[test]
    fn prepare_plain_text_without_rich_formats_keeps_text_hash() {
        let dir = tempfile::tempdir().unwrap();
        let prepared = prepare(
            dir.path(),
            &detail("text", Some("hello"), None),
            &ItemRich::default(),
        )
        .unwrap();
        assert!(matches!(prepared.payload, Prepared::Text(_)));
        assert_eq!(prepared.hash, hash_text("hello"));
    }

    #[test]
    fn prepare_ignores_empty_rich_formats() {
        let dir = tempfile::tempdir().unwrap();
        let rich = ItemRich {
            html: Some(Vec::new()),
            rtf: Some(Vec::new()),
        };
        let prepared = prepare(dir.path(), &detail("text", Some("hello"), None), &rich).unwrap();
        assert!(matches!(prepared.payload, Prepared::Text(_)));
        assert_eq!(prepared.hash, hash_text("hello"));
    }
}
