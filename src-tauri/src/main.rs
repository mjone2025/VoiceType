#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod ctrl_shift;
mod native_shortcut;
mod openai;
mod platform;
mod settings;
mod startup;
mod super_key;
mod update;
mod usage;

use serde_json::{json, Value};
use settings::{valid_shortcut, Mode, Settings};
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
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, ShortcutState};
use tokio::{
    sync::{mpsc, watch},
    time::{sleep, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Recording,
    Finish,
    Cancel,
}

struct Session {
    action: watch::Sender<Action>,
    down: bool,
    // The editor lost focus, so the transcript will be kept instead of typed.
    lost: bool,
    // A press after that asks for the transcript in the field focused now.
    again: bool,
}
impl Session {
    fn start() -> (Self, watch::Receiver<Action>) {
        let (action, rx) = watch::channel(Action::Recording);
        (
            Self {
                action,
                down: true,
                lost: false,
                again: false,
            },
            rx,
        )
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
            if self.lost {
                self.again = true;
            }
            self.finish();
        }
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
    err != platform::PARTIAL && err != platform::EMPTY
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
async fn record(
    app: &AppHandle,
    cfg: &Settings,
    mut action: watch::Receiver<Action>,
    tx: mpsc::Sender<Vec<u8>>,
    lost: &std::cell::Cell<bool>,
) -> Result<()> {
    let mut mic = audio::start(&cfg.mic)?;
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
                let peak=pcm.as_chunks::<2>().0.iter().map(|b|i16::from_le_bytes(*b).unsigned_abs()).max().unwrap_or(0);
                audible|=peak>64;
                if meter.elapsed()>=Duration::from_millis(65){
                    let _=app.emit_to("overlay","meter",((peak as f32)/6000.).min(1.));
                    meter=Instant::now();
                }
                if usage_tick.elapsed() >= Duration::from_secs(1) {
                    let _ = app.emit_to("main", "usage-changed", ());
                    usage_tick = Instant::now();
                }
                tx.try_send(pcm).map_err(|_|"네트워크가 느려 전사를 중단했습니다.")?;
            },
            _=sleep(if started { MIC_GAP } else { MIC_START })=>return Err(MIC),
        }
    }
    if !audible {
        return Err("목소리가 들리지 않습니다. 마이크를 확인하세요.");
    }
    status(
        app,
        "working",
        if lost.get() {
            LOST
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
    let usage = app.state::<usage::Meter>();
    let work = async {
        let (_, mut text) = tokio::try_join!(
            record(app, &cfg, capture, tx, &lost),
            openai::live(&key, &cfg.language, rx, &usage, |delta| {
                if *action.borrow() == Action::Recording {
                    status(app, "live", delta)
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
        let note = if lost.get() {
            KEPT
        } else {
            match target.insert(&text, corrected) {
                Err(err) if keepable(err) => keep_note(err),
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

// Returns the note to show. A transcript that reached no field stays kept for
// the rest of its original time, so another field can be tried.
fn type_kept(app: &AppHandle, kept: Kept, hwnd: usize) -> &'static str {
    status(app, "working", RETYPING);
    match retype(&kept, hwnd) {
        Ok(()) => "",
        Err(err) if keepable(err) => {
            app.state::<Shared>().lock().unwrap().kept = Some(kept);
            keep_note(err)
        }
        Err(err) => err,
    }
}

// Show the outcome, then hide the overlay unless a newer session took it over.
// While a transcript is kept, count down and let Esc delete it.
fn conclude(app: &AppHandle, id: u64, mut note: &'static str) {
    let state = app.state::<Shared>();
    state.lock().unwrap().active = None;
    let mut shown = None;
    loop {
        let step = {
            let mut s = state.lock().unwrap();
            if SESSION.load(Ordering::SeqCst) != id {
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
            if SESSION.load(Ordering::SeqCst) != id {
                return;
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
        let queued = session.again;
        session.signal(esc, pressed);
        if session.again && !queued {
            status(app, "working", QUEUED);
        }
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
    // Under the lock, so the previous session's countdown never sees its
    // transcript taken while it still owns the overlay.
    let id = SESSION.fetch_add(1, Ordering::SeqCst) + 1;
    drop(s);
    let hwnd = platform::foreground();
    let app = app.clone();
    if let Some(kept) = kept {
        overlay(&app);
        std::thread::spawn(move || {
            let note = type_kept(&app, kept, hwnd);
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
        // Cancelled and failed sessions can also have sent audio.
        app.state::<usage::Meter>().lock().unwrap().flush();
        let _ = app.emit_to("main", "usage-changed", ());
        let mut note = match result {
            Ok("") | Err(CANCEL) => "",
            Ok(s) | Err(s) => s,
        };
        // A press while the transcript was finishing asked for it at once. Decide
        // under one lock, so a later press finds either this session or the kept words.
        let asked = {
            let state = app.state::<Shared>();
            let mut s = state.lock().unwrap();
            if s.active.as_ref().is_some_and(|session| session.again) {
                s.kept.take()
            } else {
                s.active = None;
                None
            }
        };
        if let Some(kept) = asked {
            note = type_kept(&app, kept, platform::foreground());
        }
        conclude(&app, id, note);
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
    fn a_press_after_focus_loss_asks_for_the_transcript_but_never_restarts() {
        // While the editor still has focus, extra presses during finishing do nothing.
        let (mut session, rx) = Session::start();
        session.signal(false, false);
        session.signal(false, true);
        session.signal(false, false);
        session.signal(false, true);
        assert!(!session.again);
        assert_eq!(*rx.borrow(), Action::Finish);

        let (mut session, mut rx) = Session::start();
        session.lose();
        assert_eq!(*rx.borrow_and_update(), Action::Finish);
        // The key that started the dictation is still down: releasing it is not a press.
        session.signal(false, false);
        assert!(!session.again);
        session.signal(false, true);
        assert!(session.again);
        assert!(!rx.has_changed().unwrap());
        session.signal(true, true);
        assert_eq!(*rx.borrow(), Action::Cancel);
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
}
