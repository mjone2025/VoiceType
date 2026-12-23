import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { AudioLines } from "lucide-react";

type Status =
  | { phase: "live" | "working" | "note"; text: string }
  // A transcript is kept in memory for this many more seconds.
  | { phase: "kept"; text: string; seconds: number };

export function Overlay() {
  const [s, update] = useState<Status>({ phase: "note", text: "" });
  const [bars, level] = useState<number[]>(Array(12).fill(0));
  const [seconds, tick] = useState(0);
  // A microphone can need seconds to start. Its first level shows that it is on.
  const [hearing, setHearing] = useState(false);
  useEffect(() => {
    const events = [
      listen<Status>("status", (e) => {
        if (e.payload.phase === "live" && !e.payload.text) {
          setHearing(false);
          tick(0);
          level(Array(12).fill(0));
        }
        update(e.payload);
      }),
      listen<number>("meter", (e) => {
        setHearing(true);
        level((prev) => [...prev.slice(1), e.payload]);
      }),
    ];
    return () => events.forEach((p) => void p.then((unlisten) => unlisten()));
  }, []);
  const live = s.phase === "live";
  useEffect(() => {
    if (!live || !hearing) return;
    const start = performance.now();
    const timer = setInterval(
      () => tick(Math.floor((performance.now() - start) / 1000)),
      1000,
    );
    return () => clearInterval(timer);
  }, [live, hearing]);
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
        {live && !hearing ? (
          <span className="waking">마이크를 켜는 중입니다</span>
        ) : (
          <span>
            {live ? Array.from(s.text).slice(-60).join("") || "듣고 있어요" : s.text}
          </span>
        )}
      </div>
      {s.phase === "kept" && (
        <small>
          {s.seconds}초 보관 · Esc 삭제
          <br />
          <strong>단축키로 입력</strong>
        </small>
      )}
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
