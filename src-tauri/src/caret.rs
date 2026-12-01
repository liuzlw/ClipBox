/// A screen-space text anchor. `top`/`bottom` describe the caret or focused
/// element's vertical extent so the panel can be placed below `bottom` or
/// flipped above `top` without covering the current line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusAnchor {
    pub x: i32,
    pub top: i32,
    pub bottom: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorSource {
    Win32Caret,
    UiaFocus,
    None,
}

impl AnchorSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Win32Caret => "win32_caret",
            Self::UiaFocus => "uia_focus",
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnchorProbe {
    pub anchor: Option<FocusAnchor>,
    pub source: AnchorSource,
}

/// Returns a screen-space anchor at the current text caret (Windows), else at
/// the focused UI element (UI Automation), else None. The source is reported
/// so panel-position diagnostics can explain which path produced the anchor.
pub fn focus_anchor() -> AnchorProbe {
    #[cfg(windows)]
    {
        if let Some(anchor) = windows_caret_anchor() {
            return AnchorProbe {
                anchor: Some(anchor),
                source: AnchorSource::Win32Caret,
            };
        }
        if let Some(anchor) = uia_focus_anchor() {
            return AnchorProbe {
                anchor: Some(anchor),
                source: AnchorSource::UiaFocus,
            };
        }
        AnchorProbe {
            anchor: None,
            source: AnchorSource::None,
        }
    }
    #[cfg(not(windows))]
    {
        AnchorProbe {
            anchor: None,
            source: AnchorSource::None,
        }
    }
}

#[cfg(windows)]
fn windows_caret_anchor() -> Option<FocusAnchor> {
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
        let caret_height = info.rcCaret.bottom - info.rcCaret.top;
        if caret_height <= 0 {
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
        Some(FocusAnchor {
            x: point.x,
            top: point.y - caret_height,
            bottom: point.y,
            width: (info.rcCaret.right - info.rcCaret.left).max(1) as u32,
            height: caret_height as u32,
        })
    }
}

#[cfg(windows)]
type UiaRequest = std::sync::mpsc::Sender<Option<FocusAnchor>>;

/// Sends a query to the process-lifetime UI Automation worker and waits up to
/// 300 ms for a reply.
#[cfg(windows)]
fn uia_focus_anchor() -> Option<FocusAnchor> {
    use std::sync::OnceLock;
    use std::sync::mpsc;

    static WORKER: OnceLock<mpsc::Sender<UiaRequest>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<UiaRequest>();
        std::thread::spawn(move || uia_worker(receiver));
        sender
    });
    let (reply_sender, reply_receiver) = mpsc::channel();
    if worker.send(reply_sender).is_err() {
        return None;
    }
    reply_receiver
        .recv_timeout(std::time::Duration::from_millis(300))
        .ok()
        .flatten()
}

/// One COM thread owns the `IUIAutomation` instance for the process lifetime.
/// A hung provider only stalls this worker; callers still time out and no
/// per-call threads accumulate.
#[cfg(windows)]
fn uia_worker(receiver: std::sync::mpsc::Receiver<UiaRequest>) {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
    use windows::core::IUnknown;

    // SAFETY: COM is initialized once on this process-lifetime worker thread and
    // all UIA objects created below stay on it.
    let automation: Option<IUIAutomation> = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None::<&IUnknown>, CLSCTX_INPROC_SERVER).ok()
    };
    while let Ok(reply) = receiver.recv() {
        // SAFETY: the automation object is only used from this worker thread.
        let anchor = automation.as_ref().and_then(|automation| unsafe {
            let element = automation.GetFocusedElement().ok()?;
            let rect = element.CurrentBoundingRectangle().ok()?;
            if rect.right <= rect.left || rect.bottom <= rect.top {
                return None;
            }
            Some(FocusAnchor {
                x: rect.left,
                top: rect.top,
                bottom: rect.bottom,
                width: (rect.right - rect.left).max(1) as u32,
                height: (rect.bottom - rect.top).max(1) as u32,
            })
        });
        let _ = reply.send(anchor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_source_labels_are_stable() {
        assert_eq!(AnchorSource::Win32Caret.label(), "win32_caret");
        assert_eq!(AnchorSource::UiaFocus.label(), "uia_focus");
        assert_eq!(AnchorSource::None.label(), "none");
    }
}
