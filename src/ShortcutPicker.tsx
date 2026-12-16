import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Keyboard, Pencil, X } from "lucide-react";

export const symbols: Record<string, string> = {
  SuperLeft: "왼쪽 Windows 키",
  SuperRight: "오른쪽 Windows 키",
  ContextMenu: "메뉴 키 (Context Menu)",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
  BracketLeft: "[",
  BracketRight: "]",
  Backquote: "`",
  Semicolon: ";",
  Quote: "'",
  Minus: "-",
  Equal: "=",
};
export const keyLabels = (value: string) =>
  value.split("+").map((k) => symbols[k] ?? k);

export function ShortcutPicker({
  value,
  onChange,
}: {
  value: string;
  onChange: (value: string) => void;
}) {
  const [listening, setListening] = useState(false);
  const [hint, setHint] = useState("");
  const [preview, setPreview] = useState("");
  const ctrlShift = useRef(false);
  const rightCtrl = useRef(false);
  const field = useRef<HTMLInputElement>(null);
  const help = "사용할 키나 키 조합을 누르세요. Esc로 취소합니다.";

  function startCapture() {
    if (listening) return;
    setHint("");
    setPreview("");
    ctrlShift.current = false;
    rightCtrl.current = false;
    setListening(true);
  }

  useEffect(() => {
    if (!listening) {
      field.current?.blur();
      return;
    }
    let active = true;
    const subscription = listen<string>("captured-current", (e) => {
      if (active) {
        onChange(e.payload);
        setListening(false);
      }
    });
    void invoke("shortcut_capture", { enabled: true });
    return () => {
      active = false;
      void invoke("shortcut_capture", { enabled: false });
      void subscription.then((off) => off());
    };
  }, [listening, onChange]);

  function capture(e: KeyboardEvent<HTMLInputElement>) {
    if (!listening || e.code === "Tab") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat) return;
    ctrlShift.current = false;
    if (e.code === "Escape" || e.key === "Escape") {
      setListening(false);
      return;
    }
    const mods = [
      e.ctrlKey && "Ctrl",
      e.altKey && "Alt",
      e.shiftKey && "Shift",
    ].filter(Boolean);
    if (
      e.code === "ContextMenu" ||
      e.key === "ContextMenu" ||
      e.nativeEvent.keyCode === 93
    ) {
      if (mods.length || e.metaKey) {
        setHint("메뉴 키는 다른 키와 조합하지 않고 단독으로 눌러 주세요.");
        return;
      }
      onChange("ContextMenu");
      setListening(false);
      return;
    }
    if (e.code === "MetaLeft" || e.code === "MetaRight") {
      setPreview(symbols[e.code === "MetaLeft" ? "SuperLeft" : "SuperRight"]);
      return;
    }
    if (e.metaKey || e.code === "F12") {
      setHint("Windows에서 예약한 조합입니다. 다른 키를 눌러 주세요.");
      return;
    }
    // Korean WebView2 reports ControlRight as HanjaMode (ctrlKey=false)
    // and can send Shift without a physical code.
    if (
      /^(Control|Alt|Shift)(Left|Right)$/.test(e.code) ||
      ["Control", "Shift", "Alt"].includes(e.key)
    ) {
      if (e.code === "ControlRight") rightCtrl.current = true;
      ctrlShift.current =
        (e.ctrlKey || rightCtrl.current) && e.shiftKey && !e.altKey;
      setPreview(
        ctrlShift.current
          ? "Ctrl + Shift"
          : rightCtrl.current && !e.ctrlKey
            ? "Ctrl + …"
            : [...mods, "…"].join(" + "),
      );
      setHint("");
      return;
    }
    // Physical codes are stable even when the Korean IME reports 'Process'.
    const key = e.code.replace(/^Key([A-Z])$|^Digit([0-9])$/, "$1$2");
    const detected = symbols[key] ?? (key || "알 수 없는 키");
    if (!/^F([1-9]|1\d|2[0-4])$/.test(key) && !e.ctrlKey && !e.altKey) {
      setHint(
        `감지된 키는 ${detected}입니다. Ctrl 또는 Alt와 함께 눌러 주세요.`,
      );
      return;
    }
    const next = [...mods, key].join("+");
    if (
      !key ||
      ["Alt+F4", "Ctrl+Alt+Delete"].includes(next) ||
      key === "Unidentified" ||
      key === "Fn" ||
      key === "CapsLock"
    ) {
      setHint(`${detected} 키는 사용할 수 없습니다. 다른 조합을 눌러 주세요.`);
      return;
    }
    onChange(next);
    setListening(false);
  }

  return (
    <div className="row shortcut-row">
      <label htmlFor="shortcut">
        <Keyboard />
        단축키
      </label>
      <div className="shortcut-controls">
        <input
          ref={field}
          id="shortcut"
          className="shortcut-input"
          readOnly
          placeholder={listening ? "키를 누르세요" : "예) Ctrl + Shift"}
          value={listening ? preview : keyLabels(value).join(" + ")}
          aria-describedby={listening ? "shortcut-help" : undefined}
          onFocus={startCapture}
          onKeyDown={capture}
          onContextMenu={(e) => e.preventDefault()}
          onKeyUp={(e) => {
            if (e.code === "ControlRight") rightCtrl.current = false;
            if (
              listening &&
              (e.code === "MetaLeft" || e.code === "MetaRight")
            ) {
              onChange(e.code === "MetaLeft" ? "SuperLeft" : "SuperRight");
              setListening(false);
              return;
            }
            if (
              listening &&
              !rightCtrl.current &&
              !e.ctrlKey &&
              !e.altKey &&
              !e.shiftKey
            ) {
              if (ctrlShift.current) {
                onChange("Ctrl+Shift");
                setListening(false);
              }
              ctrlShift.current = false;
              setPreview("");
            }
          }}
          onBlur={() => setListening(false)}
        />
        <button
          type="button"
          className="edit-shortcut"
          aria-pressed={listening}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() =>
            listening ? field.current?.blur() : field.current?.focus()
          }
        >
          {listening ? (
            <>
              <X />
              취소
            </>
          ) : (
            <>
              <Pencil />
              직접 설정
            </>
          )}
        </button>
      </div>
      {listening && (
        <p className={hint ? "error" : ""} id="shortcut-help" role="status">
          {hint || help}
        </p>
      )}
      {!listening && value === "Ctrl+Shift" && (
        <p>Ctrl과 Shift를 함께 눌렀다 둘 다 떼세요.</p>
      )}
      {!listening && value.startsWith("Super") && (
        <p>
          Windows 키는 누를 때마다 0.3초 이상 길게 누르세요. 짧게 누르면 시작
          메뉴가 열립니다.
        </p>
      )}
      {!listening && value === "ContextMenu" && (
        <p>받아쓰기가 켜져 있을 때는 마우스 오른쪽 버튼으로 메뉴를 여세요.</p>
      )}
    </div>
  );
}
