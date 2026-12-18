import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Estimate = { seconds: number; usd: number };
type Summary = {
  today: Estimate;
  week: Estimate;
  month: Estimate;
  warning: boolean;
};

const periods = [
  ["today", "오늘"],
  ["week", "이번 주"],
  ["month", "이번 달"],
] as const;

function duration(seconds: number) {
  if (seconds > 0 && seconds < 1) return "1초 미만";
  const total = Math.floor(seconds);
  const minutes = Math.floor(total / 60);
  if (minutes === 0) return total + "초";
  if (minutes < 60) {
    return minutes + "분" + (total % 60 ? " " + (total % 60) + "초" : "");
  }
  return Math.floor(minutes / 60) + "시간" + (minutes % 60 ? " " + (minutes % 60) + "분" : "");
}

function dollars(usd: number) {
  if (!usd) return "$0.00";
  return usd < 0.001 ? "$0.001 미만" : "$" + usd.toFixed(3);
}

export function UsageSummary() {
  const [usage, setUsage] = useState<Summary | null>();
  useEffect(() => {
    let request = 0;
    async function refresh() {
      const id = ++request;
      const summary = await invoke<Summary>("usage_summary").catch(() => null);
      if (id === request) setUsage(summary);
    }
    // The settings window stays mounted while VoiceType is in the tray.
    const unlisten = listen("usage-changed", refresh).catch(() => null);
    void unlisten.then(refresh);
    window.addEventListener("focus", refresh);
    let timer: number;
    function nextDay() {
      const midnight = new Date().setHours(24, 0, 0, 0);
      timer = window.setTimeout(() => {
        void refresh();
        nextDay();
      }, midnight - Date.now());
    }
    nextDay();
    return () => {
      ++request;
      void unlisten.then((off) => off?.());
      window.removeEventListener("focus", refresh);
      window.clearTimeout(timer);
    };
  }, []);

  return (
    <section className="usage" aria-label="API 크레딧 예상 사용량">
      <div className="usage-title">
        <strong>API 크레딧 예상 사용량</strong>
        <span>이 PC의 VoiceType 기준 · USD</span>
      </div>
      {usage ? (
        <dl>
          {periods.map(([key, label]) => (
            <div key={key}>
              <dt>{label}</dt>
              <dd>
                <strong>{dollars(usage[key].usd)}</strong>
                <span>{duration(usage[key].seconds)}</span>
              </dd>
            </div>
          ))}
        </dl>
      ) : (
        <p>{usage === null ? "사용량을 불러올 수 없습니다." : "사용량을 불러오는 중…"}</p>
      )}
      {usage?.warning && (
        <p className="error">
          사용량 파일을 읽거나 저장하지 못해 일부 내역이 빠질 수 있습니다.
        </p>
      )}
    </section>
  );
}
