//! Benchmark and run report formatting.
//!
//! The numbers are computed by the engine; this module only turns them into
//! stable human/JSON/CSV output so benchmark results can be compared between
//! runs and machines.

use std::fmt;

/// Result of one benchmark repetition (or of a `run`).
#[derive(Debug, Clone, PartialEq)]
pub struct RunReport {
    /// Input/scenario label.
    pub label: String,
    /// Simulated ticks.
    pub ticks: u64,
    /// Population at the start of the measured run.
    pub bibites_start: usize,
    /// Population at the end.
    pub bibites_end: usize,
    /// Wall-clock seconds.
    pub wall_secs: f64,
    /// Simulated seconds (`ticks * dt`).
    pub sim_secs: f64,
    /// Worker threads used (0 = serial).
    pub threads: usize,
    /// Peak resident bytes, if known.
    pub peak_bytes: Option<u64>,
    /// Deterministic world-state fingerprint after the run (FNV-1a over entity
    /// state), for same-seed determinism checks and CI.
    pub state_fingerprint: Option<u64>,
    /// What only `bench` measures (SPEC-037 D3); `None` for a `run`.
    pub detail: Option<BenchDetail>,
}

/// The per-tick and per-phase numbers of one benchmark repetition.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchDetail {
    /// Pellets in the world at the end.
    pub pellets_end: usize,
    /// Eggs in the world at the end.
    pub eggs_end: usize,
    /// How long the ticks took, one by one.
    pub tick_times: Option<TickTimes>,
    /// Mean milliseconds per tick of every phase, in `Phase::ALL` order.
    pub phase_ms: Vec<(&'static str, f64)>,
    /// Mean milliseconds per tick of every stage, keyed `phase/stage`, in `Stage::ALL` order.
    pub stage_ms: Vec<(String, f64)>,
}

/// The spread of the tick durations of a run, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickTimes {
    /// Mean.
    pub mean_ms: f64,
    /// Median (nearest rank).
    pub p50_ms: f64,
    /// 95th percentile (nearest rank).
    pub p95_ms: f64,
    /// 99th percentile (nearest rank).
    pub p99_ms: f64,
    /// Longest tick.
    pub max_ms: f64,
}

impl TickTimes {
    /// The spread of `nanos` (one duration per tick, in nanoseconds); `None` when there are none.
    #[must_use]
    pub fn from_nanos(nanos: &[u64]) -> Option<Self> {
        if nanos.is_empty() {
            return None;
        }
        let mut sorted = nanos.to_vec();
        sorted.sort_unstable();
        let ms = |value: u64| value as f64 / 1e6;
        // Nearest rank: the smallest value with at least `p` of the samples at or below it.
        let rank = |p: f64| {
            let index = (p * sorted.len() as f64).ceil() as usize;
            ms(sorted[index.clamp(1, sorted.len()) - 1])
        };
        let total: u128 = sorted.iter().map(|&value| u128::from(value)).sum();
        Some(Self {
            mean_ms: total as f64 / sorted.len() as f64 / 1e6,
            p50_ms: rank(0.50),
            p95_ms: rank(0.95),
            p99_ms: rank(0.99),
            max_ms: ms(sorted[sorted.len() - 1]),
        })
    }

    /// One-line human-readable summary.
    #[must_use]
    pub fn summary(self) -> String {
        format!(
            "tick ms: mean {:.3}, p50 {:.3}, p95 {:.3}, p99 {:.3}, max {:.3}",
            self.mean_ms, self.p50_ms, self.p95_ms, self.p99_ms, self.max_ms
        )
    }
}

/// Mean and sample standard deviation of `values` (the deviation is 0 with fewer than two); `None` when there are none.
#[must_use]
pub fn mean_and_deviation(values: &[f64]) -> Option<(f64, f64)> {
    if values.is_empty() {
        return None;
    }
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    if values.len() < 2 {
        return Some((mean, 0.0));
    }
    let squares: f64 = values.iter().map(|value| (value - mean).powi(2)).sum();
    Some((mean, (squares / (n - 1.0)).sqrt()))
}

/// The spread of the ticks per second of the repetitions of a `bench`: what a change has to beat to count (SPEC-037 D5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RepeatSpread {
    /// Repetitions.
    pub repeat: usize,
    /// Mean ticks per second.
    pub tps_mean: f64,
    /// Sample standard deviation of the ticks per second.
    pub tps_deviation: f64,
}

impl RepeatSpread {
    /// The spread of `reports`; `None` with fewer than two.
    #[must_use]
    pub fn of(reports: &[RunReport]) -> Option<Self> {
        if reports.len() < 2 {
            return None;
        }
        let tps: Vec<f64> = reports.iter().map(RunReport::ticks_per_second).collect();
        let (tps_mean, tps_deviation) = mean_and_deviation(&tps)?;
        Some(Self {
            repeat: reports.len(),
            tps_mean,
            tps_deviation,
        })
    }

    /// The deviation as a percentage of the mean.
    #[must_use]
    pub fn variation_pct(self) -> f64 {
        if self.tps_mean > 0.0 {
            self.tps_deviation / self.tps_mean * 100.0
        } else {
            0.0
        }
    }

    /// One-line human-readable summary.
    #[must_use]
    pub fn summary(self) -> String {
        format!(
            "spread over {} repetitions: {:.1} ticks/s mean, {:.1} deviation ({:.2}%)",
            self.repeat,
            self.tps_mean,
            self.tps_deviation,
            self.variation_pct()
        )
    }

    /// JSON object (one line), told apart from the repetitions by `"kind":"spread"`.
    #[must_use]
    pub fn to_json(self) -> String {
        format!(
            "{{\"kind\":\"spread\",\"repeat\":{},\"tps_mean\":{:.3},\"tps_deviation\":{:.3},\"tps_variation_pct\":{:.3}}}",
            self.repeat,
            self.tps_mean,
            self.tps_deviation,
            self.variation_pct()
        )
    }
}

impl BenchDetail {
    /// The JSON fields this adds to a report, each with its leading comma.
    fn json_fields(&self) -> String {
        let mut out = format!(
            ",\"pellets_end\":{},\"eggs_end\":{}",
            self.pellets_end, self.eggs_end
        );
        match self.tick_times {
            Some(times) => out.push_str(&format!(
                ",\"tick_ms\":{{\"mean\":{:.6},\"p50\":{:.6},\"p95\":{:.6},\"p99\":{:.6},\"max\":{:.6}}}",
                times.mean_ms, times.p50_ms, times.p95_ms, times.p99_ms, times.max_ms
            )),
            None => out.push_str(",\"tick_ms\":null"),
        }
        let object = |entries: Vec<String>| format!("{{{}}}", entries.join(","));
        out.push_str(",\"phase_ms\":");
        out.push_str(&object(
            self.phase_ms
                .iter()
                .map(|(name, ms)| format!("\"{}\":{ms:.6}", json_escape(name)))
                .collect(),
        ));
        out.push_str(",\"stage_ms\":");
        out.push_str(&object(
            self.stage_ms
                .iter()
                .map(|(name, ms)| format!("\"{}\":{ms:.6}", json_escape(name)))
                .collect(),
        ));
        out
    }
}

impl RunReport {
    /// Simulation ticks per wall-clock second.
    pub fn ticks_per_second(&self) -> f64 {
        if self.wall_secs > 0.0 {
            self.ticks as f64 / self.wall_secs
        } else {
            0.0
        }
    }

    /// Simulated time divided by wall-clock time (`1.0` = real time).
    pub fn realtime_factor(&self) -> f64 {
        if self.wall_secs > 0.0 {
            self.sim_secs / self.wall_secs
        } else {
            0.0
        }
    }

    /// Bibite-updates per wall-clock second (the primary throughput metric).
    pub fn bibite_updates_per_second(&self) -> f64 {
        self.ticks_per_second() * self.bibites_start as f64
    }

    /// One-line human-readable summary.
    pub fn summary(&self) -> String {
        format!(
            "{}: {} bibites, {} ticks in {:.3}s = {:.0} ticks/s, {:.1}x realtime, {:.0} bibite-updates/s{}",
            self.label,
            self.bibites_start,
            self.ticks,
            self.wall_secs,
            self.ticks_per_second(),
            self.realtime_factor(),
            self.bibite_updates_per_second(),
            if self.threads > 0 {
                format!(", {} threads", self.threads)
            } else {
                String::new()
            }
        )
    }

    /// JSON object (stable field order, one line).
    pub fn to_json(&self) -> String {
        format!(
            "{{\"label\":\"{}\",\"ticks\":{},\"bibites_start\":{},\"bibites_end\":{},\
             \"wall_secs\":{:.6},\"sim_secs\":{:.6},\"ticks_per_second\":{:.3},\
             \"realtime_factor\":{:.3},\"bibite_updates_per_second\":{:.1},\
             \"threads\":{},\"peak_bytes\":{},\"state_fingerprint\":{}{}}}",
            json_escape(&self.label),
            self.ticks,
            self.bibites_start,
            self.bibites_end,
            self.wall_secs,
            self.sim_secs,
            self.ticks_per_second(),
            self.realtime_factor(),
            self.bibite_updates_per_second(),
            self.threads,
            self.peak_bytes
                .map(|b| b.to_string())
                .unwrap_or_else(|| "null".to_owned()),
            self.state_fingerprint
                .map(|fingerprint| fingerprint.to_string())
                .unwrap_or_else(|| "null".to_owned()),
            self.detail
                .as_ref()
                .map(BenchDetail::json_fields)
                .unwrap_or_default()
        )
    }

    /// CSV row (header is [`RunReport::CSV_HEADER`]).
    pub fn to_csv(&self) -> String {
        format!(
            "{},{},{},{},{:.6},{:.6},{:.3},{:.3},{:.1},{},{},{}",
            csv_escape(&self.label),
            self.ticks,
            self.bibites_start,
            self.bibites_end,
            self.wall_secs,
            self.sim_secs,
            self.ticks_per_second(),
            self.realtime_factor(),
            self.bibite_updates_per_second(),
            self.threads,
            self.peak_bytes
                .map(|b| b.to_string())
                .unwrap_or_else(|| "null".to_owned()),
            self.state_fingerprint
                .map(|fingerprint| fingerprint.to_string())
                .unwrap_or_else(|| "null".to_owned())
        )
    }

    /// CSV header matching [`RunReport::to_csv`].
    pub const CSV_HEADER: &'static str = "label,ticks,bibites_start,bibites_end,wall_secs,sim_secs,ticks_per_second,realtime_factor,bibite_updates_per_second,threads,peak_bytes,state_fingerprint";
}

impl fmt::Display for RunReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.summary())
    }
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn csv_escape(input: &str) -> String {
    if input.contains(',') || input.contains('"') || input.contains('\n') {
        format!("\"{}\"", input.replace('"', "\"\""))
    } else {
        input.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> RunReport {
        RunReport {
            label: "default".into(),
            ticks: 4000,
            bibites_start: 1000,
            bibites_end: 1234,
            wall_secs: 2.0,
            sim_secs: 100.0,
            threads: 12,
            peak_bytes: Some(1024),
            state_fingerprint: Some(0xDEAD_BEEF),
            detail: None,
        }
    }

    fn detail() -> BenchDetail {
        BenchDetail {
            pellets_end: 3000,
            eggs_end: 7,
            tick_times: TickTimes::from_nanos(&[1_000_000, 2_000_000]),
            phase_ms: vec![("physics", 4.5), ("body", 2.25)],
            stage_ms: vec![("physics/solve".to_owned(), 1.5)],
        }
    }

    #[test]
    fn tick_times_use_nearest_rank() {
        // 1..=100 ms: the p-th percentile by nearest rank is p ms.
        let nanos: Vec<u64> = (1..=100).rev().map(|ms| ms * 1_000_000).collect();
        let times = TickTimes::from_nanos(&nanos).unwrap();
        assert_eq!(times.p50_ms, 50.0);
        assert_eq!(times.p95_ms, 95.0);
        assert_eq!(times.p99_ms, 99.0);
        assert_eq!(times.max_ms, 100.0);
        assert!((times.mean_ms - 50.5).abs() < 1e-9);
        // One slow tick among many fast ones moves the tail, not the median.
        let mut nanos = vec![7_000_000_u64; 199];
        nanos.push(40_000_000);
        let times = TickTimes::from_nanos(&nanos).unwrap();
        assert_eq!(times.p50_ms, 7.0);
        assert_eq!(times.p99_ms, 7.0);
        assert_eq!(times.max_ms, 40.0);
        let one = TickTimes::from_nanos(&[3_000_000]).unwrap();
        assert_eq!((one.p50_ms, one.p99_ms, one.max_ms), (3.0, 3.0, 3.0));
        assert_eq!(TickTimes::from_nanos(&[]), None);
    }

    #[test]
    fn json_keeps_the_old_fields_and_adds_the_detail() {
        let plain = report().to_json();
        let detailed = RunReport {
            detail: Some(detail()),
            ..report()
        }
        .to_json();
        // Every field of the plain report is there, in the same order, before the new ones.
        assert!(detailed.starts_with(plain.trim_end_matches('}')));
        let parsed: serde_json::Value = serde_json::from_str(&detailed).unwrap();
        assert_eq!(parsed["ticks"], 4000);
        assert_eq!(parsed["state_fingerprint"], 0xDEAD_BEEF_u64);
        assert_eq!(parsed["pellets_end"], 3000);
        assert_eq!(parsed["eggs_end"], 7);
        assert_eq!(parsed["tick_ms"]["max"], 2.0);
        assert_eq!(parsed["tick_ms"]["p50"], 1.0);
        assert_eq!(parsed["phase_ms"]["physics"], 4.5);
        assert_eq!(parsed["stage_ms"]["physics/solve"], 1.5);
        let parsed: serde_json::Value = serde_json::from_str(&plain).unwrap();
        assert!(parsed.get("tick_ms").is_none());
    }

    #[test]
    fn spread_of_repetitions() {
        assert_eq!(mean_and_deviation(&[]), None);
        assert_eq!(mean_and_deviation(&[5.0]), Some((5.0, 0.0)));
        let (mean, deviation) =
            mean_and_deviation(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]).unwrap();
        assert!((mean - 5.0).abs() < 1e-12);
        assert!((deviation - (32.0_f64 / 7.0).sqrt()).abs() < 1e-12);
        // Two repetitions at 1000 and 3000 ticks/s (wall 4 s and 4/3 s for 4000 ticks).
        let reports = [
            RunReport {
                wall_secs: 4.0,
                ..report()
            },
            RunReport {
                wall_secs: 4.0 / 3.0,
                ..report()
            },
        ];
        let spread = RepeatSpread::of(&reports).unwrap();
        assert_eq!(spread.repeat, 2);
        assert!((spread.tps_mean - 2000.0).abs() < 1e-6);
        assert!((spread.variation_pct() - 2.0_f64.sqrt() * 50.0).abs() < 1e-6);
        let parsed: serde_json::Value = serde_json::from_str(&spread.to_json()).unwrap();
        assert_eq!(parsed["kind"], "spread");
        assert_eq!(parsed["repeat"], 2);
        assert_eq!(RepeatSpread::of(&reports[..1]), None);
    }

    #[test]
    fn math_is_consistent() {
        let r = report();
        assert!((r.ticks_per_second() - 2000.0).abs() < 1e-9);
        assert!((r.realtime_factor() - 50.0).abs() < 1e-9);
        assert!((r.bibite_updates_per_second() - 2_000_000.0).abs() < 1e-6);
    }

    #[test]
    fn zero_wall_time_does_not_divide_by_zero() {
        let mut r = report();
        r.wall_secs = 0.0;
        assert_eq!(r.ticks_per_second(), 0.0);
        assert_eq!(r.realtime_factor(), 0.0);
        assert_eq!(r.bibite_updates_per_second(), 0.0);
    }

    #[test]
    fn json_is_well_formed_and_escaped() {
        let mut r = report();
        r.label = "a\"b\\c".into();
        let json = r.to_json();
        assert!(json.starts_with('{') && json.ends_with('}'));
        assert!(json.contains("\"label\":\"a\\\"b\\\\c\""));
        assert!(json.contains("\"ticks\":4000"));
    }

    #[test]
    fn csv_escaping() {
        let r = RunReport {
            label: "a,b".into(),
            ..report()
        };
        assert!(r.to_csv().starts_with("\"a,b\","));
        assert!(!report().to_csv().starts_with('"'));
    }

    #[test]
    fn summary_contains_key_numbers() {
        let text = report().summary();
        assert!(text.contains("2000 ticks/s"));
        assert!(text.contains("50.0x realtime"));
        assert!(text.contains("12 threads"));
    }
}
