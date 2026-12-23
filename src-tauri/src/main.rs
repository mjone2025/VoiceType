#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod ctrl_shift;
mod native_shortcut;
mod openai;
mod platform;
mod settings;
mod startup;
mod super_key;
mod translate;
mod update;
mod usage;

use serde_json::{json, Value};
use settings::{valid_shortcut, valid_translate_shortcut, Mode, Settings};
use std::{
    fs,
    future::Future,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{
    async_runtime::JoinHandle,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{sleep, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Recording,
    Finish,
    Cancel,
}

// What a session does with the speech: type it, or show it with a translation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Job {
    #[default]
    Dictate,
    Translate,
}

// A shortcut press made after the editor lost focus. It asks for the transcript
// in the window that was in front at that moment, never in a later one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ask {
    hwnd: usize,
    // Counts the presses of one session, so a newer press replaces an older one.
    press: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum Speaker {
    #[default]
    Auto,
    Staff,
    Patient,
}

impl Speaker {
    fn direction<'a>(self, text: &str, other: &'a str) -> (&'a str, &'a str) {
        match self {
            Self::Auto => translate::direction(text, other),
            Self::Staff => ("ko", other),
            Self::Patient => (other, "ko"),
        }
    }
}

struct Session {
    job: Job,
    speaker: Speaker,
    action: watch::Sender<Action>,
    down: bool,
    // The editor lost focus, so the transcript will be kept instead of typed.
    lost: bool,
    again: Option<Ask>,
    // The last press that the dictation itself bound to a field and answered.
    served: u32,
}
impl Session {
    fn start() -> (Self, watch::Receiver<Action>) {
        let (action, rx) = watch::channel(Action::Recording);
        (
            Self {
                job: Job::Dictate,
                speaker: Speaker::Auto,
                action,
                down: true,
                lost: false,
                again: None,
                served: 0,
            },
            rx,
        )
    }

    // `hwnd` is the window in front when the key event arrived.
    fn signal(&mut self, esc: bool, pressed: bool, hwnd: usize) {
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
            if self.lost {
                let press = self.again.map_or(1, |ask| ask.press + 1);
                self.again = Some(Ask { hwnd, press });
            }
            self.finish();
        }
    }

    // A press that the dictation has not answered yet.
    fn unserved(&self) -> Option<Ask> {
        self.again.filter(|ask| ask.press != self.served)
    }

    // The editor lost focus. Stop the microphone but let the transcript finish.
    fn lose(&mut self) {
        self.lost = true;
        self.finish();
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

// Only a transcript of which nothing reached a field can be typed again.
// After a partial write a second attempt would repeat the first part.
fn keepable(err: &str) -> bool {
    err != platform::PARTIAL && err != platform::EMPTY && err != CANCEL
}

// What happens to a finished transcript.
#[derive(Debug, PartialEq)]
enum Delivery {
    // Typed, or failed in a way that must not be offered again.
    Done(Result<()>),
    // Nothing was typed. Keep the words and show this note.
    Keep(&'static str),
}
// `original` is the field in which the dictation started. After a focus change
// it is never typed into again: only a field bound by a later press is, and only
// while that same field still has focus. `insert` performs that check.
fn deliver<T>(
    original: &T,
    lost: bool,
    asked: Option<Result<T>>,
    insert: impl FnOnce(&T) -> Result<()>,
) -> Delivery {
    let result = match (lost, asked) {
        (false, _) => insert(original),
        (true, None) => return Delivery::Keep(KEPT),
        (true, Some(Err(err))) => Err(err),
        (true, Some(Ok(field))) => insert(&field),
    };
    match result {
        Err(err) if keepable(err) => Delivery::Keep(keep_note(err)),
        result => Delivery::Done(result),
    }
}

// The session `id` has ended. Clear it unless a newer one already started:
// `handle` stores a session and advances SESSION under the same lock.
fn release(state: &mut State, current: u64, id: u64) {
    if current == id {
        state.active = None;
    }
}

// After a dictation ended: a press that it did not answer itself asks for the
// kept words at once. The session stays active while they are typed, so further
// presses cannot start a recording. Otherwise the session ends here, and the
// next press finds the kept words.
fn take_asked(state: &mut State, current: u64, id: u64) -> Option<(Kept, usize)> {
    let ask = state.active.as_ref().and_then(Session::unserved);
    if current == id {
        if let (Some(ask), true) = (ask, state.kept.is_some()) {
            return state.kept.take().map(|kept| (kept, ask.hwnd));
        }
    }
    release(state, current, id);
    None
}

// Say why the words were not typed and what types them.
fn keep_note(err: &'static str) -> &'static str {
    match err {
        platform::CHANGED => KEPT,
        platform::HELD => KEPT_HELD,
        _ => KEPT_ELSEWHERE,
    }
}

#[derive(Debug, PartialEq)]
enum Keeping {
    Waiting(u64),
    Expired,
    Discarded,
    Gone,
}
// `age` is how long a transcript has been kept, or None when none is kept.
fn keeping(age: Option<Duration>, escape: bool) -> Keeping {
    match age {
        None => Keeping::Gone,
        Some(age) if age >= KEEP => Keeping::Expired,
        Some(_) if escape => Keeping::Discarded,
        Some(age) => Keeping::Waiting((KEEP - age).as_secs_f64().ceil() as u64),
    }
}

#[derive(Default)]
struct State {
    cfg: Settings,
    updating: bool,
    capturing: bool,
    super_monitor: Option<std::sync::mpsc::Sender<()>>,
    native: Option<native_shortcut::Binding>,
    // Dropping a sender cancels just that bubble's pending request.
    translations: std::collections::HashMap<u64, oneshot::Sender<()>>,
    active: Option<Session>,
    kept: Option<Kept>,
    warning: String,
}
impl State {
    fn restore(&mut self, mut cfg: Settings) {
        // Never silently extend microphone capture past release on older installs.
        if cfg.mode == Mode::Hold && cfg.enabled {
            cfg.enabled = false;
            self.warning = "이제 키를 떼도 실시간 전사가 계속됩니다. 다시 누르면 입력됩니다. 사용하려면 설정을 저장하세요.".into();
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
const TRANSLATE_KEY: &str =
    "번역 단축키로 쓸 수 없는 키입니다. Ctrl 또는 Alt 조합이나 F1~F24 키를 지정하세요.";
const TRANSLATE_SAME: &str = "번역 단축키는 받아쓰기 단축키와 다른 키로 지정하세요.";
const TRANSLATE_CONFLICT: &str =
    "번역 단축키를 다른 앱이나 Windows가 사용 중입니다. 다른 조합을 선택하세요.";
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
    // An empty dictation shortcut is allowed: with an API key the conversation
    // window can still translate.
    if !cfg.shortcut.is_empty() && !valid_shortcut(&cfg.shortcut) {
        return Err("지원하지 않는 단축키입니다. 다른 키를 눌러 주세요.");
    }
    if !cfg.translate_shortcut.is_empty() {
        if !valid_translate_shortcut(&cfg.translate_shortcut) {
            return Err(TRANSLATE_KEY);
        }
        if cfg.translate_shortcut == cfg.shortcut {
            return Err(TRANSLATE_SAME);
        }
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
    // There is no switch of its own: an API key is all that the app needs.
    cfg.enabled = key.as_ref().or(old.as_ref()).is_some_and(|k| !k.is_empty());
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
    // Check availability even without an API key, but do not leave a binding active.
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
    // Like the dictation shortcut, this one is registered only while the app is on.
    let translated = s.cfg.enabled && !s.cfg.translate_shortcut.is_empty();
    let translate = cfg.enabled && !cfg.translate_shortcut.is_empty();
    let translate_changed = s.cfg.translate_shortcut != cfg.translate_shortcut;
    let register_translate = translate && (!translated || translate_changed);
    if register_translate && hotkeys.register(cfg.translate_shortcut.as_str()).is_err() {
        if register {
            let _ = hotkeys.unregister(cfg.shortcut.as_str());
        }
        return Err(TRANSLATE_CONFLICT);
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
        if register_translate {
            let _ = hotkeys.unregister(cfg.translate_shortcut.as_str());
        }
        return Err(err);
    }
    if translated && (!translate || translate_changed) {
        let _ = hotkeys.unregister(s.cfg.translate_shortcut.as_str());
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
    if translate {
        // Have the window ready before the first press.
        conversation(&app, Show::Ready);
    }
    announce(&app, &s.cfg);
    Ok(())
}

// The settings window opens the conversation window, and the other way round.
#[tauri::command]
fn open_conversation(app: AppHandle) {
    conversation(&app, Show::Focused);
}
#[tauri::command]
fn open_settings(app: AppHandle) {
    show_settings(&app);
}

// The conversation window asks which shortcut and language are in use.
#[tauri::command]
fn translation(state: tauri::State<'_, Shared>) -> Value {
    let s = state.lock().unwrap();
    json!({
        "ready": s.cfg.enabled,
        "shortcut": if s.cfg.enabled { s.cfg.translate_shortcut.as_str() } else { "" },
        "language": s.cfg.translate_language,
        "staffKey": s.cfg.staff_key,
        "patientKey": s.cfg.patient_key,
    })
}

// Change the other person's language from the conversation window. Only this
// one value is written, so nothing else in the saved settings can change.
#[tauri::command]
fn translate_language(app: AppHandle, language: String) -> Result<()> {
    if !translate::supports(&language) {
        return Err("지원하지 않는 언어입니다.");
    }
    let file = path(&app)?;
    let state = app.state::<Shared>();
    let mut s = state.lock().unwrap();
    if s.updating {
        return Err("업데이트 중에는 바꿀 수 없습니다.");
    }
    if s.active.is_some() {
        return Err("말하기를 마친 뒤 바꾸세요.");
    }
    let mut saved: Value = fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(Value::is_object)
        .ok_or(SAVE)?;
    saved["translateLanguage"] = json!(language);
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(&saved).map_err(|_| SAVE)?).map_err(|_| SAVE)?;
    fs::rename(&tmp, file).map_err(|_| SAVE)?;
    s.cfg.translate_language = language;
    announce(&app, &s.cfg);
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
// The window that shows a session: the small overlay for dictation, the
// conversation window for translation.
const OVERLAY: &str = "overlay";
const TALK: &str = "conversation";
fn say(app: &AppHandle, window: &str, phase: &str, text: &str) {
    let _ = app.emit_to(window, "status", json!({"phase":phase,"text":text}));
}
fn status(app: &AppHandle, phase: &str, text: &str) {
    say(app, OVERLAY, phase, text);
}
// How the conversation window is brought up.
#[derive(Clone, Copy, PartialEq)]
enum Show {
    // Only build it, so it is ready before the first use.
    Ready,
    // In front, without taking the keyboard focus from the field in use.
    Quiet,
    // In front with the keyboard focus, when the user asked for the window:
    // its talk keys only work while it has the focus.
    Focused,
}

// Build the conversation window if it is missing, then show it as asked.
// Building a window on the main thread can deadlock on Windows, so that
// happens on a thread of its own.
fn conversation(app: &AppHandle, show: Show) {
    let reveal = move |w: &tauri::WebviewWindow| {
        if show != Show::Ready {
            platform::bring_up(w, show == Show::Focused);
        }
    };
    if let Some(w) = app.get_webview_window(TALK) {
        reveal(&w);
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let config = app.config().app.windows.iter().find(|w| w.label == TALK);
        let built = config.and_then(|config| {
            tauri::WebviewWindowBuilder::from_config(&app, config)
                .and_then(|builder| builder.build())
                .ok()
        });
        if let Some(w) = built {
            reveal(&w);
        }
    });
}
// Tell both windows which shortcut and language the translation uses now.
fn announce(app: &AppHandle, cfg: &Settings) {
    let translation = json!({
        "ready": cfg.enabled,
        "shortcut": if cfg.enabled { cfg.translate_shortcut.as_str() } else { "" },
        "language": cfg.translate_language,
        "staffKey": cfg.staff_key,
        "patientKey": cfg.patient_key,
    });
    for window in ["main", TALK] {
        let _ = app.emit_to(window, "translation-changed", &translation);
    }
}
const CANCEL: &str = platform::CANCELLED;
// Shown beside a countdown, so these do not repeat how long the words are kept.
const KEPT: &str = "입력 위치가 바뀌었습니다. 입력할 곳을 클릭하고 단축키를 누르세요.";
const KEPT_HELD: &str = "키를 누르고 있어 입력하지 못했습니다. 키를 놓고 단축키를 다시 누르세요.";
const KEPT_ELSEWHERE: &str =
    "이곳에는 입력하지 못했습니다. 입력할 곳을 클릭하고 단축키를 누르세요.";
const RETYPING: &str = "방금 받아쓴 내용 입력 중";
const QUEUED: &str = "전사가 끝나는 대로 지금 입력칸에 입력합니다.";
const LOST: &str = "입력 위치가 바뀌어 마이크를 껐습니다. 전사를 마무리하고 있습니다.";
const DISCARDED: &str = "보관한 내용을 지웠습니다.";
const EXPIRED: &str = "보관 시간이 지나 방금 내용을 지웠습니다.";
const BROKEN: &str =
    "설정 파일을 읽을 수 없어 기본 설정으로 시작했습니다. 설정을 확인한 뒤 저장하세요.";
// A Bluetooth headset can need several seconds to switch to its microphone profile.
const MIC_START: Duration = Duration::from_secs(8);
const MIC_GAP: Duration = Duration::from_secs(2);
const MIC: &str = "마이크 입력이 끊겼습니다.";
const SILENT: &str = "목소리가 들리지 않습니다. 마이크를 확인하세요.";
async fn record(
    app: &AppHandle,
    window: &str,
    cfg: &Settings,
    mut action: watch::Receiver<Action>,
    tx: mpsc::Sender<Vec<u8>>,
    lost: &std::cell::Cell<bool>,
) -> Result<()> {
    let mut mic = audio::start(&cfg.mic)?;
    let peak = |pcm: &[u8]| {
        let samples = pcm.as_chunks::<2>().0.iter();
        samples
            .map(|b| i16::from_le_bytes(*b).unsigned_abs())
            .max()
            .unwrap_or(0)
    };
    let send = |pcm| {
        tx.try_send(pcm)
            .map_err(|_| "네트워크가 느려 전사를 중단했습니다.")
    };
    let mut audible = false;
    let mut started = false;
    let mut meter = Instant::now();
    let mut usage_tick = Instant::now();
    loop {
        if mic.failed.load(Ordering::Acquire) {
            return Err(MIC);
        }
        tokio::select! {
            biased;
            _=action.wait_for(|a|*a!=Action::Recording)=>break,
            frame=mic.frames.recv()=>{
                let pcm=frame.ok_or(MIC)?;
                started=true;
                let peak=peak(&pcm);
                audible|=peak>64;
                if meter.elapsed()>=Duration::from_millis(65){
                    let _=app.emit_to(window,"meter",((peak as f32)/6000.).min(1.));
                    meter=Instant::now();
                }
                if usage_tick.elapsed() >= Duration::from_secs(1) {
                    let _ = app.emit_to("main", "usage-changed", ());
                    usage_tick = Instant::now();
                }
                send(pcm)?;
            },
            _=sleep(if started { MIC_GAP } else { MIC_START })=>return Err(MIC),
        }
    }
    // What was recorded before the stop, but not read yet, is the end of the last word.
    while let Ok(pcm) = mic.frames.try_recv() {
        audible |= peak(&pcm) > 64;
        send(pcm)?;
    }
    if !audible {
        return Err(SILENT);
    }
    say(
        app,
        window,
        "working",
        if lost.get() {
            LOST
        } else if window == TALK {
            "말하기 종료"
        } else {
            "전사 마무리 중"
        },
    );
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
    // The field that had focus when a shortcut press asked for the transcript.
    let asked = std::cell::RefCell::new(None::<(u32, Result<platform::Target>)>);
    let usage = app.state::<usage::Meter>();
    // An empty setting lets the model detect the language.
    let language: Vec<&str> = [cfg.language.as_str()]
        .into_iter()
        .filter(|code| !code.is_empty())
        .collect();
    let work = async {
        let mut tail = openai::Tail::default();
        let (_, mut text) = tokio::try_join!(
            record(app, OVERLAY, &cfg, capture, tx, &lost),
            openai::live(&key, &language, rx, &usage, |words| {
                let words = tail.push(words);
                if *action.borrow() == Action::Recording {
                    status(app, "live", words)
                }
            })
        )?;
        let mut corrected = false;
        if cfg.cleanup {
            status(app, "working", "문장교정 중");
            if let Some(clean) = openai::cleanup(&key, &cfg, &text, &usage).await {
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
        let bound = asked.borrow_mut().take().map(|(press, field)| {
            // This press is answered here, whatever the outcome.
            if let Some(session) = &mut app.state::<Shared>().lock().unwrap().active {
                session.served = press;
            }
            field
        });
        let note = match deliver(&target, lost.get(), bound, |field| {
            field.insert(&text, corrected)
        }) {
            Delivery::Keep(note) => note,
            Delivery::Done(result) => {
                return result.map(|_| {
                    if cfg.cleanup && !corrected {
                        "문장교정 실패 · 원문을 입력했습니다."
                    } else {
                        ""
                    }
                })
            }
        };
        // Never type into a different field. Keep the words for the next press.
        app.state::<Shared>().lock().unwrap().kept = Some(Kept {
            text,
            corrected,
            at: std::time::Instant::now(),
        });
        Err(note)
    };
    let watch = async {
        if guard_target(&target).await == CANCEL {
            return;
        }
        // The editor lost focus. Stop the microphone at once, but let the
        // transcript finish so a long dictation is not thrown away.
        lost.set(true);
        if let Some(session) = &mut app.state::<Shared>().lock().unwrap().active {
            session.lose();
        }
        status(app, "working", LOST);
        while !platform::escape_down() {
            // Bind the field at the press, not when the transcript is ready: the
            // user may click somewhere else in between.
            let ask = app
                .state::<Shared>()
                .lock()
                .unwrap()
                .active
                .as_ref()
                .and_then(|session| session.again);
            if let Some(ask) = ask {
                let mut asked = asked.borrow_mut();
                if asked.as_ref().is_none_or(|(press, _)| *press != ask.press) {
                    *asked = Some((ask.press, platform::Target::new(ask.hwnd)));
                }
            }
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

const TRANSLATING: &str = "번역 중";
const UNTRANSLATED: &str = "번역하지 못했습니다. 네트워크를 확인하고 다시 시도하세요.";
static TURN: AtomicU64 = AtomicU64::new(0);

// Complete one bubble in the background with the event that `work` ends with,
// unless the bubble was cancelled or cleared in the meantime.
fn complete_turn(
    app: AppHandle,
    id: u64,
    cancelled: oneshot::Receiver<()>,
    work: impl Future<Output = Value> + Send + 'static,
) -> JoinHandle<()> {
    tauri::async_runtime::spawn(async move {
        let event = tokio::select! {
            biased;
            _ = cancelled => None,
            event = work => Some(event),
        };
        let state = app.state::<Shared>();
        let pending = state.lock().unwrap().translations.remove(&id).is_some();
        if let Some(event) = event.filter(|_| pending) {
            let _ = app.emit_to(TALK, "turn", event);
        }
        app.state::<usage::Meter>().lock().unwrap().flush();
        let _ = app.emit_to("main", "usage-changed", ());
    })
}

// The last event of a turn whose words are known.
async fn translated(
    app: &AppHandle,
    id: u64,
    key: &str,
    (from, to): (&str, &str),
    other: &str,
    text: &str,
) -> Value {
    let meter = app.state::<usage::Meter>();
    match translate::translate(key, from, to, other, text, &meter).await {
        Some(translation) => json!({"id":id,"phase":"done","translation":translation}),
        None => json!({"id":id,"phase":"failed","failed":UNTRANSLATED}),
    }
}

// The key that was pressed says who speaks, so the direction is known before the
// first word. The words appear while they are spoken. They are translated when
// the turn has ended, because the end of a sentence can reverse its meaning.
// The next speaker does not wait for that: only the microphone is shared.
async fn interpret_speech(
    app: &AppHandle,
    cfg: &Settings,
    mut action: watch::Receiver<Action>,
    key: String,
    speaker: Speaker,
) -> Result<()> {
    let id = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let other = cfg.translate_language.clone();
    let (cancel, cancelled) = oneshot::channel();
    {
        let (from, to) = speaker.direction("", &other);
        let state = app.state::<Shared>();
        let mut s = state.lock().unwrap();
        if *action.borrow() != Action::Recording {
            return Err(CANCEL);
        }
        if s.translations.len() >= MAX_TRANSLATIONS {
            return Err(BACKLOG);
        }
        s.translations.insert(id, cancel);
        let _ = app.emit_to(
            TALK,
            "turn",
            json!({
                "id":id,"from":from,"to":to,"source":"","phase":"listening"
            }),
        );
    }
    let (tx, rx) = mpsc::channel(1000);
    let ui = app.clone();
    let network = complete_turn(app.clone(), id, cancelled, async move {
        let direction = speaker.direction("", &other);
        let show = |event: Value| {
            let _ = ui.emit_to(TALK, "turn", event);
        };
        let meter = ui.state::<usage::Meter>();
        let heard = openai::live(&key, &[direction.0], rx, &meter, |words| {
            show(json!({"id":id,"sourceDelta":words}))
        })
        .await;
        match heard {
            Ok(text) => {
                show(json!({"id":id,"source":text}));
                translated(&ui, id, &key, direction, &other, &text).await
            }
            // Half a sentence can say the opposite, so it is not kept to be translated.
            Err(reason) => json!({"id":id,"phase":"failed","source":"","failed":reason}),
        }
    });
    let lost = std::cell::Cell::new(false);
    let mic_action = action.clone();
    // The last sender stays here until the bubble is marked as finishing, so
    // that mark never arrives after the translation.
    let capture = tokio::select! {
        biased;
        _ = action.wait_for(|a| *a == Action::Cancel) => Err(CANCEL),
        // The transcription failed before the turn ended. Its bubble says why.
        finished = network => match finished {
            Ok(()) => return Ok(()),
            Err(_) => Err(UNTRANSLATED),
        },
        result = record(app, TALK, cfg, mic_action, tx.clone(), &lost) => result,
    };
    if let Err(message) = capture {
        let state = app.state::<Shared>();
        let pending = state.lock().unwrap().translations.remove(&id).is_some();
        if !pending && message != CANCEL {
            // The microphone only stopped because the transcription had failed.
            return Ok(());
        }
        let _ = app.emit_to(TALK, "turn", json!({"id":id,"removed":true}));
        return Err(message);
    }
    let _ = app.emit_to(TALK, "turn", json!({"id":id,"phase":"finishing"}));
    drop(tx);
    Ok(())
}

// One turn of the conversation. Typed text, and speech started with the old
// translation shortcut, has no key that names the speaker. The language of the
// words themselves decides then.
async fn converse(
    app: &AppHandle,
    cfg: Settings,
    action: watch::Receiver<Action>,
    typed: Option<String>,
    speaker: Speaker,
) -> Result<()> {
    let key = platform::key()?.ok_or(KEY)?;
    if *action.borrow() != Action::Recording {
        return Err(CANCEL);
    }
    if typed.is_none() && speaker != Speaker::Auto {
        return interpret_speech(app, &cfg, action, key, speaker).await;
    }
    let mut cancelled = action.clone();
    let usage = app.state::<usage::Meter>();
    let other = cfg.translate_language.as_str();
    let work = async {
        let text = if let Some(text) = typed {
            text
        } else {
            let (tx, rx) = mpsc::channel(1000);
            let lost = std::cell::Cell::new(false);
            let spoken = &["ko", other];
            let mut tail = openai::Tail::default();
            let (_, text) = tokio::try_join!(
                record(app, TALK, &cfg, action.clone(), tx, &lost),
                openai::live(&key, spoken, rx, &usage, |words| {
                    let words = tail.push(words);
                    if *action.borrow() == Action::Recording {
                        say(app, TALK, "live", words)
                    }
                })
            )?;
            text
        };
        queue_translation(
            app,
            &action,
            key,
            text,
            cfg.translate_language.clone(),
            speaker,
        )
    };
    tokio::select! {
        biased;
        _ = cancelled.wait_for(|a| *a == Action::Cancel) => Err(CANCEL),
        result = work => result
    }
}

// A finalized transcript has its own bubble. Release the mic immediately
// and let translations complete in any order on the shared runtime.
const MAX_TRANSLATIONS: usize = 4;
const BACKLOG: &str = "이전 번역이 끝난 뒤 다시 시도하세요.";
fn queue_translation(
    app: &AppHandle,
    action: &watch::Receiver<Action>,
    key: String,
    text: String,
    other: String,
    speaker: Speaker,
) -> Result<()> {
    let id = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let (cancel, cancelled) = oneshot::channel();
    {
        let state = app.state::<Shared>();
        let mut s = state.lock().unwrap();
        if *action.borrow() == Action::Cancel {
            return Err(CANCEL);
        }
        let (from, to) = speaker.direction(&text, &other);
        let _ = app.emit_to(
            TALK,
            "turn",
            json!({"id":id,"from":from,"to":to,"source":text}),
        );
        if s.translations.len() >= MAX_TRANSLATIONS {
            let _ = app.emit_to(
                TALK,
                "turn",
                json!({"id":id,"failed":"이전 번역이 끝난 뒤 다시 보내세요."}),
            );
            return Ok(());
        }
        s.translations.insert(id, cancel);
    }
    let ui = app.clone();
    complete_turn(app.clone(), id, cancelled, async move {
        let direction = speaker.direction(&text, &other);
        translated(&ui, id, &key, direction, &other, &text).await
    });
    Ok(())
}

// Type a kept transcript into the field that has focus at the shortcut press.
// Bind that field first, then wait for the shortcut's own keys to be released:
// a click elsewhere during the wait makes the insert refuse, and Esc deletes
// the words until the moment they are typed.
fn retype_with<T>(
    bind: impl FnOnce() -> Result<T>,
    mut keys_down: impl FnMut() -> bool,
    mut escape: impl FnMut() -> bool,
    mut pause: impl FnMut(),
    insert: impl FnOnce(&T) -> Result<()>,
) -> Result<()> {
    let field = bind()?;
    for _ in 0..40 {
        if escape() {
            return Err(CANCEL);
        }
        if !keys_down() {
            break;
        }
        pause();
    }
    if escape() {
        return Err(CANCEL);
    }
    insert(&field)
}

// The same password, read-only and focus checks apply as for a new dictation.
fn retype(kept: &Kept, hwnd: usize) -> Result<()> {
    let _com = platform::Com::init()?;
    retype_with(
        || platform::Target::new(hwnd),
        platform::modifiers_down,
        platform::escape_down,
        || std::thread::sleep(Duration::from_millis(25)),
        |field| field.insert(&kept.text, kept.corrected),
    )
}

// Returns the note to show. A transcript that reached no field stays kept for
// the rest of its original time, so another field can be tried.
fn type_kept(app: &AppHandle, kept: Kept, hwnd: usize) -> &'static str {
    status(app, "working", RETYPING);
    match retype(&kept, hwnd) {
        Ok(()) => "",
        Err(CANCEL) => DISCARDED,
        Err(err) if keepable(err) => {
            app.state::<Shared>().lock().unwrap().kept = Some(kept);
            keep_note(err)
        }
        Err(err) => err,
    }
}

// Show the outcome, then hide the overlay unless a newer dictation took it over.
// While a transcript is kept, count down and let Esc delete it. `view` is this
// dictation's turn at the overlay: a translation in between does not use the
// overlay, so the countdown carries on.
fn conclude(app: &AppHandle, id: u64, view: u64, mut note: &'static str) {
    let state = app.state::<Shared>();
    release(
        &mut state.lock().unwrap(),
        SESSION.load(Ordering::SeqCst),
        id,
    );
    let mut shown = None;
    loop {
        let step = {
            let mut s = state.lock().unwrap();
            if VIEW.load(Ordering::SeqCst) != view {
                return;
            }
            let step = keeping(
                s.kept.as_ref().map(|k| k.at.elapsed()),
                platform::escape_down(),
            );
            if matches!(step, Keeping::Expired | Keeping::Discarded) {
                s.kept = None;
            }
            step
        };
        match step {
            Keeping::Waiting(seconds) => {
                if shown != Some(seconds) {
                    shown = Some(seconds);
                    let _ = app.emit_to(
                        "overlay",
                        "status",
                        json!({"phase":"kept","text":note,"seconds":seconds}),
                    );
                }
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
            Keeping::Expired => note = EXPIRED,
            Keeping::Discarded => note = DISCARDED,
            // Typed, never kept, or cleared by saving the settings.
            Keeping::Gone if shown.is_some() => note = "",
            Keeping::Gone => {}
        }
        break;
    }
    status(app, "note", note);
    if !note.is_empty() {
        for _ in 0..16 {
            std::thread::sleep(Duration::from_millis(250));
            if VIEW.load(Ordering::SeqCst) != view {
                return;
            }
        }
    }
    let ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        if VIEW.load(Ordering::SeqCst) == view {
            if let Some(w) = ui.get_webview_window(OVERLAY) {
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
// Counts the dictations that have shown the overlay.
static VIEW: AtomicU64 = AtomicU64::new(0);
const ESC_BUSY: &str = "Esc 키가 사용 중입니다. 다른 앱의 단축키를 확인하세요.";

// The dictation shortcut or Esc, from a keyboard hook or a registered hotkey.
fn handle(app: &AppHandle, esc: bool, pressed: bool) {
    press(app, Job::Dictate, esc, pressed);
}

// A registered hotkey: Esc, the translation shortcut or the dictation shortcut.
fn hotkey(app: &AppHandle, shortcut: &Shortcut, pressed: bool) {
    let esc = shortcut.key == Code::Escape;
    let translate = !esc
        && app
            .state::<Shared>()
            .lock()
            .unwrap()
            .cfg
            .translate_shortcut
            .parse::<Shortcut>()
            .is_ok_and(|own| own == *shortcut);
    let job = if translate {
        Job::Translate
    } else {
        Job::Dictate
    };
    press(app, job, esc, pressed);
}

// Whether a key event belongs to the session in progress. Esc always does.
// The other shortcut does nothing until the session has ended.
fn concerns(session: &Session, job: Job, esc: bool) -> bool {
    esc || session.job == job
}

fn launch_turn(
    app: &AppHandle,
    cfg: Settings,
    id: u64,
    rx: watch::Receiver<Action>,
    typed: Option<String>,
    speaker: Speaker,
) -> Result<()> {
    let app = app.clone();
    let escape = app.global_shortcut().register("Escape").is_ok();
    if !escape {
        release(
            &mut app.state::<Shared>().lock().unwrap(),
            SESSION.load(Ordering::SeqCst),
            id,
        );
        return Err(ESC_BUSY);
    }
    if typed.is_none() {
        conversation(&app, Show::Quiet);
        let _ = app.emit_to(
            TALK,
            "status",
            json!({"phase":"live","text":"","speaker":speaker}),
        );
    } else {
        say(&app, TALK, "working", TRANSLATING);
    }
    std::thread::spawn(move || {
        let result = if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            rt.block_on(converse(&app, cfg, rx, typed, speaker))
        } else {
            Err("대화 번역을 시작할 수 없습니다.")
        };
        let _ = app.global_shortcut().unregister("Escape");
        app.state::<usage::Meter>().lock().unwrap().flush();
        let _ = app.emit_to("main", "usage-changed", ());
        release(
            &mut app.state::<Shared>().lock().unwrap(),
            SESSION.load(Ordering::SeqCst),
            id,
        );
        // This status belongs to the mic, never to a pending translation.
        // The outcome tells the window whether a queued next turn may start.
        let (note, outcome) = match result {
            Ok(()) => ("", "done"),
            Err(CANCEL) => ("", "cancelled"),
            Err(SILENT) => (SILENT, "silent"),
            Err(err) => (err, "failed"),
        };
        let _ = app.emit_to(
            TALK,
            "status",
            json!({"phase":"note","text":note,"outcome":outcome}),
        );
    });
    Ok(())
}

fn ensure_conversation_idle(state: &State) -> Result<()> {
    // The window starts from its own button; no translation shortcut is needed.
    if !state.cfg.enabled {
        return Err("설정에서 OpenAI API 키를 확인하고 저장하세요.");
    }
    if state.translations.len() >= MAX_TRANSLATIONS {
        return Err(BACKLOG);
    }
    if state.updating || state.capturing || state.active.is_some() {
        return Err("진행 중인 작업을 마친 뒤 다시 보내세요.");
    }
    Ok(())
}

fn text_for_translation(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.encode_utf16().count() > 4000 {
        return Err("번역할 문장을 4,000자 이내로 입력하세요.");
    }
    Ok(text.to_owned())
}

fn talk_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if window.label() != TALK {
        return;
    }
    if let tauri::WindowEvent::Focused(focused) = event {
        // Talking with Shift must not open the Windows dialogs that Shift opens.
        let shift = window.try_state::<Shared>().is_some_and(|state| {
            let s = state.lock().unwrap();
            [&s.cfg.staff_key, &s.cfg.patient_key]
                .iter()
                .any(|key| key.starts_with("Shift"))
        });
        platform::allow_shift_hotkeys(!(*focused && shift));
        return;
    }
    let closing = matches!(event, tauri::WindowEvent::CloseRequested { .. });
    if closing
        || (matches!(event, tauri::WindowEvent::Resized(_))
            && window.is_minimized().unwrap_or(false))
    {
        if let Some(state) = window.try_state::<Shared>() {
            let mut s = state.lock().unwrap();
            if closing {
                s.translations.clear();
            }
            if let Some(session) = &s.active {
                if session.job == Job::Translate {
                    let _ = session.action.send(Action::Cancel);
                }
            }
        }
    }
}

#[tauri::command]
fn clear_translations(window: tauri::WebviewWindow) {
    if window.label() == TALK {
        window
            .state::<Shared>()
            .lock()
            .unwrap()
            .translations
            .clear();
    }
}

#[tauri::command]
fn translate_text(window: tauri::WebviewWindow, text: String, speaker: Speaker) -> Result<()> {
    conversation_input(&window, Some(&text), false, speaker)
}

#[tauri::command]
fn conversation_mic(window: tauri::WebviewWindow, stop: bool, speaker: Speaker) -> Result<()> {
    conversation_input(&window, None, stop, speaker)
}

fn conversation_input(
    window: &tauri::WebviewWindow,
    text: Option<&str>,
    stop: bool,
    speaker: Speaker,
) -> Result<()> {
    if window.label() != TALK
        || !window.is_visible().unwrap_or(false)
        || window.is_minimized().unwrap_or(true)
    {
        return Err("대화 번역 창에서만 사용할 수 있습니다.");
    }
    let app = window.app_handle();
    let state = app.state::<Shared>();
    let mut s = state.lock().unwrap();
    if stop {
        if let Some(session) = s
            .active
            .as_ref()
            .filter(|t| t.job == Job::Translate && t.speaker == speaker)
        {
            session.finish();
        }
        return Ok(());
    }
    ensure_conversation_idle(&s)?;
    let text = text.map(text_for_translation).transpose()?;
    let cfg = s.cfg.clone();
    let (mut session, rx) = Session::start();
    session.job = Job::Translate;
    session.speaker = speaker;
    // Button clicks do not emit a shortcut release. The next press can end this turn.
    session.down = false;
    s.active = Some(session);
    let id = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
    drop(s);
    launch_turn(app, cfg, id, rx, text, speaker)
}

fn press(app: &AppHandle, job: Job, esc: bool, pressed: bool) {
    let state = app.state::<Shared>();
    let mut s = state.lock().unwrap();
    if let Some(session) = &mut s.active {
        if !concerns(session, job, esc) {
            return;
        }
        let queued = session.again;
        session.signal(esc, pressed, platform::foreground());
        if session.again != queued {
            status(app, "working", QUEUED);
        }
        return;
    }
    if s.updating || !s.cfg.enabled || !pressed || esc {
        return;
    }
    // Report a registered shortcut to the picker without starting a recording.
    if s.capturing {
        let current = match job {
            Job::Dictate => &s.cfg.shortcut,
            Job::Translate => &s.cfg.translate_shortcut,
        };
        let _ = app.emit_to("main", "captured-current", current);
        return;
    }
    let cfg = s.cfg.clone();
    let (mut session, rx) = Session::start();
    session.job = job;
    if job == Job::Translate {
        s.active = Some(session);
        let id = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
        drop(s);
        if let Err(err) = launch_turn(app, cfg, id, rx, None, Speaker::Auto) {
            conversation(app, Show::Quiet);
            say(app, TALK, "note", err);
        }
        return;
    }
    let kept = s.kept.take().filter(|k| k.at.elapsed() < KEEP);
    s.active = Some(session);
    // Under the lock, so the previous session's countdown never sees its
    // transcript taken while it still owns the overlay.
    let id = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
    let view = VIEW.fetch_add(1, Ordering::SeqCst) + 1;
    drop(s);
    let hwnd = platform::foreground();
    let app = app.clone();
    if let Some(kept) = kept {
        overlay(&app);
        std::thread::spawn(move || {
            let note = type_kept(&app, kept, hwnd);
            conclude(&app, id, view, note);
        });
        return;
    }
    let escape = app.global_shortcut().register("Escape").is_ok();
    overlay(&app);
    status(&app, "live", "");
    std::thread::spawn(move || {
        let result = if !escape {
            Err(ESC_BUSY)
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
        // Cancelled and failed sessions can also have sent audio.
        app.state::<usage::Meter>().lock().unwrap().flush();
        let _ = app.emit_to("main", "usage-changed", ());
        let mut note = match result {
            Ok("") | Err(CANCEL) => "",
            Ok(s) | Err(s) => s,
        };
        // A press that arrived too late for the dictation to answer.
        let asked = take_asked(
            &mut app.state::<Shared>().lock().unwrap(),
            SESSION.load(Ordering::SeqCst),
            id,
        );
        if let Some((kept, hwnd)) = asked {
            note = type_kept(&app, kept, hwnd);
        }
        conclude(&app, id, view, note);
    });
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
                    hotkey(app, shortcut, event.state == ShortcutState::Pressed)
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            settings,
            save,
            shortcut_capture,
            translation,
            translate_language,
            open_conversation,
            open_settings,
            clear_translations,
            translate_text,
            conversation_mic,
            usage::usage_summary,
            update::check_update,
            update::install_update
        ])
        .setup(|app| {
            let mut s = State::default();
            if let Ok(path) = path(app.handle()) {
                // A missing file is a first run. A damaged one is reported, not hidden.
                if let Ok(bytes) = fs::read(path) {
                    match serde_json::from_slice::<Settings>(&bytes) {
                        Ok(cfg) if cfg.valid() => s.restore(cfg),
                        _ => s.warning = BROKEN.into(),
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
                } else if !s.cfg.shortcut.is_empty()
                    && !super_key::is_super(&s.cfg.shortcut)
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
            if s.cfg.enabled
                && !s.cfg.translate_shortcut.is_empty()
                && app
                    .global_shortcut()
                    .register(s.cfg.translate_shortcut.as_str())
                    .is_err()
            {
                // Dictation still works. The settings window shows what happened.
                s.cfg.translate_shortcut.clear();
                s.warning = TRANSLATE_CONFLICT.into();
            }
            // With a translation shortcut the conversation window is ready before
            // the first press. Otherwise it is built when it is first opened.
            let talks = s.cfg.enabled && !s.cfg.translate_shortcut.is_empty();
            app.manage(Mutex::new(s));
            app.manage(Mutex::new(usage::Usage::load(
                app.path().app_local_data_dir().ok(),
            )));
            app.state::<Shared>()
                .lock()
                .unwrap()
                .refresh_monitor(app.handle());
            let title = format!("VoiceType v{}", app.package_info().version);
            let login = startup::is_login(std::env::args_os());
            // The main webview may request settings while the other window is being built.
            for config in app.config().app.windows.iter().rev() {
                if config.label == TALK && !talks {
                    continue;
                }
                let mut builder = tauri::WebviewWindowBuilder::from_config(app, config)?;
                if config.label == "main" {
                    builder = builder.title(&title).visible(!login).focused(!login);
                }
                builder.build()?;
            }
            let open = MenuItem::with_id(app, "settings", "VoiceType 설정", true, None::<&str>)?;
            let talk = MenuItem::with_id(app, TALK, "대화 번역 창 열기", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &talk, &quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip(title)
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "settings" => show_settings(app),
                    TALK => conversation(app, Show::Focused),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            talk_window_event(window, event);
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
                if window.label() == TALK {
                    let app = window.app_handle();
                    if let Some(talk) = app.get_webview_window(TALK) {
                        platform::put_away(&talk);
                    }
                    // A closed conversation is forgotten, and a turn still being
                    // spoken is cancelled so the microphone never runs unseen.
                    let _ = app.emit_to(TALK, "clear", ());
                } else {
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("VoiceType failed to start")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                platform::allow_shift_hotkeys(true);
            }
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
        expected["translateShortcut"] = json!("");
        expected["translateLanguage"] = json!("en");
        expected["staffKey"] = json!("ShiftLeft");
        expected["patientKey"] = json!("ShiftRight");
        assert_eq!(serde_json::to_value(state.cfg).unwrap(), expected);
    }

    #[test]
    fn recording_requires_a_distinct_second_press() {
        let (mut session, mut rx) = Session::start();
        session.signal(false, true, 0);
        session.signal(true, false, 0);
        assert_eq!(*rx.borrow(), Action::Recording);
        session.signal(false, false, 0);
        session.signal(false, false, 0);
        assert_eq!(*rx.borrow(), Action::Recording);
        session.signal(false, true, 0);
        assert_eq!(*rx.borrow_and_update(), Action::Finish);
        session.signal(false, false, 0);
        session.signal(false, true, 0);
        assert!(!rx.has_changed().unwrap());
    }
    #[test]
    fn cancellation_wins_before_and_after_finish() {
        for early in [true, false] {
            let (mut session, rx) = Session::start();
            if early {
                session.signal(true, true, 0);
            }
            session.signal(false, false, 0);
            session.signal(false, true, 0);
            if !early {
                assert_eq!(*rx.borrow(), Action::Finish);
                session.signal(true, true, 0);
            }
            session.signal(true, false, 0);
            session.signal(false, false, 0);
            session.signal(false, true, 0);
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
        session.signal(true, true, 0);
        session.finish();
        assert_eq!(*rx.borrow(), Action::Cancel);
    }
    #[test]
    fn a_press_after_focus_loss_asks_for_the_window_in_front_at_that_press() {
        // While the editor still has focus, extra presses during finishing do nothing.
        let (mut session, rx) = Session::start();
        session.signal(false, false, 7);
        session.signal(false, true, 7);
        session.signal(false, false, 7);
        session.signal(false, true, 7);
        assert_eq!(session.again, None);
        assert_eq!(*rx.borrow(), Action::Finish);

        let (mut session, mut rx) = Session::start();
        session.lose();
        assert_eq!(*rx.borrow_and_update(), Action::Finish);
        // The key that started the dictation is still down: releasing it is not a press.
        session.signal(false, false, 7);
        assert_eq!(session.unserved(), None);
        session.signal(false, true, 7);
        assert_eq!(session.unserved(), Some(Ask { hwnd: 7, press: 1 }));
        assert!(!rx.has_changed().unwrap());
        // A press in another window replaces the earlier one. An answered press is not repeated.
        session.signal(false, false, 9);
        session.signal(false, true, 9);
        assert_eq!(session.unserved(), Some(Ask { hwnd: 9, press: 2 }));
        session.served = 2;
        assert_eq!(session.unserved(), None);
        session.signal(true, true, 9);
        assert_eq!(*rx.borrow(), Action::Cancel);
    }
    #[test]
    fn a_transcript_goes_only_to_the_field_bound_at_the_press() {
        use std::cell::RefCell;
        // Fields are numbers here. `focused` is the one that has focus when typing starts.
        let typed = RefCell::new(Vec::new());
        let insert_while = |focused: u8| {
            let typed = &typed;
            move |field: &u8| {
                if *field != focused {
                    return Err(platform::CHANGED);
                }
                typed.borrow_mut().push(*field);
                Ok(())
            }
        };
        // Focus never left: the original field.
        assert_eq!(
            deliver(&1, false, None, insert_while(1)),
            Delivery::Done(Ok(()))
        );
        // Focus left and nobody pressed: keep, even if focus is back on the original field.
        assert_eq!(
            deliver(&1, true, None, insert_while(1)),
            Delivery::Keep(KEPT)
        );
        // Pressed in field 2 and still there when the transcript is ready.
        assert_eq!(
            deliver(&1, true, Some(Ok(2)), insert_while(2)),
            Delivery::Done(Ok(()))
        );
        assert_eq!(*typed.borrow(), [1, 2]);
        // Pressed in field 2, then clicked field 3 before the transcript was ready:
        // nothing is typed anywhere and the words are kept.
        assert_eq!(
            deliver(&1, true, Some(Ok(2)), insert_while(3)),
            Delivery::Keep(KEPT)
        );
        // Pressed where typing is not allowed, such as a password field.
        assert_eq!(
            deliver(&1, true, Some(Err("암호란")), insert_while(1)),
            Delivery::Keep(KEPT_ELSEWHERE)
        );
        assert_eq!(*typed.borrow(), [1, 2]);
        // A partial write and Esc are final: never kept for another attempt.
        for err in [platform::PARTIAL, CANCEL] {
            assert_eq!(
                deliver(&1, true, Some(Ok(2)), |_| Err(err)),
                Delivery::Done(Err(err))
            );
        }
    }
    #[test]
    fn retyping_binds_the_field_first_and_escape_cancels_until_it_types() {
        use std::cell::{Cell, RefCell};
        let log = RefCell::new(Vec::new());
        // `held` polls report the shortcut keys as down. Esc goes down at poll `esc_at`.
        let run = |held: u32, esc_at: Option<u32>, bind: Result<u8>| {
            log.borrow_mut().clear();
            let (keys, escapes) = (Cell::new(0), Cell::new(0));
            retype_with(
                || {
                    log.borrow_mut().push("bind");
                    bind
                },
                || {
                    keys.set(keys.get() + 1);
                    keys.get() <= held
                },
                || {
                    escapes.set(escapes.get() + 1);
                    esc_at.is_some_and(|at| escapes.get() >= at)
                },
                || log.borrow_mut().push("wait"),
                |_| {
                    log.borrow_mut().push("insert");
                    Ok(())
                },
            )
        };
        // The field is bound before the wait for the keys, and typed into afterwards.
        assert_eq!(run(2, None, Ok(1)), Ok(()));
        assert_eq!(*log.borrow(), ["bind", "wait", "wait", "insert"]);
        // Nowhere to type: no waiting and no typing.
        assert_eq!(run(2, None, Err(platform::CHANGED)), Err(platform::CHANGED));
        assert_eq!(*log.borrow(), ["bind"]);
        // Esc while the keys are still held, and Esc after they were released.
        assert_eq!(run(5, Some(3), Ok(1)), Err(CANCEL));
        assert_eq!(*log.borrow(), ["bind", "wait", "wait"]);
        assert_eq!(run(0, Some(2), Ok(1)), Err(CANCEL));
        assert_eq!(*log.borrow(), ["bind"]);
        // Keys that are never released do not block forever. The insert then refuses.
        assert_eq!(run(u32::MAX, None, Ok(1)), Ok(()));
        assert_eq!(log.borrow().len(), 42);
    }
    #[test]
    fn an_ended_session_never_clears_a_newer_one() {
        let kept = || Kept {
            text: "방금 내용".into(),
            corrected: true,
            at: std::time::Instant::now(),
        };
        // A session that lost focus, with or without a press in window 7 afterwards.
        let lost = |pressed: bool, kept: Option<Kept>| {
            let (mut session, _rx) = Session::start();
            session.lose();
            if pressed {
                session.signal(false, false, 7);
                session.signal(false, true, 7);
            }
            State {
                active: Some(session),
                kept,
                ..Default::default()
            }
        };
        // Session 1 ended, then session 2 started before session 1 finished cleaning up.
        let mut state = State {
            active: Some(Session::start().0),
            ..Default::default()
        };
        release(&mut state, 2, 1);
        assert!(state.active.is_some());
        assert!(take_asked(&mut state, 2, 1).is_none());
        assert!(state.active.is_some());
        release(&mut state, 2, 2);
        assert!(state.active.is_none());

        // No press after the focus change: the session ends and the words stay kept.
        let mut state = lost(false, Some(kept()));
        assert!(take_asked(&mut state, 1, 1).is_none());
        assert!(state.active.is_none() && state.kept.is_some());

        // A press that the dictation did not answer: type the kept words in that
        // window, and hold the session so another press cannot start a recording.
        let mut state = lost(true, Some(kept()));
        let (words, hwnd) = take_asked(&mut state, 1, 1).unwrap();
        assert_eq!((words.text.as_str(), hwnd), ("방금 내용", 7));
        assert!(state.active.is_some() && state.kept.is_none());

        // The dictation answered that press itself and kept the words again
        // because the field had changed: do not type them a second time.
        let mut state = lost(true, Some(kept()));
        state.active.as_mut().unwrap().served = 1;
        assert!(take_asked(&mut state, 1, 1).is_none());
        assert!(state.active.is_none() && state.kept.is_some());

        // A press with nothing kept, for example after Esc: nothing to type.
        let mut state = lost(true, None);
        assert!(take_asked(&mut state, 1, 1).is_none());
        assert!(state.active.is_none());
    }
    #[test]
    fn explicit_speaker_beats_script_detection() {
        assert_eq!(Speaker::Staff.direction("implant", "en"), ("ko", "en"));
        assert_eq!(Speaker::Patient.direction("36", "vi"), ("vi", "ko"));
        assert_eq!(Speaker::Auto.direction("감사합니다", "ja"), ("ko", "ja"));
        assert_eq!(Speaker::Auto.direction("Thank you", "en"), ("en", "ko"));
    }

    #[test]
    fn typed_turns_require_a_ready_app_and_an_idle_conversation() {
        let mut s = State::default();
        assert!(ensure_conversation_idle(&s).is_err());
        s.cfg.enabled = true;
        // No translation shortcut is needed to talk from the window.
        assert!(ensure_conversation_idle(&s).is_ok());
        assert!(text_for_translation(" \n ").is_err());
        assert_eq!(
            text_for_translation("  안녕\nHello ").unwrap(),
            "안녕\nHello"
        );
        assert!(text_for_translation(&"가".repeat(4000)).is_ok());
        assert!(text_for_translation(&"가".repeat(4001)).is_err());
        s.active = Some(Session::start().0);
        assert!(ensure_conversation_idle(&s).is_err());
        s.active.as_mut().unwrap().job = Job::Translate;
        assert!(ensure_conversation_idle(&s).is_err());
        s.active = None;
        s.updating = true;
        assert!(ensure_conversation_idle(&s).is_err());
    }

    #[test]
    fn the_other_shortcut_waits_until_a_session_has_ended() {
        let (mut dictation, typed) = Session::start();
        assert_eq!(dictation.job, Job::Dictate);
        let (mut talk, heard) = Session::start();
        talk.job = Job::Translate;
        // Esc always reaches the session in progress.
        assert!(concerns(&dictation, Job::Translate, true));
        assert!(concerns(&talk, Job::Dictate, true));
        // Its own shortcut ends the recording. The other one is ignored, so a
        // conversation turn can never be typed and a dictation never shown.
        assert!(concerns(&dictation, Job::Dictate, false));
        assert!(!concerns(&dictation, Job::Translate, false));
        assert!(concerns(&talk, Job::Translate, false));
        assert!(!concerns(&talk, Job::Dictate, false));
        for (session, rx) in [(&mut dictation, &typed), (&mut talk, &heard)] {
            session.signal(false, false, 0);
            session.signal(false, true, 0);
            assert_eq!(*rx.borrow(), Action::Finish);
        }
    }
    #[test]
    fn only_a_transcript_that_reached_no_field_is_kept() {
        for err in [
            platform::CHANGED,
            platform::HELD,
            "이 창에 입력할 수 없습니다.",
        ] {
            assert!(keepable(err), "{err}");
        }
        assert!(!keepable(platform::PARTIAL));
        assert!(!keepable(platform::EMPTY));
        assert!(!keepable(CANCEL));
        assert_eq!(keep_note(platform::CHANGED), KEPT);
        assert_eq!(keep_note(platform::HELD), KEPT_HELD);
        assert_eq!(keep_note("이 창에 입력할 수 없습니다."), KEPT_ELSEWHERE);
    }
    #[test]
    fn kept_words_count_down_then_expire_and_escape_deletes_them() {
        let secs = Duration::from_secs;
        assert_eq!(keeping(None, false), Keeping::Gone);
        assert_eq!(keeping(None, true), Keeping::Gone);
        assert_eq!(keeping(Some(secs(0)), false), Keeping::Waiting(30));
        assert_eq!(
            keeping(Some(Duration::from_millis(100)), false),
            Keeping::Waiting(30)
        );
        assert_eq!(
            keeping(Some(Duration::from_millis(29_001)), false),
            Keeping::Waiting(1)
        );
        assert_eq!(keeping(Some(secs(12)), true), Keeping::Discarded);
        // Time wins over Esc and over a late shortcut press.
        assert_eq!(keeping(Some(KEEP), false), Keeping::Expired);
        assert_eq!(keeping(Some(KEEP + secs(5)), true), Keeping::Expired);
    }
    #[test]
    fn legacy_hold_needs_a_new_save_but_toggle_settings_are_unchanged() {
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
}
