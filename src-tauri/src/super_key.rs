//! Windows reports the two Super keys as modifiers, not regular RegisterHotKey triggers.
//! Only check these two keys, and only during shortcut selection or Super dictation.
use crate::{handle, platform, Shared};
use std::{
    sync::mpsc::{self, RecvTimeoutError},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const HOLD: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_millis(15);
const KEYS: [(u16, &str); 2] = [(VK_LWIN, "SuperLeft"), (VK_RWIN, "SuperRight")];

pub fn is_super(name: &str) -> bool {
    KEYS.iter().any(|(_, k)| *k == name)
}

fn down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

fn last_input() -> Option<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    (unsafe { GetLastInputInfo(&mut info) } != 0).then_some(info.dwTime)
}

// An unassigned, non-text virtual key keeps Windows from opening Start after a long hold.
// A normal tap or Win+key shortcut is left alone.
fn suppress_start() -> bool {
    let pair = [0, KEYEVENTF_KEYUP].map(|flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0xe8,
                dwFlags: flags,
                ..Default::default()
            },
        },
    });
    unsafe { SendInput(2, pair.as_ptr(), size_of::<INPUT>() as i32) == 2 }
}

fn isolated(first: Option<u32>, latest: Option<u32>, same_window: bool) -> bool {
    same_window && first.is_some() && first == latest
}

// Dropping the sender stops this worker when a setting changes or capture ends.
pub fn monitor(app: &AppHandle, capture: bool, selected: &str) -> mpsc::Sender<()> {
    let (stop, rx) = mpsc::channel();
    let app = app.clone();
    let selected = selected.to_owned();
    std::thread::spawn(move || {
        let tick = || matches!(rx.recv_timeout(POLL), Err(RecvTimeoutError::Timeout));
        let mut armed = false;
        while tick() {
            let Some((vk, name)) = KEYS.iter().copied().find(|(vk, _)| down(*vk)) else {
                armed = true;
                continue;
            };
            if !armed {
                continue;
            }
            armed = false;
            if (!capture && name != selected)
                || [VK_CONTROL, VK_SHIFT, VK_MENU].into_iter().any(down)
            {
                continue;
            }
            let hwnd = platform::foreground();
            if capture {
                let own = app.get_webview_window("main").and_then(|w| w.hwnd().ok());
                if own.is_some_and(|w| w.0 as usize == hwnd) {
                    if down(vk) {
                        suppress_start();
                    }
                    let _ = app.emit_to("main", "captured-current", name);
                }
                continue;
            }
            let first = last_input();
            let start = Instant::now();
            while down(vk) && start.elapsed() < HOLD {
                if !tick() {
                    return;
                }
            }
            if !down(vk)
                || !isolated(first, last_input(), platform::foreground() == hwnd)
                || !suppress_start()
            {
                continue;
            }
            let current = app.state::<Shared>();
            {
                let s = current.lock().unwrap();
                if s.capturing || !s.cfg.enabled || s.cfg.shortcut != name {
                    continue;
                }
            }
            if !down(vk) {
                continue;
            }
            handle(&app, false, true);
            while down(vk) && tick() {}
            handle(&app, false, false);
        }
    });
    stop
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_isolated_holds_in_the_same_window_count() {
        assert!(isolated(Some(17), Some(17), true));
        assert!(!isolated(Some(17), Some(19), true));
        assert!(!isolated(Some(17), Some(17), false));
        assert!(!isolated(None, None, true));
    }
}
