use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn send(app: &AppHandle, body: &str) {
    let _ = app
        .notification()
        .builder()
        .title("ClipBox")
        .body(body)
        .show();
}
