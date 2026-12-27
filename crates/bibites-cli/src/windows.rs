//! Per-window tick log of `bench --window N` (SPEC-042, stage 3).
//!
//! Observational only: it reads the world's counters after every tick (`PhaseTimings`, the resting-pellet layer's `SleepStats`
//! and the pool tuner's `PoolTunerStats`, all `Copy` snapshots) and never writes to the world, so the state fingerprint is the
//! same with and without it.

use bibites_core::sim::{PHASE_COUNT, Phase, STAGE_COUNT, Stage};
use bibites_core::world::World;

/// What one tick cost and what it did, taken from outside the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickSample {
    /// Wall time of the tick in nanoseconds.
    pub nanos: u64,
    /// Sleeping pellets put into the physics step this tick.
    pub promoted: u64,
    /// Pellets that fell asleep this tick.
    pub slept: u64,
    /// Sleepers that woke this tick.
    pub woken: u64,
    /// Bodies in the solver's islands this tick.
    pub island_bodies: u64,
    /// Bodies in the largest island this tick.
    pub largest_island: u64,
    /// Resting-layer pellets awake at the end of the tick.
    pub awake: u64,
    /// Corpses in the world at the end of the tick (SPEC-041).
    pub corpses: u64,
    /// The way the tick ran (`Arm::index`: 0 inline, 1 + level on the pool).
    pub arm: u8,
    /// The way the pool tuner kept before the tick (`Arm::index`).
    pub incumbent: u8,
    /// Nanoseconds of every phase this tick (`Phase::ALL` order).
    pub phase: [u64; PHASE_COUNT],
    /// Nanoseconds of every stage this tick (`Stage::ALL` order).
    pub stage: [u64; STAGE_COUNT],
}

impl TickSample {
    /// A tick the tuner ran in a way other than the one it keeps (a probe of the other ways).
    #[must_use]
    pub fn is_probe(&self) -> bool {
        self.arm != self.incumbent
    }
}

/// Reads the counters of a world around each tick and keeps the previous snapshot to subtract.
pub struct TickSampler {
    timings: bibites_core::sim::PhaseTimings,
    sleep: bibites_core::pellet_sleep::SleepStats,
    tuner: bibites_core::pool_tuner::PoolTunerStats,
    load: bibites_core::sim::LoadStats,
}

impl TickSampler {
    /// Starts from the world's counters now.
    #[must_use]
    pub fn new(world: &World) -> Self {
        Self {
            timings: *world.phase_timings(),
            sleep: world.pellet_sleep_stats(),
            tuner: world.pool_tuner_stats(),
            load: world.load_stats(),
        }
    }

    /// The incumbent way before the next tick; call it just before `world.tick()`.
    #[must_use]
    pub fn incumbent(world: &World) -> u8 {
        world.pool_arm().index() as u8
    }

    /// The sample of the tick that just ran in `nanos`, after `world.tick()`.
    pub fn after_tick(&mut self, world: &World, nanos: u64, incumbent: u8) -> TickSample {
        let timings = *world.phase_timings();
        let sleep = world.pellet_sleep_stats();
        let tuner = world.pool_tuner_stats();
        let load = world.load_stats();
        let mut phase = [0u64; PHASE_COUNT];
        for (index, slot) in phase.iter_mut().enumerate() {
            *slot = timings.nanos[index].saturating_sub(self.timings.nanos[index]);
        }
        let mut stage = [0u64; STAGE_COUNT];
        for (index, slot) in stage.iter_mut().enumerate() {
            *slot = timings.stage_nanos[index].saturating_sub(self.timings.stage_nanos[index]);
        }
        // Which way the tick took: the counter that moved (inline, or the level of the pool).
        let mut arm = 0u8;
        if tuner.inline_ticks == self.tuner.inline_ticks {
            for (level, (now, before)) in tuner
                .level_ticks
                .iter()
                .zip(self.tuner.level_ticks.iter())
                .enumerate()
            {
                if now != before {
                    arm = 1 + level as u8;
                }
            }
        }
        let sample = TickSample {
            nanos,
            promoted: sleep.promoted.saturating_sub(self.sleep.promoted),
            slept: sleep.slept.saturating_sub(self.sleep.slept),
            woken: sleep.woken.saturating_sub(self.sleep.woken),
            island_bodies: load.island_bodies.saturating_sub(self.load.island_bodies),
            largest_island: load
                .largest_island_bodies
                .saturating_sub(self.load.largest_island_bodies),
            awake: sleep.awake as u64,
            corpses: world
                .bibites
                .iter()
                .filter(|(_, record)| record.body.dead)
                .count() as u64,
            arm,
            incumbent,
            phase,
            stage,
        };
        self.timings = timings;
        self.sleep = sleep;
        self.tuner = tuner;
        self.load = load;
        sample
    }
}

/// The numbers of one window of consecutive ticks.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSummary {
    /// Position of the window in the run (0-based).
    pub index: usize,
    /// Ticks in the window.
    pub ticks: usize,
    /// Ticks per second of the window (ticks over the summed tick time).
    pub tps: f64,
    /// Mean tick time in milliseconds.
    pub mean_ms: f64,
    /// 95th percentile (nearest rank) in milliseconds.
    pub p95_ms: f64,
    /// Longest tick in milliseconds.
    pub max_ms: f64,
    /// Pellets promoted into the step, per tick.
    pub promoted: f64,
    /// Pellets that fell asleep, per tick.
    pub slept: f64,
    /// Sleepers that woke, per tick.
    pub woken: f64,
    /// Bodies in the solver's islands, per tick.
    pub island_bodies: f64,
    /// Bodies in the largest island, per tick.
    pub largest_island: f64,
    /// Resting-layer pellets awake at the end of a tick, on average.
    pub awake: f64,
    /// Corpses in the world, on average over the ticks of the window (SPEC-041).
    pub corpses: f64,
    /// Ticks run inline.
    pub inline_ticks: usize,
    /// Ticks run on the pool.
    pub pooled_ticks: usize,
    /// Ticks that were a probe of another way.
    pub probe_ticks: usize,
    /// Mean milliseconds per tick of every phase.
    pub phase_ms: [f64; PHASE_COUNT],
    /// Mean milliseconds per tick of every stage.
    pub stage_ms: [f64; STAGE_COUNT],
}

/// Cuts `samples` into windows of `per_window` ticks (the last one may be shorter) and summarises each.
#[must_use]
pub fn summarize_windows(samples: &[TickSample], per_window: usize) -> Vec<WindowSummary> {
    if per_window == 0 {
        return Vec::new();
    }
    samples
        .chunks(per_window)
        .enumerate()
        .map(|(index, chunk)| summarize(index, chunk))
        .collect()
}

fn summarize(index: usize, chunk: &[TickSample]) -> WindowSummary {
    let count = chunk.len().max(1) as f64;
    let total: u64 = chunk.iter().map(|tick| tick.nanos).sum();
    let mut sorted: Vec<u64> = chunk.iter().map(|tick| tick.nanos).collect();
    sorted.sort_unstable();
    let rank95 = ((0.95 * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len().max(1));
    let mut phase_ms = [0.0; PHASE_COUNT];
    for (slot, value) in phase_ms.iter_mut().enumerate() {
        *value = chunk.iter().map(|tick| tick.phase[slot]).sum::<u64>() as f64 / count / 1e6;
    }
    let mut stage_ms = [0.0; STAGE_COUNT];
    for (slot, value) in stage_ms.iter_mut().enumerate() {
        *value = chunk.iter().map(|tick| tick.stage[slot]).sum::<u64>() as f64 / count / 1e6;
    }
    WindowSummary {
        index,
        ticks: chunk.len(),
        tps: if total == 0 {
            0.0
        } else {
            chunk.len() as f64 / (total as f64 / 1e9)
        },
        mean_ms: total as f64 / count / 1e6,
        p95_ms: sorted.get(rank95 - 1).copied().unwrap_or(0) as f64 / 1e6,
        max_ms: sorted.last().copied().unwrap_or(0) as f64 / 1e6,
        promoted: chunk.iter().map(|tick| tick.promoted).sum::<u64>() as f64 / count,
        slept: chunk.iter().map(|tick| tick.slept).sum::<u64>() as f64 / count,
        woken: chunk.iter().map(|tick| tick.woken).sum::<u64>() as f64 / count,
        island_bodies: chunk.iter().map(|tick| tick.island_bodies).sum::<u64>() as f64 / count,
        largest_island: chunk.iter().map(|tick| tick.largest_island).sum::<u64>() as f64 / count,
        awake: chunk.iter().map(|tick| tick.awake).sum::<u64>() as f64 / count,
        corpses: chunk.iter().map(|tick| tick.corpses).sum::<u64>() as f64 / count,
        inline_ticks: chunk.iter().filter(|tick| tick.arm == 0).count(),
        pooled_ticks: chunk.iter().filter(|tick| tick.arm != 0).count(),
        probe_ticks: chunk.iter().filter(|tick| tick.is_probe()).count(),
        phase_ms,
        stage_ms,
    }
}

/// Coefficient of variation (deviation over mean, in percent) of the tps of the windows; `None` with fewer than two.
#[must_use]
pub fn tps_variation_pct(windows: &[WindowSummary]) -> Option<f64> {
    let values: Vec<f64> = windows.iter().map(|window| window.tps).collect();
    let (mean, deviation) = crate::report::mean_and_deviation(&values)?;
    (windows.len() >= 2 && mean > 0.0).then_some(deviation / mean * 100.0)
}

/// Pearson correlation of two series; `None` when they differ in length, are shorter than two or one of them is constant.
#[must_use]
pub fn correlation(xs: &[f64], ys: &[f64]) -> Option<f64> {
    if xs.len() != ys.len() || xs.len() < 2 {
        return None;
    }
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (x, y) in xs.iter().zip(ys) {
        sxy += (x - mx) * (y - my);
        sxx += (x - mx) * (x - mx);
        syy += (y - my) * (y - my);
    }
    (sxx > 0.0 && syy > 0.0).then(|| sxy / (sxx.sqrt() * syy.sqrt()))
}

/// The verdict of a run on the two suspects: how much the tick time follows the pellets promoted, and what the probes cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attribution {
    /// Correlation of tick time with pellets promoted that tick (over ticks).
    pub tick_vs_promoted: Option<f64>,
    /// The same inside each window (tick and promotions minus their window means, so the drift of the world does not count).
    pub tick_vs_promoted_within: Option<f64>,
    /// Correlation of window mean tick time with window mean promoted (over windows).
    pub window_vs_promoted: Option<f64>,
    /// Mean milliseconds of the ticks that were a probe (`None`: no probes).
    pub probe_mean_ms: Option<f64>,
    /// Mean milliseconds of the other ticks.
    pub steady_mean_ms: f64,
    /// How many ticks were a probe.
    pub probe_ticks: usize,
    /// Of the slowest 1 % of the ticks, how many were probes.
    pub probes_in_slowest: usize,
    /// Size of that slowest 1 % (at least one tick).
    pub slowest: usize,
}

/// Contrasts the suspects over a whole run.
#[must_use]
pub fn attribute(samples: &[TickSample], windows: &[WindowSummary]) -> Attribution {
    let ms: Vec<f64> = samples.iter().map(|tick| tick.nanos as f64 / 1e6).collect();
    let promoted: Vec<f64> = samples.iter().map(|tick| tick.promoted as f64).collect();
    let window_ms: Vec<f64> = windows.iter().map(|window| window.mean_ms).collect();
    let window_promoted: Vec<f64> = windows.iter().map(|window| window.promoted).collect();
    let mean_of = |select: &dyn Fn(&TickSample) -> bool| {
        let picked: Vec<f64> = samples
            .iter()
            .filter(|tick| select(tick))
            .map(|tick| tick.nanos as f64 / 1e6)
            .collect();
        (!picked.is_empty()).then(|| picked.iter().sum::<f64>() / picked.len() as f64)
    };
    let mut order: Vec<usize> = (0..samples.len()).collect();
    order.sort_by_key(|&index| std::cmp::Reverse(samples[index].nanos));
    let slowest = (samples.len() / 100).max(1).min(samples.len());
    // Inside each window: remove the window mean so only the tick-to-tick swing is left.
    let (mut ms_dev, mut promoted_dev) = (Vec::new(), Vec::new());
    let per_window = windows.first().map_or(0, |window| window.ticks);
    if per_window > 0 {
        for (chunk_ms, chunk_promoted) in ms.chunks(per_window).zip(promoted.chunks(per_window)) {
            let mean_ms = chunk_ms.iter().sum::<f64>() / chunk_ms.len() as f64;
            let mean_promoted = chunk_promoted.iter().sum::<f64>() / chunk_promoted.len() as f64;
            ms_dev.extend(chunk_ms.iter().map(|v| v - mean_ms));
            promoted_dev.extend(chunk_promoted.iter().map(|v| v - mean_promoted));
        }
    }
    Attribution {
        tick_vs_promoted: correlation(&ms, &promoted),
        tick_vs_promoted_within: correlation(&ms_dev, &promoted_dev),
        window_vs_promoted: correlation(&window_ms, &window_promoted),
        probe_mean_ms: mean_of(&|tick| tick.is_probe()),
        steady_mean_ms: mean_of(&|tick| !tick.is_probe()).unwrap_or(0.0),
        probe_ticks: samples.iter().filter(|tick| tick.is_probe()).count(),
        probes_in_slowest: order
            .iter()
            .take(slowest)
            .filter(|&&index| samples[index].is_probe())
            .count(),
        slowest,
    }
}

/// Names of the columns of [`window_csv_row`], in order.
#[must_use]
pub fn window_csv_header() -> String {
    let mut header = String::from(
        "window,ticks,tps,mean_ms,p95_ms,max_ms,promoted,slept,woken,inline,pooled,probes,island_bodies,largest_island,awake,corpses",
    );
    for phase in Phase::ALL {
        header.push_str(&format!(",{}", phase.name()));
    }
    for stage in Stage::ALL {
        header.push_str(&format!(",{}/{}", stage.phase().name(), stage.name()));
    }
    header
}

/// One CSV row for a window (phase and stage columns in milliseconds per tick).
#[must_use]
pub fn window_csv_row(window: &WindowSummary) -> String {
    let mut row = format!(
        "{},{},{:.2},{:.3},{:.3},{:.3},{:.1},{:.1},{:.1},{},{},{},{:.1},{:.1},{:.1},{:.1}",
        window.index,
        window.ticks,
        window.tps,
        window.mean_ms,
        window.p95_ms,
        window.max_ms,
        window.promoted,
        window.slept,
        window.woken,
        window.inline_ticks,
        window.pooled_ticks,
        window.probe_ticks,
        window.island_bodies,
        window.largest_island,
        window.awake,
        window.corpses
    );
    for value in window.phase_ms {
        row.push_str(&format!(",{value:.3}"));
    }
    for value in window.stage_ms {
        row.push_str(&format!(",{value:.3}"));
    }
    row
}

/// The phases and stages in which `slow` costs most over `fast`, as `name +x.xxx ms` (largest first, at most `count`).
#[must_use]
pub fn largest_differences(
    slow: &WindowSummary,
    fast: &WindowSummary,
    count: usize,
) -> Vec<(String, f64)> {
    let mut rows: Vec<(String, f64)> = Phase::ALL
        .into_iter()
        .map(|phase| {
            (
                phase.name().to_owned(),
                slow.phase_ms[phase as usize] - fast.phase_ms[phase as usize],
            )
        })
        .chain(Stage::ALL.into_iter().map(|stage| {
            (
                format!("{}/{}", stage.phase().name(), stage.name()),
                slow.stage_ms[stage as usize] - fast.stage_ms[stage as usize],
            )
        }))
        .collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    rows.truncate(count);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(nanos: u64, promoted: u64, arm: u8, incumbent: u8) -> TickSample {
        let mut phase = [0u64; PHASE_COUNT];
        phase[0] = nanos / 2;
        TickSample {
            nanos,
            promoted,
            slept: 1,
            woken: 0,
            island_bodies: 0,
            largest_island: 0,
            awake: 0,
            corpses: 0,
            arm,
            incumbent,
            phase,
            stage: [0; STAGE_COUNT],
        }
    }

    #[test]
    fn windows_split_the_ticks_and_average_them() {
        let samples: Vec<TickSample> = (0..5)
            .map(|i| sample(1_000_000 * (i + 1), 10 * i, 0, 0))
            .collect();
        let windows = summarize_windows(&samples, 2);
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].ticks, 2);
        assert_eq!(windows[2].ticks, 1);
        // 1 ms + 2 ms in the first window: 2 ticks over 3 ms.
        assert!((windows[0].tps - 2.0 / 0.003).abs() < 1e-6);
        assert!((windows[0].mean_ms - 1.5).abs() < 1e-9);
        assert!((windows[0].promoted - 5.0).abs() < 1e-9);
        assert!((windows[0].phase_ms[0] - 0.75).abs() < 1e-9);
        assert_eq!(windows[1].max_ms, 4.0);
        assert!(summarize_windows(&samples, 0).is_empty());
    }

    #[test]
    fn variation_is_zero_for_equal_windows_and_none_for_one() {
        let steady: Vec<TickSample> = (0..8).map(|_| sample(2_000_000, 0, 0, 0)).collect();
        let windows = summarize_windows(&steady, 4);
        assert!(tps_variation_pct(&windows).unwrap().abs() < 1e-9);
        assert!(tps_variation_pct(&windows[..1]).is_none());
        let mixed: Vec<TickSample> = [1, 1, 3, 3]
            .iter()
            .map(|ms| sample(ms * 1_000_000, 0, 0, 0))
            .collect();
        assert!(tps_variation_pct(&summarize_windows(&mixed, 2)).unwrap() > 10.0);
    }

    #[test]
    fn correlation_finds_a_line_and_refuses_a_constant() {
        let xs = [1.0, 2.0, 3.0, 4.0];
        assert!((correlation(&xs, &[2.0, 4.0, 6.0, 8.0]).unwrap() - 1.0).abs() < 1e-12);
        assert!((correlation(&xs, &[8.0, 6.0, 4.0, 2.0]).unwrap() + 1.0).abs() < 1e-12);
        assert!(correlation(&xs, &[5.0; 4]).is_none());
        assert!(correlation(&xs, &[1.0]).is_none());
    }

    #[test]
    fn attribution_ties_slow_ticks_to_promotions_and_probes() {
        // Ticks cost 1 ms per 100 promoted; the two probe ticks are the slowest.
        let mut samples: Vec<TickSample> = (0..98)
            .map(|i| sample(1_000_000 + (i % 7) * 100_000, 100 + (i % 7) * 10, 1, 1))
            .collect();
        samples.push(sample(30_000_000, 100, 0, 1));
        samples.push(sample(28_000_000, 100, 0, 1));
        let windows = summarize_windows(&samples, 10);
        let verdict = attribute(&samples, &windows);
        assert_eq!(verdict.probe_ticks, 2);
        assert_eq!(verdict.slowest, 1);
        assert_eq!(verdict.probes_in_slowest, 1);
        assert!((verdict.probe_mean_ms.unwrap() - 29.0).abs() < 1e-9);
        assert!(verdict.steady_mean_ms < 2.0);
        assert!(verdict.tick_vs_promoted.is_some());
        assert!(verdict.tick_vs_promoted_within.is_some());
    }

    #[test]
    fn largest_differences_sorts_by_the_extra_cost() {
        let mut slow = summarize(0, &[sample(10_000_000, 0, 0, 0)]);
        let fast = summarize(1, &[sample(2_000_000, 0, 0, 0)]);
        slow.stage_ms[3] = 5.0;
        let top = largest_differences(&slow, &fast, 2);
        assert_eq!(top.len(), 2);
        assert!(top[0].1 >= top[1].1);
        assert!((top[0].1 - 5.0).abs() < 1e-9);
    }

    #[test]
    fn csv_row_has_one_cell_per_header_column() {
        let window = summarize(0, &[sample(1_000_000, 3, 0, 0)]);
        assert_eq!(
            window_csv_header().split(',').count(),
            window_csv_row(&window).split(',').count()
        );
    }
}
