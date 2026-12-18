import { useEffect, useRef, useState } from "react";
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
