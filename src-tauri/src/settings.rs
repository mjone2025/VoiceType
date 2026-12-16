//! Saved settings and the rules for which shortcuts may be bound.
use crate::{native_shortcut, super_key};
use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::Shortcut;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    // Older settings promised that releasing the shortcut stops the microphone.
    #[default]
    Hold,
    Toggle,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub shortcut: String,
    #[serde(default)]
    pub mode: Mode,
    pub language: String,
    pub mic: String,
    pub cleanup: bool,
    #[serde(default = "default_english_dev_terms")]
    pub english_dev_terms: bool,
    #[serde(default)]
    pub english_medical_terms: bool,
    pub prompt: String,
    pub enabled: bool,
}

fn default_english_dev_terms() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: String::new(),
            mode: Mode::Toggle,
            language: "ko".into(),
            mic: String::new(),
            cleanup: true,
            english_dev_terms: default_english_dev_terms(),
            english_medical_terms: false,
            prompt: String::new(),
            enabled: false,
        }
    }
}
impl Settings {
    pub fn valid(&self) -> bool {
        ((!self.enabled && self.shortcut.is_empty()) || valid_shortcut(&self.shortcut))
            && matches!(self.language.as_str(), "" | "ko" | "en" | "ja" | "zh")
            && self.prompt.len() <= 4000
            && self.mic.len() <= 1024
    }
}

// A global binding must not consume ordinary typing (including Shift + letter).
// Use one spelling and modifier order so an existing registration compares equal.
pub fn valid_shortcut(value: &str) -> bool {
    if super_key::is_super(value) || native_shortcut::handles(value) {
        return true;
    }
    let (mods, key) = value.rsplit_once('+').unwrap_or(("", value));
    if !matches!(
        mods,
        "" | "Ctrl" | "Alt" | "Shift" | "Ctrl+Alt" | "Ctrl+Shift" | "Alt+Shift" | "Ctrl+Alt+Shift"
    ) || value.starts_with('+')
        || value.parse::<Shortcut>().is_err()
    {
        return false;
    }
    let function = key
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    if function {
        return key != "F12" && value != "Alt+F4";
    }
    if matches!(mods, "" | "Shift") || value == "Ctrl+Alt+Delete" {
        return false;
    }
    (key.len() == 1
        && key
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
        || matches!(
            key,
            "Space"
                | "Backspace"
                | "Enter"
                | "Delete"
                | "Insert"
                | "Home"
                | "End"
                | "PageUp"
                | "PageDown"
                | "ArrowUp"
                | "ArrowDown"
                | "ArrowLeft"
                | "ArrowRight"
                | "Comma"
                | "Period"
                | "Slash"
                | "Backslash"
                | "BracketLeft"
                | "BracketRight"
                | "Backquote"
                | "Semicolon"
                | "Quote"
                | "Minus"
                | "Equal"
                | "NumpadAdd"
                | "NumpadSubtract"
                | "NumpadMultiply"
                | "NumpadDivide"
                | "NumpadDecimal"
        )
        || key
            .strip_prefix("Numpad")
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn disabling_cleanup_does_not_reset_term_choices() {
        let cfg = Settings {
            cleanup: false,
            english_dev_terms: false,
            english_medical_terms: true,
            ..Settings::default()
        };
        let saved = serde_json::to_vec(&cfg).unwrap();
        let restored: Settings = serde_json::from_slice(&saved).unwrap();
        assert!(!restored.cleanup && !restored.english_dev_terms && restored.english_medical_terms);
    }

    #[test]
    fn a_shortcut_is_required_only_when_enabling_dictation() {
        let mut cfg = Settings::default();
        assert!(cfg.shortcut.is_empty());
        assert!(cfg.valid() && !cfg.enabled);
        let mut data = serde_json::to_value(&cfg).unwrap();
        data.as_object_mut().unwrap().remove("shortcut");
        let restored: Settings = serde_json::from_value(data).unwrap();
        assert!(restored.valid() && restored.shortcut.is_empty());
        cfg.enabled = true;
        assert!(!cfg.valid());
        cfg.enabled = false;
        cfg.shortcut = "Ctrl".into();
        assert!(!cfg.valid());
    }
    #[test]
    fn old_presets_and_custom_bindings_load() {
        let cfg = Settings {
            enabled: true,
            ..Settings::default()
        };
        for value in [
            "Ctrl+Shift",
            "Ctrl+Shift+Space",
            "Ctrl+Space",
            "Alt+Space",
            "Ctrl+Shift+D",
            "F8",
            "F9",
            "F24",
            "SuperLeft",
            "SuperRight",
            "ContextMenu",
            "Alt+F7",
            "Ctrl+Alt+K",
            "Ctrl+Shift+3",
            "Alt+Shift+Period",
            "Shift+F6",
            "Ctrl+Alt+Shift+Space",
            "Ctrl+Numpad2",
            "Ctrl+ArrowLeft",
        ] {
            let mut data = serde_json::to_value(&cfg).unwrap();
            data["shortcut"] = json!(value);
            let restored: Settings = serde_json::from_value(data).unwrap();
            assert!(restored.valid(), "{value}");
        }
    }
    #[test]
    fn rejects_unsafe_and_malformed_bindings() {
        for value in [
            "",
            "A",
            "Space",
            "Shift+K",
            "Ctrl",
            "Shift+Ctrl",
            "Ctrl+Esc",
            "Escape",
            "Esc",
            "Alt+F4",
            "Ctrl+Alt+Delete",
            "F25",
            "F12",
            "Ctrl+F12",
            "Super",
            "SuperBoth",
            "Ctrl+ContextMenu",
            "Ctrl++J",
            "Ctrl+Ctrl+D",
            "Win+X",
            "Ctrl+K+L",
            "Ctrl+F0",
            "+F7",
            "Ctrl+NumpadEqual",
        ] {
            assert!(!valid_shortcut(value), "{value}");
        }
    }
}
