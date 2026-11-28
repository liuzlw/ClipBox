pub mod clip;
pub mod db;
pub mod hotkey;
pub mod logging;
pub mod notify;
pub mod paste;
pub mod settings;
pub mod state;
pub mod storage;
pub mod tray;
pub mod window_mgr;

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod time_tests {
    #[test]
    fn now_is_positive() {
        assert!(super::now_ms() > 0);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
