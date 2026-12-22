import { useEffect, useState, type FormEvent } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Conversation, languages } from "./Conversation";
import { Overlay } from "./Overlay";
import { keyLabels, ShortcutPicker } from "./ShortcutPicker";
import { UpdateDialog } from "./UpdateDialog";
import { UsageSummary } from "./UsageSummary";
import { TALK_KEYS, talkKeyName } from "./talkKeys";
import {
  Check,
  ChevronDown,
  Globe2,
  Keyboard,
  KeyRound,
  Languages,
  Mic,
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
  translateShortcut: string;
  translateLanguage: string;
  staffKey: string;
  patientKey: string;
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

type Tab = "dictation" | "translate";
const TAB_KEY = "settings-tab";
function savedTab(): Tab {
  try {
    return localStorage.getItem(TAB_KEY) === "translate" ? "translate" : "dictation";
  } catch {
    return "dictation";
  }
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
  const [tab, setTab] = useState<Tab>(savedTab);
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
  useEffect(() => {
    // The other person's language can also be changed in the conversation window.
    const changed = listen<{ language: string }>("translation-changed", (e) => {
      const translateLanguage = e.payload.language;
      load((old) => old && { ...old, cfg: { ...old.cfg, translateLanguage } });
      change((old) => old && { ...old, translateLanguage });
    });
    return () => void changed.then((off) => off());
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
    if (needsShortcut) setTab("dictation");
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
  const translateChanged =
    cfg.translateShortcut !== initial.cfg.translateShortcut;
  // The window can be opened once translation is saved and switched on.
  const translateReady =
    initial.cfg.enabled && !!initial.cfg.translateShortcut && !translateChanged;
  const winKey = displayedShortcut.startsWith("Super");
  const differs = (keys: (keyof Config)[]) =>
    keys.some((k) => initial.cfg[k] !== cfg[k]);
  const dictationDirty = differs([
    "shortcut",
    "mic",
    "language",
    "cleanup",
    "englishDevTerms",
    "englishMedicalTerms",
    "prompt",
  ]);
  const translateDirty = differs([
    "translateShortcut",
    "translateLanguage",
    "staffKey",
    "patientKey",
  ]);
  const pick = (next: Tab) => {
    setTab(next);
    try {
      localStorage.setItem(TAB_KEY, next);
    } catch {
      // The tab is only a convenience; nothing breaks if it is not kept.
    }
  };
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
                  A4 한 장(300단어)을 3분간 말하면 문장교정 포함 약 $0.052가 소모됩니다.
                  <br />
                  개인정보나 비밀번호는 말하지 마세요. 앱은 음성과 전사문을
                  저장하지 않습니다.
                </p>
              </span>
            </label>
            <UsageSummary />
          </section>
          <div className="tabs" role="tablist" aria-label="설정 종류">
            {(
              [
                ["dictation", "받아쓰기", dictationDirty],
                ["translate", "대화 번역", translateDirty],
              ] as const
            ).map(([id, title, changed]) => (
              <button
                key={id}
                type="button"
                role="tab"
                id={`tab-${id}`}
                aria-selected={tab === id}
                aria-controls={`panel-${id}`}
                tabIndex={tab === id ? 0 : -1}
                onClick={() => pick(id)}
                onKeyDown={(e) => {
                  if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
                    const next = id === "dictation" ? "translate" : "dictation";
                    pick(next);
                    document.getElementById(`tab-${next}`)?.focus();
                  }
                }}
              >
                {title}
                {changed && <i className="tab-dot" aria-label="저장하지 않은 변경 있음" />}
              </button>
            ))}
          </div>
          <div
            role="tabpanel"
            id="panel-dictation"
            aria-labelledby="tab-dictation"
            hidden={tab !== "dictation"}
          >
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
          <section className="card">
            <ShortcutPicker
              value={cfg.shortcut}
              other={cfg.translateShortcut}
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
          </div>
          <div
            role="tabpanel"
            id="panel-translate"
            aria-labelledby="tab-translate"
            hidden={tab !== "translate"}
          >
          <section className="card translate-card">
            <ShortcutPicker
              id="translate-shortcut"
              label="대화 번역 단축키"
              placeholder="사용 안 함"
              plain
              value={cfg.translateShortcut}
              other={cfg.shortcut}
              onChange={(translateShortcut) => update({ translateShortcut })}
            />
            <div className="row">
              <label htmlFor="translate-language">
                <Languages />
                상대 언어
              </label>
              <div className="select">
                <select
                  id="translate-language"
                  value={cfg.translateLanguage}
                  onChange={(e) =>
                    update({ translateLanguage: e.target.value })
                  }
                >
                  {Object.entries(languages).map(([code, { label }]) => (
                    <option key={code} value={code}>
                      {label}
                    </option>
                  ))}
                </select>
                <ChevronDown />
              </div>
            </div>
            {(
              [
                ["staffKey", "한국어 말하기 키", "patientKey"],
                ["patientKey", "상대 언어 말하기 키", "staffKey"],
              ] as const
            ).map(([id, title, pair]) => (
              <div className="row" key={id}>
                <label htmlFor={id}>
                  <Keyboard />
                  {title}
                </label>
                <div className="select">
                  <select
                    id={id}
                    value={cfg[id]}
                    onChange={(e) => update({ [id]: e.target.value })}
                  >
                    {Object.entries(TALK_KEYS)
                      .filter(
                        ([code]) =>
                          code === cfg[id] ||
                          (code !== cfg[pair] &&
                            code !== cfg.shortcut &&
                            code !== cfg.translateShortcut),
                      )
                      .map(([code, name]) => (
                        <option key={code} value={code}>
                          {name}
                        </option>
                      ))}
                  </select>
                  <ChevronDown />
                </div>
              </div>
            ))}
            <p>
              대화 번역 창에서 <strong>{talkKeyName(cfg.staffKey)}</strong> 키는 한국어,{" "}
              <strong>{talkKeyName(cfg.patientKey)}</strong> 키는 상대 언어입니다. 한 번 누르고
              말하면 말하는 동안 번역이 표시되고, 같은 키를 다시 누르면
              마칩니다. 창 안의 버튼과 글자 입력으로도 번역할 수 있습니다.
              <br />
              위 번역 단축키는 다른 프로그램을 쓰는 중에도 작동합니다. 말을 마친
              뒤 어느 언어인지 판별해 번역합니다.
              <br />
              실시간 번역은 분당 $0.034입니다. 원문 전사가 별도로 과금되면
              합계는 분당 약 $0.051입니다. 대화는 앱에 저장하지 않습니다.
              {!cfg.translateShortcut && (
                <>
                  <br />
                  번역 단축키를 지정하고 저장하면 대화 번역이 켜집니다.
                </>
              )}
              {cfg.translateShortcut && !cfg.enabled && (
                <>
                  <br />
                  <span className="error">
                    받아쓰기를 켜야 대화 번역도 작동합니다.
                  </span>
                </>
              )}
            </p>
            {cfg.translateShortcut && (
              <p className="translate-actions">
                <button
                  type="button"
                  disabled={!translateReady}
                  title={
                    translateReady
                      ? "대화 번역 창을 엽니다. 트레이 메뉴에서도 열 수 있습니다."
                      : "설정을 저장한 뒤에 열 수 있습니다."
                  }
                  onClick={() => void invoke("open_conversation")}
                >
                  <Languages />
                  대화 번역 창 열기
                </button>
                <button
                  type="button"
                  className="shortcut-clear"
                  onClick={() => update({ translateShortcut: "" })}
                >
                  대화 번역 사용 안 함
                </button>
              </p>
            )}
          </section>
          </div>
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
            ) : translateChanged ? (
              cfg.translateShortcut ? (
                "설정 저장을 누르면 대화 번역 단축키가 적용됩니다."
              ) : (
                "설정 저장을 누르면 대화 번역을 끕니다."
              )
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
const view = getCurrentWindow().label;
createRoot(document.getElementById("root")!).render(
  view === "overlay" ? (
    <Overlay />
  ) : view === "conversation" ? (
    <Conversation />
  ) : (
    <Settings />
  ),
);
