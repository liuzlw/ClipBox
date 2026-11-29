use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WindowEvent,
};

use crate::caret;
use crate::paste;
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
    if let Some(window) = app.get_webview_window("panel") {
        let _ = window.hide();
    }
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

/// Places the panel near an anchor (usually the caret's bottom-left), below it
/// with a gap, flipping above when it would overflow the work area, and
/// clamping horizontally/vertically.
pub fn place_near(
    anchor: PhysicalPosition<i32>,
    work_position: PhysicalPosition<i32>,
    work_size: PhysicalSize<u32>,
    size: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    const GAP: i32 = 8;
    let min_x = work_position.x;
    let max_x = work_position.x + work_size.width as i32 - size.width as i32;
    let min_y = work_position.y;
    let max_y = work_position.y + work_size.height as i32 - size.height as i32;

    let x = anchor.x.clamp(min_x, max_x.max(min_x));
    let below = anchor.y + GAP;
    let above = anchor.y - size.height as i32 - GAP;
    let y = if below <= max_y { below } else { above };
    PhysicalPosition::new(x, y.clamp(min_y, max_y.max(min_y)))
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

pub fn show_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(panel) = app.get_webview_window("panel") else {
        return Ok(());
    };
    if panel.is_visible().unwrap_or(false) {
        let _ = panel.hide();
        return Ok(());
    }

    if let Some(state) = app.try_state::<AppState>() {
        state.set_prev_hwnd(paste::current_foreground());
    }

    let focus_anchor = caret::focus_anchor();
    let cursor = app.cursor_position()?;
    let anchor = focus_anchor
        .map(|point| PhysicalPosition::new(point.x as f64, point.y as f64))
        .unwrap_or(cursor);
    let Some(monitor) = monitor_at(app, anchor) else {
        return Ok(());
    };

    // Normalize the panel size to the target monitor's DPI, falling back to the
    // configured logical size when the physical size is not yet meaningful.
    let logical = panel.outer_size()?.to_logical::<f64>(panel.scale_factor()?);
    let logical_width = if logical.width > 0.0 {
        logical.width
    } else {
        520.0
    };
    let logical_height = if logical.height > 0.0 {
        logical.height
    } else {
        420.0
    };
    let target =
        LogicalSize::new(logical_width, logical_height).to_physical::<u32>(monitor.scale_factor());

    let work = monitor.work_area();
    let position = match focus_anchor {
        Some(point) => place_near(point, work.position, work.size, target),
        None => center_in(work.position, work.size, target),
    };
    panel.set_position(position)?;
    panel.show()?;
    panel.set_focus()?;
    if let Some(state) = app.try_state::<AppState>() {
        state.mark_panel_shown();
    }
    let _ = app.emit_to("panel", "panel://shown", ());
    Ok(())
}

pub fn register_panel_events(app: &AppHandle) {
    let Some(panel) = app.get_webview_window("panel") else {
        return;
    };
    let window = panel.clone();
    let app = app.clone();
    panel.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let just_shown = app
                .try_state::<AppState>()
                .is_some_and(|state| state.panel_just_shown());
            if !just_shown {
                let _ = window.hide();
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

    #[test]
    fn places_below_caret_by_default() {
        let position = place_near(
            PhysicalPosition::new(100, 100),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
        );
        assert_eq!(position, PhysicalPosition::new(100, 108));
    }

    #[test]
    fn flips_above_when_below_overflows() {
        let position = place_near(
            PhysicalPosition::new(100, 700),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
        );
        assert_eq!(position, PhysicalPosition::new(100, 392));
    }

    #[test]
    fn clamps_right_edge() {
        let position = place_near(
            PhysicalPosition::new(900, 100),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
        );
        assert_eq!(position, PhysicalPosition::new(600, 108));
    }

    #[test]
    fn clamps_left_and_top_edges() {
        let position = place_near(
            PhysicalPosition::new(-50, -20),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1000, 800),
            PhysicalSize::new(400, 300),
        );
        assert_eq!(position, PhysicalPosition::new(0, 0));
    }

    #[test]
    fn place_near_oversized_panel_pins_to_work_origin() {
        let position = place_near(
            PhysicalPosition::new(50, 50),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(300, 200),
            PhysicalSize::new(400, 300),
        );
        assert_eq!(position, PhysicalPosition::new(0, 0));
    }
}
