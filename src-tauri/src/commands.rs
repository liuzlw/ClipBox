use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::clip::watcher;
use crate::db::{
    self,
    model::{ItemDetail, ItemPage, ListFilter, SourceCount, Stats},
};
use crate::paste::{self, PasteResult};
use crate::settings::Settings;
use crate::state::AppState;
use crate::{hotkey, storage, tray, window_mgr};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListParams {
    pub query: Option<String>,
    pub kind: Option<String>,
    pub source: Option<String>,
    pub pinned_only: bool,
    pub offset: i64,
    pub limit: i64,
}

impl Default for ListParams {
    fn default() -> Self {
        Self {
            query: None,
            kind: None,
            source: None,
            pinned_only: false,
            offset: 0,
            limit: 100,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteParams {
    pub id: i64,
    pub auto_paste: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    pub settings: Settings,
    pub paused: bool,
}

fn settings_view(state: &AppState) -> SettingsView {
    SettingsView {
        settings: state
            .settings
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|e| e.into_inner().clone()),
        paused: state.is_paused(),
    }
}

fn absolute(data_dir: &std::path::Path, relative: Option<String>) -> Option<String> {
    relative.map(|path| data_dir.join(path).to_string_lossy().into_owned())
}

#[tauri::command]
pub fn list_items(state: State<'_, AppState>, params: ListParams) -> Result<ItemPage, String> {
    let filter = ListFilter {
        query: params.query.filter(|q| !q.trim().is_empty()),
        kind: params.kind.filter(|kind| kind == "text" || kind == "image"),
        source: params.source.filter(|source| !source.is_empty()),
        pinned_only: params.pinned_only,
    };
    let connection = state
        .db
        .lock()
        .map_err(|_| "db lock poisoned".to_string())?;
    let mut page = db::repo::list(
        &connection,
        &filter,
        params.offset.max(0),
        params.limit.clamp(1, 200),
    )
    .map_err(|e| e.to_string())?;
    for item in &mut page.items {
        item.thumb_path = absolute(&state.data_dir, item.thumb_path.take());
    }
    Ok(page)
}

#[tauri::command]
pub fn get_item(state: State<'_, AppState>, id: i64) -> Result<Option<ItemDetail>, String> {
    let connection = state
        .db
        .lock()
        .map_err(|_| "db lock poisoned".to_string())?;
    let mut detail = db::repo::get(&connection, id).map_err(|e| e.to_string())?;
    if let Some(detail) = &mut detail {
        detail.base.thumb_path = absolute(&state.data_dir, detail.base.thumb_path.take());
        detail.image_path = absolute(&state.data_dir, detail.image_path.take());
    }
    Ok(detail)
}

#[tauri::command]
pub fn toggle_pin(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let pinned = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        let current = db::repo::get(&connection, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?;
        let next = !current.base.pinned;
        db::repo::set_pinned(&connection, id, next).map_err(|e| e.to_string())?;
        next
    };
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "pin" }));
    Ok(pinned)
}

#[tauri::command]
pub fn delete_item(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let files = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        db::repo::delete(&connection, id).map_err(|e| e.to_string())?
    };
    if let Some(files) = files {
        storage::remove(&state.data_dir, files.image_path.as_deref());
        storage::remove(&state.data_dir, files.thumb_path.as_deref());
        let _ = app.emit("items://changed", serde_json::json!({ "reason": "delete" }));
    }
    Ok(())
}

#[tauri::command]
pub fn clear_all(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let files = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        db::repo::clear(&connection).map_err(|e| e.to_string())?
    };
    for files in files {
        storage::remove(&state.data_dir, files.image_path.as_deref());
        storage::remove(&state.data_dir, files.thumb_path.as_deref());
    }
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "clear" }));
    Ok(())
}

#[tauri::command]
pub fn copy_item(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let detail = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        db::repo::get(&connection, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?
    };
    let prepared = paste::prepare(&state.data_dir, &detail)?;
    state.remember_own_write(prepared.hash.clone());
    paste::write(prepared)
}

#[tauri::command]
pub fn paste_item(
    app: AppHandle,
    state: State<'_, AppState>,
    params: PasteParams,
) -> Result<PasteResult, String> {
    let detail = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        db::repo::get(&connection, params.id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?
    };
    let prepared = paste::prepare(&state.data_dir, &detail)?;
    state.remember_own_write(prepared.hash.clone());
    paste::write(prepared)?;

    let previous = state.prev_hwnd();
    window_mgr::hide_panel(&app);

    if !params.auto_paste {
        return Ok(PasteResult {
            pasted: true,
            reason: None,
        });
    }

    if previous != 0 {
        let restored = paste::restore_foreground(previous);
        std::thread::sleep(std::time::Duration::from_millis(120));
        if !restored || paste::current_foreground() != previous {
            crate::notify::send(&app, "焦点窗口已变化，内容已复制到剪贴板");
            return Ok(PasteResult {
                pasted: false,
                reason: Some("焦点窗口已变化，请手动按 Ctrl+V".into()),
            });
        }
    } else {
        std::thread::sleep(std::time::Duration::from_millis(120));
    }

    if paste::send_paste() {
        Ok(PasteResult {
            pasted: true,
            reason: None,
        })
    } else {
        crate::notify::send(&app, "内容已复制，请手动按 Ctrl+V");
        Ok(PasteResult {
            pasted: false,
            reason: Some("自动粘贴失败，内容已复制到剪贴板".into()),
        })
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsView {
    settings_view(&state)
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: Value,
) -> Result<SettingsView, String> {
    let before = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|e| e.into_inner().clone());
    let mut next = before.clone();
    next.apply_patch(patch)?;

    if before.hotkey != next.hotkey {
        hotkey::apply(&app, &before.hotkey, &next.hotkey)
            .map_err(|e| format!("热键不可用：{e}"))?;
    }
    if before.autostart != next.autostart {
        if let Err(error) = hotkey::apply_autostart(&app, next.autostart) {
            crate::logging::line(&format!("autostart update failed: {error}"));
            crate::notify::send(&app, &format!("开机自启设置失败: {error}"));
        }
    }
    next.save(&state.data_dir)?;
    *state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())? = next.clone();

    if before.max_items != next.max_items || before.max_days != next.max_days {
        watcher::run_cleanup(&app, &next);
    }

    let view = SettingsView {
        settings: next,
        paused: state.is_paused(),
    };
    let _ = app.emit("settings://changed", &view);
    Ok(view)
}

#[tauri::command]
pub fn get_sources(state: State<'_, AppState>) -> Result<Vec<SourceCount>, String> {
    let connection = state
        .db
        .lock()
        .map_err(|_| "db lock poisoned".to_string())?;
    db::repo::sources(&connection).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_stats(state: State<'_, AppState>) -> Result<Stats, String> {
    let (total, text_count, image_count, pinned_count) = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        db::repo::counts(&connection).map_err(|e| e.to_string())?
    };
    Ok(Stats {
        total,
        text_count,
        image_count,
        pinned_count,
        disk_bytes: storage::disk_usage(&state.data_dir),
    })
}

#[tauri::command]
pub fn set_paused(app: AppHandle, paused: bool) -> Result<bool, String> {
    tray::apply_pause(&app, paused);
    Ok(paused)
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) -> Result<(), String> {
    window_mgr::show_main(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) -> Result<(), String> {
    window_mgr::hide_panel(&app);
    Ok(())
}

#[tauri::command]
pub fn open_logs_dir(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state.data_dir.join("logs");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&dir).spawn();
    Ok(())
}

#[tauri::command]
pub fn clear_all_data(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        let files = db::repo::clear(&connection).map_err(|e| e.to_string())?;
        for files in files {
            storage::remove(&state.data_dir, files.image_path.as_deref());
            storage::remove(&state.data_dir, files.thumb_path.as_deref());
        }
    }
    let _ = std::fs::remove_dir_all(state.data_dir.join("images"));
    let _ = std::fs::remove_dir_all(state.data_dir.join("thumbs"));
    let _ = std::fs::remove_file(state.data_dir.join("config.json"));
    app.restart();
}
