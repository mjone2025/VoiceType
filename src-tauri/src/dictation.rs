use crate::{audio, openai, platform, status, Result, Settings, KEY};
use serde_json::json;
use std::{sync::atomic::Ordering, time::Duration};
use tauri::{AppHandle, Emitter};
use tokio::{
    sync::{mpsc, watch},
    time::{sleep, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Recording,
    Finish,
    Interrupted,
    Ready,
    Retry,
    Cancel,
}

pub(super) struct Session {
    action: watch::Sender<Action>,
    down: bool,
}
impl Session {
    pub(super) fn start() -> (Self, watch::Sender<Action>) {
        let action = watch::Sender::new(Action::Recording);
        (
            Self {
                action: action.clone(),
                down: true,
            },
            action,
        )
    }

    pub(super) fn signal(&mut self, esc: bool, pressed: bool) {
        if esc {
            if pressed {
                self.action.send_replace(Action::Cancel);
            }
            return;
        }
        // Only a distinct press after release can stop a toggle recording.
        if self.down == pressed {
            return;
        }
        self.down = pressed;
        if pressed {
            self.action.send_if_modified(|value| {
                *value = match *value {
                    Action::Recording => Action::Finish,
                    Action::Ready => Action::Retry,
                    _ => return false,
                };
                true
            });
        }
    }
}

pub(super) const CANCEL: &str = "취소했습니다.";
const MIC: &str = "마이크 입력이 끊겼습니다.";
fn frame_wait(started: bool) -> Duration {
    // Bluetooth devices can take longer to open. Silence is still a frame.
    Duration::from_secs(if started { 2 } else { 8 })
}

async fn record(
    app: &AppHandle,
    cfg: &Settings,
    mut action: watch::Receiver<Action>,
    tx: mpsc::Sender<Vec<u8>>,
) -> Result<()> {
    let mut mic = audio::start(&cfg.mic)?;
    let mut started = false;
    let mut audible = false;
    let mut meter = Instant::now();
    loop {
        if mic.failed.load(Ordering::Acquire) {
            return Err(MIC);
        }
        tokio::select! {
            biased;
            _ = action.wait_for(|a| *a != Action::Recording) => break,
            frame = mic.frames.recv() => {
                let pcm = frame.ok_or(MIC)?;
                started = true;
                let peak = pcm.as_chunks::<2>().0.iter()
                    .map(|&b| i16::from_le_bytes(b).unsigned_abs()).max().unwrap_or(0);
                audible |= peak > 64;
                if meter.elapsed() >= Duration::from_millis(65) {
                    let _ = app.emit_to("overlay", "meter", ((peak as f32) / 6000.).min(1.));
                    meter = Instant::now();
                }
                tx.try_send(pcm).map_err(|_| "네트워크가 느려 전사를 중단했습니다.")?;
            },
            _ = sleep(frame_wait(started)) => return Err(if started {
                MIC
            } else {
                "마이크가 응답하지 않습니다. 연결을 확인하세요."
            }),
        }
    }
    drop(mic);
    if !audible {
        return Err("목소리가 들리지 않습니다. 마이크를 확인하세요.");
    }
    status(
        app,
        "working",
        if *action.borrow() == Action::Interrupted {
            "입력 위치 변경 · 마이크를 끄고 전사를 마무리하고 있습니다."
        } else {
            "전사 마무리 중"
        },
    );
    Ok(())
}

// The microphone and the decision to type have different lifetimes. When
// focus moves, close the audio channel but let its last turn finish. Never
// start recording again or rebind this session to a different control.
fn interrupt(control: &watch::Sender<Action>) {
    control.send_if_modified(|a| {
        if matches!(*a, Action::Recording | Action::Finish) {
            *a = Action::Interrupted;
            true
        } else {
            false
        }
    });
}

const RECOVERY_TIME: Duration = Duration::from_secs(60);
const EXPIRED: &str = "복구 시간이 지나 전사문을 삭제했습니다.";

async fn wait_for_retry(
    control: &watch::Sender<Action>,
    deadline: Instant,
    mut show: impl FnMut(u64),
) -> Result<()> {
    let mut action = control.subscribe();
    // Never overwrite an explicit cancellation, including one during cleanup.
    if !control.send_if_modified(|a| {
        if *a == Action::Cancel {
            return false;
        }
        *a = Action::Ready;
        true
    }) {
        return Err(CANCEL);
    }
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(EXPIRED);
        }
        show((deadline - now).as_secs_f64().ceil() as u64);
        tokio::select! {
            biased;
            changed = action.wait_for(|a| *a != Action::Ready) => {
                return match changed.as_deref() {
                    Ok(Action::Retry) if Instant::now() < deadline => Ok(()),
                    Ok(Action::Retry) => Err(EXPIRED),
                    _ => Err(CANCEL),
                };
            }
            _ = tokio::time::sleep_until(deadline.min(now + Duration::from_secs(1))) => {}
        }
    }
}

// Only a failure before the first keystroke is retryable. A partial write
// must never cause an automatic replay of the entire text.
async fn deliver(
    control: &watch::Sender<Action>,
    mut modifiers_down: impl FnMut() -> bool,
    mut insert: impl FnMut() -> Result<()>,
    mut show: impl FnMut(&str, u64),
) -> Result<()> {
    let mut deadline = None;
    loop {
        let state = *control.borrow();
        let reason = match state {
            Action::Interrupted => platform::CHANGED,
            Action::Finish | Action::Retry => {
                for _ in 0..40 {
                    if !modifiers_down() {
                        break;
                    }
                    sleep(Duration::from_millis(25)).await;
                }
                if deadline.is_some_and(|end| Instant::now() >= end) {
                    return Err(EXPIRED);
                }
                let state = *control.borrow();
                match state {
                    Action::Cancel => return Err(CANCEL),
                    Action::Interrupted => platform::CHANGED,
                    _ => match insert() {
                        Err(e @ (platform::CHANGED | platform::HELD)) => e,
                        result => return result,
                    },
                }
            }
            _ => return Err(CANCEL),
        };
        let end = *deadline.get_or_insert_with(|| Instant::now() + RECOVERY_TIME);
        let hint = if reason == platform::HELD {
            "보조 키를 놓고 원래 칸에서 단축키를 다시 누르세요."
        } else {
            "원래 입력칸을 다시 클릭하고 단축키를 눌러 복구하세요."
        };
        wait_for_retry(control, end, |seconds| show(hint, seconds)).await?;
    }
}

pub(super) async fn dictate(
    app: &AppHandle,
    cfg: Settings,
    hwnd: usize,
    control: watch::Sender<Action>,
) -> Result<&'static str> {
    let _com = platform::Com::init()?;
    let target = platform::Target::new(hwnd)?;
    let key = platform::key()?.ok_or(KEY)?;
    if *control.borrow() != Action::Recording {
        return Err(CANCEL);
    }
    // 40 seconds of audio can queue while a turn finishes and a new socket opens.
    let (tx, rx) = mpsc::channel(1000);
    let mut cancelled = control.subscribe();
    let work = async {
        let (_, mut text) = tokio::try_join!(
            record(app, &cfg, control.subscribe(), tx),
            openai::live(&key, &cfg.language, rx, |delta| {
                if *control.borrow() == Action::Recording {
                    status(app, "live", delta)
                }
            })
        )?;
        let mut corrected = false;
        if cfg.cleanup && *control.borrow() == Action::Finish {
            status(app, "working", "문장교정 중");
            let mut action = control.subscribe();
            tokio::select! {
                biased;
                _ = action.wait_for(|a| *a != Action::Finish) => {}
                result = openai::cleanup(&key, &cfg, &text) => {
                    if let Some(clean) = result {
                        text = clean;
                        corrected = true;
                    }
                }
            }
        }
        let mut recovered = false;
        deliver(
            &control,
            platform::modifiers_down,
            || {
                target.insert(&text, corrected, || {
                    if *control.borrow() == Action::Cancel || platform::escape_down() {
                        Err(CANCEL)
                    } else {
                        Ok(())
                    }
                })
            },
            |hint, seconds| {
                recovered = true;
                let _ = app.emit_to(
                    "overlay",
                    "status",
                    json!({"phase":"recovery", "text":hint, "seconds":seconds}),
                );
            },
        )
        .await?;
        Ok(if cfg.cleanup && !corrected {
            if recovered {
                "교정 전 원문을 복구했습니다."
            } else {
                "문장교정 실패 · 원문을 입력했습니다."
            }
        } else {
            ""
        })
    };
    tokio::select! {
        biased;
        _ = cancelled.wait_for(|a| *a == Action::Cancel) => Err(CANCEL),
        _ = guard_target(&target, &control) => Err(CANCEL),
        result = work => result
    }
}

async fn guard_target(target: &platform::Target, control: &watch::Sender<Action>) {
    // A plain Esc hotkey will not fire while shortcut modifiers are still held.
    loop {
        for _ in 0..6 {
            sleep(Duration::from_millis(30)).await;
            if platform::escape_down() {
                return;
            }
        }
        let active = matches!(*control.borrow(), Action::Recording | Action::Finish);
        if active && target.check().is_err() {
            interrupt(control);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recording_requires_a_distinct_second_press() {
        let (mut session, control) = Session::start();
        let mut rx = control.subscribe();
        session.signal(false, true);
        session.signal(true, false);
        assert_eq!(*rx.borrow(), Action::Recording);
        session.signal(false, false);
        session.signal(false, false);
        assert_eq!(*rx.borrow(), Action::Recording);
        session.signal(false, true);
        assert_eq!(*rx.borrow_and_update(), Action::Finish);
        session.signal(false, false);
        session.signal(false, true);
        assert!(!rx.has_changed().unwrap());
    }
    #[test]
    fn cancellation_wins_before_and_after_finish() {
        for early in [true, false] {
            let (mut session, rx) = Session::start();
            if early {
                session.signal(true, true);
            }
            session.signal(false, false);
            session.signal(false, true);
            if !early {
                assert_eq!(*rx.borrow(), Action::Finish);
                session.signal(true, true);
            }
            session.signal(true, false);
            session.signal(false, false);
            session.signal(false, true);
            assert_eq!(*rx.borrow(), Action::Cancel);
        }
    }

    #[test]
    fn startup_allows_slow_devices_but_running_streams_fail_fast() {
        assert_eq!(frame_wait(false), Duration::from_secs(8));
        assert_eq!(frame_wait(true), Duration::from_secs(2));
    }

    #[tokio::test]
    async fn losing_focus_stops_capture_and_requires_a_fresh_press() {
        let (mut session, control) = Session::start();
        let mut capture = control.subscribe();
        interrupt(&control);
        assert_eq!(
            *capture.wait_for(|a| *a != Action::Recording).await.unwrap(),
            Action::Interrupted
        );
        // Even a stop press while finalizing cannot authorize recovery.
        session.signal(false, false);
        session.signal(false, true);
        assert_eq!(*control.borrow(), Action::Interrupted);
        let mut writes = 0;
        let result = deliver(
            &control,
            || false,
            || {
                writes += 1;
                assert_eq!(*control.borrow(), Action::Retry);
                Ok(())
            },
            |_, _| {
                session.signal(false, true);
                assert_eq!(*control.borrow(), Action::Ready);
                session.signal(false, false);
                session.signal(false, true);
            },
        )
        .await;
        assert_eq!(result, Ok(()));
        assert_eq!(writes, 1);
    }

    #[tokio::test]
    async fn retries_recheck_the_target_and_never_replay_partial_input() {
        let (mut session, control) = Session::start();
        session.signal(false, false);
        session.signal(false, true);
        let mut results = [
            Err(platform::CHANGED),
            Err(platform::CHANGED),
            Err("partial"),
        ]
        .into_iter();
        let mut offers = 0;
        let result = deliver(
            &control,
            || false,
            || results.next().unwrap(),
            |_, _| {
                offers += 1;
                session.signal(false, false);
                session.signal(false, true);
            },
        )
        .await;
        assert_eq!(result, Err("partial"));
        assert_eq!(offers, 2);
    }

    #[tokio::test]
    async fn explicit_cancel_is_terminal_before_and_during_recovery() {
        for early in [true, false] {
            let (mut session, control) = Session::start();
            interrupt(&control);
            if early {
                session.signal(true, true);
            }
            let result = deliver(
                &control,
                || false,
                || panic!("unexpected input"),
                |_, _| {
                    assert!(!early);
                    session.signal(true, true);
                    session.signal(false, false);
                    session.signal(false, true);
                },
            )
            .await;
            assert_eq!(result, Err(CANCEL));
            assert_eq!(*control.borrow(), Action::Cancel);
        }
    }

    #[tokio::test]
    async fn recovery_expires_even_when_the_user_does_nothing() {
        let (_, control) = Session::start();
        interrupt(&control);
        assert_eq!(
            wait_for_retry(&control, Instant::now() + Duration::from_millis(10), |_| {}).await,
            Err(EXPIRED)
        );
    }

    #[tokio::test]
    async fn interruption_during_modifier_wait_prevents_the_first_write() {
        let (mut session, control) = Session::start();
        session.signal(false, false);
        session.signal(false, true);
        let result = deliver(
            &control,
            || {
                interrupt(&control);
                false
            },
            || panic!("unexpected input"),
            |_, _| session.signal(true, true),
        )
        .await;
        assert_eq!(result, Err(CANCEL));
    }

    #[tokio::test]
    async fn normal_finish_inserts_once_without_offering_recovery() {
        let (mut session, control) = Session::start();
        session.signal(false, false);
        session.signal(false, true);
        let mut writes = 0;
        let result = deliver(
            &control,
            || false,
            || {
                writes += 1;
                Ok(())
            },
            |_, _| panic!("unexpected recovery"),
        )
        .await;
        assert_eq!(result, Ok(()));
        assert_eq!(writes, 1);
    }

    #[tokio::test]
    async fn a_held_modifier_has_a_specific_prompt_and_requires_confirmation() {
        let (mut session, control) = Session::start();
        session.signal(false, false);
        session.signal(false, true);
        let mut tries = [Err(platform::HELD), Ok(())].into_iter();
        let mut offers = 0;
        let result = deliver(
            &control,
            || false,
            || tries.next().unwrap(),
            |hint, _| {
                assert!(hint.contains("보조 키"));
                offers += 1;
                session.signal(false, false);
                session.signal(false, true);
            },
        )
        .await;
        assert_eq!(result, Ok(()));
        assert_eq!(offers, 1);
    }
}
