import {
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AArrowDown,
  AArrowUp,
  ArrowUp,
  Check,
  ChevronDown,
  Copy,
  Languages,
  Mic,
  RotateCw,
  Square,
  Trash2,
} from "lucide-react";
import {
  DEFAULT_PATIENT_KEY,
  DEFAULT_STAFF_KEY,
  otherModifier,
  talkKeyName,
  talkKeyOf,
} from "./talkKeys";

// The other person's language, with a notice they can read themselves.
export const languages: Record<
  string,
  {
    label: string;
    native: string;
    stop: string;
    draft: string;
    placeholder: string;
    guide: string;
    notice: string;
    // Shown while it is their turn, so they know the microphone is on.
    speakNow: string;
    listening: string;
  }
> = {
  en: {
    native: "English", stop: "Stop", draft: "Draft", placeholder: "Type a message",
    guide: "Tap English to speak. Tap again to finish.",
    speakNow: "Please speak now", listening: "Listening…",
    label: "영어 (English)",
    notice: "This is an AI translation and may contain errors.",
  },
  zh: {
    native: "中文", stop: "结束", draft: "暂译", placeholder: "输入消息",
    guide: "点击中文按钮开始说话，再点一次结束。", label: "중국어 (中文)", notice: "这是AI翻译，可能有误。",
    speakNow: "请现在说话", listening: "正在听…" },
  ja: {
    native: "日本語", stop: "終了", draft: "仮訳", placeholder: "メッセージを入力",
    guide: "日本語のボタンを押して話し、もう一度押すと終了します。",
    speakNow: "どうぞお話しください", listening: "聞いています…",
    label: "일본어 (日本語)",
    notice: "AIによる翻訳のため、誤りが含まれる場合があります。",
  },
  vi: {
    native: "Tiếng Việt", stop: "Dừng", draft: "Bản tạm", placeholder: "Nhập tin nhắn",
    guide: "Nhấn Tiếng Việt để nói. Nhấn lần nữa để kết thúc.",
    speakNow: "Xin mời nói", listening: "Đang nghe…",
    label: "베트남어 (Tiếng Việt)",
    notice: "Đây là bản dịch bằng AI và có thể có sai sót.",
  },
  ru: {
    native: "Русский", stop: "Стоп", draft: "Черновик", placeholder: "Введите сообщение",
    guide: "Нажмите «Русский», чтобы говорить. Нажмите ещё раз, чтобы закончить.",
    speakNow: "Говорите, пожалуйста", listening: "Слушаю…",
    label: "러시아어 (Русский)",
    notice: "Это перевод, выполненный ИИ. В нём возможны ошибки.",
  },
  fr: {
    native: "Français", stop: "Terminer", draft: "Brouillon", placeholder: "Saisissez un message",
    guide: "Appuyez sur Français pour parler. Appuyez à nouveau pour terminer.",
    speakNow: "Vous pouvez parler", listening: "Écoute en cours…",
    label: "프랑스어 (Français)",
    notice: "Ceci est une traduction automatique par IA et peut contenir des erreurs.",
  },
};

type Turn = {
  id: number;
  from: string;
  to: string;
  source: string;
  translation?: string;
  phase?: "listening" | "finishing" | "done" | "failed";
  // Why there is no translation.
  failed?: string;
};
type TurnEvent = Partial<Turn> & {
  id: number;
  removed?: boolean;
  sourceDelta?: string;
  translationDelta?: string;
};
type Speaker = "staff" | "patient" | "auto";
type Status = {
  phase: "live" | "working" | "note";
  text: string;
  speaker?: Speaker;
  outcome?: "done" | "cancelled" | "failed";
};
type Translation = {
  ready?: boolean;
  shortcut: string;
  language: string;
  staffKey?: string;
  patientKey?: string;
};
const SHOWN = 50;

// Only a start event can create a bubble. After clear/cancel, late deltas
// have no destination. Preserve whitespace exactly as streamed.
function updateTurns(all: Turn[], event: TurnEvent): Turn[] {
  if (event.removed) return all.filter((turn) => turn.id !== event.id);
  const at = all.findIndex((turn) => turn.id === event.id);
  if (at < 0) {
    if (event.source === undefined || !event.from || !event.to) return all;
    return [...all, event as Turn].slice(-SHOWN);
  }
  const turn = all[at];
  if (turn.phase === "done" || turn.phase === "failed") return all;
  const { sourceDelta, translationDelta, ...changes } = event;
  const next = { ...turn, ...changes };
  if (sourceDelta) next.source += sourceDelta;
  if (translationDelta) next.translation = (next.translation ?? "") + translationDelta;
  const result = all.slice();
  result[at] = next;
  return result;
}

// Each side is named by its language, which both people can recognize.
// `copy` and `retry` are offered once a turn has ended.
function Bubble({
  turn,
  copied,
  onCopy,
  onRetry,
}: {
  turn: Turn;
  copied: boolean;
  onCopy: () => void;
  onRetry?: () => void;
}) {
  const staff = turn.from === "ko";
  const interim = turn.phase === "listening" || turn.phase === "finishing";
  const language = languages[staff ? turn.to : turn.from] ?? languages.en;
  const done = !interim && !turn.failed && !!turn.translation;
  return (
    <li className={staff ? "ours" : "theirs"} aria-busy={interim}>
      <div className="turn-label">
        <span className="speaker-name" lang={turn.from}>
          {staff ? "한국어" : language.native}
        </span>
        {interim && (
          <span className="interim">
            {turn.phase === "finishing" ? "마무리 중" : "임시 번역"} · {language.draft}
          </span>
        )}
        {done && (
          <button
            type="button"
            className="turn-action"
            title="번역한 문장을 복사합니다."
            onClick={onCopy}
          >
            {copied ? <Check /> : <Copy />}
            {copied ? "복사됨" : "복사"}
          </button>
        )}
      </div>
      {turn.source && <p className="said" lang={turn.from}>{turn.source}</p>}
      {turn.failed ? (
        <p className="means error">
          {turn.failed}
          {turn.source && onRetry && (
            <button type="button" className="turn-action retry" onClick={onRetry}>
              <RotateCw />
              이 문장 다시 번역
            </button>
          )}
        </p>
      ) : turn.translation ? (
        <p className="means" lang={turn.to}>{turn.translation}</p>
      ) : turn.phase === "listening" && !turn.source ? (
        // The speaker reads this, so it is in the speaker's language.
        <p className="means pending" lang={turn.from}>
          {staff ? "듣고 있어요…" : language.listening}
        </p>
      ) : (
        <p className="means pending">번역 중…</p>
      )}
    </li>
  );
}

function clock(seconds: number) {
  return Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0");
}

// The reading size is a preference of this PC, not part of a conversation.
const SIZES = [1, 1.3, 1.65];
function savedSize() {
  const saved = Number(localStorage.getItem("talk-size"));
  return Number.isInteger(saved) && saved >= 0 && saved < SIZES.length ? saved : 0;
}

// This listener only runs inside the focused conversation WebView.
// Keep the physical side until release. A chord, click, scroll, or leaving
// the window cancels the tap without suppressing normal keyboard actions.
function watchKeys(
  keys: () => { staff: string; patient: string },
  tap: (side: Speaker) => void,
  show: (side: Speaker | null) => void,
) {
  let held: Speaker | null = null;
  let pointer = false;
  const reset = () => {
    held = null;
    show(null);
  };
  const side = (e: KeyboardEvent): Speaker | null => {
    const code = talkKeyOf(e);
    if (!code) return null;
    const { staff, patient } = keys();
    return code === staff ? "staff" : code === patient ? "patient" : null;
  };
  const down = (e: KeyboardEvent) => {
    const key = side(e);
    // A function key chosen for talking must not also reload or open help.
    if (key && /^F\d/.test(e.code)) e.preventDefault();
    if (e.repeat && key && held === key) return;
    const code = talkKeyOf(e) ?? "";
    if (!key || pointer || held || e.repeat || otherModifier(e, code)) {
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
  const press = () => { pointer = true; reset(); };
  const release = () => { pointer = false; reset(); };
  window.addEventListener("keydown", down, true);
  window.addEventListener("keyup", up, true);
  window.addEventListener("pointerdown", press, true);
  window.addEventListener("pointerup", release, true);
  window.addEventListener("pointercancel", release, true);
  window.addEventListener("wheel", reset, true);
  window.addEventListener("blur", release);
  return () => {
    window.removeEventListener("keydown", down, true);
    window.removeEventListener("keyup", up, true);
    window.removeEventListener("pointerdown", press, true);
    window.removeEventListener("pointerup", release, true);
    window.removeEventListener("pointercancel", release, true);
    window.removeEventListener("wheel", reset, true);
    window.removeEventListener("blur", release);
  };
}

export function Conversation() {
  const [turns, setTurns] = useState<Turn[]>([]);
  const [status, setStatus] = useState<Status>({ phase: "note", text: "" });
  const [bars, level] = useState<number[]>(Array(12).fill(0));
  const [use, setUse] = useState<Translation>({ shortcut: "", language: "en" });
  const [error, setError] = useState("");
  const [draft, setDraft] = useState("");
  const [author, setAuthor] = useState<Speaker>("auto");
  const [active, setActive] = useState<Speaker>("auto");
  const [held, setHeld] = useState<Speaker | null>(null);
  const [pending, setPending] = useState(false);
  // The talk keys only reach this window while it has the keyboard focus.
  const [focused, setFocused] = useState(document.hasFocus());
  const [size, setSize] = useState(savedSize);
  const [seconds, tick] = useState(0);
  const [copied, setCopied] = useState(0);
  const [confirming, confirm] = useState(false);
  const started = useRef(0);
  const submitting = useRef(false);
  // The other side's turn, asked for while this one was still going.
  const [next, setNext] = useState<Speaker | null>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const end = useRef<HTMLLIElement>(null);
  const other = languages[use.language] ?? languages.en;
  const staffKey = talkKeyName(use.staffKey || DEFAULT_STAFF_KEY);
  const patientKey = talkKeyName(use.patientKey || DEFAULT_PATIENT_KEY);
  const keys = useRef({ staff: DEFAULT_STAFF_KEY, patient: DEFAULT_PATIENT_KEY });
  keys.current = {
    staff: use.staffKey || DEFAULT_STAFF_KEY,
    patient: use.patientKey || DEFAULT_PATIENT_KEY,
  };
  const live = status.phase === "live";
  const busy = live || status.phase === "working" || pending;
  // Dictation consent and the API key are all the window needs.
  const enabled = use.ready ?? !!use.shortcut;

  function clear() {
    setNext(null);
    setTurns([]);
    setDraft("");
    setAuthor("auto");
    setError("");
    setStatus({ phase: "note", text: "" });
    confirm(false);
  }

  function resize(step: number) {
    const next = Math.min(SIZES.length - 1, Math.max(0, size + step));
    setSize(next);
    localStorage.setItem("talk-size", String(next));
  }

  async function copy(turn: Turn) {
    try {
      await navigator.clipboard.writeText(turn.translation ?? "");
      setCopied(turn.id);
      setTimeout(() => setCopied((id) => (id === turn.id ? 0 : id)), 1500);
    } catch {
      setError("복사하지 못했습니다. 문장을 끌어서 선택한 뒤 Ctrl + C를 누르세요.");
    }
  }

  // A failed turn keeps what was heard, so it can be translated without
  // saying it again.
  function retry(turn: Turn) {
    if (!enabled || busy) return;
    setTurns((all) => all.filter((item) => item.id !== turn.id));
    void submit("translate_text", {
      text: turn.source,
      speaker: turn.from === "ko" ? "staff" : "patient",
    });
  }

  async function submit(command: string, args: Record<string, unknown>) {
    if (submitting.current) return;
    submitting.current = true;
    setPending(true);
    setError("");
    try {
      await invoke(command, args);
      if (command === "translate_text" && args.text === draft) {
        setDraft((value) => value === draft ? "" : value);
        field.current?.focus();
      }
    } catch (err) {
      setError(typeof err === "string" ? err : "요청을 처리하지 못했습니다.");
    } finally {
      submitting.current = false;
      setPending(false);
    }
  }

  function speak(speaker: Speaker) {
    if (!enabled) return;
    if (live && active === speaker) {
      setNext(null);
      void submit("conversation_mic", { speaker, stop: true });
      return;
    }
    if (busy) {
      // The other side answers: end this turn, then start theirs once it is translated.
      if (speaker === active || speaker === "auto") return;
      setNext((queued) => (queued === speaker ? null : speaker));
      if (live) void invoke("conversation_mic", { speaker: active, stop: true }).catch(() => {});
      return;
    }
    setNext(null);
    void submit("conversation_mic", { speaker, stop: false });
  }

  // Start the queued side as soon as the previous turn is done.
  useEffect(() => {
    if (!next || busy) return;
    if (!enabled || error) {
      setNext(null);
      return;
    }
    setNext(null);
    void submit("conversation_mic", { speaker: next, stop: false });
  }, [next, busy, enabled, error]);

  function send() {
    if (enabled && !busy && draft.trim()) {
      void submit("translate_text", { text: draft, speaker: author });
    }
  }

  const tap = useEffectEvent((speaker: Speaker) => {
    speak(speaker);
  });

  useEffect(() => {
    const unwatch = watchKeys(() => keys.current, tap, setHeld);
    const events = [
      listen<Status>("status", (e) => {
        const next = e.payload;
        if (next.speaker) setActive(next.speaker);
        if (next.phase === "live" && !next.text) {
          level(Array(12).fill(0));
          started.current = performance.now();
          tick(0);
        }
        if (next.phase === "note") {
          setActive("auto");
          // Only a turn that finished normally hands over to the queued side.
          if (next.outcome !== "done") setNext(null);
        }
        setError("");
        setStatus(next);
      }),
      listen<number>("meter", (e) => level((prev) => [...prev.slice(1), e.payload])),
      listen<TurnEvent>("turn", (e) => setTurns((all) => updateTurns(all, e.payload))),
      listen<Translation>("translation-changed", (e) => setUse(e.payload)),
      listen("clear", clear),
    ];
    void Promise.all(events).then(() => invoke<Translation>("translation")).then(setUse);
    const focus = () => setFocused(true);
    const blur = () => setFocused(false);
    window.addEventListener("focus", focus);
    window.addEventListener("blur", blur);
    return () => {
      unwatch();
      window.removeEventListener("focus", focus);
      window.removeEventListener("blur", blur);
      events.forEach((p) => void p.then((unlisten) => unlisten()));
    };
  }, []);

  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
  }, [turns, status.phase, size]);
  useEffect(() => {
    if (!live) return;
    const timer = setInterval(
      () => tick(Math.floor((performance.now() - started.current) / 1000)),
      1000,
    );
    return () => clearInterval(timer);
  }, [live]);
  useEffect(() => {
    // An unanswered "really clear?" goes back to the plain button.
    if (!confirming) return;
    const timer = setTimeout(() => confirm(false), 4000);
    return () => clearTimeout(timer);
  }, [confirming]);

  function mic(side: "staff" | "patient") {
    const staff = side === "staff";
    const recording = live && active === side;
    const shortcut = staff ? staffKey : patientKey;
    const language = staff ? "한국어" : other.native;
    return (
      <button
        type="button"
        className={`speaker ${side}`}
        disabled={!enabled || (pending && !live)}
        aria-pressed={recording}
        data-held={held === side || next === side}
        aria-label={`${language} ${recording ? "말하기 종료" : "말하기"} · ${shortcut}`}
        title={
          focused
            ? `${shortcut} 키를 한 번 눌러 시작하고 다시 눌러 마칩니다.`
            : `이 창을 한 번 클릭한 뒤에 ${shortcut} 키가 작동합니다.`
        }
        onClick={() => speak(side)}
      >
        {recording ? <Square fill="currentColor" size={17} /> : <Mic size={21} />}
        <b lang={staff ? "ko" : use.language}>
          {recording ? (staff ? "마치기" : other.stop) : language}
        </b>
        <kbd>{shortcut}</kbd>
      </button>
    );
  }
  async function choose(language: string) {
    try {
      await invoke("translate_language", { language });
      setError("");
    } catch (err) {
      setError(typeof err === "string" ? err : "언어를 바꾸지 못했습니다.");
    }
  }
  return (
    <div
      className="talk"
      data-focused={focused}
      style={{ "--talk-scale": SIZES[size] } as CSSProperties}
    >
      <div className="talk-head">
        <Languages />
        <h1>대화 번역</h1>
        <span className="pair">한국어 ↔</span>
        <div className="select">
          <select
            aria-label="상대 언어"
            value={use.language}
            disabled={busy}
            onChange={(e) => void choose(e.target.value)}
          >
            {Object.entries(languages).map(([code, { label }]) => (
              <option key={code} value={code}>
                {label}
              </option>
            ))}
          </select>
          <ChevronDown />
        </div>
        <div className="talk-size" role="group" aria-label="글자 크기">
          <button
            type="button"
            className="icon"
            aria-label="글자 작게"
            title="글자 작게"
            disabled={size === 0}
            onClick={() => resize(-1)}
          >
            <AArrowDown />
          </button>
          <button
            type="button"
            className="icon"
            aria-label="글자 크게"
            title="글자 크게"
            disabled={size === SIZES.length - 1}
            onClick={() => resize(1)}
          >
            <AArrowUp />
          </button>
        </div>
        <button
          type="button"
          className={confirming ? "talk-clear confirming" : "talk-clear icon"}
          aria-label={confirming ? "대화를 모두 지우기" : "대화 지우기"}
          title="대화를 모두 지웁니다. 되돌릴 수 없습니다."
          disabled={(!turns.length && !draft) || busy}
          onBlur={() => confirm(false)}
          onClick={() => {
            // Nothing is saved, so a cleared conversation cannot come back.
            if (turns.length && !confirming) {
              confirm(true);
              return;
            }
            clear();
            void invoke("clear_translations");
          }}
        >
          <Trash2 />
          {confirming && "모두 지우기"}
        </button>
      </div>
      <p className="talk-notice">
        <span lang={use.language}>{other.notice}</span>
        <span>말하는 동안에는 임시 번역입니다. 중요한 내용은 다시 확인하세요.</span>
      </p>
      <ol className="turns" aria-live="polite">
        {!turns.length && !busy && (
          <li className="talk-empty">
            {enabled ? (
              <>
                <strong>말할 사람의 언어 버튼을 누르고 말하세요.</strong>
                <span>말하는 동안 번역이 표시됩니다. 같은 버튼을 다시 눌러 마치세요.</span>
                <span className="talk-keys">
                  <kbd>{staffKey}</kbd> 한국어
                  <i aria-hidden />
                  <kbd>{patientKey}</kbd> <span lang={use.language}>{other.native}</span>
                </span>
                <span className="talk-guide" lang={use.language}>{other.guide}</span>
              </>
            ) : (
              <>
                <strong>받아쓰기가 꺼져 있어 번역할 수 없습니다.</strong>
                <span>설정의 받아쓰기 탭에서 받아쓰기를 켜고 저장하세요.</span>
                <button type="button" onClick={() => void invoke("open_settings")}>
                  설정 열기
                </button>
              </>
            )}
          </li>
        )}
        {turns.map((turn) => (
          <Bubble
            key={turn.id}
            turn={turn}
            copied={copied === turn.id}
            onCopy={() => void copy(turn)}
            onRetry={enabled && !busy ? () => retry(turn) : undefined}
          />
        ))}
        <li className="talk-end" aria-hidden ref={end} />
      </ol>
      <div className="talk-tools">
        <div className={live ? "talk-foot live" : "talk-foot"} role="status">
          {live ? (
            <>
              <div className="wave" aria-hidden>
                {bars.map((h, i) => (
                  <i key={i} style={{ height: 4 + Math.sqrt(h) * 23 }} />
                ))}
              </div>
              <span className="heard">
                {active === "patient" ? (
                  // The other person reads this to know it is their turn.
                  <span lang={use.language}>
                    <b>{other.speakNow}</b>
                    <span className="way"> · {other.native} → 한국어</span>
                  </span>
                ) : (
                  <span>
                    {active === "staff"
                      ? `한국어 → ${other.native}`
                      : Array.from(status.text).slice(-80).join("") || "듣고 있어요"}
                  </span>
                )}
              </span>
              <small>
                <time>{clock(seconds)}</time> ·{" "}
                {active === "auto" ? "Esc 취소" : "같은 버튼으로 마치기 · Esc 취소"}
              </small>
              {active === "auto" && (
                <button className="end-auto" onClick={() => speak("auto")}>번역하기</button>
              )}
            </>
          ) : error || status.text ? (
            <span className={error || status.phase === "note" ? "error" : ""}>
              {error || status.text}
            </span>
          ) : enabled && !focused ? (
            <span className="talk-focus">
              {staffKey}·{patientKey} 키로 말하려면 이 창을 한 번 클릭하세요.
            </span>
          ) : (
            <span>OpenAI로 전송됩니다. 개인정보는 제외하세요.</span>
          )}
          {!live && <small className="talk-cost" title="음성 번역 $0.034 + 원문 전사 $0.017 별도 과금 가정">음성 번역 · 분당 약 $0.051</small>}
        </div>
        <div className="speakers">
          {mic("staff")}
          {mic("patient")}
        </div>
        <div className="talk-compose">
          <div className="select">
            <select
              aria-label="입력 문장의 언어"
              value={author}
              onChange={(e) => setAuthor(e.target.value as Speaker)}
            >
              <option value="auto">자동 감지</option>
              <option value="staff">한국어</option>
              <option value="patient">{other.native}</option>
            </select>
            <ChevronDown />
          </div>
          <textarea
            ref={field}
            rows={1}
            maxLength={4000}
            aria-label="번역할 메시지"
            placeholder={"메시지 입력  /  " + other.placeholder}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing || e.keyCode === 229) return;
              e.preventDefault();
              if (!e.repeat) send();
            }}
          />
          <button
            type="button"
            className="send"
            aria-label="메시지 번역"
            title="Enter로 번역 · Shift + Enter로 줄바꿈"
            disabled={!enabled || busy || !draft.trim()}
            onClick={send}
          >
            <ArrowUp size={20} />
          </button>
        </div>
      </div>
    </div>
  );
}
