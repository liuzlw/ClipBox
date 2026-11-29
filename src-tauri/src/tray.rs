use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::state::AppState;
use crate::{logging, window_mgr};

fn build_menu(app: &AppHandle, paused: bool) -> tauri::Result<Menu<Wry>> {
    let open_panel = MenuItem::with_id(app, "open_panel", "打开面板", true, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, "pause", "暂停记录", true, paused, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open_panel, &pause, &settings, &separator, &quit])
}

pub fn build(app: &AppHandle, paused: bool) -> tauri::Result<()> {
    let menu = build_menu(app, paused)?;
    if let Some(tray) = app.tray_by_id("main-tray") {
        tray.set_menu(Some(menu))?;
        let _ = tray.set_tooltip(Some(if paused {
            "ClipBox（已暂停记录）"
        } else {
            "ClipBox"
        }));
        return Ok(());
    }

    let Some(icon) = app.default_window_icon().cloned() else {
        logging::line("tray icon missing");
        return Ok(());
    };
    TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("ClipBox")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open_panel" => {
                let _ = window_mgr::show_panel(app);
            }
            "pause" => {
                let _ = toggle_pause(app);
            }
            "settings" => {
                let _ = window_mgr::show_main(app);
                let _ = app.emit_to("main", "nav://settings", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = window_mgr::show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn apply_pause(app: &AppHandle, paused: bool) {
    if let Some(state) = app.try_state::<AppState>() {
        state.set_paused(paused);
    }
    let _ = app.emit(
        "recording://paused",
        serde_json::json!({ "paused": paused }),
    );
    let _ = build(app, paused);
}

pub fn toggle_pause(app: &AppHandle) -> bool {
    let paused = app
        .try_state::<AppState>()
        .map(|state| !state.is_paused())
        .unwrap_or(false);
    apply_pause(app, paused);
    paused
}
