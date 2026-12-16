#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod ctrl_shift;
mod native_shortcut;
mod openai;
mod platform;
mod startup;
mod super_key;
mod update;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};
use tokio::{
    sync::{mpsc, watch},
    time::{sleep, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    // Older settings promised that releasing the shortcut stops the microphone.
    #[default]
    Hold,
    Toggle,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default)]
    shortcut: String,
    #[serde(default)]
    mode: Mode,
    language: String,
    mic: String,
    cleanup: bool,
    #[serde(default = "default_english_dev_terms")]
    english_dev_terms: bool,
    #[serde(default)]
    english_medical_terms: bool,
    prompt: String,
    enabled: bool,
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
    fn valid(&self) -> bool {
        ((!self.enabled && self.shortcut.is_empty()) || valid_shortcut(&self.shortcut))
            && matches!(self.language.as_str(), "" | "ko" | "en" | "ja" | "zh")
            && self.prompt.len() <= 4000
            && self.mic.len() <= 1024
    }
}

// A global binding must not consume ordinary typing (including Shift + letter).
// Use one spelling and modifier order so an existing registration compares equal.
fn valid_shortcut(value: &str) -> bool {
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
#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Recording,
    Finish,
    Cancel,
}

struct Session {
    action: watch::Sender<Action>,
    down: bool,
}
impl Session {
    fn start() -> (Self, watch::Receiver<Action>) {
        let (action, rx) = watch::channel(Action::Recording);
        (Self { action, down: true }, rx)
    }

    fn signal(&mut self, esc: bool, pressed: bool) {
        if esc {
            if pressed {
                let _ = self.action.send(Action::Cancel);
            }
            return;
        }
        // Only a distinct press after release can stop a toggle recording.
        if self.down == pressed {
            return;
        }
        self.down = pressed;
        if pressed {
            self.finish();
        }
    }

    // Stop the microphone and complete the transcript. Never overrides a cancellation.
    fn finish(&self) {
        self.action.send_if_modified(|value| {
            if *value != Action::Recording {
                return false;
            }
            *value = Action::Finish;
            true
        });
    }
}

// A finished transcript whose editor lost focus. It stays in memory only, and
// only until KEEP elapses, so the next shortcut press can type it elsewhere.
struct Kept {
    text: String,
    corrected: bool,
    at: std::time::Instant,
}
const KEEP: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    cfg: Settings,
    updating: bool,
    capturing: bool,
    super_monitor: Option<std::sync::mpsc::Sender<()>>,
    native: Option<native_shortcut::Binding>,
    active: Option<Session>,
    kept: Option<Kept>,
    warning: String,
}
impl State {
    fn restore(&mut self, mut cfg: Settings) {
        // Never silently extend microphone capture past release on older installs.
        if cfg.mode == Mode::Hold && cfg.enabled {
            cfg.enabled = false;
            self.warning = "이제 키를 떼도 실시간 전사가 계속됩니다. 다시 누르면 입력됩니다. 사용하려면 받아쓰기를 켜고 저장하세요.".into();
        }
        cfg.mode = Mode::Toggle;
        self.cfg = cfg;
    }

    fn refresh_monitor(&mut self, app: &AppHandle) {
        if let Some(binding) = &self.native {
            binding.set_capture(self.capturing);
        }
        self.super_monitor = None;
        if self.capturing || (self.cfg.enabled && super_key::is_super(&self.cfg.shortcut)) {
            self.super_monitor = Some(super_key::monitor(app, self.capturing, &self.cfg.shortcut));
        }
    }
    fn set_capture(&mut self, app: &AppHandle, enabled: bool) {
        if self.capturing != enabled {
            self.capturing = enabled;
            self.refresh_monitor(app);
        }
    }
}
type Shared = Mutex<State>;
fn path(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .app_config_dir()
        .map_err(|_| "설정 경로 오류")?
        .join("settings.json"))
}
const CONFLICT: &str = "다른 앱이나 Windows가 사용 중인 단축키입니다. 다른 조합을 선택하세요.";
const SAVE: &str = "설정 파일을 저장하지 못했습니다.";
const KEY: &str = "먼저 OpenAI API 키를 입력하세요.";

#[tauri::command]
fn shortcut_capture(app: AppHandle, state: tauri::State<'_, Shared>, enabled: bool) {
    state.lock().unwrap().set_capture(&app, enabled);
}

#[tauri::command]
fn settings(app: AppHandle) -> Result<Value> {
    let devices = audio::devices();
    let has_key = platform::key()?.is_some();
    let autostart = startup::enabled(&app.package_info().name);
    let state = app.state::<Shared>();
    let s = state.lock().unwrap();
    Ok(json!({
        "cfg": s.cfg, "hasKey": has_key, "devices": devices, "warning": s.warning,
        "version": app.package_info().version,
        "autostart": autostart.ok(), "autostartError": autostart.err()
    }))
}
#[tauri::command]
fn save(
    app: AppHandle,
    mut cfg: Settings,
    key: Option<String>,
    autostart: Option<bool>,
) -> Result<()> {
    cfg.mode = Mode::Toggle;
    if cfg.enabled && cfg.shortcut.is_empty() {
        return Err("받아쓰기에 사용할 단축키를 먼저 지정하세요.");
    }
    if !cfg.shortcut.is_empty() && !valid_shortcut(&cfg.shortcut) {
        return Err("지원하지 않는 단축키입니다. 다른 키를 눌러 주세요.");
    }
    if !cfg.valid() {
        return Err("설정값을 확인하세요.");
    }
    if let Some(k) = &key {
        if !k.is_empty()
            && (k.len() < 12 || k.len() > 2048 || !k.bytes().all(|c| c.is_ascii_graphic()))
        {
            return Err("API 키 형식을 확인하세요.");
        }
    }
    let old = platform::key()?;
    if cfg.enabled && key.as_ref().or(old.as_ref()).is_none_or(|k| k.is_empty()) {
        return Err(KEY);
    }
    let file = path(&app)?;
    fs::create_dir_all(file.parent().unwrap()).map_err(|_| SAVE)?;
    let tmp = file.with_extension("tmp");
    let state = app.state::<Shared>();
    let mut s = state.lock().unwrap();
    if s.updating {
        return Err("업데이트 중에는 설정을 저장할 수 없습니다.");
    }
    if s.active.is_some() {
        return Err("받아쓰기를 마친 뒤 저장하세요.");
    }
    let app_name = &app.package_info().name;
    if autostart.is_some() && cfg == s.cfg && key.is_none() && s.warning.is_empty() {
        return startup::save_with(app_name, autostart, || Ok(()));
    }
    let hotkeys = app.global_shortcut();
    let changed = s.cfg.shortcut != cfg.shortcut;
    let native = native_shortcut::handles(&cfg.shortcut);
    let regular = !cfg.shortcut.is_empty() && !super_key::is_super(&cfg.shortcut) && !native;
    // A staged binding is dropped on any save failure, leaving the old one intact.
    let binding = if native && cfg.enabled && (changed || s.native.is_none()) {
        Some(native_shortcut::Binding::register(&app, &cfg.shortcut)?)
    } else {
        None
    };
    let register = regular && cfg.enabled && (!s.cfg.enabled || changed);
    // Check availability even when dictation is disabled, without leaving a binding active.
    if regular && changed && !cfg.enabled {
        hotkeys
            .register(cfg.shortcut.as_str())
            .map_err(|_| CONFLICT)?;
        hotkeys
            .unregister(cfg.shortcut.as_str())
            .map_err(|_| CONFLICT)?;
    }
    if register {
        hotkeys
            .register(cfg.shortcut.as_str())
            .map_err(|_| CONFLICT)?;
    }
    let update = startup::save_with(app_name, autostart, || {
        fs::write(&tmp, serde_json::to_vec(&cfg).map_err(|_| SAVE)?).map_err(|_| SAVE)?;
        if let Some(value) = &key {
            if old.is_some() || !value.is_empty() {
                platform::save_key(value)?;
            }
        }
        if fs::rename(&tmp, file).is_err() {
            if key.is_some() {
                let _ = platform::save_key(old.as_deref().unwrap_or_default());
            }
            return Err(SAVE);
        }
        Ok(())
    });
    if let Err(err) = update {
        if register {
            let _ = hotkeys.unregister(cfg.shortcut.as_str());
        }
        return Err(err);
    }
    if s.cfg.enabled
        && !super_key::is_super(&s.cfg.shortcut)
        && s.native.is_none()
        && (!cfg.enabled || changed)
    {
        let _ = hotkeys.unregister(s.cfg.shortcut.as_str());
    }
    if !cfg.enabled || !native {
        s.native = None;
    } else if binding.is_some() {
        s.native = binding;
    }
    s.cfg = cfg;
    s.kept = None;
    s.capturing = false;
    s.refresh_monitor(&app);
    s.warning.clear();
    Ok(())
}

fn show_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn overlay(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        if let Some(m) = app
            .cursor_position()
            .ok()
            .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        {
            let area = m.work_area();
            let x =
                area.position.x + (area.size.width as i32 - (420. * m.scale_factor()) as i32) / 2;
            let y = area.position.y + area.size.height as i32 - (118. * m.scale_factor()) as i32;
            let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
        }
        platform::overlay_visible(&w, true);
    }
}
fn status(app: &AppHandle, phase: &str, text: &str) {
    let _ = app.emit_to("overlay", "status", json!({"phase":phase,"text":text}));
}
const CANCEL: &str = "취소했습니다.";
const KEPT: &str =
    "입력 위치가 바뀌었습니다. 30초 안에 입력할 곳을 클릭하고 단축키를 누르면 방금 내용을 입력합니다.";
const MIC: &str = "마이크 입력이 끊겼습니다.";
async fn record(
    app: &AppHandle,
    cfg: &Settings,
    mut action: watch::Receiver<Action>,
    tx: mpsc::Sender<Vec<u8>>,
) -> Result<()> {
    let mut mic = audio::start(&cfg.mic)?;
    let mut audible = false;
    let mut meter = Instant::now();
    loop {
        if mic.failed.load(Ordering::Acquire) {
            return Err(MIC);
        }
        tokio::select! {
            biased;
            _=action.wait_for(|a|*a!=Action::Recording)=>break,
            frame=mic.frames.recv()=>{
                let pcm=frame.ok_or(MIC)?;
                let peak=pcm.chunks_exact(2).map(|b|i16::from_le_bytes([b[0],b[1]]).unsigned_abs()).max().unwrap_or(0);
                audible|=peak>64;
                if meter.elapsed()>=Duration::from_millis(65){
                    let _=app.emit_to("overlay","meter",((peak as f32)/6000.).min(1.));
                    meter=Instant::now();
                }
                tx.try_send(pcm).map_err(|_|"네트워크가 느려 전사를 중단했습니다.")?;
            },
            _=sleep(Duration::from_secs(2))=>return Err(MIC),
        }
    }
    if !audible {
        return Err("목소리가 들리지 않습니다. 마이크를 확인하세요.");
    }
    status(app, "working", "전사 마무리 중");
    Ok(())
}

async fn dictate(
    app: &AppHandle,
    cfg: Settings,
    hwnd: usize,
    mut action: watch::Receiver<Action>,
) -> Result<&'static str> {
    let _com = platform::Com::init()?;
    let target = platform::Target::new(hwnd)?;
    let key = platform::key()?.ok_or(KEY)?;
    if *action.borrow() != Action::Recording {
        return Err(CANCEL);
    }
    // Keep capturing while the previous turn finishes and the next socket opens.
    // At 40 ms per frame this holds up to 40 s of audio, independent of run time.
    let (tx, rx) = mpsc::channel(1000);
    let capture = action.clone();
    let mut cancelled = action.clone();
    let lost = std::cell::Cell::new(false);
    let work = async {
        let (_, mut text) = tokio::try_join!(
            record(app, &cfg, capture, tx),
            openai::live(&key, &cfg.language, rx, |delta| {
                if *action.borrow() == Action::Recording {
                    status(app, "live", delta)
                }
            })
        )?;
        let mut corrected = false;
        if cfg.cleanup {
            status(app, "working", "문장교정 중");
            if let Some(clean) = openai::cleanup(&key, &cfg, &text).await {
                text = clean;
                corrected = true;
            }
        }
        for _ in 0..40 {
            if !platform::modifiers_down() {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
        if *action.borrow_and_update() != Action::Finish || platform::escape_down() {
            return Err(CANCEL);
        }
        if !lost.get() {
            match target.insert(&text, corrected) {
                Err(platform::CHANGED) => {}
                result => {
                    return result.map(|_| {
                        if cfg.cleanup && !corrected {
                            "문장교정 실패 · 원문을 입력했습니다."
                        } else {
                            ""
                        }
                    })
                }
            }
        }
        // Never type into a different field. Keep the words for the next press.
        app.state::<Shared>().lock().unwrap().kept = Some(Kept {
            text,
            corrected,
            at: std::time::Instant::now(),
        });
        Err(KEPT)
    };
    let watch = async {
        if guard_target(&target).await == CANCEL {
            return;
        }
        // The editor lost focus. Stop the microphone at once, but let the
        // transcript finish so a long dictation is not thrown away.
        lost.set(true);
        if let Some(session) = &app.state::<Shared>().lock().unwrap().active {
            session.finish();
        }
        while !platform::escape_down() {
            sleep(Duration::from_millis(30)).await;
        }
    };
    tokio::select! {
        biased;
        _ = cancelled.wait_for(|a| *a == Action::Cancel) => Err(CANCEL),
        _ = watch => Err(CANCEL),
        result=work=>result
    }
}

// Type a kept transcript into the field that is focused now. The same
// password, read-only and focus checks apply as for a new dictation.
fn retype(kept: &Kept, hwnd: usize) -> Result<()> {
    let _com = platform::Com::init()?;
    for _ in 0..40 {
        if !platform::modifiers_down() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    platform::Target::new(hwnd)?.insert(&kept.text, kept.corrected)
}

// Show the outcome, then hide the overlay unless a newer session took it over.
// A note stays visible for as long as a kept transcript can still be typed.
fn conclude(app: &AppHandle, id: u64, note: &str) {
    status(app, "note", note);
    let state = app.state::<Shared>();
    state.lock().unwrap().active = None;
    if !note.is_empty() {
        let shown = std::time::Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let mut s = state.lock().unwrap();
            if SESSION.load(Ordering::SeqCst) != id {
                break;
            }
            if s.kept.as_ref().is_some_and(|k| k.at.elapsed() >= KEEP) {
                s.kept = None;
            }
            if s.kept.is_none() && shown.elapsed() >= Duration::from_secs(4) {
                break;
            }
        }
    }
    let ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        if SESSION.load(Ordering::SeqCst) == id {
            if let Some(w) = ui.get_webview_window("overlay") {
                platform::overlay_visible(&w, false);
            }
        }
    });
}

async fn guard_target(target: &platform::Target) -> &'static str {
    // A plain Esc hotkey will not fire while shortcut modifiers are still held.
    loop {
        for _ in 0..6 {
            sleep(Duration::from_millis(30)).await;
            if platform::escape_down() {
                return CANCEL;
            }
        }
        if let Err(err) = target.check() {
            return err;
        }
    }
}

static SESSION: AtomicU64 = AtomicU64::new(0);
fn handle(app: &AppHandle, esc: bool, pressed: bool) {
    let state = app.state::<Shared>();
    let mut s = state.lock().unwrap();
    if let Some(session) = &mut s.active {
        session.signal(esc, pressed);
        return;
    }
    if s.updating || !s.cfg.enabled || !pressed || esc {
        return;
    }
    // Report a registered shortcut to the picker without starting a recording.
    if s.capturing {
        let _ = app.emit_to("main", "captured-current", &s.cfg.shortcut);
        return;
    }
    let kept = s.kept.take().filter(|k| k.at.elapsed() < KEEP);
    let cfg = s.cfg.clone();
    let (session, rx) = Session::start();
    s.active = Some(session);
    drop(s);
    let id = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
    let hwnd = platform::foreground();
    let app = app.clone();
    if let Some(kept) = kept {
        overlay(&app);
        status(&app, "working", "방금 받아쓴 내용 입력 중");
        std::thread::spawn(move || {
            let note = match retype(&kept, hwnd) {
                Ok(()) => "",
                Err(err) => {
                    // Still within its original 30 seconds. Try another field.
                    app.state::<Shared>().lock().unwrap().kept = Some(kept);
                    err
                }
            };
            conclude(&app, id, note);
        });
        return;
    }
    let escape = app.global_shortcut().register("Escape").is_ok();
    overlay(&app);
    status(&app, "live", "");
    std::thread::spawn(move || {
        let result = if !escape {
            Err("Esc 키가 사용 중입니다. 다른 앱의 단축키를 확인하세요.")
        } else if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            rt.block_on(dictate(&app, cfg, hwnd, rx))
        } else {
            Err("받아쓰기를 시작할 수 없습니다.")
        };
        if escape {
            let _ = app.global_shortcut().unregister("Escape");
        }
        let note = match result {
            Ok("") | Err(CANCEL) => "",
            Ok(s) | Err(s) => s,
        };
        conclude(&app, id, note);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn term_defaults_also_apply_to_settings_without_choices() {
        let fresh = Settings::default();
        assert!(fresh.english_dev_terms && !fresh.english_medical_terms);
        let old = json!({
            "shortcut":"F8", "mode":"toggle", "language":"ko", "mic":"demo",
            "cleanup":false, "prompt":"말투 유지", "enabled":true
        });
        let mut state = State::default();
        state.restore(serde_json::from_value(old.clone()).unwrap());
        let mut expected = old;
        expected["englishDevTerms"] = json!(true);
        expected["englishMedicalTerms"] = json!(false);
        assert_eq!(serde_json::to_value(state.cfg).unwrap(), expected);
    }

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
    fn recording_requires_a_distinct_second_press() {
        let (mut session, mut rx) = Session::start();
        session.signal(false, true);
        session.signal(true, false);
        assert_eq!(*rx.borrow(), Action::Recording);
        session.signal(false, false);
        session.signal(false, false);
        assert_eq!(*rx.borrow(), Action::Recording);
        session.signal(false, true);
        assert_eq!(*rx.borrow_and_update(), Action::Finish);
        session.signal(false, false);
        session.signal(false, true);
        assert!(!rx.has_changed().unwrap());
    }
    #[test]
    fn cancellation_wins_before_and_after_finish() {
        for early in [true, false] {
            let (mut session, rx) = Session::start();
            if early {
                session.signal(true, true);
            }
            session.signal(false, false);
            session.signal(false, true);
            if !early {
                assert_eq!(*rx.borrow(), Action::Finish);
                session.signal(true, true);
            }
            session.signal(true, false);
            session.signal(false, false);
            session.signal(false, true);
            assert_eq!(*rx.borrow(), Action::Cancel);
        }
    }
    #[test]
    fn focus_loss_finishes_once_and_never_overrides_cancel() {
        let (mut session, mut rx) = Session::start();
        session.finish();
        assert_eq!(*rx.borrow_and_update(), Action::Finish);
        session.finish();
        assert!(!rx.has_changed().unwrap());
        session.signal(true, true);
        session.finish();
        assert_eq!(*rx.borrow(), Action::Cancel);
    }
    #[test]
    fn legacy_hold_needs_consent_but_toggle_settings_are_unchanged() {
        let mut data = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(data["mode"], "toggle");
        data["shortcut"] = json!("ContextMenu");
        data["enabled"] = json!(true);
        data["cleanup"] = json!(false);
        for previous in [Some("toggle"), Some("hold"), None] {
            if let Some(mode) = previous {
                data["mode"] = json!(mode);
            } else {
                data.as_object_mut().unwrap().remove("mode");
            }
            let mut s = State::default();
            s.restore(serde_json::from_value(data.clone()).unwrap());
            assert_eq!(s.cfg.mode, Mode::Toggle);
            assert_eq!(s.cfg.shortcut, "ContextMenu");
            assert!(!s.cfg.cleanup);
            assert_eq!(s.cfg.enabled, previous == Some("toggle"));
            assert_eq!(s.warning.is_empty(), s.cfg.enabled);
        }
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

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !startup::is_login(args) {
                show_settings(app);
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    handle(
                        app,
                        shortcut.key == Code::Escape,
                        event.state == ShortcutState::Pressed,
                    )
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            settings,
            save,
            shortcut_capture,
            update::check_update,
            update::install_update
        ])
        .setup(|app| {
            let mut s = State::default();
            if let Ok(path) = path(app.handle()) {
                if let Ok(bytes) = fs::read(path) {
                    if let Ok(cfg) = serde_json::from_slice::<Settings>(&bytes) {
                        if cfg.valid() {
                            s.restore(cfg);
                        }
                    }
                }
            }
            if s.cfg.enabled {
                let err = if platform::key().ok().flatten().is_none() {
                    Some(KEY)
                } else if native_shortcut::handles(&s.cfg.shortcut) {
                    match native_shortcut::Binding::register(app.handle(), &s.cfg.shortcut) {
                        Ok(binding) => {
                            s.native = Some(binding);
                            None
                        }
                        Err(err) => Some(err),
                    }
                } else if !super_key::is_super(&s.cfg.shortcut)
                    && app
                        .global_shortcut()
                        .register(s.cfg.shortcut.as_str())
                        .is_err()
                {
                    Some(CONFLICT)
                } else {
                    None
                };
                if let Some(e) = err {
                    s.cfg.enabled = false;
                    s.warning = e.into();
                }
            }
            app.manage(Mutex::new(s));
            app.state::<Shared>()
                .lock()
                .unwrap()
                .refresh_monitor(app.handle());
            let title = format!("VoiceType v{}", app.package_info().version);
            let login = startup::is_login(std::env::args_os());
            // The main webview may request settings while the other window is being built.
            for config in app.config().app.windows.iter().rev() {
                let mut builder = tauri::WebviewWindowBuilder::from_config(app, config)?;
                if config.label == "main" {
                    builder = builder.title(&title).visible(!login).focused(!login);
                }
                builder.build()?;
            }
            let open = MenuItem::with_id(app, "settings", "VoiceType 설정", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip(title)
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "settings" => show_settings(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main"
                && matches!(
                    event,
                    tauri::WindowEvent::Focused(false) | tauri::WindowEvent::CloseRequested { .. }
                )
            {
                if let Some(state) = window.try_state::<Shared>() {
                    state
                        .lock()
                        .unwrap()
                        .set_capture(window.app_handle(), false);
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("VoiceType failed to start");
}
