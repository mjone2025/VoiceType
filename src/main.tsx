import {
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
} from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { UpdateDialog } from "./UpdateDialog";
import {
  AudioLines,
  Check,
  ChevronDown,
  Globe2,
  Keyboard,
  KeyRound,
  Mic,
  Pencil,
  ShieldCheck,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import mark from "./icon.svg";
import "./styles.css";

type Config = {
  shortcut: string;
  mic: string;
  language: string;
  cleanup: boolean;
  englishDevTerms: boolean;
  englishMedicalTerms: boolean;
  enabled: boolean;
  prompt: string;
};
type Loaded = {
  version: string;
  autostart: boolean | null;
  autostartError: string | null;
  cfg: Config;
  devices: string[];
  hasKey: boolean;
  warning: string;
};
type Status = {
  phase: "live" | "working" | "note";
  text: string;
};

const symbols: Record<string, string> = {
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
const keyLabels = (value: string) =>
  value.split("+").map((k) => symbols[k] ?? k);

function ShortcutPicker({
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

function Overlay() {
  const [s, update] = useState<Status>({ phase: "note", text: "" });
  const [bars, level] = useState<number[]>(Array(12).fill(0));
  const [seconds, tick] = useState(0);
  const started = useRef(0);
  useEffect(() => {
    const events = [
      listen<Status>("status", (e) => {
        if (e.payload.phase === "live" && !e.payload.text) {
          started.current = performance.now();
          tick(0);
          level(Array(12).fill(0));
        }
        update(e.payload);
      }),
      listen<number>("meter", (e) =>
        level((prev) => [...prev.slice(1), e.payload]),
      ),
    ];
    return () => events.forEach((p) => void p.then((unlisten) => unlisten()));
  }, []);
  useEffect(() => {
    if (s.phase !== "live") return;
    const timer = setInterval(
      () => tick(Math.floor((performance.now() - started.current) / 1000)),
      1000,
    );
    return () => clearInterval(timer);
  }, [s.phase]);
  const live = s.phase === "live";
  if (!live && !s.text) return null;
  return (
    <aside className="overlay">
      {live ? (
        <div className="wave">
          {bars.map((h, i) => (
            <i key={i} style={{ height: 4 + Math.sqrt(h) * 29 }} />
          ))}
        </div>
      ) : (
        <AudioLines />
      )}
      <div className={live ? "words live" : "words"}>
        <span>
          {live
            ? Array.from(s.text).slice(-60).join("") || "듣고 있어요"
            : s.text}
        </span>
      </div>
      {live && (
        <small>
          {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")} ·
          Esc 취소
          <br />
          <strong>다시 눌러 입력</strong>
        </small>
      )}
    </aside>
  );
}

function CleanupExample({ englishDevTerms, englishMedicalTerms }: Config) {
  return (
    <figure className="cleanup-example">
      <figcaption>예시</figcaption>
      <dl>
        <dt>문장교정 전</dt>
        <dd>
          {englishMedicalTerms
            ? "어 고혈압 용어집을 깃허브에 올려 주실수있나요"
            : "어 에이피아이 연결이 안되요 확인해 주실수있나요"}
        </dd>
        <dt>문장교정 후</dt>
        <dd>
          {englishMedicalTerms ? (
            <>
              <strong>hypertension</strong> 용어집을{" "}
              {englishDevTerms ? <strong>GitHub</strong> : "깃허브"}에 올려{" "}
            </>
          ) : (
            <>
              {englishDevTerms ? <strong>API</strong> : "에이피아이"} 연결이{" "}
              <strong>안 돼요.</strong> 확인해{" "}
            </>
          )}
          <strong>주실 수 있나요?</strong>
        </dd>
      </dl>
    </figure>
  );
}

function Settings() {
  const [initial, load] = useState<Loaded>();
  const [cfg, change] = useState<Config>();
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [key, setKey] = useState("");
  const [remove, forget] = useState(false);
  const [busy, working] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [error, warn] = useState("");
  const [done, saved] = useState(false);
  useEffect(() => {
    invoke<Loaded>("settings")
      .then((data) => {
        load(data);
        change(data.cfg);
        setAutostart(data.autostart);
        warn(data.warning);
      })
      .catch(() => warn("설정을 불러오지 못했습니다. 앱을 다시 시작하세요."));
  }, []);
  if (!cfg || !initial)
    return <main role="status">{error || "설정을 불러오는 중…"}</main>;
  const update = (patch: Partial<Config>) => {
    change({ ...cfg, ...patch });
    saved(false);
    warn("");
  };
  const hasKey = !remove && (initial.hasKey || !!key.trim());
  const needsShortcut = cfg.enabled && !cfg.shortcut;
  const startupChanged = autostart !== initial.autostart;
  const dirty =
    startupChanged || JSON.stringify(initial.cfg) !== JSON.stringify(cfg) || !!key || remove;
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!initial || !cfg || busy || installing || needsShortcut) return;
    working(true);
    warn("");
    try {
      await invoke("save", {
        cfg,
        key: remove ? "" : key.trim() || null,
        autostart: startupChanged ? autostart : null,
      });
      load({ ...initial, cfg, autostart, hasKey, warning: "" });
      setKey("");
      forget(false);
      saved(true);
    } catch (err) {
      warn(typeof err === "string" ? err : "저장에 실패했습니다.");
    } finally {
      working(false);
    }
  }
  const missing = cfg.mic && !initial.devices.includes(cfg.mic);
  const displayedShortcut = cfg.shortcut;
  const shortcutChanged = cfg.shortcut !== initial.cfg.shortcut;
  const winKey = displayedShortcut.startsWith("Super");
  return (
    <form onSubmit={submit}>
      <main>
        <header>
          <img src={mark} alt="" />
          <h1>VoiceType</h1>
          <UpdateDialog
            current={initial.version}
            dirty={dirty}
            busy={busy}
            installing={installing}
            setInstalling={setInstalling}
          />
          <span className={"state " + (initial.cfg.enabled ? "on" : "")}>
            <i />
            {initial.cfg.enabled ? "받아쓰기 켜짐" : "받아쓰기 꺼짐"}
          </span>
        </header>
        <section className="guide">
          <div>
            <strong>
              {!displayedShortcut
                ? "말하는 내용이 화면 아래에 바로 표시됩니다"
                : winKey
                  ? "길게 누르면 실시간 전사, 다시 길게 누르면 입력"
                  : "한 번 누르면 실시간 전사, 다시 누르면 입력"}
            </strong>
            <p>
              {displayedShortcut
                ? "말하는 내용이 화면 아래에 바로 표시됩니다. Esc로 취소합니다."
                : "아래 단축키 입력칸을 클릭하고 원하는 키를 누르세요."}
            </p>
          </div>
          {displayedShortcut && (
            <div className="keys" aria-live="polite">
              {shortcutChanged && (
                <span className="pending-key">저장 후 적용</span>
              )}
              {keyLabels(displayedShortcut).map((k) => (
                <kbd key={k}>{k}</kbd>
              ))}
            </div>
          )}
        </section>
        <fieldset disabled={busy || installing}>
          <section className="card">
            <div className="row">
              <label htmlFor="key">
                <KeyRound /> OpenAI API 키
              </label>
              <div className="api">
                <input
                  id="key"
                  type="password"
                  spellCheck={false}
                  autoComplete="off"
                  autoCapitalize="none"
                  autoCorrect="off"
                  onKeyDown={(e) => {
                    if (e.altKey && e.code === "F8") e.preventDefault();
                  }}
                  value={key}
                  disabled={remove}
                  placeholder={
                    remove
                      ? "저장하면 키가 삭제됩니다"
                      : initial.hasKey
                        ? "저장됨 · 다음 실행부터 자동 사용"
                        : "여기에 OpenAI API 키를 붙여넣으세요"
                  }
                  onChange={(e) => {
                    setKey(e.target.value);
                    update({});
                  }}
                />
                {initial.hasKey && (
                  <button
                    className="icon"
                    type="button"
                    aria-label={remove ? "삭제 취소" : "키 삭제"}
                    title={remove ? "삭제 취소" : "키 삭제"}
                    onClick={() => {
                      forget(!remove);
                      setKey("");
                      update({ enabled: false });
                    }}
                  >
                    {remove ? <X /> : <Trash2 />}
                  </button>
                )}
              </div>
            </div>
            <label className="consent">
              <input
                type="checkbox"
                checked={cfg.enabled}
                onChange={(e) => update({ enabled: e.target.checked })}
              />
              <span>
                <strong>OpenAI로 음성을 전송하고 받아쓰기 사용</strong>
                <p>
                  <span title="1달러 1,340원 기준 예시입니다. 실제 요금은 전사 시간, 문장교정 사용량과 환율에 따라 달라집니다.">
                    API 비용 예시 · A4 한 장(300단어)을 3분간 말하면 문장교정
                    포함 약 70원
                  </span>
                  <br />
                  개인정보나 비밀번호는 말하지 마세요. 앱은 음성과 전사문을
                  저장하지 않습니다.
                </p>
              </span>
            </label>
          </section>
          <section className="card">
            <ShortcutPicker
              value={cfg.shortcut}
              onChange={(shortcut) => update({ shortcut })}
            />
            {[
              {
                id: "mic",
                icon: <Mic />,
                title: "마이크",
                options: [
                  ["", "시스템 기본 장치"],
                  ...(missing ? [[cfg.mic, "연결되지 않은 장치"]] : []),
                  ...Array.from(new Set(initial.devices)).map((k) => [k, k]),
                ],
              },
              {
                id: "language",
                icon: <Globe2 />,
                title: "인식 언어",
                options: [
                  ["", "자동 감지"],
                  ["ko", "한국어"],
                  ["en", "English"],
                  ["ja", "日本語"],
                  ["zh", "中文"],
                ],
              },
            ].map(({ id, icon, title, options }) => (
              <div className="row" key={id}>
                <label htmlFor={id}>
                  {icon}
                  {title}
                </label>
                <div className="select">
                  <select
                    id={id}
                    value={cfg[id as "mic" | "language"]}
                    onChange={(e) => update({ [id]: e.target.value })}
                  >
                    {options.map(([v, name]) => (
                      <option key={v} value={v}>
                        {name}
                      </option>
                    ))}
                  </select>
                  <ChevronDown />
                </div>
              </div>
            ))}
          </section>
          <section className="card cleanup-card">
            <div className="row">
              <label htmlFor="cleanup">
                <Sparkles /> AI 문장교정
              </label>
              <span className="model">
                {cfg.cleanup ? "GPT-6 Luna" : "원문 그대로"}
              </span>
              <input
                type="checkbox"
                role="switch"
                id="cleanup"
                aria-describedby="cleanup-hint"
                checked={cfg.cleanup}
                onChange={(e) => update({ cleanup: e.target.checked })}
              />
            </div>
            <p id="cleanup-hint">
              추임새를 빼고 맞춤법·띄어쓰기·문장부호를 다듬습니다.
              <br />
              빠른 입력을 원하시면 문장교정을 꺼 두세요.
            </p>
            {cfg.cleanup && (
              <div className="term-options" role="group" aria-label="전문 용어 표기">
                <label>
                  <input
                    type="checkbox"
                    checked={cfg.englishDevTerms}
                    onChange={(e) => update({ englishDevTerms: e.target.checked })}
                  />
                  개발 용어 영어 표기
                </label>
                <label>
                  <input
                    type="checkbox"
                    checked={cfg.englishMedicalTerms}
                    onChange={(e) =>
                      update({ englishMedicalTerms: e.target.checked })
                    }
                  />
                  의학·치의학 용어 영어 표기
                </label>
              </div>
            )}
            <CleanupExample {...cfg} />
            {cfg.cleanup && (
              <>
                <label className="prompt-label" htmlFor="prompt">
                  추가 요청 <span>(선택)</span>
                </label>
                <textarea
                  id="prompt"
                  maxLength={900}
                  rows={2}
                  value={cfg.prompt}
                  placeholder="예) 긴 문장은 짧게 나눠 줘."
                  onChange={(e) => update({ prompt: e.target.value })}
                />
              </>
            )}
          </section>
          <section className="card">
            <label className="consent startup">
              <input
                id="autostart"
                type="checkbox"
                disabled={autostart === null}
                checked={autostart === true}
                aria-labelledby="autostart-title"
                aria-describedby="autostart-hint"
                onChange={(e) => {
                  setAutostart(e.target.checked);
                  saved(false);
                  warn("");
                }}
              />
              <span>
                <strong id="autostart-title">Windows 시작 시 자동 실행</strong>
                <p id="autostart-hint" className={initial.autostartError ? "error" : ""}>
                  {initial.autostartError || "로그인하면 설정 창을 열지 않고 트레이에서 실행합니다."}
                </p>
              </span>
            </label>
          </section>
        </fieldset>
      </main>
      <footer>
        <div role="status" className={error ? "error" : ""}>
          {error ||
            (done ? (
              <>
                <Check />
                설정을 저장했습니다.
              </>
            ) : needsShortcut ? (
              "받아쓰기에 사용할 단축키를 먼저 지정하세요."
            ) : cfg.enabled && !hasKey ? (
              "받아쓰기를 켜려면 API 키를 입력하세요."
            ) : key.trim() ? (
              "한 번 저장하면 다음 실행부터 API 키를 자동으로 사용합니다."
            ) : shortcutChanged ? (
              "설정 저장을 누르면 새 단축키가 적용됩니다."
            ) : startupChanged ? (
              autostart
                ? "저장하면 다음 로그인부터 VoiceType이 자동으로 실행됩니다."
                : "저장하면 다음 로그인부터 자동 실행이 꺼집니다."
            ) : cfg.cleanup !== initial.cfg.cleanup ? (
              cfg.cleanup ? (
                "저장하면 다음 받아쓰기부터 문장교정을 적용합니다."
              ) : (
                "저장하면 다음 받아쓰기부터 원문을 입력합니다."
              )
            ) : cfg.englishDevTerms !== initial.cfg.englishDevTerms ||
              cfg.englishMedicalTerms !== initial.cfg.englishMedicalTerms ? (
              "설정을 저장하면 문장교정에 선택한 용어 표기를 적용합니다."
            ) : (
              <>
                <ShieldCheck />
                키는 Windows 자격 증명 관리자에 저장됩니다.
              </>
            ))}
        </div>
        <button
          type="submit"
          disabled={
            busy ||
            installing ||
            (!dirty && !initial.warning) ||
            needsShortcut ||
            (cfg.enabled && !hasKey)
          }
        >
          {busy ? "저장 중…" : "설정 저장"}
        </button>
      </footer>
    </form>
  );
}
createRoot(document.getElementById("root")!).render(
  getCurrentWindow().label === "overlay" ? <Overlay /> : <Settings />,
);
