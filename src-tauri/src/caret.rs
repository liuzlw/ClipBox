use tauri::PhysicalPosition;

/// Returns a screen-space anchor at the current text caret (Windows), else at
/// the focused UI element's bottom-left (UI Automation), else None.
pub fn focus_anchor() -> Option<PhysicalPosition<i32>> {
    #[cfg(windows)]
    {
        if let Some(point) = windows_caret_point() {
            return Some(point);
        }
        return uia_focus_point();
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn windows_caret_point() -> Option<PhysicalPosition<i32>> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
    };

    // SAFETY: queries the current foreground thread's caret; all structures are initialized.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let thread_id = GetWindowThreadProcessId(hwnd, None);
        if thread_id == 0 {
            return None;
        }
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread_id, &mut info).is_err() || info.hwndCaret.0.is_null() {
            return None;
        }
        let mut point = POINT {
            x: info.rcCaret.left,
            y: info.rcCaret.bottom,
        };
        if !ClientToScreen(info.hwndCaret, &mut point).as_bool() {
            return None;
        }
        if point.x == 0 && point.y == 0 {
            return None;
        }
        Some(PhysicalPosition::new(point.x, point.y))
    }
}

#[cfg(windows)]
fn uia_focus_point() -> Option<PhysicalPosition<i32>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(uia_query());
    });
    receiver
        .recv_timeout(std::time::Duration::from_millis(300))
        .ok()
        .flatten()
}

#[cfg(windows)]
fn uia_query() -> Option<PhysicalPosition<i32>> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
    use windows::core::IUnknown;

    // SAFETY: COM is initialized on this worker thread and UIA objects stay on it.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None::<&IUnknown>, CLSCTX_INPROC_SERVER).ok()?;
        let element = automation.GetFocusedElement().ok()?;
        let rect = element.CurrentBoundingRectangle().ok()?;
        if rect.right <= rect.left || rect.bottom <= rect.top {
            return None;
        }
        Some(PhysicalPosition::new(rect.left, rect.bottom))
    }
}
