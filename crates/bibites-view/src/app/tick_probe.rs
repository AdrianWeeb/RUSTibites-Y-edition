//! What the per-second frame log says about the thread that ticks (SPEC-046): the CPU and kind of core it runs on, the ticks it ran and
//! how long they took, the way the pool tuner runs them (and what each way costs), and where a tick's time goes by phase.
//!
//! The three routes (`loop` on the window's thread, `overlap` on the helper, `sim-thread` on the worker) call [`note`] once per batch of
//! ticks. With `RUSTIBITES_LOG_FRAMES` off the call is one relaxed atomic load and nothing else (no clock, no lock, no copy); with it on
//! the batch is added to a small shared record that the window drains once a second ([`drain`]). Nothing here is read by the simulation:
//! it never changes a tick, the `state_fingerprint` or the pace.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use bibites_core::pool_tuner::{ARMS, Arm, PoolTunerStats};
use bibites_core::sim::{PHASE_COUNT, Phase, PhaseTimings};
use bibites_core::world::World;
use bibites_sysprobe::CpuPlace;

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Whether the frame log is on (and so whether the routes should time their batches).
#[inline]
#[must_use]
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Turns the probe on or off (the frame log does it from `RUSTIBITES_LOG_FRAMES`).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// The batches since the last [`drain`], and the state of the world after the latest one.
#[derive(Clone, Copy, Debug)]
pub struct TickSample {
    /// Ticks run by the batches, and the nanoseconds they took on the thread that ran them.
    pub ticks: u64,
    pub nanos: u64,
    /// Where the thread that ticked last ran (the last batch's end).
    pub place: Option<CpuPlace>,
    /// The way the world's ticks run between probes, and the tuner's counters (`arm_ns`: the mean tick time of each way).
    pub arm: Arm,
    pub stats: PoolTunerStats,
    /// The world's accumulated phase timings after the latest batch, and the ones at the previous drain.
    pub phase_now: PhaseTimings,
    pub phase_before: PhaseTimings,
}

#[derive(Default)]
struct Acc {
    ticks: u64,
    nanos: u64,
    latest: Option<(Option<CpuPlace>, Arm, PoolTunerStats, PhaseTimings)>,
    phase_before: PhaseTimings,
}

fn acc() -> &'static Mutex<Acc> {
    static ACC: OnceLock<Mutex<Acc>> = OnceLock::new();
    ACC.get_or_init(|| Mutex::new(Acc::default()))
}

/// Notes a batch of `ticks` ticks that took `nanos` on the calling thread, after which `world` is as read here. Does nothing when the
/// frame log is off (callers also skip their clock then, see [`enabled`]).
pub fn note(world: &World, ticks: u64, nanos: u64) {
    if !enabled() || ticks == 0 {
        return;
    }
    let state = (
        bibites_sysprobe::current_place(),
        world.pool_arm(),
        world.pool_tuner_stats(),
        *world.phase_timings(),
    );
    let mut acc = acc()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    acc.ticks += ticks;
    acc.nanos = acc.nanos.saturating_add(nanos);
    acc.latest = Some(state);
}

/// Takes what the batches since the last call added (`None` when no batch ran).
pub fn drain() -> Option<TickSample> {
    let mut acc = acc()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (place, arm, stats, phase_now) = acc.latest.take()?;
    let sample = TickSample {
        ticks: acc.ticks,
        nanos: acc.nanos,
        place,
        arm,
        stats,
        phase_now,
        phase_before: acc.phase_before,
    };
    acc.ticks = 0;
    acc.nanos = 0;
    acc.phase_before = phase_now;
    Some(sample)
}

/// Tests: whether a batch is waiting to be drained (nothing is taken).
#[cfg(test)]
pub fn drain_peek() -> bool {
    acc()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .latest
        .is_some()
}

/// `cpu 7 (E)` or `cpu n/a`.
fn place_text(place: Option<CpuPlace>) -> String {
    place.map_or_else(
        || "cpu n/a".to_owned(),
        |place| format!("cpu {} ({})", place.cpu, place.class.label()),
    )
}

/// `4200/4700 MHz` or `n/a MHz`.
fn clock_text(place: Option<CpuPlace>) -> String {
    place
        .and_then(|place| bibites_sysprobe::frequency_mhz(place.cpu))
        .map_or_else(
            || "n/a MHz".to_owned(),
            |(current, max)| format!("{current}/{max} MHz"),
        )
}

/// The label of one way of the tuner for the log (`inline`, `pool0` ...).
fn arm_label(index: usize) -> String {
    match Arm::from_index(index) {
        Arm::Inline => "inline".to_owned(),
        Arm::Pooled(level) => format!("pool{level}"),
    }
}

/// The fields SPEC-046 adds to the per-second line, for the thread that ticks and the window's thread. `sample` is `None` when no tick
/// ran in the second; `route` is the one of the line.
#[must_use]
pub fn fields(sample: Option<&TickSample>, window: Option<CpuPlace>) -> String {
    let ticker = match sample {
        Some(sample) => {
            let ms_per_tick = sample.nanos as f64 / 1e6 / sample.ticks.max(1) as f64;
            format!(
                "ticker: {} ticks, {ms_per_tick:.3} ms/tick, {}, {}",
                sample.ticks,
                place_text(sample.place),
                clock_text(sample.place),
            )
        }
        None => "ticker: 0 ticks, n/a ms/tick, cpu n/a, n/a MHz".to_owned(),
    };
    let window = format!("window: {}, {}", place_text(window), clock_text(window));
    let (tuner, phases) = match sample {
        Some(sample) => (tuner_text(sample), phases_text(sample)),
        None => ("tuner: n/a".to_owned(), "phases ms/tick: n/a".to_owned()),
    };
    format!("{ticker} | {window} | {tuner} | {phases}")
}

fn tuner_text(sample: &TickSample) -> String {
    let arms: Vec<String> = (0..ARMS)
        .map(|index| match sample.stats.arm_ns[index] {
            Some(ns) => format!("{} {:.3}", arm_label(index), ns / 1e6),
            None => format!("{} n/a", arm_label(index)),
        })
        .collect();
    format!(
        "tuner: now {}, ms/tick by way [{}], probes {} (aborted {}), switches {}",
        sample.arm.label(),
        arms.join(", "),
        sample.stats.probes,
        sample.stats.aborted_probes,
        sample.stats.switches,
    )
}

fn phases_text(sample: &TickSample) -> String {
    // A world whose timings were reset (a new world) has fewer ticks than at the previous drain: its totals are the interval.
    let reset = sample.phase_now.ticks < sample.phase_before.ticks;
    let ticks = if reset {
        sample.phase_now.ticks
    } else {
        sample.phase_now.ticks - sample.phase_before.ticks
    };
    let parts: Vec<String> = Phase::ALL
        .iter()
        .map(|&phase| {
            let now = sample.phase_now.nanos[phase as usize];
            let before = if reset {
                0
            } else {
                sample.phase_before.nanos[phase as usize]
            };
            let mean = if ticks == 0 {
                0.0
            } else {
                now.saturating_sub(before) as f64 / 1e6 / ticks as f64
            };
            format!("{} {mean:.3}", phase.name())
        })
        .collect();
    debug_assert_eq!(parts.len(), PHASE_COUNT);
    format!("phases ms/tick: {}", parts.join(", "))
}
