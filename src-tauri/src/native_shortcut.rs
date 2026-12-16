//! Windows shortcuts requiring release handling outside the regular hotkey plugin.
//! Only the configured binding is active. Ctrl+Shift always passes through.
use crate::{ctrl_shift, handle, platform, Result, Shared, CONFLICT};
use std::{ptr::null_mut, sync::mpsc, thread};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const MENU: &str = "ContextMenu";
pub const CTRL_SHIFT: &str = "Ctrl+Shift";
pub const TAP: u32 = WM_APP + 2;
const CAPTURE: u32 = WM_APP + 3;
const EDGE: u32 = WM_APP + 1;
const ID: i32 = 1;
const UNAVAILABLE: &str = "단축키를 등록하지 못했습니다. 다른 단축키를 선택하세요.";

pub fn handles(shortcut: &str) -> bool {
    matches!(shortcut, MENU | CTRL_SHIFT)
}

pub struct Binding {
    thread: u32,
    worker: Option<thread::JoinHandle<()>>,
}

// Windows opens the context menu on release even if RegisterHotKey consumed the press.
unsafe extern "system" fn menu_only(code: i32, w: usize, l: isize) -> isize {
    if code == HC_ACTION as i32 {
        let key = &*(l as *const KBDLLHOOKSTRUCT);
        if key.vkCode == VK_APPS as u32 {
            let down = key.flags & LLKHF_UP == 0;
            if PostThreadMessageW(GetCurrentThreadId(), EDGE, down as usize, 0) != 0 {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

impl Binding {
    // Serialize capture mode changes with TAP so choosing a shortcut
    // cannot also start a recording.
    pub fn set_capture(&self, enabled: bool) {
        unsafe {
            PostThreadMessageW(self.thread, CAPTURE, enabled as usize, 0);
        }
    }

    pub fn register(app: &AppHandle, shortcut: &str) -> Result<Self> {
        let menu = match shortcut {
            MENU => true,
            CTRL_SHIFT => false,
            _ => return Err(UNAVAILABLE),
        };
        let app = app.clone();
        let (ready, started) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("native-shortcut".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                // Create the message queue before exposing the thread ID for shutdown.
                PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                if menu && RegisterHotKey(null_mut(), ID, MOD_NOREPEAT, VK_APPS.into()) == 0 {
                    let _ = ready.send(Err(CONFLICT));
                    return;
                }
                let hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(if menu {
                        menu_only
                    } else {
                        ctrl_shift::keyboard
                    }),
                    GetModuleHandleW(null_mut()),
                    0,
                );
                if hook.is_null() {
                    if menu {
                        UnregisterHotKey(null_mut(), ID);
                    }
                    let _ = ready.send(Err(UNAVAILABLE));
                    return;
                }
                let mouse = if menu {
                    null_mut()
                } else {
                    let mouse = SetWindowsHookExW(
                        WH_MOUSE_LL,
                        Some(ctrl_shift::mouse),
                        GetModuleHandleW(null_mut()),
                        0,
                    );
                    if mouse.is_null() {
                        UnhookWindowsHookEx(hook);
                        let _ = ready.send(Err(UNAVAILABLE));
                        return;
                    }
                    mouse
                };
                let id = GetCurrentThreadId();
                let mut pressed = false;
                let mut capturing = false;
                let mut timer = 0;
                if ready.send(Ok(id)).is_ok() {
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        if msg.message == CAPTURE {
                            capturing = msg.wParam != 0;
                            continue;
                        }
                        // In a focused WebView Windows can deliver the registered
                        // hotkey directly. WM_HOTKEY has no corresponding key-up.
                        let tap = !menu && msg.message == TAP;
                        let target = msg.wParam;
                        let down = match msg.message {
                            TAP if tap && !capturing => true,
                            EDGE if menu => msg.wParam != 0,
                            WM_HOTKEY if menu && msg.wParam == ID as usize && !pressed => {
                                timer = SetTimer(null_mut(), 0, 15, None);
                                timer != 0
                            }
                            WM_TIMER if timer != 0 && msg.wParam == timer => {
                                GetAsyncKeyState(VK_APPS.into()) < 0
                            }
                            _ => continue,
                        };
                        if !down && timer != 0 {
                            KillTimer(null_mut(), timer);
                            timer = 0;
                        }
                        if !tap && pressed == down {
                            continue;
                        }
                        pressed = down && !tap;
                        let ui = app.clone();
                        let _ = app.run_on_main_thread(move || {
                            let Some(state) = ui.try_state::<Shared>() else {
                                return;
                            };
                            let current = state.lock().unwrap().native.as_ref().map(|b| b.thread);
                            if current == Some(id) && (!tap || platform::foreground() == target) {
                                handle(&ui, false, down);
                                if tap {
                                    handle(&ui, false, false);
                                }
                            }
                        });
                    }
                }
                if timer != 0 {
                    KillTimer(null_mut(), timer);
                }
                UnhookWindowsHookEx(hook);
                if menu {
                    UnregisterHotKey(null_mut(), ID);
                } else {
                    UnhookWindowsHookEx(mouse);
                }
            })
            .map_err(|_| UNAVAILABLE)?;
        let thread = started.recv().map_err(|_| UNAVAILABLE)??;
        Ok(Self {
            thread,
            worker: Some(worker),
        })
    }
}

impl Drop for Binding {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread, WM_QUIT, 0, 0);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
