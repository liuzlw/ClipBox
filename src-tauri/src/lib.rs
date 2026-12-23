pub mod caret;
pub mod clip;
pub mod commands;
pub mod db;
pub mod hotkey;
pub mod logging;
pub mod notify;
pub mod panel_focus;
pub mod paste;
pub mod settings;
pub mod state;
pub mod storage;
pub mod tray;
pub mod window_mgr;

use std::path::Path;

use tauri::Manager;
use tauri_plugin_global_shortcut::ShortcutState;

use crate::state::AppState;

/// Keep the marker throughout deletion, including after a crash or sharing violation.
fn purge_data_dir(data_dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(data_dir) else {
        return false;
    };
    let mut ok = true;
    for entry in entries {
        let Ok(entry) = entry else {
            ok = false;
            continue;
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            ok = false;
            continue;
        };
        let result = if kind.is_dir() && matches!(name.as_ref(), "images" | "thumbs" | "logs") {
            std::fs::remove_dir_all(entry.path())
        } else if !kind.is_dir()
            && (name.starts_with("clipboard.db")
                || matches!(
                    name.as_ref(),
                    "config.json" | "config.json.bak" | "config.json.tmp"
                ))
        {
            std::fs::remove_file(entry.path())
        } else {
            continue;
        };
        if let Err(error) = result
            && error.kind() != std::io::ErrorKind::NotFound
        {
            ok = false;
        }
    }
    ok && std::fs::remove_file(data_dir.join("purge.flag")).is_ok()
}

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

#[cfg(test)]
mod purge_tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn incomplete_purge_keeps_marker_until_retry_succeeds() {
        use std::os::windows::fs::OpenOptionsExt;
        for name in [
            "images/x.png",
            "thumbs/x.png",
            "logs/test.log",
            "config.json",
            "clipboard.db",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let file = root.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            let marker = root.join("purge.flag");
            std::fs::write(&marker, b"purge").unwrap();
            std::fs::write(&file, b"test").unwrap();
            let lock = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&file)
                .unwrap();
            assert!(!purge_data_dir(root), "{name}");
            assert!(marker.exists());
            drop(lock);
            assert!(purge_data_dir(root));
            assert!(!file.exists() && !marker.exists());
        }
    }

    #[test]
    fn purge_removes_clipboard_data_and_keeps_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("clipboard.db"), b"db").unwrap();
        std::fs::write(root.join("clipboard.db-wal"), b"wal").unwrap();
        std::fs::write(root.join("clipboard.db-shm"), b"shm").unwrap();
        std::fs::write(root.join("clipboard.db.bak"), b"bak").unwrap();
        std::fs::create_dir_all(root.join("images")).unwrap();
        std::fs::write(root.join("images/x.png"), b"x").unwrap();
        std::fs::create_dir_all(root.join("thumbs")).unwrap();
        std::fs::write(root.join("thumbs/x.png"), b"x").unwrap();
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::write(root.join("logs/app.log"), b"log").unwrap();
        std::fs::create_dir_all(root.join("other")).unwrap();
        std::fs::write(root.join("other/keep.bin"), b"keep").unwrap();
        std::fs::write(root.join("config.json"), b"{}").unwrap();
        std::fs::write(root.join("config.json.bak"), b"old config").unwrap();
        std::fs::write(root.join("config.json.tmp"), b"tmp").unwrap();
        std::fs::write(root.join("purge.flag"), b"purge").unwrap();
        std::fs::write(root.join("keep.txt"), b"keep").unwrap();

        assert!(purge_data_dir(root));

        assert!(root.join("keep.txt").exists());
        assert_eq!(std::fs::read(root.join("keep.txt")).unwrap(), b"keep");
        assert_eq!(std::fs::read(root.join("other/keep.bin")).unwrap(), b"keep");
        assert!(!root.join("clipboard.db").exists());
        assert!(!root.join("clipboard.db-wal").exists());
        assert!(!root.join("clipboard.db-shm").exists());
        assert!(!root.join("clipboard.db.bak").exists());
        assert!(!root.join("images").exists());
        assert!(!root.join("thumbs").exists());
        assert!(!root.join("logs").exists());
        assert!(!root.join("config.json").exists());
        assert!(!root.join("config.json.bak").exists());
        assert!(!root.join("config.json.tmp").exists());
        assert!(!root.join("purge.flag").exists());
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
            let purge_flag = data_dir.join("purge.flag");
            if purge_flag.try_exists()? && !purge_data_dir(&data_dir) {
                // Never start a new history that the pending purge would erase.
                let message = "数据清除未完成，请关闭占用文件的程序，再次启动 ClipBox 重试。";
                #[cfg(windows)]
                unsafe {
                    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
                    use windows::core::{HSTRING, w};
                    // SAFETY: both strings remain valid for the synchronous dialog.
                    let _ = MessageBoxW(None, &HSTRING::from(message), w!("ClipBox"), MB_ICONERROR);
                }
                #[cfg(not(windows))]
                notify::send(&handle, message);
                handle.exit(1);
                return Ok(());
            }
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

            if settings.autostart {
                if let Err(error) = hotkey::apply_autostart(&handle, true) {
                    logging::line(&format!("autostart reconcile failed: {error}"));
                    notify::send(&handle, &format!("开机自启设置失败: {error}"));
                }
            } else if let Err(error) = hotkey::apply_autostart(&handle, false) {
                logging::line(&format!("autostart reconcile failed: {error}"));
            }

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
            commands::toggle_top,
            commands::delete_item,
            commands::clear_all,
            commands::copy_item,
            commands::copy_items,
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
