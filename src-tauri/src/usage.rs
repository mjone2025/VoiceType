use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf, sync::Mutex};
use time::{Date, OffsetDateTime};

pub const PCM_PER_SECOND: usize = 24_000 * 2;
const USD_PER_MINUTE: f64 = 0.017;
// Budget for both realtime interpretation and the optional original captions.
const TRANSLATION_USD_PER_MINUTE: f64 = 0.034 + 0.017;

// Keep only three running totals. No keys, transcripts or individual sessions.
#[derive(Default, Clone, Copy, Serialize, Deserialize)]
struct Period {
    start: i32,
    audio_bytes: u64,
    #[serde(default)]
    translation_bytes: u64,
    correction_nanos: u64,
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
struct Totals {
    today: Period,
    week: Period,
    month: Period,
}

impl Totals {
    fn add(&mut self, date: Date, audio_bytes: u64, correction_nanos: u64) {
        let today = date.to_julian_day();
        let monday = today - i32::from(date.weekday().number_days_from_monday());
        let first = today - i32::from(date.day()) + 1;
        for (period, start) in [
            (&mut self.today, today),
            (&mut self.week, monday),
            (&mut self.month, first),
        ] {
            if period.start != start {
                *period = Period {
                    start,
                    ..Period::default()
                };
            }
            period.audio_bytes = period.audio_bytes.saturating_add(audio_bytes);
            period.correction_nanos = period.correction_nanos.saturating_add(correction_nanos);
        }
    }
}

#[derive(Serialize)]
pub struct Estimate {
    pub seconds: f64,
    pub usd: f64,
}

impl From<Period> for Estimate {
    fn from(period: Period) -> Self {
        let ordinary = period.audio_bytes as f64 / PCM_PER_SECOND as f64;
        let translated = period.translation_bytes as f64 / PCM_PER_SECOND as f64;
        Self {
            seconds: ordinary + translated,
            usd: (ordinary * USD_PER_MINUTE + translated * TRANSLATION_USD_PER_MINUTE) / 60.0
                + period.correction_nanos as f64 / 1e9,
        }
    }
}

#[derive(Serialize)]
pub struct Summary {
    today: Estimate,
    week: Estimate,
    month: Estimate,
    warning: bool,
}

fn local_date() -> Date {
    OffsetDateTime::now_local()
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .date()
}

#[derive(Default)]
pub struct Usage {
    file: Option<PathBuf>,
    totals: Totals,
    dirty: bool,
    warning: bool,
}

impl Usage {
    #[cfg(test)]
    pub fn today_estimate(&self) -> Estimate {
        self.totals.today.into()
    }

    pub fn load(directory: Option<PathBuf>) -> Self {
        let file = directory.map(|dir| dir.join("usage.json"));
        if let Some(path) = &file {
            match fs::read(path) {
                Ok(bytes) => {
                    if let Ok(totals) = serde_json::from_slice(&bytes) {
                        return Self {
                            file,
                            totals,
                            ..Self::default()
                        };
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Self {
                        file,
                        ..Self::default()
                    };
                }
                Err(_) => {}
            }
        }
        // Preserve unreadable counters and continue in memory.
        Self {
            warning: true,
            ..Self::default()
        }
    }

    pub fn audio(&mut self, bytes: usize) {
        self.totals.add(local_date(), bytes as u64, 0);
        self.dirty = true;
    }

    pub fn translated_audio(&mut self, bytes: usize) {
        let totals = &mut self.totals;
        totals.add(local_date(), 0, 0);
        for period in [&mut totals.today, &mut totals.week, &mut totals.month] {
            period.translation_bytes = period.translation_bytes.saturating_add(bytes as u64);
        }
        self.dirty = true;
    }

    pub fn correction(&mut self, input: u64, cached: u64, output: u64) {
        // GPT-6 Luna costs $0.10 / $0.01 cached / $0.50 per million tokens.
        let cached = cached.min(input);
        let nanos = (input - cached)
            .saturating_mul(100)
            .saturating_add(cached.saturating_mul(10))
            .saturating_add(output.saturating_mul(500));
        self.totals.add(local_date(), 0, nanos);
        self.dirty = true;
    }

    pub fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        let Some(path) = &self.file else { return };
        let tmp = path.with_extension("tmp");
        let saved = fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| fs::write(&tmp, serde_json::to_vec(&self.totals)?))
            .and_then(|_| fs::rename(&tmp, path));
        self.warning = saved.is_err();
        self.dirty = self.warning;
    }

    fn summary(&self, date: Date) -> Summary {
        let mut totals = self.totals;
        totals.add(date, 0, 0);
        Summary {
            today: totals.today.into(),
            week: totals.week.into(),
            month: totals.month.into(),
            warning: self.warning,
        }
    }
}

pub type Meter = Mutex<Usage>;

#[tauri::command]
pub fn usage_summary(meter: tauri::State<'_, Meter>) -> Summary {
    meter.lock().unwrap().summary(local_date())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    #[test]
    fn guide_example_and_cached_input() {
        let mut usage = Usage::default();
        usage.audio(180 * PCM_PER_SECOND);
        assert!((usage.today_estimate().usd - 0.051).abs() < 1e-10);
        usage.correction(1500, 0, 1000);
        assert!((usage.today_estimate().usd - 0.05165).abs() < 1e-10);
        usage.correction(1500, 1000, 1000);
        assert!((usage.today_estimate().usd - 0.05221).abs() < 1e-10);
    }

    #[test]
    fn realtime_translation_counts_time_once_and_reads_old_files() {
        let old: Period =
            serde_json::from_str(r#"{"start":0,"audio_bytes":48000,"correction_nanos":0}"#)
                .unwrap();
        assert_eq!(old.translation_bytes, 0);
        let mut meter = Usage::default();
        meter.audio(60 * PCM_PER_SECOND);
        meter.translated_audio(60 * PCM_PER_SECOND);
        let summary = meter.summary(local_date());
        for period in [summary.today, summary.week, summary.month] {
            assert_eq!(period.seconds, 120.0);
            assert!((period.usd - 0.068).abs() < 1e-10);
        }
    }

    #[test]
    fn new_day_month_and_week_reset_independently() {
        let mut usage = Usage::default();
        let dec31 = Date::from_calendar_date(2026, Month::December, 31).unwrap();
        let jan1 = dec31.next_day().unwrap();
        let monday = Date::from_calendar_date(2027, Month::January, 4).unwrap();
        usage.totals.add(dec31, PCM_PER_SECOND as u64, 0);
        let new_year = usage.summary(jan1);
        assert_eq!(new_year.today.usd, 0.0);
        assert_eq!(new_year.week.seconds, 1.0);
        assert_eq!(new_year.month.seconds, 0.0);
        usage.totals.add(jan1, PCM_PER_SECOND as u64 * 3, 0);
        assert_eq!(usage.summary(jan1).week.seconds, 4.0);
        let next_week = usage.summary(monday);
        assert_eq!(next_week.today.seconds, 0.0);
        assert_eq!(next_week.week.usd, 0.0);
        assert_eq!(next_week.month.seconds, 3.0);
    }

    #[test]
    fn counters_survive_restart_and_corrupt_files_are_preserved() {
        let dir = std::env::temp_dir().join(format!(
            "voicetype-usage-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let file = dir.join("usage.json");
        let mut usage = Usage::load(Some(dir.clone()));
        usage.audio(PCM_PER_SECOND);
        usage.flush();
        usage.correction(100, 0, 100);
        usage.flush();
        let restored = Usage::load(Some(dir.clone()));
        assert!(!restored.warning);
        assert_eq!(restored.today_estimate().seconds, 1.0);
        assert_eq!(restored.totals.today.correction_nanos, 60_000);
        fs::write(&file, b"bad").unwrap();
        let mut broken = Usage::load(Some(dir.clone()));
        broken.audio(PCM_PER_SECOND);
        broken.flush();
        assert!(broken.warning);
        assert_eq!(fs::read(&file).unwrap(), b"bad");
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
