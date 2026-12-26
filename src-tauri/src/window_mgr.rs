use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WindowEvent,
};

use crate::caret;
use crate::clip;
use crate::logging;
use crate::panel_focus;
use crate::paste;
use crate::settings::PanelPosition;
use crate::state::AppState;

pub fn show_main(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.show()?;
        let _ = window.unminimize();
        window.set_focus()?;
    }
    Ok(())
}

pub fn hide_panel(app: &AppHandle) {
    panel_focus::hide(app);
}

/// Centers `size` within a monitor work area, clamping negative offsets (an
/// oversized window) to the work-area origin.
pub fn center_in(
    work_position: PhysicalPosition<i32>,
    work_size: PhysicalSize<u32>,
    size: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    let x = work_position.x + ((work_size.width as i32 - size.width as i32) / 2).max(0);
    let y = work_position.y + ((work_size.height as i32 - size.height as i32) / 2).max(0);
    PhysicalPosition::new(x, y)
}

/// Position a panel on a single monitor, centering it if no side fits.
pub fn place_near(
    anchor: caret::FocusAnchor,
    work_position: PhysicalPosition<i32>,
    work_size: PhysicalSize<u32>,
    size: PhysicalSize<u32>,
    gap: i32,
) -> PhysicalPosition<i32> {
    try_place_near(anchor, work_position, work_size, size, gap)
        .unwrap_or_else(|| center_in(work_position, work_size, size))
}

/// Keep the insertion point visible. A missing result lets the caller
/// distinguish a lack of free space from a missing or invalid anchor.
fn try_place_near(
    anchor: caret::FocusAnchor,
    work_position: PhysicalPosition<i32>,
    work_size: PhysicalSize<u32>,
    size: PhysicalSize<u32>,
    gap: i32,
) -> Option<PhysicalPosition<i32>> {
    if size.width > work_size.width || size.height > work_size.height {
        return None;
    }
    let min_x = work_position.x;
    let max_x = work_position.x + work_size.width as i32 - size.width as i32;
    let min_y = work_position.y;
    let max_y = work_position.y + work_size.height as i32 - size.height as i32;

    let x = anchor.x.clamp(min_x, max_x);
    let below = anchor.bottom.saturating_add(gap);
    let above = anchor
        .top
        .saturating_sub(size.height as i32)
        .saturating_sub(gap);
    if below <= max_y {
        return Some(PhysicalPosition::new(x, below.max(min_y)));
    }
    if above >= min_y {
        return Some(PhysicalPosition::new(x, above.min(max_y)));
    }
    let y = anchor
        .top
        .midpoint(anchor.bottom)
        .saturating_sub(size.height as i32 / 2)
        .clamp(min_y, max_y);
    let right = i64::from(anchor.x) + i64::from(anchor.width) + i64::from(gap);
    let left = i64::from(anchor.x) - i64::from(size.width) - i64::from(gap);
    if right <= i64::from(max_x) {
        Some(PhysicalPosition::new((right as i32).max(min_x), y))
    } else if left >= i64::from(min_x) {
        Some(PhysicalPosition::new((left as i32).min(max_x), y))
    } else {
        None
    }
}

struct PanelLog<'a> {
    source: &'a str,
    anchor: Option<caret::FocusAnchor>,
    target_hwnd: isize,
    target_rect: Option<(i32, i32, i32, i32)>,
    cursor: PhysicalPosition<f64>,
    monitor: PhysicalPosition<i32>,
    monitor_size: PhysicalSize<u32>,
    work: PhysicalPosition<i32>,
    work_size: PhysicalSize<u32>,
    scale: f64,
    panel_size: PhysicalSize<u32>,
    gap: i32,
    mode: &'a str,
    reason: Option<&'a str>,
    position: PhysicalPosition<i32>,
    actual: Option<PhysicalPosition<i32>>,
}

/// Only geometry and positioning strategy are shown in Settings. Do not
/// expose HWNDs, application names, titles or clipboard content.
fn placement_summary(log: &PanelLog<'_>) -> String {
    let method = match log.reason {
        Some("anchor_too_large") => "控件范围过大，已居中",
        Some("no_space") => "周围空间不足，已居中",
        Some("no_anchor") => "未获取到光标或输入框，已居中",
        _ if log.mode == "mouse" => "跟随鼠标",
        _ if log.mode == "center" => "屏幕居中",
        _ => match log.source {
            "win32_caret" => "系统光标",
            "uia_caret_range" => "文本光标",
            "uia_character" => "相邻字符推算",
            "uia_text_caret" => "文本选区",
            _ => "焦点控件",
        },
    };
    let dimensions = log
        .anchor
        .filter(|_| log.mode != "mouse")
        .map(|a| format!(" · {} × {} 像素", a.width, a.height))
        .unwrap_or_default();
    format!("{method}{dimensions} · 缩放 {:.0}%", log.scale * 100.0)
}

fn panel_line(log: &PanelLog<'_>) -> String {
    let anchor = match log.anchor {
        Some(anchor) => format!(
            "{},{},{},{},{}",
            anchor.x, anchor.top, anchor.bottom, anchor.width, anchor.height
        ),
        None => "none".to_string(),
    };
    let target_rect = match log.target_rect {
        Some((left, top, right, bottom)) => format!("{left},{top},{right},{bottom}"),
        None => "none".to_string(),
    };

    let mut parts = vec![
        format!("source={}", log.source),
        format!("anchor={anchor}"),
        format!("target_hwnd=0x{:x}", log.target_hwnd),
        format!("target_rect={target_rect}"),
        format!(
            "cursor={},{}",
            log.cursor.x.round() as i32,
            log.cursor.y.round() as i32
        ),
        format!(
            "monitor={},{},{},{}",
            log.monitor.x, log.monitor.y, log.monitor_size.width, log.monitor_size.height
        ),
        format!(
            "work={},{},{},{}",
            log.work.x, log.work.y, log.work_size.width, log.work_size.height
        ),
        format!("scale={:.2}", log.scale),
        format!("panel={},{}", log.panel_size.width, log.panel_size.height),
        format!("gap={}", log.gap),
        format!("mode={}", log.mode),
    ];
    if let Some(reason) = log.reason {
        parts.push(format!("reason={reason}"));
    }
    parts.push(format!("position={},{}", log.position.x, log.position.y));
    if let Some(actual) = log.actual {
        parts.push(format!("actual={},{}", actual.x, actual.y));
    }
    format!("panel show {}", parts.join(" "))
}

fn monitor_at(app: &AppHandle, cursor: PhysicalPosition<f64>) -> Option<tauri::Monitor> {
    app.available_monitors()
        .unwrap_or_default()
        .into_iter()
        .find(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            let x = cursor.x as i32;
            let y = cursor.y as i32;
            x >= position.x
                && x < position.x + size.width as i32
                && y >= position.y
                && y < position.y + size.height as i32
        })
        .or_else(|| app.monitor_from_point(cursor.x, cursor.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
}

/// A UIA provider can report its top-level window or nearly its entire client
/// area. Compare overlap in both axes, allowing for borders and a title bar.
fn covers_window(
    anchor: caret::FocusAnchor,
    (left, top, right, bottom): (i32, i32, i32, i32),
) -> bool {
    let (left, top, right, bottom) = (
        i64::from(left),
        i64::from(top),
        i64::from(right),
        i64::from(bottom),
    );
    let x = i64::from(anchor.x);
    let overlap_x = right.min(x + i64::from(anchor.width)) - left.max(x);
    let overlap_y = bottom.min(i64::from(anchor.bottom)) - top.max(i64::from(anchor.top));
    right > left
        && bottom > top
        && overlap_x * 100 >= (right - left) * 85
        && overlap_y * 100 >= (bottom - top) * 85
}

fn anchor_is_usable(
    anchor: caret::FocusAnchor,
    work_size: PhysicalSize<u32>,
    target: Option<(i32, i32, i32, i32)>,
) -> bool {
    let work_width = work_size.width as u64;
    let work_height = work_size.height as u64;
    !target.is_some_and(|rect| covers_window(anchor, rect))
        && !((anchor.width as u64 * 4 > work_width * 3)
            && (anchor.height as u64 * 4 > work_height * 3))
}

fn position_anchor(
    mode: PanelPosition,
    anchor: Option<caret::FocusAnchor>,
    cursor: PhysicalPosition<f64>,
) -> Option<caret::FocusAnchor> {
    match mode {
        PanelPosition::Smart => anchor,
        PanelPosition::Center => None,
        PanelPosition::Mouse => Some(caret::FocusAnchor {
            x: cursor.x.round() as i32,
            top: cursor.y.round() as i32,
            bottom: cursor.y.round() as i32,
            width: 1,
            height: 1,
        }),
    }
}

pub fn show_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(panel) = app.get_webview_window("panel") else {
        return Ok(());
    };
    if panel.is_visible().unwrap_or(false) {
        hide_panel(app);
        return Ok(());
    }

    // Capture the paste target now, on the main thread; the caret lookup may
    // block on UI Automation and must not run on the event loop.
    let (preserve_focus, placement) = if let Some(state) = app.try_state::<AppState>() {
        // Do not overwrite the paste target while another show is still
        // resolving its anchor; the pending show owns prev_hwnd.
        if !state.begin_panel_show() {
            return Ok(());
        }
        let target = paste::current_foreground();
        state.set_prev_hwnd(target);
        let app_name = clip::source::for_window(target).and_then(|source| source.app);
        let placement = state
            .settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .panel_position;
        (
            panel_focus::should_preserve_focus(app_name.as_deref()),
            placement,
        )
    } else {
        (false, PanelPosition::Smart)
    };

    let worker_app = app.clone();
    std::thread::spawn(move || {
        // Manual modes must not wait for UI Automation or a stalled provider.
        let probe = if placement == PanelPosition::Smart {
            caret::focus_anchor()
        } else {
            caret::AnchorProbe {
                anchor: None,
                source: caret::AnchorSource::None,
            }
        };
        let main_app = worker_app.clone();
        let scheduled = worker_app.run_on_main_thread(move || {
            let _ = finalize_show_panel(&main_app, probe, preserve_focus, placement);
            if let Some(state) = main_app.try_state::<AppState>() {
                state.end_panel_show();
            }
        });
        if scheduled.is_err() {
            if let Some(state) = worker_app.try_state::<AppState>() {
                state.end_panel_show();
            }
        }
    });
    Ok(())
}

fn finalize_show_panel(
    app: &AppHandle,
    probe: caret::AnchorProbe,
    preserve_focus: bool,
    placement: PanelPosition,
) -> tauri::Result<()> {
    let Some(panel) = app.get_webview_window("panel") else {
        logging::line("panel show failed reason=no_panel_window");
        return Ok(());
    };
    if panel.is_visible().unwrap_or(false) {
        logging::line("panel show skipped reason=already_visible");
        return Ok(());
    }

    let cursor = match app.cursor_position() {
        Ok(cursor) => cursor,
        Err(error) => {
            logging::line(&format!("panel show failed stage=cursor error={error}"));
            return Err(error);
        }
    };
    let target_hwnd = app
        .try_state::<AppState>()
        .map(|state| state.prev_hwnd())
        .unwrap_or(0);
    let target_rect = target_window_rect(target_hwnd);
    let anchor = position_anchor(placement, probe.anchor, cursor);

    // Normalize the panel size to the target monitor's DPI, falling back to the
    // configured logical size when the physical size is not yet meaningful.
    let physical = match panel.outer_size() {
        Ok(size) => size,
        Err(error) => {
            logging::line(&format!("panel show failed stage=size error={error}"));
            return Err(error);
        }
    };
    let scale_factor = match panel.scale_factor() {
        Ok(scale) => scale,
        Err(error) => {
            logging::line(&format!("panel show failed stage=scale error={error}"));
            return Err(error);
        }
    };
    let logical = physical.to_logical::<f64>(scale_factor);
    let logical_width = if logical.width > 0.0 {
        logical.width
    } else {
        440.0
    };
    let logical_height = if logical.height > 0.0 {
        logical.height
    } else {
        420.0
    };

    // The anchor chooses the monitor for "near" placement. When the anchor is
    // missing or unusable, center on the monitor under the mouse, as specified
    // for the fallback path.
    let anchor_point = anchor
        .map(|anchor| PhysicalPosition::new(anchor.x as f64, anchor.bottom as f64))
        .unwrap_or(cursor);
    let Some(mut monitor) = monitor_at(app, anchor_point) else {
        logging::line("panel show failed reason=no_monitor");
        return Ok(());
    };
    let usable_anchor = anchor.filter(|a| {
        placement == PanelPosition::Mouse
            || anchor_is_usable(*a, monitor.work_area().size, target_rect)
    });
    if anchor.is_some() && usable_anchor.is_none() {
        monitor = monitor_at(app, cursor).unwrap_or(monitor);
    }

    let monitor_scale = monitor.scale_factor();
    let target = LogicalSize::new(logical_width, logical_height).to_physical::<u32>(monitor_scale);

    let work = monitor.work_area();
    let gap = (8.0 * monitor_scale).round() as i32;
    let near = usable_anchor.and_then(|a| try_place_near(a, work.position, work.size, target, gap));
    let (mode, reason) = match (placement, near) {
        (PanelPosition::Center, _) => ("center", None),
        (PanelPosition::Mouse, Some(_)) => ("mouse", None),
        (_, Some(_)) => ("near", None),
        (_, None) if usable_anchor.is_some() => ("center", Some("no_space")),
        (_, None) if anchor.is_some() => ("center", Some("anchor_too_large")),
        _ => ("center", Some("no_anchor")),
    };
    let position = near.unwrap_or_else(|| center_in(work.position, work.size, target));

    if let Err(error) = panel.set_position(position) {
        logging::line(&format!("panel show failed stage=position error={error}"));
        return Err(error);
    }
    // VS Code closes its Quick Input when it loses activation, so show the
    // panel without taking focus there and let low-level hooks route keys.
    if preserve_focus {
        if let Err(error) = panel_focus::show_passive(app, target_hwnd) {
            hide_panel(app);
            logging::line(&format!("panel passive show failed: {error}"));
            return Ok(());
        }
        logging::line("panel focus-preserving mode armed");
    } else if let Err(error) = panel.show() {
        logging::line(&format!("panel show failed stage=show error={error}"));
        return Err(error);
    }
    // Moving a window between monitors with different DPI can make the runtime
    // apply Windows' suggested rectangle, overriding the requested position;
    // re-assert it after showing so the panel still lands at the caret.
    if let Err(error) = panel.set_position(position) {
        logging::line(&format!("panel reposition after show failed: {error}"));
    }
    if !preserve_focus {
        if let Err(error) = panel.set_focus() {
            logging::line(&format!("panel show failed stage=focus error={error}"));
            return Err(error);
        }
    }
    let actual = panel.outer_position().ok();

    if let Some(state) = app.try_state::<AppState>() {
        state.mark_panel_shown();
    }
    let _ = app.emit_to(
        "panel",
        "panel://shown",
        serde_json::json!({
            "preserveFocus": preserve_focus
        }),
    );

    let log = PanelLog {
        source: probe.source.label(),
        anchor,
        target_hwnd,
        target_rect,
        cursor,
        monitor: *monitor.position(),
        monitor_size: *monitor.size(),
        work: work.position,
        work_size: work.size,
        scale: monitor_scale,
        panel_size: target,
        gap,
        mode,
        reason,
        position,
        actual,
    };
    logging::line(&panel_line(&log));
    let _ = app.emit_to("main", "panel://position", placement_summary(&log));
    Ok(())
}

#[cfg(windows)]
fn target_window_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

    if hwnd == 0 {
        return None;
    }
    let mut rect = RECT::default();
    // SAFETY: the handle comes from GetForegroundWindow and is only queried.
    unsafe { GetWindowRect(HWND(hwnd as *mut _), &mut rect).ok()? };
    Some((rect.left, rect.top, rect.right, rect.bottom))
}

#[cfg(not(windows))]
fn target_window_rect(_hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    None
}

pub fn register_panel_events(app: &AppHandle) {
    let Some(panel) = app.get_webview_window("panel") else {
        return;
    };
    let app = app.clone();
    panel.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let just_shown = app
                .try_state::<AppState>()
                .is_some_and(|state| state.panel_just_shown());
            if !just_shown {
                hide_panel(&app);
            }
        }
    });
}

pub fn register_main_events(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let target = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = target.hide();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_line_includes_anchor_target_and_positions() {
        let log = PanelLog {
            source: "win32_caret",
            anchor: Some(caret::FocusAnchor {
                x: 100,
                top: 200,
                bottom: 218,
                width: 2,
                height: 18,
            }),
            target_hwnd: 0x1a2b,
            target_rect: Some((10, 20, 1010, 720)),
            cursor: PhysicalPosition::new(500.0, 400.0),
            monitor: PhysicalPosition::new(0, 0),
            monitor_size: PhysicalSize::new(2560, 1440),
            work: PhysicalPosition::new(0, 0),
            work_size: PhysicalSize::new(2560, 1400),
            scale: 1.5,
            panel_size: PhysicalSize::new(780, 630),
            gap: 12,
            mode: "near",
            reason: None,
            position: PhysicalPosition::new(100, 218),
            actual: Some(PhysicalPosition::new(100, 218)),
        };

        assert_eq!(
            panel_line(&log),
            "panel show source=win32_caret anchor=100,200,218,2,18 target_hwnd=0x1a2b target_rect=10,20,1010,720 cursor=500,400 monitor=0,0,2560,1440 work=0,0,2560,1400 scale=1.50 panel=780,630 gap=12 mode=near position=100,218 actual=100,218"
        );
    }

    #[test]
    fn panel_line_marks_center_without_anchor() {
        let log = PanelLog {
            source: "none",
            anchor: None,
            target_hwnd: 0,
            target_rect: None,
            cursor: PhysicalPosition::new(0.0, 0.0),
            monitor: PhysicalPosition::new(0, 0),
            monitor_size: PhysicalSize::new(1000, 800),
            work: PhysicalPosition::new(0, 0),
            work_size: PhysicalSize::new(1000, 800),
            scale: 1.0,
            panel_size: PhysicalSize::new(400, 300),
            gap: 8,
            mode: "center",
            reason: None,
            position: PhysicalPosition::new(300, 250),
            actual: None,
        };

        assert_eq!(
            panel_line(&log),
            "panel show source=none anchor=none target_hwnd=0x0 target_rect=none cursor=0,0 monitor=0,0,1000,800 work=0,0,1000,800 scale=1.00 panel=400,300 gap=8 mode=center position=300,250"
        );
    }

    #[test]
    fn panel_line_keeps_rejected_anchor_and_reason() {
        let log = PanelLog {
            source: "uia_focus",
            anchor: Some(caret::FocusAnchor {
                x: 10,
                top: 20,
                bottom: 900,
                width: 1900,
                height: 880,
            }),
            target_hwnd: 0x42,
            target_rect: Some((0, 0, 1920, 1080)),
            cursor: PhysicalPosition::new(300.0, 200.0),
            monitor: PhysicalPosition::new(0, 0),
            monitor_size: PhysicalSize::new(1920, 1080),
            work: PhysicalPosition::new(0, 0),
            work_size: PhysicalSize::new(1920, 1040),
            scale: 1.0,
            panel_size: PhysicalSize::new(520, 420),
            gap: 8,
            mode: "center",
            reason: Some("anchor_too_large"),
            position: PhysicalPosition::new(700, 310),
            actual: Some(PhysicalPosition::new(700, 310)),
        };

        let line = panel_line(&log);

        assert!(line.contains("anchor=10,20,900,1900,880"));
        assert!(line.contains("mode=center reason=anchor_too_large"));
        assert_eq!(
            placement_summary(&log),
            "控件范围过大，已居中 · 1900 × 880 像素 · 缩放 100%"
        );
    }

    #[test]
    fn centers_within_work_area() {
        let position = center_in(
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
        );
        assert_eq!(position, PhysicalPosition::new(300, 250));
    }

    #[test]
    fn handles_negative_work_area_origin() {
        let position = center_in(
            PhysicalPosition::new(-1920, -100),
            PhysicalSize::new(1920, 1080),
            PhysicalSize::new(520, 420),
        );
        assert_eq!(position, PhysicalPosition::new(-1220, 230));
    }

    #[test]
    fn oversized_panel_pins_to_work_origin() {
        let position = center_in(
            PhysicalPosition::new(-500, 40),
            PhysicalSize::new(300, 200),
            PhysicalSize::new(520, 420),
        );
        assert_eq!(position, PhysicalPosition::new(-500, 40));
    }

    #[test]
    fn zero_size_centers_in_full_work_area() {
        let position = center_in(
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(0, 0),
        );
        assert_eq!(position, PhysicalPosition::new(500, 400));
    }

    fn anchor(x: i32, top: i32, bottom: i32) -> caret::FocusAnchor {
        caret::FocusAnchor {
            x,
            top,
            bottom,
            width: 1,
            height: (bottom - top) as u32,
        }
    }

    #[test]
    fn window_sized_anchor_does_not_push_panel_to_top_of_4k_screen() {
        let input = caret::FocusAnchor {
            x: 1010,
            top: 480,
            bottom: 1695,
            width: 1825,
            height: 1215,
        };
        let work = PhysicalSize::new(3840, 2088);
        let panel = PhysicalSize::new(682, 643);
        let origin = PhysicalPosition::new(0, 0);
        let target = Some((1010, 480, 2835, 1695));
        let usable = Some(input).filter(|a| anchor_is_usable(*a, work, target));
        assert!(usable.is_none());
        let position = usable
            .and_then(|a| try_place_near(a, origin, work, panel, 12))
            .unwrap_or_else(|| center_in(origin, work, panel));
        assert_eq!(position, PhysicalPosition::new(1579, 722));
        let client = caret::FocusAnchor {
            x: 1018,
            top: 540,
            bottom: 1687,
            width: 1809,
            height: 1147,
        };
        assert!(!anchor_is_usable(client, work, target));
        let chat_box = caret::FocusAnchor {
            top: 1450,
            height: 237,
            ..client
        };
        assert!(anchor_is_usable(chat_box, work, target));
    }

    #[test]
    fn manual_modes_ignore_input_geometry() {
        let caret = Some(anchor(600, 120, 144));
        let mouse = PhysicalPosition::new(-190.0, 675.0);
        assert_eq!(position_anchor(PanelPosition::Smart, caret, mouse), caret);
        assert_eq!(position_anchor(PanelPosition::Center, caret, mouse), None);
        let point = position_anchor(PanelPosition::Mouse, caret, mouse).unwrap();
        assert_eq!((point.x, point.top, point.bottom), (-190, 675, 675));
        assert_eq!(
            place_near(
                point,
                PhysicalPosition::new(-1280, 0),
                PhysicalSize::new(1280, 720),
                PhysicalSize::new(440, 420),
                8
            ),
            PhysicalPosition::new(-440, 247)
        );
    }

    #[test]
    fn uses_left_side_or_declines_placement_if_no_side_fits() {
        let origin = PhysicalPosition::new(0, 0);
        let work = PhysicalSize::new(800, 720);
        let panel = PhysicalSize::new(440, 420);
        assert_eq!(
            place_near(anchor(710, 320, 344), origin, work, panel, 8),
            PhysicalPosition::new(262, 122)
        );
        assert_eq!(
            place_near(anchor(400, 320, 344), origin, work, panel, 8),
            PhysicalPosition::new(180, 150)
        );
    }

    #[test]
    fn no_vertical_space_places_panel_beside_caret_on_secondary_screen() {
        let position = place_near(
            anchor(-720, 320, 344),
            PhysicalPosition::new(-1280, 0),
            PhysicalSize::new(1280, 720),
            PhysicalSize::new(440, 420),
            8,
        );
        assert_eq!(position, PhysicalPosition::new(-711, 122));
    }

    #[test]
    fn places_below_caret_by_default() {
        let position = place_near(
            anchor(100, 100, 110),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
            8,
        );
        assert_eq!(position, PhysicalPosition::new(100, 118));
    }

    #[test]
    fn flips_above_without_covering_the_current_line() {
        let position = place_near(
            anchor(100, 690, 700),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
            8,
        );
        assert_eq!(position, PhysicalPosition::new(100, 382));
    }

    #[test]
    fn clamps_right_edge() {
        let position = place_near(
            anchor(900, 100, 110),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
            8,
        );
        assert_eq!(position, PhysicalPosition::new(600, 118));
    }

    #[test]
    fn clamps_left_and_top_edges() {
        let position = place_near(
            anchor(-50, -30, -20),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
            8,
        );
        assert_eq!(position, PhysicalPosition::new(0, 0));
    }

    #[test]
    fn place_near_oversized_panel_pins_to_work_origin() {
        let position = place_near(
            anchor(50, 40, 50),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(300, 200),
            PhysicalSize::new(400, 300),
            8,
        );
        assert_eq!(position, PhysicalPosition::new(0, 0));
    }

    #[test]
    fn place_near_handles_negative_work_origin() {
        let position = place_near(
            anchor(-2000, -200, -190),
            PhysicalPosition::new(-1920, -100),
            PhysicalSize::new(1920, 1080),
            PhysicalSize::new(400, 300),
            8,
        );
        assert_eq!(position, PhysicalPosition::new(-1920, -100));
    }

    #[test]
    fn oversized_anchor_is_unusable_for_near_placement() {
        let work = PhysicalSize::new(1920, 1040);
        let caret = caret::FocusAnchor {
            x: 10,
            top: 20,
            bottom: 40,
            width: 2,
            height: 20,
        };
        assert!(anchor_is_usable(caret, work, None));

        let whole_window = caret::FocusAnchor {
            x: 0,
            top: 0,
            bottom: 1040,
            width: 1920,
            height: 1040,
        };
        assert!(!anchor_is_usable(whole_window, work, None));
    }

    #[test]
    fn wide_but_short_anchor_stays_usable() {
        let work = PhysicalSize::new(1920, 1040);
        let wide_editor = caret::FocusAnchor {
            x: 0,
            top: 100,
            bottom: 700,
            width: 1920,
            height: 600,
        };
        assert!(anchor_is_usable(wide_editor, work, None));
    }
}
