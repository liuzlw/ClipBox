use std::time::{Duration, Instant};

use clipboard_master::{CallbackResult, ClipboardHandler, Master};
use tauri::{AppHandle, Emitter, Manager};

use crate::clip::{self, read::Content};
use crate::db::{self, model::NewItem};
use crate::settings::Settings;
use crate::state::AppState;
use crate::{logging, now_ms, storage};

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut master = match Master::new(Handler { app }) {
            Ok(master) => master,
            Err(error) => {
                logging::line(&format!("clipboard watcher start failed: {error}"));
                return;
            }
        };
        if let Err(error) = master.run() {
            logging::line(&format!("clipboard watcher stopped: {error}"));
        }
    });
}

struct Handler {
    app: AppHandle,
}

impl ClipboardHandler for Handler {
    fn on_clipboard_change(&mut self) -> CallbackResult {
        // Capture the foreground app before the settle delay: a password
        // manager may hide itself and return focus elsewhere while we wait.
        let source = clip::source::foreground();
        std::thread::sleep(Duration::from_millis(100));
        if let Err(error) = process(&self.app, source) {
            emit_storage_error(&self.app, &format!("记录失败: {error}"));
        }
        CallbackResult::Next
    }

    fn on_clipboard_error(&mut self, error: std::io::Error) -> CallbackResult {
        logging::line(&format!("clipboard watcher error: {error}"));
        CallbackResult::Next
    }
}

fn settings_snapshot(state: &AppState) -> Settings {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|e| e.into_inner().clone())
}

pub fn emit_storage_error(app: &AppHandle, message: &str) {
    logging::line(message);
    let _ = app.emit("storage://error", serde_json::json!({ "message": message }));
}

fn process(app: &AppHandle, source: Option<clip::source::SourceInfo>) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.is_paused() {
        return Ok(());
    }
    let settings = settings_snapshot(&state);

    if clip::sensitive::windows_opt_out() {
        return Ok(());
    }

    if let Some(info) = &source {
        if clip::sensitive::is_blacklisted(info.app.as_deref(), &settings.blacklist) {
            return Ok(());
        }
    }

    let Some(payload) = clip::read::read(settings.max_image_mb, 1024 * 1024)? else {
        return Ok(());
    };
    if state.take_ignore(&payload.hash) {
        return Ok(());
    }

    let (width, height, size_bytes) = match &payload.content {
        Content::Text(text) => (None, None, Some(text.len() as i64)),
        Content::Image {
            width,
            height,
            rgba,
        } => (Some(*width), Some(*height), Some(rgba.len() as i64)),
    };

    let (source_app, source_title) = match source {
        Some(info) => (info.app, info.title),
        None => (None, None),
    };

    let mut new_item = NewItem {
        kind: match &payload.content {
            Content::Text(_) => "text".into(),
            Content::Image { .. } => "image".into(),
        },
        content: match &payload.content {
            Content::Text(text) => Some(text.clone()),
            Content::Image { .. } => None,
        },
        image_path: None,
        thumb_path: None,
        hash: payload.hash,
        source_app,
        source_title,
        width,
        height,
        size_bytes,
    };

    let mut created = Vec::new();
    let stored = (|| -> Result<(), String> {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        if let Content::Image {
            width,
            height,
            rgba,
        } = &payload.content
        {
            // Only write files for a hash we have not stored yet. Re-copying
            // an existing item must not overwrite or later remove its files.
            if !db::repo::exists(&connection, &new_item.hash).map_err(|e| e.to_string())? {
                let (image_path, thumb_path) =
                    storage::save_image(&state.data_dir, &new_item.hash, *width, *height, rgba)?;
                created.push(image_path.clone());
                created.push(thumb_path.clone());
                new_item.image_path = Some(image_path);
                new_item.thumb_path = Some(thumb_path);
            }
        }
        db::repo::upsert(&connection, &new_item, now_ms()).map_err(|e| e.to_string())?;
        Ok(())
    })();

    if let Err(error) = stored {
        for relative in created {
            storage::remove(&state.data_dir, Some(&relative));
        }
        return Err(error);
    }

    let _ = app.emit("items://changed", serde_json::json!({ "reason": "insert" }));
    maybe_cleanup(app);
    Ok(())
}

fn maybe_cleanup(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let runtime = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if runtime.last_cleanup.elapsed() < Duration::from_secs(60) {
            return;
        }
    }
    let settings = settings_snapshot(&state);
    run_cleanup(app, &settings);
}

pub fn run_cleanup(app: &AppHandle, settings: &Settings) {
    let state = app.state::<AppState>();
    {
        let mut runtime = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
        runtime.last_cleanup = Instant::now();
    }
    // Remove the returned files while still holding the DB lock: a concurrent
    // watcher insert of the same hash must not have its freshly written files
    // unlinked by this cleanup pass.
    let removed = {
        let Ok(connection) = state.db.lock() else {
            emit_storage_error(app, "清理失败: 数据库不可用");
            return;
        };
        match db::cleanup::cleanup(&connection, now_ms(), settings.max_items, settings.max_days) {
            Ok(files) => {
                let removed = !files.is_empty();
                for file in files {
                    storage::remove(&state.data_dir, file.image_path.as_deref());
                    storage::remove(&state.data_dir, file.thumb_path.as_deref());
                }
                removed
            }
            Err(error) => {
                drop(connection);
                emit_storage_error(app, &format!("清理失败: {error}"));
                return;
            }
        }
    };
    if removed {
        let _ = app.emit("items://changed", serde_json::json!({ "reason": "delete" }));
    }
}
