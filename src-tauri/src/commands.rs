use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use crate::clip::watcher;
use crate::db::{
    self,
    model::{ItemDetail, ItemPage, ListFilter, NewItem, SourceCount, Stats},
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
    pub exclude_pinned: bool,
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
            exclude_pinned: false,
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
    pub hotkey_conflict: Option<String>,
}

fn settings_view(state: &AppState) -> SettingsView {
    SettingsView {
        settings: state
            .settings
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|e| e.into_inner().clone()),
        paused: state.is_paused(),
        hotkey_conflict: state.hotkey_conflict(),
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
        exclude_pinned: params.exclude_pinned,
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
        let current = db::repo::pinned(&connection, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?;
        let next = !current;
        db::repo::set_pinned(&connection, id, next).map_err(|e| e.to_string())?;
        next
    };
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "pin" }));
    Ok(pinned)
}

#[tauri::command]
pub fn toggle_top(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let topped = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        let current = db::repo::topped(&connection, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?;
        let next = !current;
        db::repo::set_topped(&connection, id, next).map_err(|e| e.to_string())?;
        next
    };
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "top" }));
    Ok(topped)
}

#[tauri::command]
pub fn delete_item(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    // Unlink the files while the DB lock is held so a concurrent watcher
    // insert with the same hash cannot have its files removed underneath it.
    let removed = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        match db::repo::delete(&connection, id).map_err(|e| e.to_string())? {
            Some(files) => {
                storage::remove(&state.data_dir, files.image_path.as_deref());
                storage::remove(&state.data_dir, files.thumb_path.as_deref());
                true
            }
            None => false,
        }
    };
    if removed {
        let _ = app.emit("items://changed", serde_json::json!({ "reason": "delete" }));
    }
    Ok(())
}

#[tauri::command]
pub fn clear_all(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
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
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "clear" }));
    Ok(())
}

#[tauri::command]
pub fn copy_item(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let (detail, rich) = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        db::repo::get_with_rich(&connection, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?
    };
    let prepared = paste::prepare(&state.data_dir, &detail, &rich)?;
    let hash = prepared.hash.clone();
    state.remember_own_write(hash.clone());
    if let Err(error) = paste::write(prepared) {
        state.forget_own_write(&hash);
        return Err(error);
    }
    Ok(())
}

fn merge_text_rows(rows: &[Option<(String, Option<String>)>]) -> Result<(String, usize), String> {
    let mut texts = Vec::new();
    for (kind, content) in rows.iter().flatten() {
        if kind != "text" {
            continue;
        }
        if let Some(text) = content.as_deref().filter(|text| !text.is_empty()) {
            texts.push(text);
        }
    }
    if texts.is_empty() {
        return Err("没有可合并的文本内容".to_string());
    }
    Ok((texts.join("\n"), texts.len()))
}

#[tauri::command]
pub fn copy_items(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
) -> Result<usize, String> {
    let rows = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        ids.iter()
            .map(|id| db::repo::get_text(&connection, *id).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, String>>()?
    };
    let (text, count) = merge_text_rows(&rows)?;
    let record_text = text.clone();
    let prepared = paste::prepare_text(text);
    let hash = prepared.hash.clone();
    state.remember_own_write(hash.clone());
    if let Err(error) = paste::write(prepared) {
        state.forget_own_write(&hash);
        return Err(error);
    }

    if state.is_paused() {
        return Ok(count);
    }
    if record_text.len() > crate::clip::read::MAX_TEXT_BYTES {
        watcher::emit_storage_error(
            &app,
            &format!(
                "合并内容共 {} 字节，超过 {} 字节上限，已复制到剪贴板但未写入历史",
                record_text.len(),
                crate::clip::read::MAX_TEXT_BYTES
            ),
        );
        return Ok(count);
    }

    // The merged text is new content that exists nowhere else in the history,
    // so record it explicitly. The own-write hash registered above keeps the
    // watcher from inserting a duplicate of this same clipboard write.
    match record_merge(&state, &record_text, &hash) {
        Ok(false) => return Ok(count),
        Err(error) => watcher::emit_storage_error(&app, &error),
        Ok(true) => {}
    }
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "insert" }));
    Ok(count)
}

fn record_merge(state: &AppState, text: &str, hash: &str) -> Result<bool, String> {
    let connection = state.db.lock().map_err(|_| "数据库不可用".to_string())?;
    if state.is_paused() {
        return Ok(false);
    }
    store_merged_text(&connection, text, hash, crate::now_ms())
        .map_err(|e| format!("合并记录失败：{e}"))?;
    drop(connection);
    watcher::maybe_cleanup(state)?;
    Ok(true)
}

fn store_merged_text(
    conn: &rusqlite::Connection,
    text: &str,
    hash: &str,
    now: i64,
) -> rusqlite::Result<i64> {
    let item = NewItem {
        kind: "text".into(),
        content: Some(text.to_string()),
        image_path: None,
        thumb_path: None,
        hash: hash.to_string(),
        source_app: Some("ClipBox".into()),
        source_title: None,
        width: None,
        height: None,
        size_bytes: Some(text.len() as i64),
        html: None,
        rtf: None,
    };
    db::repo::upsert(conn, &item, now)
}

#[tauri::command]
pub fn paste_item(
    app: AppHandle,
    state: State<'_, AppState>,
    params: PasteParams,
) -> Result<PasteResult, String> {
    let (detail, rich) = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        db::repo::get_with_rich(&connection, params.id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?
    };
    let prepared = paste::prepare(&state.data_dir, &detail, &rich)?;
    let hash = prepared.hash.clone();
    state.remember_own_write(hash.clone());
    if let Err(error) = paste::write(prepared) {
        state.forget_own_write(&hash);
        return Err(error);
    }

    let previous = state.prev_hwnd();
    window_mgr::hide_panel(&app);

    if !params.auto_paste {
        return Ok(PasteResult {
            pasted: true,
            reason: None,
        });
    }

    // Never inject Ctrl+V without a verified target: if no foreground window
    // was captured, keystrokes could land in an arbitrary application.
    if previous == 0 {
        crate::notify::send(&app, "无法确认目标窗口，内容已复制到剪贴板");
        return Ok(PasteResult {
            pasted: false,
            reason: Some("无法确认目标窗口，请手动按 Ctrl+V".into()),
        });
    }

    // In focus-preserving mode the target never lost foreground, so do not
    // treat the original window as unreachable merely because it already had
    // focus. The final foreground check below still guards the injection.
    let already_foreground = paste::current_foreground() == previous;
    let restored = already_foreground || paste::restore_foreground(previous);
    std::thread::sleep(std::time::Duration::from_millis(120));
    if !restored || paste::current_foreground() != previous {
        crate::notify::send(&app, "焦点窗口已变化，内容已复制到剪贴板");
        return Ok(PasteResult {
            pasted: false,
            reason: Some("焦点窗口已变化，请手动按 Ctrl+V".into()),
        });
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
    let _guard = state
        .settings_update
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let before = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|e| e.into_inner().clone());
    let mut next = before.clone();
    next.apply_patch(patch)?;

    // Persist first so a runtime-only change can never diverge from disk.
    next.save(&state.data_dir)?;

    let previous_conflict = state.hotkey_conflict();
    if before.hotkey != next.hotkey {
        if let Err(error) = hotkey::apply(&app, &before.hotkey, &next.hotkey) {
            if let Err(save_error) = before.save(&state.data_dir) {
                crate::logging::line(&format!("settings rollback save failed: {save_error}"));
            }
            // Disk has been rolled back to the previous hotkey. If that hotkey
            // was already unusable (for example it failed at startup), keep
            // reporting the conflict for the hotkey that is still in effect.
            state.set_hotkey_conflict(
                previous_conflict
                    .as_ref()
                    .filter(|hotkey| **hotkey == before.hotkey)
                    .cloned(),
            );
            let _ = app.emit(
                "hotkey://conflict",
                serde_json::json!({ "accelerator": next.hotkey }),
            );
            crate::notify::send(
                &app,
                &format!("热键 {} 被其他程序占用，请在设置中更换", next.hotkey),
            );
            return Err(format!("热键不可用：{error}"));
        }
        state.set_hotkey_conflict(None);
    } else if state.hotkey_conflict().is_some() {
        // The configured hotkey failed to register earlier. Saving the same
        // value should retry it, otherwise the user would have to switch to a
        // different accelerator and back just to recover.
        match hotkey::register_initial(&app, &next.hotkey) {
            Ok(()) => state.set_hotkey_conflict(None),
            Err(error) => {
                crate::logging::line(&format!("hotkey retry failed: {error}"));
                state.set_hotkey_conflict(Some(next.hotkey.clone()));
            }
        }
    }

    if before.autostart != next.autostart {
        if let Err(error) = hotkey::apply_autostart(&app, next.autostart) {
            next.autostart = before.autostart;
            if let Err(save_error) = next.save(&state.data_dir) {
                crate::logging::line(&format!("settings correction save failed: {save_error}"));
            }
            crate::logging::line(&format!("autostart update failed: {error}"));
            crate::notify::send(&app, &format!("开机自启设置失败: {error}"));
        }
    }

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
        hotkey_conflict: state.hotkey_conflict(),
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
    if let Err(error) = std::process::Command::new("explorer").arg(&dir).spawn() {
        crate::logging::line(&format!("open logs dir failed: {error}"));
    }
    #[cfg(target_os = "macos")]
    if let Err(error) = std::process::Command::new("open").arg(&dir).spawn() {
        crate::logging::line(&format!("open logs dir failed: {error}"));
    }
    Ok(())
}

#[tauri::command]
pub fn clear_all_data(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    // Deleting rows leaves data in SQLite pages/WAL and backup files, so mark
    // the directory for a full purge and restart; setup wipes it before the
    // DB is reopened. Only pause recording once the marker is durably written,
    // otherwise a failed purge request must not change the pause state.
    std::fs::write(state.data_dir.join("purge.flag"), b"purge")
        .map_err(|error| format!("无法写入清除标记: {error}"))?;
    tray::apply_pause(&app, true);
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::path::{Path, PathBuf};

    #[test]
    fn settings_view_is_flat_camel_case_with_conflict() {
        let defaults = Settings::default();
        let view = SettingsView {
            settings: defaults.clone(),
            paused: true,
            hotkey_conflict: Some("Ctrl+Shift+V".into()),
        };
        let value = serde_json::to_value(&view).unwrap();
        assert!(value.get("settings").is_none());
        assert_eq!(value["paused"], json!(true));
        assert_eq!(value["hotkeyConflict"], json!("Ctrl+Shift+V"));
        assert_eq!(value["autoPaste"], json!(defaults.auto_paste));
        assert_eq!(value["maxItems"], json!(defaults.max_items));
        assert_eq!(value["maxDays"], json!(defaults.max_days));
    }

    #[test]
    fn settings_view_serializes_null_conflict() {
        let view = SettingsView {
            settings: Settings::default(),
            paused: false,
            hotkey_conflict: None,
        };
        let value = serde_json::to_value(&view).unwrap();
        assert_eq!(value["hotkeyConflict"], Value::Null);
        assert_eq!(value["paused"], json!(false));
    }

    #[test]
    fn list_params_default_to_full_page() {
        let params: ListParams = serde_json::from_value(json!({})).unwrap();
        assert!(params.query.is_none());
        assert!(params.kind.is_none());
        assert!(params.source.is_none());
        assert!(!params.pinned_only);
        assert_eq!(params.offset, 0);
        assert_eq!(params.limit, 100);
    }

    #[test]
    fn list_params_read_camel_case_fields() {
        let params: ListParams = serde_json::from_value(json!({
            "query": "abc",
            "kind": "text",
            "source": "code",
            "pinnedOnly": true,
            "offset": 20,
            "limit": 50
        }))
        .unwrap();
        assert_eq!(params.query.as_deref(), Some("abc"));
        assert_eq!(params.kind.as_deref(), Some("text"));
        assert_eq!(params.source.as_deref(), Some("code"));
        assert!(params.pinned_only);
        assert_eq!(params.offset, 20);
        assert_eq!(params.limit, 50);
    }

    #[test]
    fn paste_params_read_camel_case() {
        let params: PasteParams =
            serde_json::from_value(json!({ "id": 7, "autoPaste": true })).unwrap();
        assert_eq!(params.id, 7);
        assert!(params.auto_paste);
        assert!(serde_json::from_value::<PasteParams>(json!({ "id": 7 })).is_err());
    }

    #[test]
    fn absolute_joins_relative_paths_only() {
        assert_eq!(absolute(Path::new("/data"), None), None);
        assert_eq!(
            absolute(Path::new("/data"), Some("images/a.png".into())).map(PathBuf::from),
            Some(Path::new("/data").join("images/a.png"))
        );
    }

    fn text_row(kind: &str, content: Option<&str>) -> Option<(String, Option<String>)> {
        Some((kind.to_string(), content.map(str::to_string)))
    }

    #[test]
    fn merge_text_rows_keeps_selection_order() {
        let rows = vec![text_row("text", Some("C")), text_row("text", Some("A"))];
        assert_eq!(merge_text_rows(&rows).unwrap(), ("C\nA".to_string(), 2));
    }

    #[test]
    fn merge_text_rows_skips_images_missing_and_empty() {
        let rows = vec![
            text_row("text", Some("A")),
            text_row("image", None),
            None,
            text_row("text", Some("")),
            text_row("text", Some("B")),
        ];
        assert_eq!(merge_text_rows(&rows).unwrap(), ("A\nB".to_string(), 2));
    }

    #[test]
    fn merge_text_rows_rejects_empty_selection() {
        assert_eq!(
            merge_text_rows(&[None, text_row("image", None)]).unwrap_err(),
            "没有可合并的文本内容"
        );
    }

    fn merge_state(dir: &Path) -> AppState {
        let conn = crate::db::open(&dir.join("test.db")).unwrap();
        AppState::new(conn, dir.to_owned(), Settings::default())
    }

    #[test]
    fn paused_merge_leaves_history_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let state = merge_state(dir.path());
        state.set_paused(true);
        assert!(!record_merge(&state, "abc", "h").unwrap());
        assert!(!db::repo::exists(&state.db.lock().unwrap(), "h").unwrap());
    }

    #[test]
    fn merged_insert_cleans_expired_items_when_due() {
        let dir = tempfile::tempdir().unwrap();
        let state = merge_state(dir.path());
        store_merged_text(&state.db.lock().unwrap(), "expired", "old", 1).unwrap();
        assert!(record_merge(&state, "new", "new").unwrap());
        let conn = state.db.lock().unwrap();
        assert!(!db::repo::exists(&conn, "old").unwrap());
        assert!(db::repo::exists(&conn, "new").unwrap());
    }

    #[test]
    fn store_merged_text_inserts_a_clipbox_item() {
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open(&dir.path().join("test.db")).unwrap();
        let text = "A\nB";
        let hash = crate::clip::hash::hash_text(text);

        let id = store_merged_text(&conn, text, &hash, 1234).unwrap();

        let row = db::repo::get(&conn, id).unwrap().unwrap();
        assert_eq!(row.base.kind, "text");
        assert_eq!(row.content.as_deref(), Some(text));
        assert_eq!(row.base.source_app.as_deref(), Some("ClipBox"));
        assert_eq!(row.base.size_bytes, Some(3));
        assert_eq!(row.base.updated_at, 1234);
    }

    #[test]
    fn store_merged_text_bumps_an_existing_duplicate() {
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open(&dir.path().join("test.db")).unwrap();
        let hash = crate::clip::hash::hash_text("A");

        let first = store_merged_text(&conn, "A", &hash, 1000).unwrap();
        let second = store_merged_text(&conn, "A", &hash, 2000).unwrap();

        assert_eq!(first, second);
        let row = db::repo::get(&conn, second).unwrap().unwrap();
        assert_eq!(row.base.updated_at, 2000);
    }
}
