//! One WebSocket per spoken turn. No playback, model prompts, or retained audio.
use crate::{
    openai::{self, send, Endpoint},
    usage::{Meter, PCM_PER_SECOND},
    Result,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::mpsc,
    time::{interval, sleep, Duration, Instant},
};
use tokio_tungstenite::{tungstenite::Message, WebSocketStream};

const FRAME: usize = PCM_PER_SECOND / 5;
const FRAME_TIME: Duration = Duration::from_millis(200);
// The original is written down in real time, a little behind the audio, and
// closing the session drops the words that are still missing. A second of
// silence at the pace of live audio lets it finish. Sent at once, it does not.
const TAIL_FRAMES: u32 = 5;
const CONFIG: &str = "실시간 번역을 시작하지 못했습니다. 모델 접근 권한과 언어를 확인하세요.";
const INTERRUPTED: &str = "번역 연결이 끊겼습니다. 다시 말해 주세요.";
const TIMEOUT: &str = "번역을 마무리하지 못했습니다. 다시 말해 주세요.";
const EMPTY: &str = "번역 결과가 없습니다. 선택한 언어와 말한 언어를 확인하세요.";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Caption<'a> {
    Original(&'a str),
    Translation(&'a str),
}

pub async fn stream(
    key: &str,
    target: &str,
    audio: mpsc::Receiver<Vec<u8>>,
    meter: &Meter,
    caption: impl FnMut(Caption<'_>),
) -> Result<()> {
    let ws = openai::connect(key, Endpoint::Translate).await?;
    exchange(ws, target, audio, meter, caption).await
}

async fn append<S: AsyncRead + AsyncWrite + Unpin>(
    ws: &mut WebSocketStream<S>,
    pcm: &[u8],
    meter: &Meter,
) -> Result<()> {
    send(
        ws,
        json!({"type":"session.input_audio_buffer.append", "audio":STANDARD.encode(pcm)}),
    )
    .await?;
    meter.lock().unwrap().translated_audio(pcm.len());
    Ok(())
}

async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(
    mut ws: WebSocketStream<S>,
    target: &str,
    mut audio: mpsc::Receiver<Vec<u8>>,
    meter: &Meter,
    mut caption: impl FnMut(Caption<'_>),
) -> Result<()> {
    send(
        &mut ws,
        json!({"type":"session.update","session":{"audio":{
            "input":{"transcription":{"model":"gpt-realtime-whisper"}},
            "output":{"language":target}
        }}}),
    )
    .await?;
    // Buffer in the bounded microphone channel until the requested language
    // is active. Sending before the acknowledgement risks the wrong language.
    let mut ready = false;
    let mut closing = false;
    let mut translated = false;
    let mut tail = 0;
    let mut pace = interval(FRAME_TIME);
    let mut buffer = Vec::with_capacity(FRAME);
    let deadline = sleep(Duration::from_secs(8));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline, if !ready || closing => {
                return Err(if closing { TIMEOUT } else { CONFIG });
            }
            frame = audio.recv(), if ready && !closing => {
                if let Some(pcm) = frame {
                    buffer.extend_from_slice(&pcm);
                    while buffer.len() >= FRAME {
                        append(&mut ws, &buffer[..FRAME], meter).await?;
                        buffer.drain(..FRAME);
                    }
                } else {
                    if !buffer.is_empty() {
                        append(&mut ws, &buffer, meter).await?;
                    }
                    // Words may still arrive after the speaker stops.
                    closing = true;
                    tail = TAIL_FRAMES;
                    pace.reset();
                    deadline.as_mut().reset(Instant::now() + Duration::from_secs(15));
                }
            }
            _ = pace.tick(), if tail > 0 => {
                append(&mut ws, &[0; FRAME], meter).await?;
                tail -= 1;
                if tail == 0 {
                    send(&mut ws, json!({"type":"session.close"})).await?;
                }
            }
            message = ws.next() => {
                let data = match message {
                    Some(Ok(Message::Text(data))) => data,
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return Err(INTERRUPTED),
                    _ => continue,
                };
                let event: Value = serde_json::from_str(&data).map_err(|_| INTERRUPTED)?;
                match event["type"].as_str() {
                    Some("session.updated") => {
                        if let Some(confirmed) = event["session"]["audio"]["output"]["language"].as_str() {
                            if confirmed != target { return Err(CONFIG); }
                        }
                        ready = true;
                    }
                    Some("session.input_transcript.delta") if ready => {
                        if let Some(delta) = event["delta"].as_str().filter(|d| !d.is_empty()) {
                            caption(Caption::Original(delta));
                        }
                    }
                    Some("session.output_transcript.delta") if ready => {
                        if let Some(delta) = event["delta"].as_str().filter(|d| !d.is_empty()) {
                            translated |= !delta.trim().is_empty();
                            caption(Caption::Translation(delta));
                        }
                    }
                    Some("session.closed") => {
                        if !closing { return Err(INTERRUPTED); }
                        return if translated { Ok(()) } else { Err(EMPTY) };
                    }
                    Some("error") => return Err(match event["error"]["code"].as_str() {
                        Some("insufficient_quota") => "OpenAI API 잔액을 확인하세요.",
                        Some("rate_limit_exceeded") => "요청이 많습니다. 잠시 후 다시 시도하세요.",
                        _ if !ready => CONFIG,
                        _ => INTERRUPTED,
                    }),
                    // Ignore synthesized audio. The two speakers share a microphone.
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::DuplexStream;
    use tokio_tungstenite::tungstenite::protocol::Role;

    type Socket = WebSocketStream<DuplexStream>;

    async fn pair() -> (Socket, Socket) {
        let (a, b) = tokio::io::duplex(64 * 1024);
        (
            WebSocketStream::from_raw_socket(a, Role::Client, None).await,
            WebSocketStream::from_raw_socket(b, Role::Server, None).await,
        )
    }

    async fn read(ws: &mut Socket) -> Value {
        let message = ws.next().await.unwrap().unwrap();
        serde_json::from_str(message.to_text().unwrap()).unwrap()
    }

    // Everything the microphone and the silence after it sent before the close.
    async fn until_close(ws: &mut Socket) -> Vec<u8> {
        let mut pcm = Vec::new();
        loop {
            let event = read(ws).await;
            if event["type"] == "session.close" {
                return pcm;
            }
            assert_eq!(event["type"], "session.input_audio_buffer.append");
            pcm.extend(STANDARD.decode(event["audio"].as_str().unwrap()).unwrap());
        }
    }

    async fn configure(ws: &mut Socket, language: &str) {
        let event = read(ws).await;
        assert_eq!(event["type"], "session.update");
        let audio = &event["session"]["audio"];
        assert_eq!(
            audio["input"]["transcription"]["model"],
            "gpt-realtime-whisper"
        );
        assert_eq!(audio["output"]["language"], language);
        send(
            ws,
            json!({"type":"session.updated","session":event["session"]}),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn captions_arrive_while_speaking_and_drain_after_release() {
        let (client, mut server) = pair().await;
        let meter = Meter::default();
        let (audio, rx) = mpsc::channel(8);
        let (seen, mut events) = mpsc::unbounded_channel();
        let listen = exchange(client, "en", rx, &meter, |fragment| {
            let data = match fragment {
                Caption::Original(text) => ("ko", text.to_owned()),
                Caption::Translation(text) => ("en", text.to_owned()),
            };
            seen.send(data).unwrap();
        });
        let talk = async {
            configure(&mut server, "en").await;
            for _ in 0..5 {
                audio.send(vec![1; FRAME / 5]).await.unwrap();
            }
            let first = read(&mut server).await;
            assert_eq!(first["type"], "session.input_audio_buffer.append");
            assert_eq!(
                STANDARD.decode(first["audio"].as_str().unwrap()).unwrap(),
                vec![1; FRAME]
            );
            send(
                &mut server,
                json!({"type":"session.input_transcript.delta","delta":"내일"}),
            )
            .await
            .unwrap();
            send(
                &mut server,
                json!({"type":"session.output_audio.delta","delta":"ignored"}),
            )
            .await
            .unwrap();
            send(
                &mut server,
                json!({"type":"session.output_transcript.delta","delta":"Tomorrow"}),
            )
            .await
            .unwrap();
            // This handshake would deadlock if translation waited for microphone end.
            assert_eq!(events.recv().await.unwrap(), ("ko", "내일".into()));
            assert_eq!(events.recv().await.unwrap(), ("en", "Tomorrow".into()));
            audio.send(vec![2; FRAME / 5]).await.unwrap();
            let released = Instant::now();
            drop(audio);
            let end = until_close(&mut server).await;
            assert!(released.elapsed() >= FRAME_TIME * TAIL_FRAMES);
            let (speech, silence) = end.split_at(FRAME / 5);
            assert_eq!(speech, vec![2; FRAME / 5]);
            assert_eq!(silence, vec![0; PCM_PER_SECOND]);
            send(
                &mut server,
                json!({"type":"session.input_transcript.delta","delta":" 오후"}),
            )
            .await
            .unwrap();
            send(
                &mut server,
                json!({"type":"session.output_transcript.delta","delta":" afternoon"}),
            )
            .await
            .unwrap();
            send(&mut server, json!({"type":"session.closed"}))
                .await
                .unwrap();
            assert_eq!(events.recv().await.unwrap(), ("ko", " 오후".into()));
            assert_eq!(events.recv().await.unwrap(), ("en", " afternoon".into()));
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            let (result, _) = tokio::join!(listen, talk);
            assert_eq!(result, Ok(()));
        })
        .await
        .unwrap();
        let total = meter.lock().unwrap().today_estimate();
        assert!((total.seconds - 1.24).abs() < 1e-9);
    }

    #[tokio::test]
    async fn refuses_the_wrong_target_before_sending_audio() {
        let (client, mut server) = pair().await;
        let meter = Meter::default();
        let (tx, rx) = mpsc::channel(1);
        tx.send(vec![0; FRAME]).await.unwrap();
        let fake = async {
            assert_eq!(
                read(&mut server).await["session"]["audio"]["output"]["language"],
                "ko"
            );
            send(
                &mut server,
                json!({"type":"session.updated","session":{"audio":{"output":{"language":"ja"}}}}),
            )
            .await
            .unwrap();
        };
        let (out, _) = tokio::join!(exchange(client, "ko", rx, &meter, |_| panic!()), fake);
        assert_eq!(out, Err(CONFIG));
        assert_eq!(meter.lock().unwrap().today_estimate().seconds, 0.0);
    }

    #[tokio::test]
    async fn partial_output_needs_a_successful_close_and_empty_output_is_an_error() {
        for partial in [true, false] {
            let (client, mut server) = pair().await;
            let (tx, rx) = mpsc::channel(1);
            tx.send(vec![0; FRAME]).await.unwrap();
            drop(tx);
            let meter = Meter::default();
            let fake = async {
                configure(&mut server, "ko").await;
                until_close(&mut server).await;
                if partial {
                    send(
                        &mut server,
                        json!({"type":"session.output_transcript.delta","delta":"미완성"}),
                    )
                    .await
                    .unwrap();
                    server.close(None).await.unwrap();
                } else {
                    send(&mut server, json!({"type":"session.closed"}))
                        .await
                        .unwrap();
                }
            };
            let (out, _) = tokio::join!(exchange(client, "ko", rx, &meter, |_| {}), fake);
            assert_eq!(out, Err(if partial { INTERRUPTED } else { EMPTY }));
        }
    }
}
