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
        let mut master = match Master::new(Handler {
            app,
            last_sequence: None,
        }) {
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
    last_sequence: Option<u32>,
}

impl ClipboardHandler for Handler {
    fn on_clipboard_change(&mut self) -> CallbackResult {
        // Capture the foreground app before the settle delay: a password
        // manager may hide itself and return focus elsewhere while we wait.
        let sequence = clipboard_sequence();
        let source = clip::source::foreground();
        // Several queued WM_CLIPBOARDUPDATE messages can reference one snapshot.
        if sequence != 0 && self.last_sequence == Some(sequence) {
            return CallbackResult::Next;
        }
        self.last_sequence = Some(sequence);
        if self.app.state::<AppState>().is_paused() {
            return CallbackResult::Next;
        }
        let source_app = source.as_ref().and_then(|info| info.app.clone());
        std::thread::sleep(Duration::from_millis(100));
        if let Err(error) = process(&self.app, source, sequence) {
            let message = match source_app {
                Some(app) => format!("记录失败 ({app}): {error}"),
                None => format!("记录失败: {error}"),
            };
            emit_storage_error(&self.app, &message);
        }
        CallbackResult::Next
    }

    fn on_clipboard_error(&mut self, error: std::io::Error) -> CallbackResult {
        logging::line(&format!("clipboard watcher error: {error}"));
        CallbackResult::Next
    }
}

/// Builds one diagnostic line per clipboard event. Only metadata is logged:
/// the source process name is included, but never the window title or content.
fn event_line(source: Option<&clip::source::SourceInfo>, result: &str, detail: &str) -> String {
    let app = source.and_then(|info| info.app.as_deref()).unwrap_or("-");
    if detail.is_empty() {
        format!("clipboard source={app} result={result}")
    } else {
        format!("clipboard source={app} result={result} {detail}")
    }
}

/// Maps a non-payload read outcome to the `(result, detail)` fields of the
/// diagnostic line. `Payload` returns `None` because the stored line is
/// emitted later, after the size limit and database write are known.
fn read_outcome_line(outcome: &clip::read::ReadOutcome) -> Option<(&'static str, String)> {
    match outcome {
        clip::read::ReadOutcome::Payload(_) => None,
        clip::read::ReadOutcome::Empty {
            text_error,
            image_error,
        } => {
            let mut parts = Vec::new();
            if let Some(error) = text_error {
                parts.push(format!("text_error=\"{}\"", sanitize_log_value(error)));
            }
            if let Some(error) = image_error {
                parts.push(format!("image_error=\"{}\"", sanitize_log_value(error)));
            }
            Some(("no_content", parts.join(" ")))
        }
        clip::read::ReadOutcome::TextTooLarge { bytes, limit } => Some((
            "skipped",
            format!("reason=text_too_large bytes={bytes} limit={limit}"),
        )),
        clip::read::ReadOutcome::ImageTooLarge {
            width,
            height,
            limit,
        } => Some((
            "skipped",
            format!("reason=image_too_large {width}x{height} limit={limit}"),
        )),
    }
}

/// Keeps each event on a single log line even if a dependency's error text
/// contains newlines.
fn sanitize_log_value(value: &str) -> String {
    value.replace(['\r', '\n'], " ")
}

fn log_event(source: Option<&clip::source::SourceInfo>, result: &str, detail: &str) {
    logging::line(&event_line(source, result, detail));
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

enum PreparedPng {
    Encoded(Vec<u8>),
    TooLarge { png_bytes: usize },
}

/// Encodes the image once so the configured limit is applied to the PNG bytes
/// that will actually be stored, not to the much larger raw RGBA buffer.
fn prepare_image_png(
    width: u32,
    height: u32,
    rgba: &[u8],
    max_image_mb: u64,
) -> Result<PreparedPng, String> {
    let png = storage::encode_png(width, height, rgba)?;
    let limit = max_image_mb.saturating_mul(1024 * 1024);
    if png.len() as u64 > limit {
        return Ok(PreparedPng::TooLarge {
            png_bytes: png.len(),
        });
    }
    Ok(PreparedPng::Encoded(png))
}

#[cfg(windows)]
fn clipboard_sequence() -> u32 {
    // SAFETY: this Win32 query takes no handles or pointers.
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

#[cfg(not(windows))]
fn clipboard_sequence() -> u32 {
    0
}

// A newer Windows notification is queued separately. Do not attribute its
// data to the source captured for this event, even if it changed mid-read.
fn read_if_current<T>(
    sequence: u32,
    current: impl Fn() -> u32,
    read: impl FnOnce() -> T,
) -> Option<T> {
    if current() != sequence {
        return None;
    }
    let payload = read();
    (current() == sequence).then_some(payload)
}

fn process(
    app: &AppHandle,
    source: Option<clip::source::SourceInfo>,
    sequence: u32,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.is_paused() {
        log_event(source.as_ref(), "skipped", "reason=paused");
        return Ok(());
    }
    let settings = settings_snapshot(&state);

    if clip::sensitive::windows_opt_out() {
        log_event(source.as_ref(), "skipped", "reason=clipboard_opt_out");
        return Ok(());
    }

    if source.as_ref().is_some_and(|info| {
        clip::sensitive::is_blacklisted(info.app.as_deref(), &settings.blacklist)
    }) {
        log_event(source.as_ref(), "skipped", "reason=blacklist");
        return Ok(());
    }

    let Some(outcome) = read_if_current(sequence, clipboard_sequence, || {
        clip::read::read(clip::read::MAX_TEXT_BYTES)
    }) else {
        log_event(source.as_ref(), "skipped", "reason=clipboard_changed");
        return Ok(());
    };
    let payload = match outcome? {
        clip::read::ReadOutcome::Payload(payload) => payload,
        outcome => {
            if let Some((result, detail)) = read_outcome_line(&outcome) {
                log_event(source.as_ref(), result, &detail);
            }
            return Ok(());
        }
    };
    if state.take_ignore(&payload.own_write_hash) {
        log_event(source.as_ref(), "skipped", "reason=own_write");
        return Ok(());
    }

    // Encode once up front so the size limit applies to the stored PNG rather
    // than to the raw RGBA buffer (a 1080p+ screenshot is easily >10 MB raw).
    let image_png = match &payload.content {
        Content::Text(_) | Content::Rich { .. } => None,
        Content::Image {
            width,
            height,
            rgba,
        } => match prepare_image_png(*width, *height, rgba, settings.max_image_mb)? {
            PreparedPng::Encoded(png) => Some(png),
            PreparedPng::TooLarge { png_bytes } => {
                log_event(
                    source.as_ref(),
                    "skipped",
                    &format!(
                        "reason=image_over_limit png_bytes={png_bytes} limit_mb={}",
                        settings.max_image_mb
                    ),
                );
                return Ok(());
            }
        },
    };

    let (width, height, size_bytes) = match &payload.content {
        Content::Text(text) => (None, None, Some(text.len() as i64)),
        Content::Rich { text, html, rtf } => (
            None,
            None,
            Some(
                (text.len() + html.as_ref().map_or(0, Vec::len) + rtf.as_ref().map_or(0, Vec::len))
                    as i64,
            ),
        ),
        Content::Image { width, height, .. } => (
            Some(*width),
            Some(*height),
            image_png.as_ref().map(|png| png.len() as i64),
        ),
    };

    let stored_detail = match (&payload.content, image_png.as_ref()) {
        (Content::Text(text), _) => format!("kind=text bytes={}", text.len()),
        (Content::Rich { text, html, rtf }, _) => format!(
            "kind=rich text_bytes={} html_bytes={} rtf_bytes={}",
            text.len(),
            html.as_ref().map_or(0, Vec::len),
            rtf.as_ref().map_or(0, Vec::len)
        ),
        (Content::Image { width, height, .. }, Some(png)) => {
            format!("kind=image {width}x{height} png={}", png.len())
        }
        (Content::Image { width, height, .. }, None) => format!("kind=image {width}x{height}"),
    };

    let source_app = source.as_ref().and_then(|info| info.app.clone());
    let source_title = source.as_ref().and_then(|info| info.title.clone());

    let mut new_item = NewItem {
        kind: match &payload.content {
            Content::Text(_) | Content::Rich { .. } => "text".into(),
            Content::Image { .. } => "image".into(),
        },
        content: match &payload.content {
            Content::Text(text) => Some(text.clone()),
            Content::Rich { text, .. } => Some(text.clone()),
            Content::Image { .. } => None,
        },
        image_path: None,
        thumb_path: None,
        hash: payload.dedupe_hash.clone(),
        source_app,
        source_title,
        width,
        height,
        size_bytes,
        html: match &payload.content {
            Content::Rich { html, .. } => html.clone(),
            _ => None,
        },
        rtf: match &payload.content {
            Content::Rich { rtf, .. } => rtf.clone(),
            _ => None,
        },
    };

    if state.is_paused() {
        return Ok(());
    }
    let mut created = Vec::new();
    let stored = (|| -> Result<bool, String> {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        let existing = db::repo::exists(&connection, &new_item.hash).map_err(|e| e.to_string())?;
        if let (
            Content::Image {
                width,
                height,
                rgba,
            },
            Some(png),
        ) = (&payload.content, image_png.as_ref())
        {
            // Only write files for a hash we have not stored yet. Re-copying
            // an existing item must not overwrite or later remove its files.
            if !existing {
                let (image_path, thumb_path) = storage::save_encoded_image(
                    &state.data_dir,
                    &new_item.hash,
                    *width,
                    *height,
                    rgba,
                    png,
                )?;
                created.push(image_path.clone());
                created.push(thumb_path.clone());
                new_item.image_path = Some(image_path);
                new_item.thumb_path = Some(thumb_path);
            }
        }
        db::repo::upsert(&connection, &new_item, now_ms()).map_err(|e| e.to_string())?;
        Ok(existing)
    })();

    let existing = match stored {
        Ok(existing) => existing,
        Err(error) => {
            for relative in created {
                storage::remove(&state.data_dir, Some(&relative));
            }
            return Err(error);
        }
    };

    let detail = if existing {
        format!("{stored_detail} duplicate=true")
    } else {
        stored_detail
    };
    log_event(source.as_ref(), "stored", &detail);

    if let Err(error) = maybe_cleanup(&state) {
        emit_storage_error(app, &error);
    }
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "insert" }));
    Ok(())
}

pub(crate) fn maybe_cleanup(state: &AppState) -> Result<(), String> {
    {
        let mut runtime = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if runtime.last_cleanup.elapsed() < Duration::from_secs(60) {
            return Ok(());
        }
        runtime.last_cleanup = Instant::now();
    }
    // The insert notification refreshes the list after any removals.
    cleanup(state, &settings_snapshot(state)).map(|_| ())
}

pub fn run_cleanup(app: &AppHandle, settings: &Settings) {
    let state = app.state::<AppState>();
    state
        .runtime
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .last_cleanup = Instant::now();
    match cleanup(&state, settings) {
        Ok(true) => {
            let _ = app.emit("items://changed", serde_json::json!({ "reason": "delete" }));
        }
        Ok(false) => {}
        Err(error) => emit_storage_error(app, &error),
    }
}

fn cleanup(state: &AppState, settings: &Settings) -> Result<bool, String> {
    // Keep the DB locked until files are unlinked so the same hash cannot
    // be reinserted while its files are being removed.
    let connection = state
        .db
        .lock()
        .map_err(|_| "清理失败：数据库不可用".to_string())?;
    let files = db::cleanup::cleanup(&connection, now_ms(), settings.max_items, settings.max_days)
        .map_err(|error| format!("清理失败：{error}"))?;
    for file in &files {
        storage::remove(&state.data_dir, file.image_path.as_deref());
        storage::remove(&state.data_dir, file.thumb_path.as_deref());
    }
    Ok(!files.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_notification_does_not_read_new_content() {
        let value = read_if_current(1, || 2, || panic!("stale read"));
        assert!(value.is_none());
    }

    #[test]
    fn change_during_read_discards_result() {
        let current = std::cell::Cell::new(1);
        let value = read_if_current(
            1,
            || current.get(),
            || {
                current.set(2);
                "stale"
            },
        );
        assert!(value.is_none());
        assert_eq!(read_if_current(2, || current.get(), || "new"), Some("new"));
    }

    #[test]
    fn event_line_includes_source_app_and_detail() {
        let source = clip::source::SourceInfo {
            app: Some("chrome.exe".into()),
            title: Some("Secret Page - Chrome".into()),
        };

        assert_eq!(
            event_line(Some(&source), "stored", "kind=text bytes=42"),
            "clipboard source=chrome.exe result=stored kind=text bytes=42"
        );
    }

    #[test]
    fn event_line_never_includes_window_title() {
        let source = clip::source::SourceInfo {
            app: Some("chrome.exe".into()),
            title: Some("Secret Page - Chrome".into()),
        };

        let line = event_line(Some(&source), "stored", "kind=text bytes=42");

        assert!(!line.contains("Secret Page"));
    }

    #[test]
    fn event_line_uses_dash_when_source_is_missing() {
        assert_eq!(
            event_line(None, "skipped", "reason=paused"),
            "clipboard source=- result=skipped reason=paused"
        );
    }

    #[test]
    fn event_line_omits_an_empty_detail() {
        assert_eq!(
            event_line(None, "stored", ""),
            "clipboard source=- result=stored"
        );
    }

    #[test]
    fn payload_read_has_no_skip_line() {
        let outcome = clip::read::ReadOutcome::Payload(clip::read::Payload {
            content: Content::Text("secret".into()),
            dedupe_hash: "hash".into(),
            own_write_hash: "hash".into(),
        });

        assert!(read_outcome_line(&outcome).is_none());
    }

    #[test]
    fn empty_read_logs_both_probe_errors() {
        let outcome = clip::read::ReadOutcome::Empty {
            text_error: Some("no text".into()),
            image_error: Some("unsupported format".into()),
        };

        assert_eq!(
            read_outcome_line(&outcome),
            Some((
                "no_content",
                "text_error=\"no text\" image_error=\"unsupported format\"".to_string()
            ))
        );
    }

    #[test]
    fn empty_read_keeps_errors_on_one_line() {
        let outcome = clip::read::ReadOutcome::Empty {
            text_error: None,
            image_error: Some("line one\nline two".into()),
        };

        let (_, detail) = read_outcome_line(&outcome).unwrap();

        assert!(!detail.contains('\n'));
    }

    #[test]
    fn oversized_text_logs_size_and_limit() {
        let outcome = clip::read::ReadOutcome::TextTooLarge {
            bytes: 1_048_577,
            limit: 1_048_576,
        };

        assert_eq!(
            read_outcome_line(&outcome),
            Some((
                "skipped",
                "reason=text_too_large bytes=1048577 limit=1048576".to_string()
            ))
        );
    }

    #[test]
    fn oversized_image_logs_dimensions_and_limit() {
        let outcome = clip::read::ReadOutcome::ImageTooLarge {
            width: 9000,
            height: 8000,
            limit: 8192,
        };

        assert_eq!(
            read_outcome_line(&outcome),
            Some((
                "skipped",
                "reason=image_too_large 9000x8000 limit=8192".to_string()
            ))
        );
    }

    #[test]
    fn screenshot_sized_image_passes_default_limit() {
        // 1920x1440 RGBA is ~11 MB, which used to exceed the 10 MB limit even
        // though the encoded PNG is only a few KB.
        let (width, height) = (1920u32, 1440u32);
        let rgba = vec![0u8; (width * height * 4) as usize];
        assert!((rgba.len() as u64) > 10 * 1024 * 1024);

        let prepared = prepare_image_png(width, height, &rgba, 10).unwrap();

        let PreparedPng::Encoded(png) = prepared else {
            panic!("screenshot-sized images must be recorded");
        };
        assert!((png.len() as u64) < 10 * 1024 * 1024);
    }

    #[test]
    fn image_whose_png_exceeds_limit_is_skipped() {
        // High-entropy pixels so PNG cannot compress below the 1 MB limit.
        let (width, height) = (1000u32, 1000u32);
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        let mut state = 0x1234_5678u32;
        for byte in &mut rgba {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (state >> 24) as u8;
        }

        let prepared = prepare_image_png(width, height, &rgba, 1).unwrap();

        let PreparedPng::TooLarge { png_bytes } = prepared else {
            panic!("PNG over the configured limit must be skipped");
        };
        assert!(png_bytes > 1024 * 1024);
    }
}
