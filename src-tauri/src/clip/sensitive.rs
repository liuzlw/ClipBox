pub fn is_blacklisted(app: Option<&str>, blacklist: &[String]) -> bool {
    let Some(app) = app else {
        return false;
    };
    blacklist
        .iter()
        .any(|entry| entry.trim().eq_ignore_ascii_case(app))
}

#[cfg(windows)]
pub fn windows_opt_out() -> bool {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::core::w;

    // SAFETY: These clipboard calls run on the single monitor thread. Every
    // successful OpenClipboard is balanced by CloseClipboard before returning,
    // and every successful GlobalLock is released with GlobalUnlock while the
    // clipboard stays open, so the locked contents cannot change underneath us.
    unsafe {
        let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let viewer_ignore = RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"));
        let include = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));

        if exclude != 0 && IsClipboardFormatAvailable(exclude).is_ok() {
            return true;
        }
        if viewer_ignore != 0 && IsClipboardFormatAvailable(viewer_ignore).is_ok() {
            return true;
        }
        if include != 0 && IsClipboardFormatAvailable(include).is_ok() {
            // Fail closed: if the clipboard is locked we cannot read the
            // opt-out flag, so treat the content as sensitive.
            if OpenClipboard(None).is_err() {
                return true;
            }
            let mut skip = true;
            if let Ok(handle) = GetClipboardData(include) {
                let mem = HGLOBAL(handle.0);
                if GlobalSize(mem) >= std::mem::size_of::<u32>() {
                    let pointer = GlobalLock(mem);
                    if !pointer.is_null() {
                        // SAFETY: GlobalSize confirmed the payload is at least
                        // u32-sized and GlobalLock returned a valid non-null
                        // pointer that stays locked until GlobalUnlock below.
                        skip = *(pointer as *const u32) == 0;
                        let _ = GlobalUnlock(mem);
                    }
                }
            }
            let _ = CloseClipboard();
            return skip;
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

    #[test]
    fn blacklist_rejects_empty_and_substrings() {
        assert!(!is_blacklisted(Some("1password.exe"), &[]));
        let list = vec!["1password.exe".to_string()];
        assert!(!is_blacklisted(Some("not1password.exe"), &list));
    }
}
