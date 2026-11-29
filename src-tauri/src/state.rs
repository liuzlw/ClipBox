use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::Connection;

use crate::settings::Settings;

const IGNORE_TTL: Duration = Duration::from_secs(2);

pub struct AppState {
    pub db: Mutex<Connection>,
    pub data_dir: PathBuf,
    pub settings: Mutex<Settings>,
    pub settings_update: Mutex<()>,
    pub runtime: Mutex<RuntimeState>,
}

pub struct RuntimeState {
    pub paused: bool,
    pub ignore: VecDeque<(String, Instant)>,
    pub last_cleanup: Instant,
    pub prev_hwnd: isize,
    pub panel_shown_at: Option<Instant>,
    pub panel_show_pending: bool,
    pub hotkey_conflict: Option<String>,
}

impl AppState {
    pub fn new(connection: Connection, data_dir: PathBuf, settings: Settings) -> Self {
        Self {
            db: Mutex::new(connection),
            data_dir,
            settings: Mutex::new(settings),
            settings_update: Mutex::new(()),
            runtime: Mutex::new(RuntimeState {
                paused: false,
                ignore: VecDeque::new(),
                last_cleanup: Instant::now()
                    .checked_sub(Duration::from_secs(60))
                    .unwrap_or_else(Instant::now),
                prev_hwnd: 0,
                panel_shown_at: None,
                panel_show_pending: false,
                hotkey_conflict: None,
            }),
        }
    }

    pub fn take_ignore(&self, hash: &str) -> bool {
        let mut runtime = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        runtime
            .ignore
            .retain(|(_, at)| now.duration_since(*at) < IGNORE_TTL);
        if let Some(index) = runtime.ignore.iter().position(|(item, _)| item == hash) {
            runtime.ignore.remove(index);
            true
        } else {
            false
        }
    }

    pub fn remember_own_write(&self, hash: String) {
        let mut runtime = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        runtime.ignore.push_back((hash, Instant::now()));
        while runtime.ignore.len() > 8 {
            runtime.ignore.pop_front();
        }
    }

    pub fn forget_own_write(&self, hash: &str) {
        let mut runtime = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = runtime.ignore.iter().position(|(item, _)| item == hash) {
            runtime.ignore.remove(index);
        }
    }

    pub fn set_hotkey_conflict(&self, accelerator: Option<String>) {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .hotkey_conflict = accelerator;
    }

    pub fn hotkey_conflict(&self) -> Option<String> {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .hotkey_conflict
            .clone()
    }

    pub fn is_paused(&self) -> bool {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .paused
    }

    pub fn set_paused(&self, paused: bool) {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .paused = paused;
    }

    pub fn set_prev_hwnd(&self, hwnd: isize) {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .prev_hwnd = hwnd;
    }

    pub fn prev_hwnd(&self) -> isize {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .prev_hwnd
    }

    pub fn mark_panel_shown(&self) {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .panel_shown_at = Some(Instant::now());
    }

    pub fn panel_just_shown(&self) -> bool {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .panel_shown_at
            .is_some_and(|shown_at| shown_at.elapsed() < Duration::from_millis(250))
    }

    /// Claims the right to run a pending panel show. Returns `false` when
    /// another show (whose caret lookup is still running) already owns it.
    pub fn begin_panel_show(&self) -> bool {
        let mut runtime = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if runtime.panel_show_pending {
            false
        } else {
            runtime.panel_show_pending = true;
            true
        }
    }

    pub fn end_panel_show(&self) {
        self.runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .panel_show_pending = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> AppState {
        AppState::new(
            rusqlite::Connection::open_in_memory().unwrap(),
            std::path::PathBuf::new(),
            crate::settings::Settings::default(),
        )
    }

    #[test]
    fn ignore_hash_is_consumed_once() {
        let state = state();
        state.remember_own_write("abc".into());
        assert!(state.take_ignore("abc"));
        assert!(!state.take_ignore("abc"));
    }

    #[test]
    fn take_ignore_miss_keeps_entry() {
        let state = state();
        state.remember_own_write("abc".into());
        assert!(!state.take_ignore("other"));
        assert!(state.take_ignore("abc"));
    }

    #[test]
    fn ignore_list_is_bounded() {
        let state = state();
        for i in 0..20 {
            state.remember_own_write(format!("h{i}"));
        }
        let len = state.runtime.lock().unwrap().ignore.len();
        assert_eq!(len, 8);
    }

    #[test]
    fn pause_and_prev_hwnd_roundtrip() {
        let state = state();
        assert!(!state.is_paused());
        state.set_paused(true);
        assert!(state.is_paused());
        state.set_prev_hwnd(42);
        assert_eq!(state.prev_hwnd(), 42);
    }

    #[test]
    fn forget_own_write_removes_only_matching_entry() {
        let state = state();
        state.remember_own_write("a".into());
        state.remember_own_write("b".into());
        state.forget_own_write("a");
        assert!(!state.take_ignore("a"));
        assert!(state.take_ignore("b"));
    }

    #[test]
    fn hotkey_conflict_roundtrip_and_clear() {
        let state = state();
        assert_eq!(state.hotkey_conflict(), None);
        state.set_hotkey_conflict(Some("Ctrl+Shift+V".into()));
        assert_eq!(state.hotkey_conflict(), Some("Ctrl+Shift+V".to_string()));
        state.set_hotkey_conflict(None);
        assert_eq!(state.hotkey_conflict(), None);
    }

    #[test]
    fn panel_just_shown_is_false_initially() {
        assert!(!state().panel_just_shown());
    }

    #[test]
    fn mark_panel_shown_makes_it_just_shown() {
        let state = state();
        state.mark_panel_shown();
        assert!(state.panel_just_shown());
    }

    #[test]
    fn panel_show_pending_guard_is_exclusive() {
        let state = state();
        assert!(state.begin_panel_show());
        assert!(!state.begin_panel_show());
        state.end_panel_show();
        assert!(state.begin_panel_show());
    }
}
