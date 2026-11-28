use std::time::Duration;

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
        std::thread::sleep(Duration::from_millis(100));
        if let Err(error) = process(&self.app) {
            logging::line(&format!("clipboard process failed: {error}"));
        }
        CallbackResult::Next
    }

    fn on_clipboard_error(&mut self, error: std::io::Error) -> CallbackResult {
        logging::line(&format!("clipboard watcher error: {error}"));
        CallbackResult::Next
    }
}

fn process(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.is_paused() {
        return Ok(());
    }
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    if clip::sensitive::windows_opt_out() {
        return Ok(());
    }

    let source = clip::source::foreground();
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

    let (image_path, thumb_path, width, height, size_bytes) = match &payload.content {
        Content::Text(text) => (None, None, None, None, Some(text.len() as i64)),
        Content::Image {
            width,
            height,
            rgba,
        } => {
            let (image_path, thumb_path) =
                storage::save_image(&state.data_dir, &payload.hash, *width, *height, rgba)?;
            (
                Some(image_path),
                Some(thumb_path),
                Some(*width),
                Some(*height),
                Some(rgba.len() as i64),
            )
        }
    };

    let (source_app, source_title) = match source {
        Some(info) => (info.app, info.title),
        None => (None, None),
    };

    let new_item = NewItem {
        kind: match &payload.content {
            Content::Text(_) => "text".into(),
            Content::Image { .. } => "image".into(),
        },
        content: match &payload.content {
            Content::Text(text) => Some(text.clone()),
            Content::Image { .. } => None,
        },
        image_path,
        thumb_path,
        hash: payload.hash,
        source_app,
        source_title,
        width,
        height,
        size_bytes,
    };

    {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        db::repo::upsert(&connection, &new_item, now_ms()).map_err(|e| e.to_string())?;
    }

    let _ = app.emit("items://changed", serde_json::json!({ "reason": "insert" }));
    maybe_cleanup(app);
    Ok(())
}

fn maybe_cleanup(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let mut runtime = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if runtime.last_cleanup.elapsed() < Duration::from_secs(60) {
            return;
        }
        runtime.last_cleanup = std::time::Instant::now();
    }
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    run_cleanup(app, &settings);
}

pub fn run_cleanup(app: &AppHandle, settings: &Settings) {
    let state = app.state::<AppState>();
    let deleted = {
        let Ok(connection) = state.db.lock() else {
            return;
        };
        db::cleanup::cleanup(&connection, now_ms(), settings.max_items, settings.max_days)
    };
    if let Ok(files) = deleted {
        for file in files {
            storage::remove(&state.data_dir, file.image_path.as_deref());
            storage::remove(&state.data_dir, file.thumb_path.as_deref());
        }
    }
}
