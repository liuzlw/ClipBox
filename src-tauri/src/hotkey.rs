use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use crate::logging;

pub fn register_initial(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    app.global_shortcut()
        .register(accelerator)
        .map_err(|e| e.to_string())
}

pub fn apply(app: &AppHandle, old: &str, new: &str) -> Result<(), String> {
    if old == new {
        return Ok(());
    }
    app.global_shortcut()
        .register(new)
        .map_err(|e| e.to_string())?;
    if let Err(error) = app.global_shortcut().unregister(old) {
        logging::line(&format!("failed to unregister old hotkey {old}: {error}"));
    }
    Ok(())
}

pub fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())
    } else {
        manager.disable().map_err(|e| e.to_string())
    }
}

pub fn report_conflict(app: &AppHandle, accelerator: &str) {
    if let Some(state) = app.try_state::<crate::state::AppState>() {
        state.set_hotkey_conflict(Some(accelerator.to_string()));
    }
    logging::line(&format!("hotkey conflict: {accelerator}"));
    let _ = app.emit(
        "hotkey://conflict",
        serde_json::json!({ "accelerator": accelerator }),
    );
    crate::notify::send(
        app,
        &format!("热键 {accelerator} 被其他程序占用，请在设置中更换"),
    );
}
