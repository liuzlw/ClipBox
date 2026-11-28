use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WindowEvent};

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

    let cursor = app.cursor_position()?;
    let monitor = app
        .monitor_from_point(cursor.x, cursor.y)?
        .or(app.primary_monitor()?);
    let Some(monitor) = monitor else {
        return Ok(());
    };

    let work = monitor.work_area();
    let size = panel.outer_size()?;
    let x = work.position.x + ((work.size.width as i32 - size.width as i32) / 2).max(0);
    let y = work.position.y + ((work.size.height as i32 - size.height as i32) / 2).max(0);
    panel.set_position(PhysicalPosition::new(x, y))?;
    panel.show()?;
    panel.set_focus()?;
    let _ = app.emit_to("panel", "panel://shown", ());
    Ok(())
}

pub fn register_panel_events(app: &AppHandle) {
    let Some(panel) = app.get_webview_window("panel") else {
        return;
    };
    let window = panel.clone();
    panel.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let _ = window.hide();
        }
    });
}
