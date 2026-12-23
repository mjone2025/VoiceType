//! Saved settings and the rules for which shortcuts may be bound.
use crate::{native_shortcut, super_key, translate};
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
    // On after a save with an API key. Off again when the key or the shortcut
    // cannot be used at start, until the next save.
    pub enabled: bool,
    // Empty while conversation translation is not used.
    #[serde(default)]
    pub translate_shortcut: String,
    // The language of the person who does not speak Korean.
    #[serde(default = "default_translate_language")]
    pub translate_language: String,
    // Keys that start speaking inside the conversation window: Korean, then the other language.
    #[serde(default = "default_staff_key")]
    pub staff_key: String,
    #[serde(default = "default_patient_key")]
    pub patient_key: String,
}

fn default_english_dev_terms() -> bool {
    true
}
fn default_staff_key() -> String {
    "ShiftLeft".into()
}
fn default_patient_key() -> String {
    "ShiftRight".into()
}
// Talk keys by KeyboardEvent.code. Keep in step with TALK_KEYS in src/talkKeys.ts.
pub fn valid_talk_key(code: &str) -> bool {
    matches!(
        code,
        "ShiftLeft" | "ShiftRight" | "ControlLeft" | "ControlRight"
    ) || code
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=11).contains(&n) && code == format!("F{n}"))
}
fn default_translate_language() -> String {
    translate::DEFAULT_LANGUAGE.into()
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
            translate_shortcut: String::new(),
            translate_language: default_translate_language(),
            staff_key: default_staff_key(),
            patient_key: default_patient_key(),
        }
    }
}
impl Settings {
    pub fn valid(&self) -> bool {
        // Without a dictation shortcut only the conversation translation is used.
        (self.shortcut.is_empty() || valid_shortcut(&self.shortcut))
            && matches!(self.language.as_str(), "" | "ko" | "en" | "ja" | "zh")
            && self.prompt.len() <= 4000
            && self.mic.len() <= 1024
            && (self.translate_shortcut.is_empty()
                || (valid_translate_shortcut(&self.translate_shortcut)
                    && self.translate_shortcut != self.shortcut))
            && translate::supports(&self.translate_language)
            && valid_talk_key(&self.staff_key)
            && valid_talk_key(&self.patient_key)
            && self.staff_key != self.patient_key
            // A function key bound as a global shortcut would fire that shortcut too.
            && ![&self.shortcut, &self.translate_shortcut]
                .iter()
                .any(|s| **s == self.staff_key || **s == self.patient_key)
    }
}

// The translation shortcut is an ordinary registered hotkey. The keys that need
// a keyboard hook (Ctrl + Shift alone, the Windows key, the menu key) stay with dictation.
pub fn valid_translate_shortcut(value: &str) -> bool {
    !super_key::is_super(value) && !native_shortcut::handles(value) && valid_shortcut(value)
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
    fn no_dictation_shortcut_is_needed_for_translation() {
        let mut cfg = Settings::default();
        assert!(cfg.shortcut.is_empty());
        assert!(cfg.valid() && !cfg.enabled);
        let mut data = serde_json::to_value(&cfg).unwrap();
        data.as_object_mut().unwrap().remove("shortcut");
        let restored: Settings = serde_json::from_value(data).unwrap();
        assert!(restored.valid() && restored.shortcut.is_empty());
        cfg.enabled = true;
        assert!(cfg.valid());
        cfg.shortcut = "Ctrl".into();
        assert!(!cfg.valid());
    }
    #[test]
    fn translation_is_off_by_default_and_needs_its_own_plain_shortcut() {
        let cfg = Settings::default();
        assert!(cfg.translate_shortcut.is_empty() && cfg.translate_language == "en");
        // Settings saved before translation existed load with it switched off.
        let mut data = serde_json::to_value(&cfg).unwrap();
        let fields = data.as_object_mut().unwrap();
        fields.remove("translateShortcut");
        fields.remove("translateLanguage");
        let old: Settings = serde_json::from_value(data).unwrap();
        assert!(old.valid() && old == cfg);

        let with = |shortcut: &str, translate: &str, language: &str| Settings {
            shortcut: shortcut.into(),
            translate_shortcut: translate.into(),
            translate_language: language.into(),
            ..Settings::default()
        };
        assert!(with("Ctrl+Shift", "Ctrl+Alt+T", "vi").valid());
        assert!(with("F8", "F9", "ru").valid());
        assert!(with("", "F9", "ja").valid());
        // The same key cannot do both, and hook-based keys stay with dictation.
        assert!(!with("F9", "F9", "en").valid());
        for translate in ["Ctrl+Shift", "SuperLeft", "ContextMenu", "T", "Escape"] {
            assert!(!with("F8", translate, "en").valid(), "{translate}");
        }
        for language in ["", "ko", "xx"] {
            assert!(!with("F8", "F9", language).valid(), "{language}");
        }
    }
    #[test]
    fn talk_keys_default_to_left_and_right_shift_and_must_differ() {
        let cfg = Settings::default();
        assert_eq!(
            (cfg.staff_key.as_str(), cfg.patient_key.as_str()),
            ("ShiftLeft", "ShiftRight")
        );
        let mut data = serde_json::to_value(&cfg).unwrap();
        let fields = data.as_object_mut().unwrap();
        fields.remove("staffKey");
        fields.remove("patientKey");
        let old: Settings = serde_json::from_value(data).unwrap();
        assert!(old.valid() && old == cfg);

        let with = |staff: &str, patient: &str, shortcut: &str| Settings {
            staff_key: staff.into(),
            patient_key: patient.into(),
            shortcut: shortcut.into(),
            ..Settings::default()
        };
        assert!(with("ControlLeft", "ControlRight", "").valid());
        assert!(with("F2", "F11", "Ctrl+Shift").valid());
        assert!(!with("ShiftLeft", "ShiftLeft", "").valid());
        for key in [
            "", "F12", "F0", "F01", "AltRight", "KeyA", "Space", "Escape",
        ] {
            assert!(!with(key, "ShiftRight", "").valid(), "{key}");
        }
        // A key that is already a global shortcut cannot also be a talk key.
        assert!(!with("F8", "ShiftRight", "F8").valid());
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
