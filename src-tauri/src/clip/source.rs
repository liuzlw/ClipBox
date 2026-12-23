use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct SourceInfo {
    pub app: Option<String>,
    pub title: Option<String>,
}

#[cfg(windows)]
pub fn foreground() -> Option<SourceInfo> {
    for_window(crate::paste::current_foreground())
}

#[cfg(windows)]
pub fn for_window(target: isize) -> Option<SourceInfo> {
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextW, GetWindowThreadProcessId};
    use windows::core::PWSTR;

    unsafe {
        let hwnd = HWND(target as *mut _);
        if hwnd.0.is_null() {
            return None;
        }

        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        let title =
            (title_len > 0).then(|| String::from_utf16_lossy(&title_buf[..title_len as usize]));

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32));
        if pid == 0 {
            return Some(SourceInfo { app: None, title });
        }

        let Some(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok() else {
            return Some(SourceInfo { app: None, title });
        };
        let mut path_buf = [0u16; 32768];
        let mut size = path_buf.len() as u32;
        let app = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path_buf.as_mut_ptr()),
            &mut size,
        )
        .ok()
        .map(|_| {
            let path = String::from_utf16_lossy(&path_buf[..size as usize]);
            path.rsplit(['\\', '/'])
                .next()
                .unwrap_or(&path)
                .to_ascii_lowercase()
        });
        let _ = CloseHandle(process);
        Some(SourceInfo { app, title })
    }
}

#[cfg(not(windows))]
pub fn foreground() -> Option<SourceInfo> {
    None
}

#[cfg(not(windows))]
pub fn for_window(_target: isize) -> Option<SourceInfo> {
    None
}
