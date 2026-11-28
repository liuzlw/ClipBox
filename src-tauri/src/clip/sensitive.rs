pub fn is_blacklisted(app: Option<&str>, blacklist: &[String]) -> bool {
    let Some(app) = app else {
        return false;
    };
    let app = app.to_ascii_lowercase();
    blacklist
        .iter()
        .any(|entry| entry.trim().eq_ignore_ascii_case(&app))
}

#[cfg(windows)]
pub fn windows_opt_out() -> bool {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::core::w;

    unsafe {
        let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let viewer_ignore = RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"));
        let include = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));

        if exclude != 0 && IsClipboardFormatAvailable(exclude).as_bool() {
            return true;
        }
        if viewer_ignore != 0 && IsClipboardFormatAvailable(viewer_ignore).as_bool() {
            return true;
        }
        if include != 0 && IsClipboardFormatAvailable(include).as_bool() {
            if OpenClipboard(None).is_ok() {
                let mut skip = false;
                if let Ok(handle) = GetClipboardData(include) {
                    let pointer = GlobalLock(HGLOBAL(handle.0));
                    if !pointer.is_null() {
                        skip = *(pointer as *const u32) == 0;
                        let _ = GlobalUnlock(HGLOBAL(handle.0));
                    }
                }
                let _ = CloseClipboard();
                return skip;
            }
        }
    }
    false
}

#[cfg(not(windows))]
pub fn windows_opt_out() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blacklist_is_case_insensitive_and_trims() {
        let list = vec!["1password.exe".to_string(), " bitwarden.exe ".to_string()];
        assert!(is_blacklisted(Some("1Password.exe"), &list));
        assert!(is_blacklisted(Some("Bitwarden.exe"), &list));
        assert!(!is_blacklisted(Some("chrome.exe"), &list));
        assert!(!is_blacklisted(None, &list));
    }
}
