//! Recognize one isolated Ctrl+Shift tap, regardless of side or order.
//! Only the four modifier bits and the target window are tracked. Nothing
//! is swallowed, and no characters, other key codes or pointer data are kept.
use crate::{native_shortcut::TAP, platform};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const CTRL: u8 = 0b0011;
const SHIFT: u8 = 0b1100;

fn modifier(vk: u16, scan: u32, extended: bool) -> u8 {
    match vk {
        VK_CONTROL | VK_LCONTROL => 1,
        VK_RCONTROL => 2,
        // Korean 101-key type 1 reports the physical right Ctrl (E0 1D)
        // as Hanja. Do not treat a dedicated Hanja key as a modifier.
        VK_HANJA if extended && scan == 0x1d => 2,
        VK_SHIFT | VK_LSHIFT => 4,
        VK_RSHIFT => 8,
        _ => 0,
    }
}

#[derive(Clone, Copy, Default)]
struct Chord {
    held: u8,
    paired: bool,
    cancelled: bool,
    window: usize,
}

impl Chord {
    fn interrupt(&mut self) {
        if self.held != 0 {
            self.cancelled = true;
        }
    }

    fn update(&mut self, bit: u8, down: bool, window: usize, busy: bool) -> bool {
        if self.held == 0 {
            if !down {
                return false;
            }
            self.window = window;
        }
        self.cancelled |= busy || self.window != window || window == 0;
        if down {
            if self.held & bit != 0 {
                return false; // auto-repeat
            }
            // Extra modifiers or a second partial chord invalidate the gesture.
            self.cancelled |= self.paired;
            self.held |= bit;
            self.paired = self.held & CTRL != 0 && self.held & SHIFT != 0;
            return false;
        }
        self.held &= !bit;
        if self.held != 0 {
            return false;
        }
        let fire = self.paired && !self.cancelled;
        *self = Self::default();
        fire
    }
}

// Both callbacks run on the dedicated binding thread, never on the UI thread.
thread_local! { static CHORD: Cell<Chord> = Cell::default(); }

fn interrupt() {
    CHORD.with(|slot| {
        let mut chord = slot.get();
        chord.interrupt();
        slot.set(chord);
    });
}

pub unsafe extern "system" fn keyboard(code: i32, w: usize, l: isize) -> isize {
    if code == HC_ACTION as i32 {
        let key = &*(l as *const KBDLLHOOKSTRUCT);
        let bit = modifier(
            key.vkCode as u16,
            key.scanCode,
            key.flags & LLKHF_EXTENDED != 0,
        );
        if bit == 0 {
            interrupt();
        } else {
            let window = platform::foreground();
            let busy = [
                VK_MENU,
                VK_LWIN,
                VK_RWIN,
                VK_LBUTTON,
                VK_RBUTTON,
                VK_MBUTTON,
                VK_XBUTTON1,
                VK_XBUTTON2,
            ]
            .into_iter()
            .any(|vk| GetAsyncKeyState(vk.into()) < 0);
            let down = key.flags & LLKHF_UP == 0;
            let fire = CHORD.with(|slot| {
                let mut chord = slot.get();
                let fire = chord.update(bit, down, window, busy);
                slot.set(chord);
                fire
            });
            if fire {
                PostThreadMessageW(GetCurrentThreadId(), TAP, window, 0);
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

pub unsafe extern "system" fn mouse(code: i32, w: usize, l: isize) -> isize {
    // Ctrl+Shift+click and Ctrl+Shift+wheel belong to the foreground application.
    if code == HC_ACTION as i32 && w as u32 != WM_MOUSEMOVE {
        interrupt();
    }
    CallNextHookEx(null_mut(), code, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_side_and_order_fire_only_on_full_release() {
        for ctrl in [
            modifier(VK_LCONTROL, 0x1d, false),
            modifier(VK_RCONTROL, 0x1d, true),
            modifier(VK_HANJA, 0x1d, true),
        ] {
            for shift in [
                modifier(VK_LSHIFT, 0x2a, false),
                modifier(VK_RSHIFT, 0x36, false),
            ] {
                for (a, b) in [(ctrl, shift), (shift, ctrl)] {
                    for (x, y) in [(a, b), (b, a)] {
                        let mut chord = Chord::default();
                        for key in [a, b, b] {
                            assert!(!chord.update(key, true, 1, false));
                        }
                        assert!(!chord.update(x, false, 1, false));
                        assert!(chord.update(y, false, 1, false));
                        assert!(!chord.update(y, false, 1, false));
                    }
                }
            }
        }
    }

    #[test]
    fn korean_right_ctrl_requires_the_physical_key_and_shift() {
        let right = modifier(VK_HANJA, 0x1d, true);
        assert_eq!(right, modifier(VK_RCONTROL, 0x1d, true));
        assert_eq!(modifier(VK_HANJA, 0x1d, false), 0);
        assert_eq!(modifier(VK_HANJA, 0x71, false), 0);
        assert_eq!(modifier(VK_HANJA, 0, false), 0);
        assert_eq!(modifier(VK_HANGUL, 0x38, true), 0);
        let mut chord = Chord::default();
        assert!(!chord.update(right, true, 1, false));
        assert!(!chord.update(right, false, 1, false));
    }

    #[test]
    fn other_input_interrupted_or_incomplete_chords_do_not_toggle() {
        let mut chord = Chord::default();
        for case in 0..7 {
            assert!(!chord.update(1, true, 1, case == 0));
            if case == 1 {
                chord.interrupt();
            }
            if case != 2 {
                assert!(!chord.update(4, true, 1, false));
            }
            if case == 3 {
                chord.interrupt();
            }
            assert!(!chord.update(1, false, 1, false));
            if case == 4 {
                chord.interrupt();
            }
            if case == 5 {
                assert!(!chord.update(1, true, 1, false));
                assert!(!chord.update(1, false, 1, false));
            }
            assert!(!chord.update(4, false, if case == 6 { 2 } else { 1 }, false));
        }
        assert!(!chord.update(4, true, 1, false));
        assert!(!chord.update(1, true, 1, false));
        assert!(!chord.update(4, false, 1, false));
        assert!(chord.update(1, false, 1, false));
    }
}
