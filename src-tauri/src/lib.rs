pub mod clip;
pub mod commands;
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

use tauri::Manager;
use tauri_plugin_global_shortcut::ShortcutState;

use crate::state::AppState;

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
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
    let silent = std::env::args().any(|arg| arg == "--silent");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = window_mgr::show_main(app);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        let _ = window_mgr::show_panel(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--silent"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let data_dir = handle
                .path()
                .app_data_dir()
                .map_err(|error| format!("无法定位数据目录: {error}"))?;
            std::fs::create_dir_all(&data_dir)?;
            logging::init(&data_dir);

            let (connection, recovered) = db::open_with_recovery(&data_dir.join("clipboard.db"))
                .map_err(|error| format!("数据库初始化失败: {error}"))?;
            if recovered {
                logging::line("database corrupted, rebuilt");
                notify::send(&handle, "历史数据库损坏，已备份并重新创建");
            }

            let settings = settings::Settings::load(&data_dir);
            handle.manage(AppState::new(
                connection,
                data_dir.clone(),
                settings.clone(),
            ));

            window_mgr::register_panel_events(&handle);
            window_mgr::register_main_events(&handle);
            tray::build(&handle, false)?;

            if let Err(error) = hotkey::register_initial(&handle, &settings.hotkey) {
                logging::line(&format!("hotkey registration failed: {error}"));
                hotkey::report_conflict(&handle, &settings.hotkey);
            }

            clip::watcher::spawn(handle.clone());
            clip::watcher::run_cleanup(&handle, &settings);

            if !silent {
                let _ = window_mgr::show_main(&handle);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_items,
            commands::get_item,
            commands::toggle_pin,
            commands::delete_item,
            commands::clear_all,
            commands::copy_item,
            commands::paste_item,
            commands::get_settings,
            commands::update_settings,
            commands::get_sources,
            commands::get_stats,
            commands::set_paused,
            commands::show_main_window,
            commands::hide_panel,
            commands::open_logs_dir,
            commands::clear_all_data,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
