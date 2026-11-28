use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const DEFAULT_HOTKEY: &str = "Ctrl+Shift+V";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub hotkey: String,
    pub auto_paste: bool,
    pub max_items: i64,
    pub max_days: i64,
    pub max_image_mb: u64,
    pub autostart: bool,
    pub theme: String,
    pub blacklist: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.into(),
            auto_paste: true,
            max_items: 500,
            max_days: 30,
            max_image_mb: 10,
            autostart: false,
            theme: "system".into(),
            blacklist: [
                "1password.exe",
                "bitwarden.exe",
                "keepass.exe",
                "keepassxc.exe",
                "lastpass.exe",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("config.json");
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Settings::default();
        };
        match serde_json::from_str::<Settings>(&raw) {
            Ok(settings) => settings.validated(),
            Err(error) => {
                crate::logging::line(&format!("config parse failed: {error}"));
                Settings::default()
            }
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("config.json"), raw).map_err(|e| e.to_string())
    }

    pub fn validated(mut self) -> Self {
        self.max_items = self.max_items.clamp(100, 5000);
        self.max_days = self.max_days.clamp(0, 365);
        self.max_image_mb = self.max_image_mb.clamp(1, 100);
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            self.theme = "system".into();
        }
        if self.hotkey.trim().is_empty() {
            self.hotkey = DEFAULT_HOTKEY.into();
        }
        self.blacklist = normalize_blacklist(&self.blacklist);
        self
    }

    pub fn apply_patch(&mut self, patch: Value) -> Result<(), String> {
        let mut base = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        merge_json(&mut base, patch);
        *self = serde_json::from_value::<Settings>(base)
            .map_err(|e| format!("设置格式无效: {e}"))?
            .validated();
        Ok(())
    }
}

pub fn normalize_blacklist(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let value = item.trim().to_ascii_lowercase();
        if !value.is_empty() && !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

fn merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (key, value) in patch_map {
                if value.is_object() {
                    merge_json(base_map.entry(key).or_insert(Value::Null), value);
                } else {
                    base_map.insert(key, value);
                }
            }
        }
        (slot, value) => *slot = value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let s: Settings = serde_json::from_str::<Settings>(r#"{"autoPaste":false}"#)
            .unwrap()
            .validated();
        assert!(!s.auto_paste);
        assert_eq!(s.hotkey, "Ctrl+Shift+V");
        assert_eq!(s.max_items, 500);
        assert_eq!(s.max_days, 30);
    }

    #[test]
    fn clamps_ranges_and_theme() {
        let s: Settings = serde_json::from_str::<Settings>(
            r#"{"maxItems":1,"maxDays":999,"maxImageMb":0,"theme":"neon"}"#,
        )
        .unwrap()
        .validated();
        assert_eq!(s.max_items, 100);
        assert_eq!(s.max_days, 365);
        assert_eq!(s.max_image_mb, 1);
        assert_eq!(s.theme, "system");
    }

    #[test]
    fn normalizes_blacklist() {
        let list = normalize_blacklist(&[
            " 1Password.EXE ".into(),
            " ".into(),
            "1password.exe".into(),
            "Bitwarden.exe".into(),
        ]);
        assert_eq!(list, vec!["1password.exe", "bitwarden.exe"]);
    }

    #[test]
    fn patch_merges_partial_json() {
        let mut s = Settings::default();
        s.apply_patch(serde_json::json!({"autoPaste": false, "maxItems": 800}))
            .unwrap();
        assert!(!s.auto_paste);
        assert_eq!(s.max_items, 800);
        assert_eq!(s.blacklist, Settings::default().blacklist);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            auto_paste: false,
            max_items: 300,
            ..Settings::default()
        };
        settings.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), settings.validated());
    }
}
