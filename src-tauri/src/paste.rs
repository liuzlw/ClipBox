use std::path::Path;

use crate::clip::hash::{hash_image, hash_text};
use crate::db::model::ItemDetail;
use crate::storage;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteResult {
    pub pasted: bool,
    pub reason: Option<String>,
}

pub fn write_to_clipboard(data_dir: &Path, detail: &ItemDetail) -> Result<String, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;
    if detail.base.kind == "text" {
        let text = detail.content.clone().unwrap_or_default();
        clipboard
            .set_text(text.clone())
            .map_err(|e| format!("写入剪贴板失败: {e}"))?;
        return Ok(hash_text(&text));
    }

    let relative = detail
        .image_path
        .as_deref()
        .ok_or_else(|| "图片文件缺失".to_string())?;
    let (width, height, rgba) = storage::load_rgba(data_dir, relative)?;
    clipboard
        .set_image(arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Owned(rgba.clone()),
        })
        .map_err(|e| format!("写入剪贴板失败: {e}"))?;
    Ok(hash_image(width, height, &rgba))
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
pub fn restore_foreground(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if hwnd != 0 {
        unsafe {
            let _ = SetForegroundWindow(HWND(hwnd as *mut _));
        }
    }
}

#[cfg(not(windows))]
pub fn restore_foreground(_hwnd: isize) {}

#[cfg(windows)]
pub fn send_paste() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
        VIRTUAL_KEY, VK_CONTROL, VK_V,
    };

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
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == 4 }
}

#[cfg(target_os = "macos")]
pub fn send_paste() -> bool {
    std::process::Command::new("osascript")
        .args([
            "-e",
            r#"tell application "System Events" to keystroke "v" using command down"#,
        ])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn send_paste() -> bool {
    false
}
