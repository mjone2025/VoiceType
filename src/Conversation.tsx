import { useEffect, useEffectEvent, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ArrowUp, ChevronDown, Languages, Mic, Square, Trash2 } from "lucide-react";

// The other person's language, with a notice they can read themselves.
export const languages: Record<
  string,
  { label: string; native: string; stop: string; draft: string; placeholder: string; guide: string; notice: string }
> = {
  en: {
    native: "English", stop: "Stop", draft: "Draft", placeholder: "Type a message",
    guide: "Tap English to speak. Tap again to finish.",
    label: "영어 (English)",
    notice: "This is an AI translation and may contain errors.",
  },
  zh: {
    native: "中文", stop: "结束", draft: "暂译", placeholder: "输入消息",
    guide: "点击中文按钮开始说话，再点一次结束。", label: "중국어 (中文)", notice: "这是AI翻译，可能有误。" },
  ja: {
    native: "日本語", stop: "終了", draft: "仮訳", placeholder: "メッセージを入力",
    guide: "日本語のボタンを押して話し、もう一度押すと終了します。",
    label: "일본어 (日本語)",
    notice: "AIによる翻訳のため、誤りが含まれる場合があります。",
  },
  vi: {
    native: "Tiếng Việt", stop: "Dừng", draft: "Bản tạm", placeholder: "Nhập tin nhắn",
    guide: "Nhấn Tiếng Việt để nói. Nhấn lần nữa để kết thúc.",
    label: "베트남어 (Tiếng Việt)",
    notice: "Đây là bản dịch bằng AI và có thể có sai sót.",
  },
  ru: {
    native: "Русский", stop: "Стоп", draft: "Черновик", placeholder: "Введите сообщение",
    guide: "Нажмите «Русский», чтобы говорить. Нажмите ещё раз, чтобы закончить.",
    label: "러시아어 (Русский)",
    notice: "Это перевод, выполненный ИИ. В нём возможны ошибки.",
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
type Status = { phase: "live" | "working" | "note"; text: string; speaker?: Speaker };
type Translation = { shortcut: string; language: string };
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

function Bubble({ turn }: { turn: Turn }) {
  const staff = turn.from === "ko";
  const interim = turn.phase === "listening" || turn.phase === "finishing";
  const language = languages[staff ? turn.to : turn.from] ?? languages.en;
  return (
    <li className={staff ? "ours" : "theirs"} aria-busy={interim}>
      <div className="turn-label">
        <span className="speaker-name">{staff ? "진료실" : "환자"}</span>
        {interim && (
          <span className="interim">
            {turn.phase === "finishing" ? "마무리 중" : "임시 번역"} · {language.draft}
          </span>
        )}
      </div>
      {turn.source && <p className="said" lang={turn.from}>{turn.source}</p>}
      {turn.failed ? (
        <p className="means error">{turn.failed}</p>
      ) : turn.translation ? (
        <p className="means" lang={turn.to}>{turn.translation}</p>
      ) : (
        <p className="means pending">
          {turn.phase === "listening" && !turn.source ? "듣고 있어요…" : "번역 중…"}
        </p>
      )}
    </li>
  );
}

// This listener only runs inside the focused conversation WebView.
// Keep the physical side until release. A chord, click, scroll, or leaving
// the window cancels the tap without suppressing normal keyboard actions.
function watchCtrl(tap: (side: Speaker) => void, show: (side: Speaker | null) => void) {
  let held: Speaker | null = null;
  let pointer = false;
  const reset = () => {
    held = null;
    show(null);
  };
  const side = (e: KeyboardEvent) => {
    // ControlRight is also sent by Korean layouts that map the key to Hanja.
    if (e.code === "ControlRight" || (e.key === "Control" && e.location === 2)) return "patient";
    if (e.code === "ControlLeft" || (e.key === "Control" && e.location === 1)) return "staff";
    return null;
  };
  const down = (e: KeyboardEvent) => {
    const key = side(e);
    if (e.repeat && key && held === key) return;
    if (!key || pointer || held || e.repeat || e.shiftKey || e.metaKey || e.altKey) {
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
    if (key && key === side(e) && !e.altKey && !e.metaKey && !e.shiftKey) tap(key);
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
  const submitting = useRef(false);
  const field = useRef<HTMLTextAreaElement>(null);
  const end = useRef<HTMLLIElement>(null);
  const other = languages[use.language] ?? languages.en;
  const live = status.phase === "live";
  const busy = live || status.phase === "working" || pending;
  const enabled = !!use.shortcut;

  function clear() {
    setTurns([]);
    setDraft("");
    setAuthor("auto");
    setError("");
    setStatus({ phase: "note", text: "" });
  }

  async function submit(command: string, args: Record<string, unknown>) {
    if (submitting.current) return;
    submitting.current = true;
    setPending(true);
    setError("");
    try {
      await invoke(command, args);
      if (command === "translate_text") {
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
    if (!enabled || (busy && !(live && active === speaker))) return;
    void submit("conversation_mic", { speaker, stop: live });
  }

  function send() {
    if (enabled && !busy && draft.trim()) {
      void submit("translate_text", { text: draft, speaker: author });
    }
  }

  const tap = useEffectEvent((speaker: Speaker) => {
    speak(speaker);
  });

  useEffect(() => {
    const unwatch = watchCtrl(tap, setHeld);
    const events = [
      listen<Status>("status", (e) => {
        const next = e.payload;
        if (next.speaker) setActive(next.speaker);
        if (next.phase === "live" && !next.text) level(Array(12).fill(0));
        if (next.phase === "note") setActive("auto");
        setError("");
        setStatus(next);
      }),
      listen<number>("meter", (e) => level((prev) => [...prev.slice(1), e.payload])),
      listen<TurnEvent>("turn", (e) => setTurns((all) => updateTurns(all, e.payload))),
      listen<Translation>("translation-changed", (e) => setUse(e.payload)),
      listen("clear", clear),
    ];
    void Promise.all(events).then(() => invoke<Translation>("translation")).then(setUse);
    return () => {
      unwatch();
      events.forEach((p) => void p.then((unlisten) => unlisten()));
    };
  }, []);

  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
  }, [turns, status.phase]);

  function mic(side: "staff" | "patient") {
    const staff = side === "staff";
    const recording = live && active === side;
    const title = staff ? "진료실" : "환자";
    const shortcut = staff ? "왼쪽 Ctrl" : "오른쪽 Ctrl";
    const language = staff ? "한국어" : other.native;
    return (
      <button
        type="button"
        className={`speaker ${side}`}
        disabled={!enabled || (busy && !recording) || pending}
        aria-pressed={recording}
        data-held={held === side}
        aria-label={`${title} ${language} ${recording ? "말하기 종료" : "말하기"} · ${shortcut}`}
        title={`${shortcut}을 한 번 눌러 시작하고 다시 눌러 마칩니다.`}
        onClick={() => speak(side)}
      >
        {recording ? <Square fill="currentColor" size={17} /> : <Mic size={19} />}
        <span>{title} <b>{recording ? (staff ? "마치기" : other.stop) : language}</b></span>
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
    <div className="talk">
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
        <button
          type="button"
          className="icon"
          aria-label="대화 지우기"
          title="대화 지우기"
          disabled={(!turns.length && !draft) || busy}
          onClick={() => {
            clear();
            void invoke("clear_translations");
          }}
        >
          <Trash2 />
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
                <strong>말할 쪽의 버튼이나 Ctrl을 누르세요.</strong>
                <span>말하는 동안 번역이 표시됩니다. 같은 쪽을 다시 눌러 마치세요.</span>
                <span lang={use.language}>{other.guide}</span>
              </>
            ) : <span>설정에서 받아쓰기와 대화 번역을 켜세요.</span>}
          </li>
        )}
        {turns.map((turn) => <Bubble key={turn.id} turn={turn} />)}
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
                <span>{active === "staff" ? `진료실 · 한국어 → ${other.native}` :
                  active === "patient" ? `환자 · ${other.native} → 한국어` :
                  Array.from(status.text).slice(-80).join("") || "듣고 있어요"}</span>
              </span>
              {active === "auto" ? (
                <button className="end-auto" onClick={() => speak("auto")}>번역하기</button>
              ) : (
                <small>다시 눌러 마치기 · Esc 취소</small>
              )}
            </>
          ) : error || status.text ? (
            <span className={error || status.phase === "note" ? "error" : ""}>
              {error || status.text}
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
