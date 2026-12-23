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
function talkKeyOf(e: KeyboardEvent): string | null {
  // Korean layouts can report the right Ctrl key as HanjaMode.
  if (e.code === "ControlRight" || (e.key === "Control" && e.location === 2)) return "ControlRight";
  if (e.code === "ControlLeft" || (e.key === "Control" && e.location === 1)) return "ControlLeft";
  if (e.code === "ShiftLeft" || (e.key === "Shift" && e.location === 1)) return "ShiftLeft";
  // In a text box the Korean input method passes on the right Shift, and only
  // that one, as an extended key (E0 36). WebView2 does not know that key and
  // reports neither its code nor its side. "Process" is the name of any key that
  // an input method is using, so there Shift must also be down.
  if (e.code === "ShiftRight" || e.key === "Shift") return "ShiftRight";
  if (!e.code && e.key === "Process" && (e.shiftKey || e.type === "keyup")) return "ShiftRight";
  return e.code in TALK_KEYS ? e.code : null;
}

// True when a modifier other than the talk key itself is held.
function otherModifier(e: KeyboardEvent, code: string) {
  return (
    e.altKey ||
    e.metaKey ||
    (e.shiftKey && !code.startsWith("Shift")) ||
    (e.ctrlKey && !code.startsWith("Control"))
  );
}

type Side = "staff" | "patient";

// This listener only runs inside the focused conversation WebView.
// Keep the physical side until release. A chord, click, scroll, or leaving
// the window cancels the tap without suppressing normal keyboard actions.
export function watchKeys(
  keys: () => { staff: string; patient: string },
  tap: (side: Side) => void,
  show: (side: Side | null) => void,
) {
  let held: Side | null = null;
  const reset = () => {
    held = null;
    show(null);
  };
  const side = (e: KeyboardEvent): Side | null => {
    const code = talkKeyOf(e);
    if (!code) return null;
    const { staff, patient } = keys();
    return code === staff ? "staff" : code === patient ? "patient" : null;
  };
  const down = (e: KeyboardEvent) => {
    const key = side(e);
    // A function key chosen for talking must not also reload or open help.
    if (key && /^F\d/.test(e.code)) e.preventDefault();
    // While a syllable is being composed, one press arrives twice: once for the
    // input method and once as the key itself.
    if (key && held === key) return;
    if (!key || held || e.repeat || otherModifier(e, talkKeyOf(e) ?? "")) {
      reset();
      return;
    }
    held = key;
    show(key);
    if (e.key === "HanjaMode") e.preventDefault();
  };
  const up = (e: KeyboardEvent) => {
    const key = held;
    reset();
    if (key && key === side(e) && !otherModifier(e, talkKeyOf(e) ?? "")) tap(key);
  };
  // Only cancel the tap in progress. An open list or a dragged scroll bar can
  // keep the release for itself, so a "button is down" state would get stuck.
  window.addEventListener("keydown", down, true);
  window.addEventListener("keyup", up, true);
  window.addEventListener("pointerdown", reset, true);
  window.addEventListener("pointerup", reset, true);
  window.addEventListener("wheel", reset, true);
  window.addEventListener("blur", reset);
  return () => {
    window.removeEventListener("keydown", down, true);
    window.removeEventListener("keyup", up, true);
    window.removeEventListener("pointerdown", reset, true);
    window.removeEventListener("pointerup", reset, true);
    window.removeEventListener("wheel", reset, true);
    window.removeEventListener("blur", reset);
  };
}
