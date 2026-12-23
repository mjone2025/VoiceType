use crate::{platform, Result};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    BufferSize, SampleFormat, Stream, StreamConfig,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::sync::mpsc;

pub fn devices() -> Vec<String> {
    cpal::default_host()
        .input_devices()
        .map(|ds| ds.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

// Integrate fractional source frames over each 24 kHz output interval.
// The remainder survives callback boundaries, including 44.1 kHz devices.
struct Mono {
    rate: u32,
    filled: u32,
    sum: f64,
}
impl Mono {
    fn push(&mut self, value: f32, output: &mut Vec<u8>) {
        let mut left = 24000;
        while left > 0 {
            let take = left.min(self.rate - self.filled);
            self.sum += value as f64 * take as f64;
            self.filled += take;
            left -= take;
            if self.filled == self.rate {
                let sample = (self.sum / self.rate as f64 * 32768.).round() as i16;
                output.extend(sample.to_le_bytes());
                self.sum = 0.;
                self.filled = 0;
            }
        }
    }
}

pub struct Microphone {
    _stream: Stream,
    pub failed: Arc<AtomicBool>,
    pub frames: mpsc::Receiver<Vec<u8>>,
}

pub fn start(name: &str) -> Result<Microphone> {
    let host = cpal::default_host();
    let device = if name.is_empty() {
        host.default_input_device()
    } else {
        host.input_devices()
            .ok()
            .and_then(|mut ds| ds.find(|d| d.name().ok().as_deref() == Some(name)))
    }
    .ok_or("마이크를 찾지 못했습니다. 입력 장치를 확인하세요.")?;
    let default = device
        .default_input_config()
        .map_err(|_| "마이크 설정을 확인하세요.")?;
    let mut cfg = default.config();
    // The default holds only about 20 ms, so a busy PC can lose parts of words.
    // With 100 ms the sound still arrives as early, every 10 ms.
    cfg.buffer_size = BufferSize::Fixed(cfg.sample_rate.0 / 10);
    match default.sample_format() {
        SampleFormat::F32 => open::<f32>(&device, cfg),
        SampleFormat::I16 => open::<i16>(&device, cfg),
        SampleFormat::U16 => open::<u16>(&device, cfg),
        SampleFormat::I32 => open::<i32>(&device, cfg),
        _ => Err("이 마이크의 오디오 형식은 지원하지 않습니다."),
    }
}
fn open<T: cpal::SizedSample + cpal::Sample>(
    device: &cpal::Device,
    cfg: StreamConfig,
) -> Result<Microphone>
where
    f32: cpal::FromSample<T>,
{
    let (tx, frames) = mpsc::channel(256);
    let failed = Arc::new(AtomicBool::new(false));
    let (overflow, error) = (failed.clone(), failed.clone());
    let channels = cfg.channels as usize;
    let mut mono = Mono {
        rate: cfg.sample_rate.0,
        filled: 0,
        sum: 0.,
    };
    let mut buf = Vec::with_capacity(1920);
    let mut raised = false;
    let stream = device
        .build_input_stream(
            &cfg,
            move |data: &[T], _| {
                if !std::mem::replace(&mut raised, true) {
                    platform::raise_thread_priority();
                }
                for frame in data.chunks_exact(channels) {
                    let v =
                        frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / channels as f32;
                    mono.push(v, &mut buf);
                    if buf.len() >= 1920
                        && tx
                            .try_send(std::mem::replace(&mut buf, Vec::with_capacity(1920)))
                            .is_err()
                    {
                        overflow.store(true, Ordering::Release);
                        break;
                    }
                }
            },
            move |_| error.store(true, Ordering::Release),
            None,
        )
        .map_err(|_| "Windows에서 마이크 사용 권한을 확인하세요.")?;
    stream.play().map_err(|_| "마이크를 시작할 수 없습니다.")?;
    Ok(Microphone {
        _stream: stream,
        failed,
        frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pcm_duration_and_amplitude() {
        for rate in [16000, 44100, 48000, 96000] {
            let mut m = Mono {
                rate,
                filled: 0,
                sum: 0.,
            };
            let mut buf = vec![];
            for _ in 0..rate {
                m.push(-0.5, &mut buf);
            }
            assert_eq!(buf.len(), 48000);
            assert!(buf.as_chunks::<2>().0.iter().all(|s| *s == [0, 192]));
        }
    }
}
