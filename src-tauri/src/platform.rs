use crate::Result;
use std::sync::Mutex;
use windows::Win32::{System::Com::*, UI::Accessibility::*};
use windows_sys::Win32::{
    Foundation::HWND,
    Security::Credentials::*,
    System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

fn target() -> Vec<u16> {
    #[cfg(test)]
    return format!("VoiceType/test/{}/credential\0", std::process::id())
        .encode_utf16()
        .collect();
    #[cfg(not(test))]
    "VoiceType/OpenAI/v1\0".encode_utf16().collect()
}

pub fn key() -> Result<Option<String>> {
    let mut raw = std::ptr::null_mut();
    unsafe {
        if CredReadW(target().as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) == 0 {
            return if std::io::Error::last_os_error().raw_os_error() == Some(1168) {
                Ok(None)
            } else {
                Err("Windows 자격 증명을 읽지 못했습니다.")
            };
        }
        let blob = (*raw).CredentialBlob;
        let len = (*raw).CredentialBlobSize as usize;
        let value = if blob.is_null() || len == 0 {
            None
        } else {
            String::from_utf8(std::slice::from_raw_parts(blob, len).to_vec()).ok()
        };
        CredFree(raw.cast());
        value.map(Some).ok_or("저장된 키를 다시 설정하세요.")
    }
}
pub fn save_key(value: &str) -> Result<()> {
    let mut name = target();
    let mut bytes = value.as_bytes().to_vec();
    let ok = unsafe {
        if value.is_empty() {
            CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0)
        } else {
            let cred = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: name.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                CredentialBlobSize: bytes.len() as u32,
                CredentialBlob: bytes.as_mut_ptr(),
                ..Default::default()
            };
            CredWriteW(&cred, 0)
        }
    };
    if ok == 0 {
        Err("Windows 자격 증명을 변경하지 못했습니다.")
    } else {
        Ok(())
    }
}

pub fn foreground() -> usize {
    unsafe { GetForegroundWindow() as usize }
}
fn overlay_placement(visible: bool) -> (HWND, SET_WINDOW_POS_FLAGS) {
    // While hidden the overlay can fall behind other windows, even with
    // WS_EX_TOPMOST set. Raise it on each show without taking focus from the editor.
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    if visible {
        (HWND_TOPMOST, flags | SWP_SHOWWINDOW)
    } else {
        (std::ptr::null_mut(), flags | SWP_HIDEWINDOW | SWP_NOZORDER)
    }
}

pub fn overlay_visible(window: &tauri::WebviewWindow, visible: bool) {
    if let Ok(hwnd) = window.hwnd() {
        let (after, flags) = overlay_placement(visible);
        unsafe {
            SetWindowPos(hwnd.0, after, 0, 0, 0, 0, flags);
        }
    }
}

// Bring up a window with a title bar, restored if it was minimized. The field in
// use keeps the keyboard focus unless `focus` is set.
//
// Tauri's own show would always take the focus. Its set_focus and hide do nothing
// for a window that Tauri has not shown itself, so a window brought up here must
// also get its focus here and be hidden with put_away.
pub fn bring_up(window: &tauri::WebviewWindow, focus: bool) {
    let Ok(hwnd) = window.hwnd() else { return };
    unsafe {
        if IsIconic(hwnd.0) != 0 {
            ShowWindow(hwnd.0, SW_SHOWNOACTIVATE);
        }
    }
    overlay_visible(window, true);
    if focus {
        unsafe {
            SetForegroundWindow(hwnd.0);
        }
    }
}
pub fn put_away(window: &tauri::WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        // Unlike SWP_HIDEWINDOW, this passes the focus on to the window behind.
        unsafe {
            ShowWindow(hwnd.0, SW_HIDE);
        }
    }
}

// Windows offers Sticky Keys after five presses of Shift, and Filter Keys when
// the right Shift is held for eight seconds. The conversation window is operated
// with these keys, so both hotkeys are off while it is in use. Windows does not
// save this change: if the app cannot undo it, signing out does.
pub fn allow_shift_hotkeys(allow: bool) {
    static OURS: Mutex<[bool; 2]> = Mutex::new([false; 2]);
    let mut ours = OURS.lock().unwrap();
    for (ours, (get, set, fields)) in ours.iter_mut().zip([
        (SPI_GETSTICKYKEYS, SPI_SETSTICKYKEYS, 2),
        (SPI_GETFILTERKEYS, SPI_SETFILTERKEYS, 6),
    ]) {
        // STICKYKEYS and FILTERKEYS both start with their size and their flags.
        let mut data = [0u32; 6];
        let size = fields * size_of::<u32>() as u32;
        data[0] = size;
        unsafe {
            if SystemParametersInfoW(get, size, data.as_mut_ptr().cast(), 0) == 0 {
                continue;
            }
            if let Some(flags) = hotkey_flags(data[1], allow, ours) {
                data[1] = flags;
                SystemParametersInfoW(set, size, data.as_mut_ptr().cast(), 0);
            }
        }
    }
}

// The flags to set, or None if they stay as they are. `ours` remembers that this
// app switched the hotkey off: only then may it be switched on again.
fn hotkey_flags(flags: u32, allow: bool, ours: &mut bool) -> Option<u32> {
    const FEATURE_ON: u32 = 1; // SKF_STICKYKEYSON, FKF_FILTERKEYSON
    const HOTKEY: u32 = 4; // SKF_HOTKEYACTIVE, FKF_HOTKEYACTIVE
    if allow {
        return std::mem::take(ours).then_some(flags | HOTKEY);
    }
    // Someone who uses the feature needs the hotkey to switch it off again.
    if *ours || flags & FEATURE_ON != 0 || flags & HOTKEY == 0 {
        return None;
    }
    *ours = true;
    Some(flags & !HOTKEY)
}

// For the thread that reads the microphone. cpal 0.16 tries the same, but it
// passes a thread ID where Windows expects a handle, so nothing happens. At the
// normal priority, programs that use the whole processor cut gaps into the sound.
pub fn raise_thread_priority() {
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
}

pub fn escape_down() -> bool {
    unsafe { GetAsyncKeyState(VK_ESCAPE as i32) < 0 }
}
pub struct Com;
impl Com {
    pub fn init() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }
            .map_err(|_| "입력칸 확인에 실패했습니다.")?;
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub struct Target {
    hwnd: usize,
    automation: IUIAutomation,
    field: IUIAutomationElement,
    // A UIA provider can reuse its panel element across multiple child editors.
    caret_owner: Option<usize>,
}
const BLOCKED: &str =
    "입력할 곳을 클릭하세요. 암호란이나 입력이 가능한지 확인할 수 없는 곳에서는 사용할 수 없습니다.";
pub const CHANGED: &str = "입력 위치가 바뀌어 받아쓰기를 취소했습니다.";
pub const HELD: &str = "Ctrl, Shift, Alt 또는 Windows 키를 누르고 있어 입력하지 못했습니다.";
pub const EMPTY: &str = "입력할 내용이 없습니다.";
pub const CANCELLED: &str = "취소했습니다.";
// Part of the text is already in the field, so it must not be typed again.
pub const PARTIAL: &str = "입력 도중 멈춰 나머지를 입력하지 않았습니다. 입력된 내용을 확인하세요.";
const REJECTED: &str = "이 창에 입력할 수 없습니다. 앱 권한을 확인하세요.";
// Some applications drop characters from one very large burst of key events.
const BURST: usize = 256;

fn needs_native_caret(kind: UIA_CONTROLTYPE_ID) -> Result<bool> {
    if [
        UIA_EditControlTypeId,
        UIA_DocumentControlTypeId,
        UIA_ComboBoxControlTypeId,
    ]
    .contains(&kind)
    {
        Ok(false)
    } else if [UIA_PaneControlTypeId, UIA_CustomControlTypeId].contains(&kind) {
        Ok(true)
    } else {
        Err(BLOCKED)
    }
}

fn owns_text_caret(root: usize, owner: usize, gui: &GUITHREADINFO) -> bool {
    // GUI_CARETBLINKING changes while typing. The owner is stable even when the
    // caret isn't in the visible phase of its blink cycle.
    let busy = GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE | GUI_INMOVESIZE;
    root != 0
        && owner != 0
        && gui.flags & busy == 0
        && gui.hwndActive as usize == root
        && gui.hwndFocus as usize == owner
        && gui.hwndCaret as usize == owner
}

fn check_caret(root: usize, owner: usize) -> Result<()> {
    let mut gui = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        // Thread 0 queries the foreground input queue, not a background editor
        // that happens to remember its own last focused child.
        if GetGUIThreadInfo(0, &mut gui) == 0
            || !owns_text_caret(root, owner, &gui)
            || GetAncestor(gui.hwndFocus, GA_ROOT) as usize != root
            || IsWindowVisible(gui.hwndFocus) == 0
            || IsWindowEnabled(gui.hwndFocus) == 0
        {
            return Err(BLOCKED);
        }
        let style = GetWindowLongW(gui.hwndFocus, GWL_STYLE);
        if style == 0 || style & (ES_PASSWORD | ES_READONLY) != 0 {
            return Err(BLOCKED);
        }
    }
    Ok(())
}

fn focused(automation: &IUIAutomation) -> Result<(IUIAutomationElement, Option<usize>)> {
    unsafe {
        let el = automation.GetFocusedElement().map_err(|_| BLOCKED)?;
        if el.CurrentIsPassword().map_err(|_| BLOCKED)?.as_bool()
            || !el.CurrentIsEnabled().map_err(|_| BLOCKED)?.as_bool()
        {
            return Err(BLOCKED);
        }
        let require_caret = needs_native_caret(el.CurrentControlType().map_err(|_| BLOCKED)?)?;
        if let Ok(value) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            if value.CurrentIsReadOnly().map_err(|_| BLOCKED)?.as_bool() {
                return Err(BLOCKED);
            }
        }
        if !require_caret {
            return Ok((el, None));
        }
        // Custom Windows editors may expose neither TextPattern nor ValuePattern.
        // Check protection flags only. Never request text to probe editability.
        if let Ok(legacy) = el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
            UIA_LegacyIAccessiblePatternId,
        ) {
            let flags = legacy.CurrentState().map_err(|_| BLOCKED)?;
            if flags & (STATE_SYSTEM_PROTECTED | STATE_SYSTEM_READONLY) != 0 {
                return Err(BLOCKED);
            }
        }
        let owner = el.CurrentNativeWindowHandle().map_err(|_| BLOCKED)?.0 as usize;
        Ok((el, Some(owner)))
    }
}
impl Target {
    pub fn new(hwnd: usize) -> Result<Self> {
        if hwnd == 0 || hwnd != foreground() {
            return Err(CHANGED);
        }
        let automation: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
                .map_err(|_| BLOCKED)?;
        let (field, caret_owner) = focused(&automation)?;
        if let Some(owner) = caret_owner {
            check_caret(hwnd, owner)?;
        }
        if foreground() != hwnd {
            return Err(CHANGED);
        }
        Ok(Self {
            hwnd,
            automation,
            field,
            caret_owner,
        })
    }
    pub fn check(&self) -> Result<()> {
        if self.hwnd != foreground() {
            return Err(CHANGED);
        }
        let (now, owner) = focused(&self.automation).map_err(|_| CHANGED)?;
        if self.caret_owner != owner
            || !unsafe { self.automation.CompareElements(&self.field, &now) }
                .map_err(|_| CHANGED)?
                .as_bool()
        {
            return Err(CHANGED);
        }
        if let Some(owner) = owner {
            check_caret(self.hwnd, owner).map_err(|_| CHANGED)?;
        }
        Ok(())
    }
    fn check_insert(&self) -> Result<()> {
        self.check()?;
        if foreground() != self.hwnd {
            return Err(CHANGED);
        }
        // A held modifier would turn the typed characters into shortcuts.
        if modifiers_down() {
            return Err(HELD);
        }
        Ok(())
    }
    pub fn insert(&self, text: &str, corrected: bool) -> Result<()> {
        if text.is_empty() {
            return Err(EMPTY);
        }
        // A caret proves where to type, not how a custom control handles newlines.
        let multiline = self.caret_owner.is_none() && corrected && text.contains(['\n', '\r']);
        let native_lines = multiline && native_multiline_edit(&self.field);
        if multiline && !native_lines {
            // WebView2 drops LF packets. SetValue replaces the entire field, so
            // only use it for a confirmed empty multiline text box.
            self.check_insert()?;
            if let Some(value) = multiline_value(&self.field) {
                let content = windows::core::BSTR::from(typing_text(text, true).as_str());
                self.check_insert()?;
                if unsafe { value.CurrentValue() }.is_ok_and(|v| empty_editor_value(&v)) {
                    return unsafe { value.SetValue(&content) }
                        .map_err(|_| "이 입력칸에 여러 줄을 입력할 수 없습니다.");
                }
            }
        }
        send_bursts(
            &typing_text(text, native_lines),
            native_lines,
            || {
                // Esc stops the typing up to the moment each burst is sent.
                if escape_down() {
                    return Err(CANCELLED);
                }
                self.check_insert()
            },
            |events| unsafe {
                SendInput(
                    events.len() as u32,
                    events.as_ptr(),
                    size_of::<INPUT>() as i32,
                )
            },
        )
    }
}

// Type in bursts and confirm before each one that the same field still has
// focus. Only a failure before the first key event keeps its own reason: the
// caller may then offer the text again. Afterwards the field holds part of it.
fn send_bursts(
    text: &str,
    keep_lines: bool,
    mut check: impl FnMut() -> Result<()>,
    mut send: impl FnMut(&[INPUT]) -> u32,
) -> Result<()> {
    for (index, part) in bursts(text, BURST).enumerate() {
        if index > 0 {
            // Let the application drain its queue.
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        if let Err(reason) = check() {
            return Err(if index == 0 { reason } else { PARTIAL });
        }
        let events = unicode_events(part, keep_lines);
        let sent = send(&events);
        if sent != events.len() as u32 {
            return Err(if index > 0 || sent > 0 {
                PARTIAL
            } else {
                REJECTED
            });
        }
    }
    Ok(())
}
// Chromium can expose the placeholder <br> of an empty chat editor as one LF.
// Do not trim other whitespace or replace a draft containing multiple breaks.
fn empty_editor_value(value: &[u16]) -> bool {
    matches!(value, [] | [10])
}
fn native_multiline_edit(field: &IUIAutomationElement) -> bool {
    unsafe {
        let Ok(handle) = field.CurrentNativeWindowHandle() else {
            return false;
        };
        if handle.0.is_null() || GetWindowLongW(handle.0, GWL_STYLE) & ES_MULTILINE == 0 {
            return false;
        }
        let mut class = [0; 64];
        let len = GetClassNameW(handle.0, class.as_mut_ptr(), class.len() as i32);
        let name = String::from_utf16_lossy(&class[..len as usize]).to_ascii_lowercase();
        matches!(
            name.as_str(),
            "edit" | "richedit20w" | "richedit50w" | "richeditd2dpt"
        )
    }
}
fn multiline_value(field: &IUIAutomationElement) -> Option<IUIAutomationValuePattern> {
    unsafe {
        if field.CurrentControlType().ok()? != UIA_EditControlTypeId
            || !field
                .CurrentAriaProperties()
                .ok()?
                .to_string()
                .split(';')
                .any(|p| p.trim().eq_ignore_ascii_case("multiline=true"))
        {
            return None;
        }
        let value = field
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .ok()?;
        (!value.CurrentIsReadOnly().ok()?.as_bool()).then_some(value)
    }
}
pub fn modifiers_down() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .any(|&vk| unsafe { GetAsyncKeyState(vk as i32) } < 0)
}
fn typing_text(text: &str, keep_lines: bool) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace(|c: char| c.is_control() && !(keep_lines && c == '\n'), " ")
}
// Split on characters, so a surrogate pair is never divided between two bursts.
fn bursts(mut text: &str, size: usize) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let end = text.char_indices().nth(size).map_or(text.len(), |(i, _)| i);
        let (part, rest) = text.split_at(end);
        text = rest;
        Some(part)
    })
}
// Native multiline edits accept LF as text. Never send Enter, Tab or clipboard shortcuts.
fn unicode_events(text: &str, keep_lines: bool) -> Vec<INPUT> {
    typing_text(text, keep_lines)
        .encode_utf16()
        .flat_map(|unit| {
            [0, KEYEVENTF_KEYUP].map(|up| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | up,
                        ..Default::default()
                    },
                },
            })
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_raises_only_on_show_and_never_takes_focus() {
        let (after, show) = overlay_placement(true);
        let (_, hide) = overlay_placement(false);
        assert_eq!(after, HWND_TOPMOST);
        assert_eq!(show & SWP_NOZORDER, 0);
        assert_ne!(show & SWP_SHOWWINDOW, 0);
        assert_ne!(hide & SWP_NOZORDER, 0);
        assert_ne!(hide & SWP_HIDEWINDOW, 0);
        assert_ne!(show & SWP_NOACTIVATE, 0);
        assert_ne!(hide & SWP_NOACTIVATE, 0);
    }

    #[test]
    fn the_recording_thread_goes_before_busy_programs() {
        use windows_sys::Win32::System::Threading::GetThreadPriority;
        let raised = std::thread::spawn(|| {
            raise_thread_priority();
            unsafe { GetThreadPriority(GetCurrentThread()) }
        });
        assert_eq!(raised.join().unwrap(), THREAD_PRIORITY_TIME_CRITICAL);
    }

    #[test]
    fn only_our_own_change_to_the_shift_hotkeys_is_undone() {
        // Flags of a PC that has never changed Sticky Keys: the hotkey is on.
        let usual = 510;
        let mut ours = false;
        assert_eq!(hotkey_flags(usual, true, &mut ours), None);
        assert_eq!(hotkey_flags(usual, false, &mut ours), Some(506));
        assert_eq!(hotkey_flags(506, false, &mut ours), None);
        assert_eq!(hotkey_flags(506, true, &mut ours), Some(usual));
        assert_eq!(hotkey_flags(usual, true, &mut ours), None);
        // Left alone: the feature is in use, or the hotkey is off already.
        for flags in [usual | 1, 506] {
            assert_eq!(hotkey_flags(flags, false, &mut ours), None);
            assert_eq!(hotkey_flags(flags, true, &mut ours), None);
        }
    }

    #[test]
    fn only_nonstandard_editors_require_a_native_caret() {
        for kind in [
            UIA_EditControlTypeId,
            UIA_DocumentControlTypeId,
            UIA_ComboBoxControlTypeId,
        ] {
            assert_eq!(needs_native_caret(kind), Ok(false));
        }
        for kind in [UIA_PaneControlTypeId, UIA_CustomControlTypeId] {
            assert_eq!(needs_native_caret(kind), Ok(true));
        }
        for kind in [
            UIA_ButtonControlTypeId,
            UIA_TextControlTypeId,
            UIA_WindowControlTypeId,
            UIA_MenuControlTypeId,
        ] {
            assert_eq!(needs_native_caret(kind), Err(BLOCKED));
        }
    }

    fn editor_gui() -> GUITHREADINFO {
        GUITHREADINFO {
            hwndActive: 1usize as _,
            hwndFocus: 2usize as _,
            hwndCaret: 2usize as _,
            ..Default::default()
        }
    }

    #[test]
    fn caret_must_belong_to_the_focused_child_in_the_same_window() {
        let mut gui = editor_gui();
        assert!(owns_text_caret(1, 2, &gui));
        assert!(!owns_text_caret(3, 2, &gui));
        assert!(!owns_text_caret(1, 3, &gui));
        gui.hwndFocus = 3usize as _;
        assert!(!owns_text_caret(1, 2, &gui));
        assert!(!owns_text_caret(1, 3, &gui));
        gui.hwndCaret = std::ptr::null_mut();
        assert!(!owns_text_caret(1, 3, &gui));
        gui.hwndFocus = std::ptr::null_mut();
        assert!(!owns_text_caret(1, 0, &gui));
    }

    #[test]
    fn caret_blink_is_allowed_but_menu_and_window_drags_are_not() {
        let mut gui = editor_gui();
        gui.flags = GUI_CARETBLINKING;
        assert!(owns_text_caret(1, 2, &gui));
        for flag in [
            GUI_INMENUMODE,
            GUI_POPUPMENUMODE,
            GUI_SYSTEMMENUMODE,
            GUI_INMOVESIZE,
        ] {
            gui.flags = flag | GUI_CARETBLINKING;
            assert!(!owns_text_caret(1, 2, &gui));
        }
    }

    #[test]
    fn isolated_credential_roundtrip() {
        assert_eq!(key(), Ok(None));
        save_key("non-secret test value").unwrap();
        let retrieved = key();
        save_key("").unwrap();
        assert!(
            retrieved.as_ref().ok().and_then(|v| v.as_deref()) == Some("non-secret test value")
        );
        assert_eq!(key(), Ok(None));
    }
    #[test]
    fn unicode_packet_pairs() {
        let events = unicode_events("한\n🌙", false);
        assert_eq!(events.len(), 8);
        unsafe {
            assert_eq!(events[2].Anonymous.ki.wScan, 32);
            assert_eq!(
                events[1].Anonymous.ki.dwFlags,
                KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
            );
        }
    }
    #[test]
    fn long_text_is_typed_in_bursts_without_splitting_characters() {
        assert_eq!(bursts("", BURST).count(), 0);
        assert_eq!(bursts("짧은 글", BURST).collect::<Vec<_>>(), ["짧은 글"]);
        let text = "가🌙\n".repeat(1000);
        let parts: Vec<_> = bursts(&text, BURST).collect();
        assert_eq!(parts.len(), 12);
        assert!(parts.iter().all(|p| p.chars().count() <= BURST));
        assert_eq!(parts.concat(), text);
        let events: usize = parts.iter().map(|p| unicode_events(p, true).len()).sum();
        assert_eq!(events, unicode_events(&text, true).len());
    }
    // The scalar values that a burst of key events types.
    fn typed(events: &[INPUT]) -> String {
        let units: Vec<_> = events
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| unsafe { pair[0].Anonymous.ki.wScan })
            .collect();
        String::from_utf16(&units).unwrap()
    }
    #[test]
    fn bursts_type_everything_once_and_recheck_the_field_each_time() {
        let text = typing_text(
            &format!("{}🌙\r\n{}", "한".repeat(BURST - 1), "가".repeat(700)),
            true,
        );
        let (mut checks, mut written) = (0, String::new());
        let result = send_bursts(
            &text,
            true,
            || {
                checks += 1;
                Ok(())
            },
            |events| {
                let part = typed(events);
                assert!(part.chars().count() <= BURST);
                written.push_str(&part);
                events.len() as u32
            },
        );
        assert_eq!(result, Ok(()));
        assert_eq!(written, text);
        assert_eq!(checks, 4);
    }
    #[test]
    fn only_a_failure_before_the_first_key_can_be_offered_again() {
        let text = "가".repeat(BURST * 3);
        // Refused before anything was typed: the reason is kept and nothing is sent.
        for reason in [CHANGED, HELD] {
            let mut sent = 0;
            let result = send_bursts(
                &text,
                false,
                || Err(reason),
                |events| {
                    sent += 1;
                    events.len() as u32
                },
            );
            assert_eq!((result, sent), (Err(reason), 0));
        }
        // The field changed after the first burst: stop, and never report a retryable reason.
        let (mut checks, mut sent) = (0, 0);
        let result = send_bursts(
            &text,
            false,
            || {
                checks += 1;
                if checks == 1 {
                    Ok(())
                } else {
                    Err(CHANGED)
                }
            },
            |events| {
                sent += 1;
                events.len() as u32
            },
        );
        assert_eq!((result, sent), (Err(PARTIAL), 1));
        // Windows accepted nothing, some of a burst, or failed on a later burst.
        for (fail_at, accepted, expected) in [(1, 0, REJECTED), (1, 7, PARTIAL), (2, 0, PARTIAL)] {
            let mut calls = 0;
            let result = send_bursts(
                &text,
                false,
                || Ok(()),
                |events| {
                    calls += 1;
                    if calls == fail_at {
                        accepted
                    } else {
                        events.len() as u32
                    }
                },
            );
            assert_eq!((result, calls), (Err(expected), fail_at));
        }
    }
    #[test]
    fn only_empty_or_one_placeholder_line_is_replaceable() {
        assert!(empty_editor_value(&[]));
        assert!(empty_editor_value(&[10]));
        for draft in [
            " ",
            "\t",
            "\n\n",
            " \n",
            "원래 글\n",
            "\n미완성",
            "\u{fffc}",
        ] {
            assert!(!empty_editor_value(
                &draft.encode_utf16().collect::<Vec<_>>()
            ));
        }
    }
    #[test]
    fn multiline_packets_keep_line_feeds_without_enter_or_tab() {
        let input = "1. 초안\r\n2. 검토\n\n마감\t내일";
        assert_eq!(typing_text(input, false), "1. 초안 2. 검토  마감 내일");
        let events = unicode_events(input, true);
        let units: Vec<_> = events
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| unsafe {
                let key = pair[0].Anonymous.ki;
                assert_eq!(key.wVk, 0);
                assert_eq!(key.dwFlags, KEYEVENTF_UNICODE);
                assert_eq!(
                    pair[1].Anonymous.ki.dwFlags,
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                );
                key.wScan
            })
            .collect();
        assert_eq!(
            String::from_utf16(&units).unwrap(),
            "1. 초안\n2. 검토\n\n마감 내일"
        );
    }
}
