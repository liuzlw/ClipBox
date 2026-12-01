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
    UiaTextCaret,
    UiaFocus,
    None,
}

impl AnchorSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Win32Caret => "win32_caret",
            Self::UiaTextCaret => "uia_text_caret",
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
        if let Some((anchor, source)) = uia_focus_anchor() {
            return AnchorProbe {
                anchor: Some(anchor),
                source,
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

/// Picks the last valid rectangle from UIA text-selection geometry. A
/// collapsed caret is reported as a 1-pixel-wide rect whose top/height describe
/// the current line.
fn anchor_from_rects(rects: &[(f64, f64, f64, f64)]) -> Option<FocusAnchor> {
    rects.iter().rev().find_map(|&(left, top, width, height)| {
        if !left.is_finite()
            || !top.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            return None;
        }
        Some(FocusAnchor {
            x: left.round() as i32,
            top: top.round() as i32,
            bottom: (top + height).round() as i32,
            width: width.round().max(1.0) as u32,
            height: height.round().max(1.0) as u32,
        })
    })
}

#[cfg(windows)]
use windows::Win32::UI::Accessibility::IUIAutomationElement;

#[cfg(windows)]
type UiaRequest = std::sync::mpsc::Sender<Option<(FocusAnchor, AnchorSource)>>;

/// Sends a query to the process-lifetime UI Automation worker and waits up to
/// 300 ms for a reply.
#[cfg(windows)]
fn uia_focus_anchor() -> Option<(FocusAnchor, AnchorSource)> {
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
            if let Some(anchor) = text_caret_anchor(&element) {
                return Some((anchor, AnchorSource::UiaTextCaret));
            }
            let rect = element.CurrentBoundingRectangle().ok()?;
            if rect.right <= rect.left || rect.bottom <= rect.top {
                return None;
            }
            Some((
                FocusAnchor {
                    x: rect.left,
                    top: rect.top,
                    bottom: rect.bottom,
                    width: (rect.right - rect.left).max(1) as u32,
                    height: (rect.bottom - rect.top).max(1) as u32,
                },
                AnchorSource::UiaFocus,
            ))
        });
        let _ = reply.send(anchor);
    }
}

/// Reads the focused element's text-selection geometry. Chromium/Electron
/// editors expose a 1-pixel-wide caret rect here while the element is focused,
/// which gives the real insertion point even though the Win32 caret API is
/// unavailable. Returns None when the provider has no usable geometry.
#[cfg(windows)]
fn text_caret_anchor(element: &IUIAutomationElement) -> Option<FocusAnchor> {
    use windows::Win32::UI::Accessibility::{IUIAutomationTextPattern, UIA_TextPatternId};

    // SAFETY: the element comes from this worker's IUIAutomation instance and
    // every UIA object created here stays on the worker thread.
    unsafe {
        let pattern: IUIAutomationTextPattern =
            element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let selection = pattern.GetSelection().ok()?;
        let count = selection.Length().ok()?;
        if count <= 0 {
            return None;
        }
        let range = selection.GetElement(count - 1).ok()?;
        let psa = range.GetBoundingRectangles().ok()?;
        let rects = read_bounding_rects(psa);
        anchor_from_rects(&rects)
    }
}

#[cfg(windows)]
unsafe fn read_bounding_rects(
    psa: *mut windows::Win32::System::Com::SAFEARRAY,
) -> Vec<(f64, f64, f64, f64)> {
    use windows::Win32::System::Ole::{
        SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
        SafeArrayUnaccessData,
    };

    unsafe {
        if psa.is_null() {
            return Vec::new();
        }

        let lower = SafeArrayGetLBound(psa, 1).unwrap_or(0);
        let upper = SafeArrayGetUBound(psa, 1).unwrap_or(-1);
        let count = (upper - lower + 1).max(0) as usize;
        let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut values = Vec::new();
        if count > 0 && SafeArrayAccessData(psa, &mut data).is_ok() && !data.is_null() {
            let doubles = std::slice::from_raw_parts(data as *const f64, count);
            values.extend(
                doubles
                    .chunks_exact(4)
                    .map(|rect| (rect[0], rect[1], rect[2], rect[3])),
            );
            let _ = SafeArrayUnaccessData(psa);
        }
        let _ = SafeArrayDestroy(psa);
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_source_labels_are_stable() {
        assert_eq!(AnchorSource::Win32Caret.label(), "win32_caret");
        assert_eq!(AnchorSource::UiaTextCaret.label(), "uia_text_caret");
        assert_eq!(AnchorSource::UiaFocus.label(), "uia_focus");
        assert_eq!(AnchorSource::None.label(), "none");
    }

    #[test]
    fn text_caret_rect_becomes_anchor() {
        let rects = [(988.0, 1099.0, 1.0, 27.0)];

        assert_eq!(
            anchor_from_rects(&rects),
            Some(FocusAnchor {
                x: 988,
                top: 1099,
                bottom: 1126,
                width: 1,
                height: 27,
            })
        );
    }

    #[test]
    fn last_selection_rect_is_used() {
        let rects = [(10.0, 20.0, 100.0, 15.0), (10.0, 40.0, 50.0, 15.0)];

        assert_eq!(
            anchor_from_rects(&rects),
            Some(FocusAnchor {
                x: 10,
                top: 40,
                bottom: 55,
                width: 50,
                height: 15,
            })
        );
    }

    #[test]
    fn invalid_selection_rects_return_none() {
        assert_eq!(anchor_from_rects(&[]), None);
        assert_eq!(anchor_from_rects(&[(f64::NAN, 1.0, 1.0, 1.0)]), None);
        assert_eq!(anchor_from_rects(&[(1.0, 2.0, 0.0, 0.0)]), None);
    }
}
