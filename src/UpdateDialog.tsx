import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, Check, ChevronRight, Download } from "lucide-react";

const CHECK_INTERVAL = 6 * 60 * 60 * 1000;

type Preview = {
  version: string;
  notes: string[];
  newer: boolean;
  canInstall: boolean;
};

type Props = {
  current: string;
  dirty: boolean;
  busy: boolean;
  installing: boolean;
  setInstalling: (value: boolean) => void;
};

export function UpdateDialog({ current, dirty, busy, installing, setInstalling }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const pending = useRef<Promise<Preview> | null>(null);
  const [release, setRelease] = useState<Preview>();
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState("");

  function latest() {
    pending.current ??= invoke<Preview>("check_update").finally(() => {
      pending.current = null;
    });
    return pending.current;
  }

  useEffect(() => {
    let disposed = false;
    async function refresh() {
      if (dialog.current?.open) return;
      try {
        const result = await latest();
        if (!disposed && !dialog.current?.open) setRelease(result);
      } catch {
        // Background checks must never interrupt dictation. Manual checks show errors.
      }
    }
    void refresh();
    const timer = window.setInterval(refresh, CHECK_INTERVAL);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, []);

  async function check() {
    if (checking || installing || busy) return;
    if (!dialog.current?.open) dialog.current?.showModal();
    setChecking(true);
    setRelease(undefined);
    setError("");
    try {
      setRelease(await latest());
    } catch (reason) {
      setError(typeof reason === "string" ? reason : "업데이트를 확인할 수 없습니다.");
    } finally {
      setChecking(false);
    }
  }

  function showDetails() {
    if (!release?.newer || error) return void check();
    dialog.current?.showModal();
  }

  async function install() {
    if (!release?.canInstall || installing || dirty || busy) return;
    setInstalling(true);
    setError("");
    try {
      await invoke("install_update", { version: release.version });
    } catch (reason) {
      setError(typeof reason === "string" ? reason : "업데이트를 완료하지 못했습니다.");
    } finally {
      setInstalling(false);
    }
  }

  return (
    <>
      <button type="button" className={release?.newer ? "update-check available" : "update-check"}
        disabled={busy || checking || installing} onClick={showDetails} aria-haspopup="dialog">
        {release?.newer ? (
          <>새 버전 v{release.version} <ChevronRight size={13} /></>
        ) : (
          "업데이트 확인"
        )}
      </button>
      <dialog ref={dialog} className="update-dialog" aria-labelledby="update-title"
        onCancel={(event) => { if (installing) event.preventDefault(); }}>
        <h2 id="update-title">VoiceType 업데이트</h2>
        <div aria-live="polite">
          <div className="update-version">
            현재 v{current}
            {release?.newer && <><ArrowRight size={16} /><strong>새 버전 v{release.version}</strong></>}
          </div>
          {checking && <p>최신 버전을 확인하고 있습니다.</p>}
          {release && !release.newer && (
            <p className="update-ok"><Check size={16} />
              {release.version === current ? "최신 버전을 사용하고 있습니다." : "새로 설치할 정식 버전이 없습니다."}
            </p>
          )}
          {release?.newer && (
            <>
              {release.notes.length > 0 && (
                <div className="update-notes">
                  <strong>달라진 점</strong>
                  <ul>{release.notes.map((note, i) => <li key={i}>{note}</li>)}</ul>
                </div>
              )}
              {!release.canInstall ? (
                <p>이 버전은 앱에서 설치할 수 없습니다. 공식 GitHub 릴리스를 확인하세요.</p>
              ) : dirty ? (
                <p>변경한 설정을 먼저 저장한 뒤 다시 시도하세요.</p>
              ) : installing ? (
                <p role="status">설치 파일을 내려받아 서명을 확인합니다. 설치가 끝나면 앱이 다시 열립니다.</p>
              ) : (
                <p>설치 후 앱이 다시 열립니다. API 키와 저장한 설정은 유지됩니다.</p>
              )}
            </>
          )}
        </div>
        {error && <p role="alert" className="error">{error}</p>}
        <div className="update-actions">
          <button type="button" className="update-dismiss" disabled={installing}
            onClick={() => dialog.current?.close()}>{release?.canInstall && !dirty && !error ? "나중에" : "닫기"}</button>
          {error ? (
            <button type="button" onClick={check}>다시 확인</button>
          ) : release?.canInstall && !dirty && (
            <button type="button" disabled={installing || busy} onClick={install}>
              <Download size={16} />{installing ? "업데이트 중…" : "업데이트 후 다시 시작"}
            </button>
          )}
        </div>
      </dialog>
    </>
  );
}
