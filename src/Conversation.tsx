import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ChevronDown, Languages, Trash2 } from "lucide-react";
import { keyLabels } from "./ShortcutPicker";

// The other person's language, with a notice they can read themselves.
export const languages: Record<
  string,
  { label: string; notice: string }
> = {
  en: {
    label: "영어 (English)",
    notice: "This is an AI translation and may contain errors.",
  },
  zh: { label: "중국어 (中文)", notice: "这是AI翻译，可能有误。" },
  ja: {
    label: "일본어 (日本語)",
    notice: "AIによる翻訳のため、誤りが含まれる場合があります。",
  },
  vi: {
    label: "베트남어 (Tiếng Việt)",
    notice: "Đây là bản dịch bằng AI và có thể có sai sót.",
  },
  ru: {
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
  // Why there is no translation.
  failed?: string;
};
type TurnEvent = Partial<Turn> & { id: number };
type Status = { phase: "live" | "working" | "note"; text: string };
type Translation = { shortcut: string; language: string };

// Only the conversation on screen exists. It is never written anywhere.
const SHOWN = 50;

export function Conversation() {
  const [turns, setTurns] = useState<Turn[]>([]);
  const [status, setStatus] = useState<Status>({ phase: "note", text: "" });
  const [bars, level] = useState<number[]>(Array(12).fill(0));
  const [use, setUse] = useState<Translation>({ shortcut: "", language: "en" });
  const [error, setError] = useState("");
  const end = useRef<HTMLLIElement>(null);

  useEffect(() => {
    void invoke<Translation>("translation").then(setUse);
    const events = [
      listen<Status>("status", (e) => {
        const next = e.payload;
        if (next.phase === "live" && !next.text) level(Array(12).fill(0));
        if (next.phase === "note") {
          // The turn has ended. One without a translation was cancelled or failed.
          setTurns((all) =>
            all
              .filter((turn) => turn.translation || turn.failed || next.text)
              .map((turn) =>
                turn.translation || turn.failed
                  ? turn
                  : { ...turn, failed: next.text },
              ),
          );
        }
        setError("");
        setStatus(next);
      }),
      listen<number>("meter", (e) =>
        level((prev) => [...prev.slice(1), e.payload]),
      ),
      listen<TurnEvent>("turn", (e) =>
        setTurns((all) =>
          all.some((turn) => turn.id === e.payload.id)
            ? all.map((turn) =>
                turn.id === e.payload.id ? { ...turn, ...e.payload } : turn,
              )
            : // A translation for a turn that was cleared meanwhile is dropped.
              e.payload.source
              ? [...all, e.payload as Turn].slice(-SHOWN)
              : all,
        ),
      ),
      listen<Translation>("translation-changed", (e) => setUse(e.payload)),
      listen("clear", () => {
        setTurns([]);
        setError("");
        setStatus({ phase: "note", text: "" });
      }),
    ];
    return () => events.forEach((p) => void p.then((unlisten) => unlisten()));
  }, []);
  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
  }, [turns, status]);

  const other = languages[use.language] ?? languages.en;
  const live = status.phase === "live";
  const busy = live || status.phase === "working";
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
          disabled={!turns.length || busy}
          onClick={() => setTurns([])}
        >
          <Trash2 />
        </button>
      </div>
      <p className="talk-notice">
        <span lang={use.language}>{other.notice}</span>
        <span>AI 번역이며 틀릴 수 있습니다. 중요한 내용은 다시 확인하세요.</span>
      </p>
      <ol className="turns" aria-live="polite">
        {!turns.length && (
          <li className="talk-empty">
            {use.shortcut ? (
              <>
                {keyLabels(use.shortcut).map((k) => (
                  <kbd key={k}>{k}</kbd>
                ))}
                <span>
                  단축키를 누르고 말한 뒤 다시 누르면 번역이 여기에 표시됩니다.
                  <br />
                  한국어는 상대 언어로, 그 밖의 말은 한국어로 옮깁니다.
                </span>
              </>
            ) : (
              <span>
                설정에서 받아쓰기를 켜고 번역 단축키를 지정한 뒤 저장하세요.
              </span>
            )}
          </li>
        )}
        {turns.map((turn) => (
          <li key={turn.id} className={turn.from === "ko" ? "ours" : "theirs"}>
            <p className="said" lang={turn.from}>
              {turn.source}
            </p>
            {turn.translation ? (
              <p className="means" lang={turn.to}>
                {turn.translation}
              </p>
            ) : (
              <p className={turn.failed ? "means error" : "means pending"}>
                {turn.failed || "번역 중…"}
              </p>
            )}
          </li>
        ))}
        <li className="talk-end" aria-hidden ref={end} />
      </ol>
      <div className={live ? "talk-foot live" : "talk-foot"} role="status">
        {live ? (
          <>
            <div className="wave">
              {bars.map((h, i) => (
                <i key={i} style={{ height: 4 + Math.sqrt(h) * 29 }} />
              ))}
            </div>
            <span className="heard">
              <span>
                {Array.from(status.text).slice(-80).join("") || "듣고 있어요"}
              </span>
            </span>
            <small>다시 눌러 번역 · Esc 취소</small>
          </>
        ) : (
          <span
            className={
              error || (status.phase === "note" && status.text) ? "error" : ""
            }
          >
            {error ||
              status.text ||
              (use.shortcut
                ? "단축키를 눌러 말하기를 시작하세요. 대화는 저장하지 않고 창을 닫으면 지워집니다."
                : "")}
          </span>
        )}
      </div>
    </div>
  );
}
