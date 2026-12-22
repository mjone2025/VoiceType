// Keys that start and stop speaking inside the conversation window, by
// KeyboardEvent.code. Keep this list in step with TALK_KEYS in settings.rs.
export const TALK_KEYS: Record<string, string> = {
  ShiftLeft: "왼쪽 Shift",
  ShiftRight: "오른쪽 Shift",
  ControlLeft: "왼쪽 Ctrl",
  ControlRight: "오른쪽 Ctrl",
  ...Object.fromEntries(
    Array.from({ length: 11 }, (_, i) => [`F${i + 1}`, `F${i + 1}`]),
  ),
};

export const DEFAULT_STAFF_KEY = "ShiftLeft";
export const DEFAULT_PATIENT_KEY = "ShiftRight";

export function talkKeyName(code: string) {
  return TALK_KEYS[code] ?? code;
}

// Which talk key a keyboard event is, or null.
export function talkKeyOf(e: KeyboardEvent): string | null {
  // Korean layouts can report the right Ctrl key as HanjaMode.
  if (e.code === "ControlRight" || (e.key === "Control" && e.location === 2)) return "ControlRight";
  if (e.code === "ControlLeft" || (e.key === "Control" && e.location === 1)) return "ControlLeft";
  if (e.code === "ShiftLeft" || (e.key === "Shift" && e.location === 1)) return "ShiftLeft";
  // Some keyboards send the right Shift with the extended-key flag (E0 36).
  // WebView2 then reports no code and no side, so any other Shift is the right one.
  if (e.code === "ShiftRight" || e.key === "Shift") return "ShiftRight";
  return e.code in TALK_KEYS ? e.code : null;
}

// True when a modifier other than the talk key itself is held.
export function otherModifier(e: KeyboardEvent, code: string) {
  return (
    e.altKey ||
    e.metaKey ||
    (e.shiftKey && !code.startsWith("Shift")) ||
    (e.ctrlKey && !code.startsWith("Control"))
  );
}
