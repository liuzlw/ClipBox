//! Focus-preserving panel mode for VS Code-family editors on Windows.
//!
//! VS Code closes its Quick Input (Ctrl+P / Ctrl+T / command palette, ...) as
//! soon as the editor window loses activation. Showing a normal focused panel
//! therefore dismisses the input the user was typing into. In that situation
//! the panel is shown with `WS_EX_NOACTIVATE`, the editor keeps focus, and
//! low-level hooks handle the keys the panel needs:
//!
//! * navigation and action keys are forwarded to the panel as synthetic
//!   `panel://key` events;
//! * the first printable key gives the panel focus so the existing search box
//!   and IME keep working;
//! * losing a mouse click outside the panel (or pressing Alt/Win unless those
//!   modifiers are part of the hotkey) dismisses the panel.
//!
//! Opening the panel and selecting with arrows/Enter/mouse never deactivates
//! the editor; only typing hands focus to ClipBox.

mod keys {
    pub const BACK: u32 = 0x08;
    pub const TAB: u32 = 0x09;
    pub const RETURN: u32 = 0x0D;
    pub const SHIFT: u32 = 0x10;
    pub const CONTROL: u32 = 0x11;
    pub const MENU: u32 = 0x12;
    pub const ESCAPE: u32 = 0x1B;
    pub const SPACE: u32 = 0x20;
    pub const PAGEUP: u32 = 0x21;
    pub const PAGEDOWN: u32 = 0x22;
    pub const END: u32 = 0x23;
    pub const HOME: u32 = 0x24;
    pub const LEFT: u32 = 0x25;
    pub const UP: u32 = 0x26;
    pub const RIGHT: u32 = 0x27;
    pub const DOWN: u32 = 0x28;
    pub const INSERT: u32 = 0x2D;
    pub const DELETE: u32 = 0x2E;
    pub const D: u32 = 0x44;
    pub const P: u32 = 0x50;
    pub const LWIN: u32 = 0x5B;
    pub const RWIN: u32 = 0x5C;
    pub const F1: u32 = 0x70;
    pub const LSHIFT: u32 = 0xA0;
    pub const RSHIFT: u32 = 0xA1;
    pub const LCONTROL: u32 = 0xA2;
    pub const RCONTROL: u32 = 0xA3;
    pub const LMENU: u32 = 0xA4;
    pub const RMENU: u32 = 0xA5;
    pub const OEM_1: u32 = 0xBA;
    pub const OEM_PLUS: u32 = 0xBB;
    pub const OEM_COMMA: u32 = 0xBC;
    pub const OEM_MINUS: u32 = 0xBD;
    pub const OEM_PERIOD: u32 = 0xBE;
    pub const OEM_2: u32 = 0xBF;
    pub const OEM_3: u32 = 0xC0;
    pub const OEM_4: u32 = 0xDB;
    pub const OEM_5: u32 = 0xDC;
    pub const OEM_6: u32 = 0xDD;
    pub const OEM_7: u32 = 0xDE;
}

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;

const COMMAND_MODS: u32 = MOD_CONTROL | MOD_ALT | MOD_WIN;

/// Editors that dismiss transient inputs when their window loses activation.
/// `source::foreground` already lowercases the executable name.
const FOCUS_PRESERVING_APPS: &[&str] = &[
    "code.exe",
    "code - insiders.exe",
    "cursor.exe",
    "vscodium.exe",
    "windsurf.exe",
    "trae.exe",
];

/// A Windows virtual-key accelerator parsed from the configured hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HotkeyChord {
    vk: u32,
    mods: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyPlan {
    /// Let the key reach the system so `RegisterHotKey` toggles the panel.
    Hotkey,
    /// Swallow the key and forward this synthetic key to the panel.
    Action { key: &'static str, ctrl: bool },
    /// A printable key: activate the panel and let this key reach it.
    Activate,
    /// Swallow/dismiss: the panel hides and the key goes to the target.
    Dismiss,
    /// Modifier or otherwise inert key: pass through without changing mode.
    Pass,
}

/// Focus policy depends on the editor, not on our accelerator parser.
pub fn should_preserve_focus(app: Option<&str>) -> bool {
    let Some(app) = app else {
        return false;
    };
    let app = app.to_ascii_lowercase();
    FOCUS_PRESERVING_APPS.contains(&app.as_str())
}

fn parse_hotkey(input: &str) -> Option<HotkeyChord> {
    let mut mods = 0u32;
    let mut key = None;
    for raw in input.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            return None;
        }
        match token.to_ascii_uppercase().as_str() {
            "ALT" | "OPTION" => mods |= MOD_ALT,
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "SHIFT" => mods |= MOD_SHIFT,
            "SUPER" | "CMD" | "COMMAND" | "META" | "WIN" | "WINDOWS" => mods |= MOD_WIN,
            "COMMANDORCONTROL" | "COMMANDORCTRL" | "CMDORCTRL" | "CMDORCONTROL" => {
                mods |= if cfg!(target_os = "macos") {
                    MOD_WIN
                } else {
                    MOD_CONTROL
                };
            }
            _ => {
                if key.is_some() {
                    return None;
                }
                key = Some(parse_key_token(token)?);
            }
        }
    }
    key.map(|vk| HotkeyChord { vk, mods })
}

fn parse_key_token(token: &str) -> Option<u32> {
    let up = token.to_ascii_uppercase();
    let vk = match up.as_str() {
        "SPACE" => keys::SPACE,
        "ENTER" => keys::RETURN,
        "TAB" => keys::TAB,
        "ESC" | "ESCAPE" => keys::ESCAPE,
        "BACKSPACE" => keys::BACK,
        "DELETE" | "DEL" => keys::DELETE,
        "INSERT" | "INS" => keys::INSERT,
        "UP" | "ARROWUP" => keys::UP,
        "DOWN" | "ARROWDOWN" => keys::DOWN,
        "LEFT" | "ARROWLEFT" => keys::LEFT,
        "RIGHT" | "ARROWRIGHT" => keys::RIGHT,
        "HOME" => keys::HOME,
        "END" => keys::END,
        "PAGEUP" => keys::PAGEUP,
        "PAGEDOWN" => keys::PAGEDOWN,
        "BACKQUOTE" | "`" => keys::OEM_3,
        "BACKSLASH" | "\\" => keys::OEM_5,
        "BRACKETLEFT" | "[" => keys::OEM_4,
        "BRACKETRIGHT" | "]" => keys::OEM_6,
        "COMMA" | "," => keys::OEM_COMMA,
        "EQUAL" | "=" => keys::OEM_PLUS,
        "MINUS" | "-" => keys::OEM_MINUS,
        "PERIOD" | "." => keys::OEM_PERIOD,
        "QUOTE" | "'" => keys::OEM_7,
        "SEMICOLON" | ";" => keys::OEM_1,
        "SLASH" | "/" => keys::OEM_2,
        _ => parse_named_key(&up)?,
    };
    Some(vk)
}

fn parse_named_key(up: &str) -> Option<u32> {
    // "A" / "KeyA", "0" / "Digit0", "F1".."F24"
    if up.len() == 1 {
        let byte = up.as_bytes()[0];
        if byte.is_ascii_uppercase() || byte.is_ascii_digit() {
            return Some(byte as u32);
        }
        return None;
    }
    if let Some(letter) = up.strip_prefix("KEY") {
        if letter.len() == 1 && letter.as_bytes()[0].is_ascii_uppercase() {
            return Some(letter.as_bytes()[0] as u32);
        }
    }
    if let Some(digit) = up.strip_prefix("DIGIT") {
        if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() {
            return Some(digit.as_bytes()[0] as u32);
        }
    }
    if let Some(number) = up.strip_prefix('F') {
        if let Ok(number) = number.parse::<u32>() {
            if (1..=24).contains(&number) {
                return Some(keys::F1 + number - 1);
            }
        }
    }
    None
}

fn is_printable_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x20 // space
            | 0x30..=0x39 // digits
            | 0x41..=0x5A // letters
            | 0x60..=0x6F // numpad digits and operators
            | 0xBA..=0xC2 // OEM punctuation and ABNT keys
            | 0xDB..=0xDF // more OEM punctuation
            | 0xE2 // OEM_102
            | 0xE5 // VK_PROCESSKEY (IME)
    )
}

fn modifier_plan(vk: u32, hotkey: HotkeyChord) -> Option<KeyPlan> {
    match vk {
        keys::SHIFT
        | keys::LSHIFT
        | keys::RSHIFT
        | keys::CONTROL
        | keys::LCONTROL
        | keys::RCONTROL => Some(KeyPlan::Pass),
        keys::MENU | keys::LMENU | keys::RMENU => Some(if hotkey.mods & MOD_ALT != 0 {
            KeyPlan::Pass
        } else {
            KeyPlan::Dismiss
        }),
        keys::LWIN | keys::RWIN => Some(if hotkey.mods & MOD_WIN != 0 {
            KeyPlan::Pass
        } else {
            KeyPlan::Dismiss
        }),
        _ => None,
    }
}

fn plan_key(vk: u32, mods: u32, hotkey: HotkeyChord) -> KeyPlan {
    if vk == hotkey.vk && mods == hotkey.mods {
        return KeyPlan::Hotkey;
    }
    if mods & COMMAND_MODS == 0 {
        return match vk {
            keys::UP => KeyPlan::Action {
                key: "ArrowUp",
                ctrl: false,
            },
            keys::DOWN => KeyPlan::Action {
                key: "ArrowDown",
                ctrl: false,
            },
            keys::RETURN => KeyPlan::Action {
                key: "Enter",
                ctrl: false,
            },
            keys::ESCAPE => KeyPlan::Action {
                key: "Escape",
                ctrl: false,
            },
            keys::DELETE => KeyPlan::Action {
                key: "Delete",
                ctrl: false,
            },
            keys::BACK => KeyPlan::Action {
                key: "Backspace",
                ctrl: false,
            },
            _ if is_printable_vk(vk) => KeyPlan::Activate,
            _ => KeyPlan::Dismiss,
        };
    }
    if mods == MOD_CONTROL {
        return match vk {
            keys::RETURN => KeyPlan::Action {
                key: "Enter",
                ctrl: true,
            },
            keys::D => KeyPlan::Action {
                key: "d",
                ctrl: true,
            },
            keys::P => KeyPlan::Action {
                key: "p",
                ctrl: true,
            },
            _ => KeyPlan::Dismiss,
        };
    }
    KeyPlan::Dismiss
}

// If Windows delivers a navigation key without invoking the low-level hook,
// the editor must not receive it. Never reserve printable or destructive keys.
#[cfg(any(windows, test))]
const PANEL_KEYS: &[(u32, u32)] = &[
    (keys::UP, 0),
    (keys::DOWN, 0),
    (keys::RETURN, 0),
    (keys::RETURN, MOD_CONTROL),
    (keys::ESCAPE, 0),
];

#[cfg(windows)]
mod imp {
    use super::*;

    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};

    use tauri::{AppHandle, Emitter, Manager};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    };
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, HHOOK, HWND_TOPMOST, KBDLLHOOKSTRUCT, KillTimer, MA_NOACTIVATE,
        MSLLHOOKSTRUCT, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SetForegroundWindow, SetTimer, SetWindowPos, SetWindowsHookExW, ShowWindow,
        UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP,
        WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
        WM_SYSKEYUP, WM_TIMER, WM_XBUTTONDOWN, WS_EX_NOACTIVATE,
    };

    struct HookState {
        app: AppHandle,
        panel: isize,
        editor: isize,
        registered: Vec<(i32, KeyPlan)>,
        hotkey: HotkeyChord,
        swallowed: [bool; 256],
    }

    static STATE: Mutex<Option<HookState>> = Mutex::new(None);
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static KEYBOARD_HOOK: AtomicIsize = AtomicIsize::new(0);
    static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
    static GENERATION: AtomicU64 = AtomicU64::new(0);

    fn state() -> std::sync::MutexGuard<'static, Option<HookState>> {
        STATE.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn hwnd(value: isize) -> HWND {
        HWND(value as *mut c_void)
    }

    fn hhook(value: isize) -> HHOOK {
        HHOOK(value as *mut c_void)
    }

    fn panel_hwnd(app: &AppHandle) -> Option<isize> {
        app.get_webview_window("panel")
            .and_then(|window| window.hwnd().ok())
            .map(|handle| handle.0 as isize)
    }

    fn has_no_activate(hwnd_value: isize) -> bool {
        // SAFETY: querying an extended style of the panel window is read-only.
        unsafe {
            (GetWindowLongPtrW(hwnd(hwnd_value), GWL_EXSTYLE) & WS_EX_NOACTIVATE.0 as isize) != 0
        }
    }

    /// Mark the panel window as non-focusable through Tauri's window flags.
    /// Tauri owns GWL_EXSTYLE while it applies flags (including on show), so
    /// the style must come from its focusable flag instead of being patched
    /// behind its back. Must be called on the main thread so the flag update is
    /// applied before the window is shown.
    pub fn show_passive(app: &AppHandle, editor: isize) -> Result<(), String> {
        let window = app.get_webview_window("panel").ok_or("面板窗口不可用")?;
        let panel = panel_hwnd(app).ok_or("面板句柄不可用")?;
        window.set_focusable(false).map_err(|e| e.to_string())?;
        if !has_no_activate(panel) {
            return Err("无法启用非激活面板".into());
        }
        arm(app, panel, editor)?;
        if editor == 0 || crate::paste::current_foreground() != editor {
            return Err("编辑器焦点已变化".into());
        }
        // Tao's normal show uses SW_SHOW even for a non-focusable window.
        // Keep its visibility flag off until the explicit handoff on typing.
        // SAFETY: this is our live panel, on its owner thread.
        unsafe {
            SetWindowPos(
                hwnd(panel),
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .map_err(|e| e.to_string())
        }
    }

    pub fn hide(app: &AppHandle) {
        suspend(app);
        if let Some(window) = app.get_webview_window("panel") {
            if let Some(panel) = panel_hwnd(app).filter(|p| has_no_activate(*p)) {
                // Pair the native passive show with a native hide. Tao still
                // considers this window hidden and may skip its own hide.
                unsafe {
                    let _ = ShowWindow(hwnd(panel), SW_HIDE);
                }
            }
            let _ = window.hide();
            let _ = window.set_focusable(true);
        }
    }

    fn current_mods() -> u32 {
        // SAFETY: GetAsyncKeyState is a pure query and may be called from any thread.
        let down = |vk: u32| unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 };
        let mut mods = 0;
        if down(keys::CONTROL) || down(keys::LCONTROL) || down(keys::RCONTROL) {
            mods |= MOD_CONTROL;
        }
        if down(keys::SHIFT) || down(keys::LSHIFT) || down(keys::RSHIFT) {
            mods |= MOD_SHIFT;
        }
        if down(keys::MENU) || down(keys::LMENU) || down(keys::RMENU) {
            mods |= MOD_ALT;
        }
        if down(keys::LWIN) || down(keys::RWIN) {
            mods |= MOD_WIN;
        }
        mods
    }

    fn force_foreground(panel: isize) -> bool {
        let target = hwnd(panel);
        // SAFETY: all handles are live windows; AttachThreadInput is balanced.
        unsafe {
            if GetForegroundWindow() == target {
                return true;
            }
            let current = GetForegroundWindow();
            let my_thread = GetCurrentThreadId();
            let foreground_thread = GetWindowThreadProcessId(current, None);
            let attached = foreground_thread != 0 && foreground_thread != my_thread;
            if attached {
                let _ = AttachThreadInput(my_thread, foreground_thread, true);
            }
            let _ = SetForegroundWindow(target);
            if attached {
                let _ = AttachThreadInput(my_thread, foreground_thread, false);
            }
            GetForegroundWindow() == target
        }
    }

    const SUBCLASS_ID: usize = 0x4342;
    const FIRST_KEY_ID: i32 = 0x4300;

    // SAFETY: installed only on our panel's owner thread. Never hold the state
    // lock across Tauri calls or the next window procedure (both may reenter).
    unsafe extern "system" fn panel_proc(
        window: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        if ACTIVE.load(Ordering::Acquire) {
            if msg == WM_MOUSEACTIVATE {
                return LRESULT(MA_NOACTIVATE as isize);
            }
            if (msg == WM_TIMER && w.0 == SUBCLASS_ID) || msg == WM_HOTKEY {
                let snapshot = state().as_ref().map(|s| {
                    (
                        s.app.clone(),
                        s.editor,
                        s.registered
                            .iter()
                            .find(|(id, _)| *id as usize == w.0)
                            .map(|(_, plan)| *plan),
                    )
                });
                if let Some((app, editor, action)) = snapshot {
                    if crate::paste::current_foreground() != editor {
                        hide(&app);
                        return LRESULT(0);
                    }
                    if msg == WM_TIMER {
                        return LRESULT(0);
                    }
                    if let Some(KeyPlan::Action { key, ctrl }) = action {
                        emit_key(&app, key, ctrl, false);
                        return LRESULT(0);
                    }
                }
            }
        }
        unsafe { DefSubclassProc(window, msg, w, l) }
    }

    fn uninstall_hooks_raw() {
        ACTIVE.store(false, Ordering::Release);
        let keyboard = KEYBOARD_HOOK.swap(0, Ordering::AcqRel);
        if keyboard != 0 {
            // SAFETY: the handle was returned by SetWindowsHookExW above.
            unsafe {
                let _ = UnhookWindowsHookEx(hhook(keyboard));
            }
        }
        let mouse = MOUSE_HOOK.swap(0, Ordering::AcqRel);
        if mouse != 0 {
            // SAFETY: the handle was returned by SetWindowsHookExW above.
            unsafe {
                let _ = UnhookWindowsHookEx(hhook(mouse));
            }
        }
        let previous = state().take();
        if let Some(previous) = previous {
            let window = hwnd(previous.panel);
            // SAFETY: only release keys successfully registered for this panel.
            unsafe {
                for (id, _) in previous.registered {
                    let _ = UnregisterHotKey(Some(window), id);
                }
                let _ = KillTimer(Some(window), SUBCLASS_ID);
                let _ = RemoveWindowSubclass(window, Some(panel_proc), SUBCLASS_ID);
            }
        }
    }

    fn schedule_uninstall(app: &AppHandle) {
        ACTIVE.store(false, Ordering::Release);
        let generation = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        let app = app.clone();
        let _ = app.run_on_main_thread(move || {
            if GENERATION.load(Ordering::Acquire) == generation {
                uninstall_hooks_raw();
            }
        });
    }

    fn emit_key(app: &AppHandle, key: &'static str, ctrl: bool, repeat: bool) {
        let dispatcher = app.clone();
        let handle = app.clone();
        let _ = dispatcher.run_on_main_thread(move || {
            let payload = serde_json::json!({
                "key": key,
                "ctrlKey": ctrl,
                "metaKey": false,
                "repeat": repeat,
            });
            let _ = handle.emit_to("panel", "panel://key", payload);
        });
    }

    fn pass(hook: isize, code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let hook = if hook == 0 { None } else { Some(hhook(hook)) };
        // SAFETY: forwarding an unmodified hook call to the next handler.
        unsafe { CallNextHookEx(hook, code, wparam, lparam) }
    }

    // SAFETY: low-level hook callbacks are invoked by Windows on the thread that
    // installed the hook. We only read the documented struct from lparam and
    // never unwind across the FFI boundary (no panicking calls in the hot path).
    unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let hook = KEYBOARD_HOOK.load(Ordering::Acquire);
        if code < 0 || !ACTIVE.load(Ordering::Acquire) || lparam.0 == 0 {
            return pass(hook, code, wparam, lparam);
        }
        let message = wparam.0 as u32;
        let key_down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        let key_up = message == WM_KEYUP || message == WM_SYSKEYUP;
        if !key_down && !key_up {
            return pass(hook, code, wparam, lparam);
        }
        // SAFETY: for a non-negative hook code lparam points to KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let vk = info.vkCode;
        if vk >= 256 {
            return pass(hook, code, wparam, lparam);
        }

        let (app, panel, editor, hotkey) = {
            let guard = state();
            match guard.as_ref() {
                Some(current) => (
                    current.app.clone(),
                    current.panel,
                    current.editor,
                    current.hotkey,
                ),
                None => return pass(hook, code, wparam, lparam),
            }
        };

        if crate::paste::current_foreground() != editor {
            return pass(hook, code, wparam, lparam);
        }
        if key_up {
            let mut guard = state();
            if let Some(current) = guard.as_mut() {
                if current.swallowed[vk as usize] {
                    current.swallowed[vk as usize] = false;
                    return LRESULT(1);
                }
            }
            return pass(hook, code, wparam, lparam);
        }

        if let Some(plan) = modifier_plan(vk, hotkey) {
            if plan == KeyPlan::Dismiss {
                schedule_uninstall(&app);
                emit_key(&app, "Escape", false, false);
            }
            return pass(hook, code, wparam, lparam);
        }

        let mods = current_mods();
        match plan_key(vk, mods, hotkey) {
            KeyPlan::Hotkey | KeyPlan::Pass => pass(hook, code, wparam, lparam),
            KeyPlan::Action { key, ctrl } => {
                let repeat = {
                    let mut guard = state();
                    match guard.as_mut() {
                        Some(current) => {
                            let repeat = current.swallowed[vk as usize];
                            current.swallowed[vk as usize] = true;
                            repeat
                        }
                        None => false,
                    }
                };
                emit_key(&app, key, ctrl, repeat);
                LRESULT(1)
            }
            KeyPlan::Activate => {
                schedule_uninstall(&app);
                // Sync Tao's visibility flag now that activation is intentional.
                let focusable = app.get_webview_window("panel").is_some_and(|window| {
                    window
                        .set_focusable(true)
                        .and_then(|_| window.show())
                        .is_ok()
                });
                if focusable && force_foreground(panel) {
                    if let Some(app_state) = app.try_state::<crate::state::AppState>() {
                        app_state.mark_panel_shown();
                    }
                    pass(hook, code, wparam, lparam)
                } else {
                    hide(&app);
                    LRESULT(1)
                }
            }
            KeyPlan::Dismiss => {
                schedule_uninstall(&app);
                emit_key(&app, "Escape", false, false);
                pass(hook, code, wparam, lparam)
            }
        }
    }

    // SAFETY: see keyboard_hook. For non-negative codes lparam points to
    // MSLLHOOKSTRUCT. The hook only observes button-down messages.
    unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let hook = MOUSE_HOOK.load(Ordering::Acquire);
        if code < 0 || !ACTIVE.load(Ordering::Acquire) || lparam.0 == 0 {
            return pass(hook, code, wparam, lparam);
        }
        let message = wparam.0 as u32;
        if !matches!(
            message,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        ) {
            return pass(hook, code, wparam, lparam);
        }
        let (app, panel) = {
            let guard = state();
            match guard.as_ref() {
                Some(current) => (current.app.clone(), current.panel),
                None => return pass(hook, code, wparam, lparam),
            }
        };
        // SAFETY: valid MSLLHOOKSTRUCT for non-negative hook codes.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let inside = {
            let mut rect = RECT::default();
            // SAFETY: querying the panel window rectangle.
            let rect_ok = unsafe { GetWindowRect(hwnd(panel), &mut rect).is_ok() };
            rect_ok
                && info.pt.x >= rect.left
                && info.pt.x < rect.right
                && info.pt.y >= rect.top
                && info.pt.y < rect.bottom
        };
        if !inside {
            schedule_uninstall(&app);
            emit_key(&app, "Escape", false, false);
        }
        pass(hook, code, wparam, lparam)
    }

    /// Install the low-level hooks for the passive panel. Must be
    /// called from the main thread (the low-level hook callbacks run on it).
    fn arm(app: &AppHandle, panel: isize, editor: isize) -> Result<(), String> {
        ACTIVE.store(false, Ordering::Release);
        uninstall_hooks_raw();
        GENERATION.fetch_add(1, Ordering::AcqRel);

        let hotkey_text = app
            .try_state::<crate::state::AppState>()
            .ok_or_else(|| "应用状态不可用".to_string())?
            .settings
            .lock()
            .map(|settings| settings.hotkey.clone())
            .unwrap_or_default();
        // An unknown accelerator must never switch the editor to active show.
        let hotkey = parse_hotkey(&hotkey_text).unwrap_or(HotkeyChord { vk: 0, mods: 0 });

        *state() = Some(HookState {
            app: app.clone(),
            panel,
            editor,
            registered: Vec::new(),
            hotkey,
            swallowed: [false; 256],
        });

        // SAFETY: installing a low-level hook with the module handle of the
        // current executable; the callback has the required signature.
        let module = unsafe { GetModuleHandleW(None) }.map_err(|error| error.to_string())?;
        let keyboard = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_hook),
                Some(HINSTANCE(module.0)),
                0,
            )
        };
        let keyboard = match keyboard {
            Ok(handle) => handle,
            Err(error) => {
                uninstall_hooks_raw();
                return Err(format!("安装键盘钩子失败: {error}"));
            }
        };
        KEYBOARD_HOOK.store(keyboard.0 as isize, Ordering::Release);

        // SAFETY: same as above for the mouse hook.
        let mouse = unsafe {
            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), Some(HINSTANCE(module.0)), 0)
        };
        let mouse = match mouse {
            Ok(handle) => handle,
            Err(error) => {
                uninstall_hooks_raw();
                return Err(format!("安装鼠标钩子失败: {error}"));
            }
        };
        MOUSE_HOOK.store(mouse.0 as isize, Ordering::Release);
        let window = hwnd(panel);
        // SAFETY: the panel belongs to this thread. The timer bounds the
        // lifetime of the shortcuts even if Windows stops delivering hooks.
        unsafe {
            if !SetWindowSubclass(window, Some(panel_proc), SUBCLASS_ID, 0).as_bool()
                || SetTimer(Some(window), SUBCLASS_ID, 80, None) == 0
            {
                return Err("无法监控编辑器焦点".into());
            }
            for (index, &(vk, mods)) in PANEL_KEYS.iter().enumerate() {
                let plan = plan_key(vk, mods, hotkey);
                if !matches!(plan, KeyPlan::Action { .. }) {
                    continue;
                }
                let id = FIRST_KEY_ID + index as i32;
                if RegisterHotKey(Some(window), id, MOD_NOREPEAT | HOT_KEY_MODIFIERS(mods), vk)
                    .is_ok()
                    && let Some(current) = state().as_mut()
                {
                    current.registered.push((id, plan));
                }
            }
        }
        ACTIVE.store(true, Ordering::Release);
        Ok(())
    }

    /// Stop intercepting input. Safe to call from any thread; hook removal is
    /// deferred to the main thread.
    fn suspend(app: &AppHandle) {
        ACTIVE.store(false, Ordering::Release);
        schedule_uninstall(app);
    }
}

#[cfg(windows)]
pub use imp::{hide, show_passive};

#[cfg(not(windows))]
pub fn show_passive(_app: &tauri::AppHandle, _editor: isize) -> Result<(), String> {
    Err("仅 Windows 支持非激活面板".into())
}

#[cfg(not(windows))]
pub fn hide(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("panel") {
        let _ = window.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> HotkeyChord {
        parse_hotkey(text).expect("valid hotkey")
    }

    #[test]
    fn parses_common_accelerators() {
        let default = chord("Ctrl+Shift+V");
        assert_eq!(
            default,
            HotkeyChord {
                vk: 0x56,
                mods: MOD_CONTROL | MOD_SHIFT,
            }
        );
        assert_eq!(chord("CommandOrControl+Shift+V"), default);
        assert_eq!(chord("KeyV"), HotkeyChord { vk: 0x56, mods: 0 });
        assert_eq!(
            chord("Alt+Space"),
            HotkeyChord {
                vk: 0x20,
                mods: MOD_ALT,
            }
        );
        assert_eq!(
            chord("Ctrl+Shift+F12"),
            HotkeyChord {
                vk: 0x7B,
                mods: MOD_CONTROL | MOD_SHIFT,
            }
        );
        assert!(parse_hotkey("Ctrl+Shift+UnknownKey").is_none());
        assert!(parse_hotkey("Ctrl+Shift+A+B").is_none());
    }

    #[test]
    fn focus_preserving_mode_is_limited_to_known_editors() {
        assert!(should_preserve_focus(Some("code.exe")));
        assert!(should_preserve_focus(Some("Code.exe")));
        assert!(should_preserve_focus(Some("cursor.exe")));
        assert!(!should_preserve_focus(Some("chrome.exe")));
        assert!(!should_preserve_focus(None));
    }

    #[test]
    fn passive_shortcuts_only_forward_safe_actions_and_respect_the_toggle() {
        for &(vk, mods) in PANEL_KEYS {
            assert!(matches!(
                plan_key(vk, mods, chord("Ctrl+Shift+V")),
                KeyPlan::Action {
                    key: "ArrowUp" | "ArrowDown" | "Escape" | "Enter",
                    ..
                }
            ));
            assert_eq!(
                plan_key(vk, mods, HotkeyChord { vk, mods }),
                KeyPlan::Hotkey
            );
        }
        assert!(PANEL_KEYS.contains(&(keys::ESCAPE, 0)));
        assert!(PANEL_KEYS.contains(&(keys::RETURN, 0)));
    }

    #[test]
    fn plans_navigation_typing_and_passthrough() {
        let hotkey = chord("Ctrl+Shift+V");
        assert_eq!(
            plan_key(keys::UP, 0, hotkey),
            KeyPlan::Action {
                key: "ArrowUp",
                ctrl: false
            }
        );
        assert_eq!(
            plan_key(keys::DOWN, MOD_SHIFT, hotkey),
            KeyPlan::Action {
                key: "ArrowDown",
                ctrl: false
            }
        );
        assert_eq!(plan_key(0x41, 0, hotkey), KeyPlan::Activate);
        assert_eq!(plan_key(0x41, MOD_SHIFT, hotkey), KeyPlan::Activate);
        assert_eq!(plan_key(keys::F1, 0, hotkey), KeyPlan::Dismiss);
        assert_eq!(
            plan_key(keys::RETURN, MOD_CONTROL, hotkey),
            KeyPlan::Action {
                key: "Enter",
                ctrl: true
            }
        );
        assert_eq!(
            plan_key(keys::P, MOD_CONTROL, hotkey),
            KeyPlan::Action {
                key: "p",
                ctrl: true
            }
        );
        // Ctrl+Shift+P is VS Code's command palette, not the panel's Ctrl+P.
        assert_eq!(
            plan_key(keys::P, MOD_CONTROL | MOD_SHIFT, hotkey),
            KeyPlan::Dismiss
        );
        assert_eq!(plan_key(0x41, MOD_CONTROL, hotkey), KeyPlan::Dismiss);
        assert_eq!(plan_key(keys::TAB, MOD_ALT, hotkey), KeyPlan::Dismiss);
    }

    #[test]
    fn hotkey_wins_over_action_handling() {
        let hotkey = chord("Ctrl+Shift+V");
        assert_eq!(
            plan_key(0x56, MOD_CONTROL | MOD_SHIFT, hotkey),
            KeyPlan::Hotkey
        );
        assert_eq!(plan_key(0x56, 0, hotkey), KeyPlan::Activate);

        let ctrl_d = chord("Ctrl+D");
        assert_eq!(plan_key(keys::D, MOD_CONTROL, ctrl_d), KeyPlan::Hotkey);

        let alt_space = chord("Alt+Space");
        assert_eq!(plan_key(keys::SPACE, MOD_ALT, alt_space), KeyPlan::Hotkey);
        assert_eq!(modifier_plan(keys::LMENU, alt_space), Some(KeyPlan::Pass));
        assert_eq!(modifier_plan(keys::LMENU, hotkey), Some(KeyPlan::Dismiss));
        assert_eq!(modifier_plan(keys::LWIN, hotkey), Some(KeyPlan::Dismiss));
    }
}
