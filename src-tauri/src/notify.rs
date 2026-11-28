use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn send(app: &AppHandle, body: &str) {
    if let Err(error) = app
        .notification()
        .builder()
        .title("ClipBox")
        .body(body)
        .show()
    {
        crate::logging::line(&format!("failed to show notification: {error}"));
    }
}
