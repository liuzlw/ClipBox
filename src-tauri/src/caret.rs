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
    UiaCaretRange,
    UiaCharacter,
    UiaTextCaret,
    UiaFocus,
    None,
}

impl AnchorSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Win32Caret => "win32_caret",
            Self::UiaCaretRange => "uia_caret_range",
            Self::UiaCharacter => "uia_character",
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

/// Providers may report an insertion point with zero width and a valid line height.
fn anchor_from_rects(rects: &[(f64, f64, f64, f64)]) -> Option<FocusAnchor> {
    rects.iter().rev().find_map(|&(left, top, width, height)| {
        if !left.is_finite()
            || !top.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width < 0.0
            || height <= 0.0
            || left < i32::MIN as f64
            || left > i32::MAX as f64
            || top < i32::MIN as f64
            || top + height > i32::MAX as f64
            || (top + height).round() <= top.round()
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
            if let Some(result) = text_caret_anchor(&element) {
                return Some(result);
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

/// Prefer the leading edge of the following character. At the end of a
/// document only the trailing edge of the previous character is available.
fn character_edge(mut rect: FocusAnchor, previous: bool) -> Option<FocusAnchor> {
    if previous {
        rect.x = rect.x.checked_add(i32::try_from(rect.width).ok()?)?;
    }
    rect.width = 1;
    Some(rect)
}

#[cfg(windows)]
use windows::Win32::UI::Accessibility::IUIAutomationTextRange;

#[cfg(windows)]
fn range_anchor(range: &IUIAutomationTextRange) -> Option<FocusAnchor> {
    // SAFETY: UIA transfers ownership of the rectangle array to the caller.
    unsafe {
        let psa = range.GetBoundingRectangles().ok()?;
        anchor_from_rects(&read_bounding_rects(psa))
    }
}

#[cfg(windows)]
fn adjacent_character(range: &IUIAutomationTextRange) -> Option<FocusAnchor> {
    use windows::Win32::UI::Accessibility::{
        TextPatternRangeEndpoint_End as END, TextPatternRangeEndpoint_Start as START,
        TextUnit_Character,
    };
    // SAFETY: only change cloned UIA ranges, never the user's actual selection.
    // No text is fetched. A nonempty selection with no bounds may be offscreen.
    unsafe {
        if range.CompareEndpoints(START, range, END).ok()? != 0 {
            return None;
        }
        for (endpoint, delta) in [(END, 1), (START, -1)] {
            let copy = range.Clone().ok()?;
            if copy
                .MoveEndpointByUnit(endpoint, TextUnit_Character, delta)
                .ok()
                == Some(delta)
                && let Some(rect) = range_anchor(&copy)
            {
                return character_edge(rect, delta < 0);
            }
        }
        None
    }
}

#[cfg(windows)]
fn text_caret_anchor(element: &IUIAutomationElement) -> Option<(FocusAnchor, AnchorSource)> {
    use windows::Win32::UI::Accessibility::{
        IUIAutomationTextPattern, IUIAutomationTextPattern2, UIA_TextPattern2Id, UIA_TextPatternId,
    };
    use windows::core::BOOL;

    // SAFETY: all COM interfaces are created and used on the same UIA worker.
    unsafe {
        let mut active = BOOL::default();
        let caret = element
            .GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
            .and_then(|pattern| pattern.GetCaretRange(&mut active))
            .ok()
            .filter(|_| active.as_bool());
        if let Some(anchor) = caret.as_ref().and_then(range_anchor) {
            return Some((anchor, AnchorSource::UiaCaretRange));
        }
        let selected = element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .and_then(|pattern| pattern.GetSelection())
            .ok()
            .and_then(|selection| {
                let count = selection.Length().ok()?;
                if count > 0 {
                    selection.GetElement(count - 1).ok()
                } else {
                    None
                }
            });
        if let Some(anchor) = selected.as_ref().and_then(range_anchor) {
            return Some((anchor, AnchorSource::UiaTextCaret));
        }
        adjacent_character(caret.as_ref().or(selected.as_ref())?)
            .map(|anchor| (anchor, AnchorSource::UiaCharacter))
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
    fn adjacent_character_uses_the_edge_next_to_the_insertion_point() {
        let rect = anchor_from_rects(&[(-230.0, 84.0, 12.0, 20.0)]).unwrap();
        let next = character_edge(rect, false).unwrap();
        let previous = character_edge(rect, true).unwrap();
        assert_eq!((next.x, next.width), (-230, 1));
        assert_eq!(
            (previous.x, previous.width, previous.bottom),
            (-218, 1, 104)
        );
    }

    #[test]
    fn zero_width_caret_with_line_height_is_usable() {
        let anchor = anchor_from_rects(&[(-230.0, 84.0, 0.0, 20.0)]).unwrap();
        assert_eq!(
            (anchor.x, anchor.top, anchor.bottom, anchor.width),
            (-230, 84, 104, 1)
        );
        assert_eq!(anchor_from_rects(&[(0.0, 1.0, -1.0, 12.0)]), None);
    }

    #[test]
    fn invalid_selection_rects_return_none() {
        assert_eq!(anchor_from_rects(&[]), None);
        assert_eq!(anchor_from_rects(&[(f64::NAN, 1.0, 1.0, 1.0)]), None);
        assert_eq!(anchor_from_rects(&[(1.0, 2.0, 0.0, 0.0)]), None);
    }
}
