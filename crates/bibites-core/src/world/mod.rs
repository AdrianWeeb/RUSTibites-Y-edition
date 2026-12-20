//! World-level infrastructure: bounds, uniform-grid spatial hash, shared bitset,
//! the world container and its tick skeleton.
//!
//! The full sensing/tools/orchestration pipeline lands in W3
//! (`docs/INTERFACES.md` §6.1); this module currently provides:
//!
//! * [`crate::world::WorldBounds`] — simulation half-size and the shade/wrap/cull radii from
//!   spec §0.2/§7.1.
//! * [`crate::world::SpatialHash`] — a uniform grid over the simulation area with
//!   **extensible class masks** (bibite / pellet / pheromone spot / egg),
//!   incremental `insert` / `remove` / `update` / `retain`, and deterministic
//!   capped queries into a reusable [`crate::world::QueryScratch`].
//! * [`crate::world::ClassMask`] — a bitmask selecting which entity classes a query returns.
//! * `BitSet` — the shared slot bitset used by the pellet and pheromone
//!   stores.
//! * [`crate::world::World`] — the ecology skeleton: bounds + zones + pellets + pheromones +
//!   hash + clock, with a partial `tick()` running the phase-1/4/7/8 systems
//!   (clock, zones/spawning, pheromone dissipation, pellet decay). W3 extends it
//!   to the full spec §9.2 pipeline and the INTERFACES fields.
//! * [`crate::world::random_inside_unit_circle`] — the deterministic equivalent of Unity's
//!   `Random.insideUnitCircle` (uniform in the unit disc).
//!
//! # Determinism & allocation rules
//!
//! * Query results are sorted by `(class, slot, generation)` before being
//!   returned, so results do **not** depend on insertion/removal history and
//!   float summation over them is order-stable.
//! * Queries never allocate once the [`crate::world::QueryScratch`] has been warmed up (the
//!   scratch is reused and sorts in place). Results are capped at the scratch
//!   capacity (the game's `Physics2D` query limit is **128**); when a query is
//!   truncated, scanning stops and `truncated = true`.
//! * Entities outside the grid bounds are clamped into border cells; exact
//!   distance/overlap tests still discard them, so a query never returns a
//!   false positive because of clamping.
//!
//! # Cell size
//!
//! The grid covers a configured world rectangle (`min..max`). Cell size should
//! be on the order of the typical query radius. A huge grid is mostly empty
//! `Vec`s, so prefer a cell size that keeps `nx · ny` modest; [`crate::world::World::new_ecology`]
//! derives `max(32, sim_size/128)` from the simulation size.

use crate::arena::Handle;
use crate::body::BibiteStore;
use crate::body::SlotSummary;
use crate::body::{
    BibiteEvent, BibiteSave, BibiteScratch, BibiteSpawn, BibiteTickCtx, DeathCause, EggSave,
    EggStore, FovSeenCache, SpawnVitals, SteeringInputs, ZoneCircle,
};
use crate::brain::Brain;
use crate::clock::FixedClock;
use crate::error::{Error, Result};
use crate::genome::{Gene, Genome, GenomeMeta, MutationFactor};
use crate::ids::{BibiteId, EggId, PelletId, ToolId, ZoneId};
use crate::math::{TAU, Vec2};
use crate::pellet::{
    DecayThrottle, MaterialKind, MaterialProperties, MaterialTable, PelletSpawn, PelletStore,
};
use crate::pheromone::{PheroEmission, PheromoneStore};
use crate::pool_tuner::{Arm, Choice, PoolSwitch, PoolTuner, PoolTunerStats, WorldSize};
use crate::rng::{Rng, domain};
use crate::senses::{self, FovCadence, FovMask, FovParams, SenseOutputs};
use crate::settings::RandomizeGenes;
use crate::settings::{
    self, BibiteSpawn as SpawnRow, ChallengeParameters, GrowthAtSpawn, InterpolationType,
    SettingKind, SettingValue, SettingsChanger, SimMetric, SimSettings, SimulationMetric,
    SplinePoint, Tagging,
};
use crate::sim::{
    FeedingInterval, Phase, PhaseTimings, SimSnapshot, SimStats, StatsSample, ThreadPool,
};
use crate::species::{LineageRecordIo, SPECIES_LOG_PERIOD_SECONDS, SpeciesRegistry};
use crate::tools::{
    BibiteTarget, ColorCandidate, ColorKiller, PheroTower, RadDose, RadTower, RedDeathBloom,
    ToolStore,
};
use crate::zone::{SeedingReport, ZoneGlobals, ZoneStore, ZoneUpdateReport};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

/// Query result cap used by the game's `Physics2D.*NonAlloc` calls.
pub const DEFAULT_QUERY_CAP: usize = 128;

/// Slowest simulation speed the game offers (`TimeController` speed slider `minValue = 0.1`).
pub const MIN_SPEED: f32 = 0.1;
/// Fastest simulation speed the game offers (`TimeController` speed slider `maxValue = 100`).
pub const MAX_SPEED: f32 = 100.0;
/// What a tick does below 1x (SPEC-035).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SlowMotionMode {
    /// One `FixedUpdate` of `1 / sim_tps` per tick at any speed: the speed only spreads the ticks over more real time, so a run evolves
    /// the same whatever speed it is watched at.
    #[default]
    Constant,
    /// The game's slow motion (`TimeController.UpdateTimeScale`, SPEC-001): below 1x each `FixedUpdate` is `base * speed` long and a tick
    /// runs as many as add up to one tick of simulated time.
    Vanilla,
}

/// Slack of the slow-motion step accumulator, so a speed that is not an exact binary fraction (`0.1`, `0.3`) still closes its
/// cycle (`0.3` makes `3, 3, 4` steps, not `3, 3, 3, 4, ...`).
const SLOW_STEP_EPSILON: f64 = 1e-6;
/// A slow speed this close to `1 / n` counts as exactly `1 / n` inside the step accumulator (SPEC-001 D2; `docs/DEVIATIONS.md`): `0.3333`
/// makes 3 steps every tick, not `3, 3, 3, 4`. The step length and [`World::speed`] keep the speed as set.
const SLOW_STEP_SNAP: f64 = 1e-3;

/// The speed the slow-motion accumulator counts with: `speed`, or `1 / n` when `speed` is within [`SLOW_STEP_SNAP`] of it.
fn accumulator_speed(speed: f32) -> f64 {
    let speed = f64::from(speed);
    let n = (1.0 / speed).round().max(1.0);
    let inverse = 1.0 / n;
    if (speed - inverse).abs() < SLOW_STEP_SNAP {
        inverse
    } else {
        speed
    }
}

/// Simulation-area bounds and world-edge constants (spec §0.2/§7.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldBounds {
    sim_size: f32,
}

impl WorldBounds {
    /// Creates bounds from the simulation half-size (`SimulationSize`).
    ///
    /// # Panics
    ///
    /// Panics if `sim_size` is not finite/positive.
    pub fn new(sim_size: f32) -> Self {
        assert!(
            sim_size.is_finite() && sim_size > 0.0,
            "simulation size must be positive and finite"
        );
        Self { sim_size }
    }

    /// The simulation half-size `S` (world spans `[-S, +S]²`).
    #[inline]
    pub fn sim_size(&self) -> f32 {
        self.sim_size
    }

    /// Lower-left corner of the simulation area.
    #[inline]
    pub fn min(&self) -> Vec2 {
        Vec2::splat(-self.sim_size)
    }

    /// Upper-right corner of the simulation area.
    #[inline]
    pub fn max(&self) -> Vec2 {
        Vec2::splat(self.sim_size)
    }

    /// Half extents `(S, S)`.
    #[inline]
    pub fn half_extents(&self) -> Vec2 {
        Vec2::splat(self.sim_size)
    }

    /// `true` if `pos` is inside the lit simulation square (`|x|,|y| <= S`).
    #[inline]
    pub fn contains(&self, pos: Vec2) -> bool {
        pos.x.abs() <= self.sim_size && pos.y.abs() <= self.sim_size
    }

    /// Clamps a position into the simulation square.
    #[inline]
    pub fn clamp_position(&self, pos: Vec2) -> Vec2 {
        Vec2::new(
            pos.x.clamp(-self.sim_size, self.sim_size),
            pos.y.clamp(-self.sim_size, self.sim_size),
        )
    }

    /// Shade start radius `1.5·S`.
    #[inline]
    pub fn shade_start(&self) -> f32 {
        SHADE_START_FACTOR * self.sim_size
    }

    /// Shade end radius `1.5·S + 1000`.
    #[inline]
    pub fn shade_end(&self) -> f32 {
        self.shade_start() + SHADE_FADE_LENGTH
    }

    /// Pellet cull radius `1.5·S + 500`.
    #[inline]
    pub fn pellet_cull_radius(&self) -> f32 {
        self.shade_start() + PELLET_CULL_MARGIN
    }

    /// `true` when a pellet at `pos` would be culled by the shade census.
    #[inline]
    pub fn pellet_out_of_bounds(&self, pos: Vec2) -> bool {
        pos.length() > self.pellet_cull_radius()
    }

    /// World-wrap teleport (`BibitePropulsion`: leaves through the shade and
    /// re-enters 180° away when `|pos| − body_length >= 1.5·S + 1000`).
    ///
    /// Returns the new position when a wrap is due.
    pub fn wrap_position(&self, pos: Vec2, body_length: f32) -> Option<Vec2> {
        let limit = self.shade_end();
        if pos.length() - body_length >= limit {
            let target = limit - 0.95 * body_length;
            Some(-pos.normalize_or(Vec2::X) * target)
        } else {
            None
        }
    }

    /// Maximum absolute centre coordinate for a circular zone of `radius`
    /// (`Zone.Move`: `maxD = S − radius`).
    #[inline]
    pub fn zone_centre_limit(&self, radius: f32) -> f32 {
        self.sim_size - radius
    }

    /// Maximum centre `(x, y)` for a rectangular zone with the given half
    /// extents (`Zone.Move`: `S − rect.width`, `S − rect.height`).
    #[inline]
    pub fn zone_rect_centre_limit(&self, half_extents: Vec2) -> Vec2 {
        Vec2::new(
            self.sim_size - half_extents.x,
            self.sim_size - half_extents.y,
        )
    }
}

/// Default spatial-hash cell size for a simulation of half-size `sim_size`
/// (`max(32, sim_size/128)` keeps the grid modest for large worlds).
#[inline]
pub fn default_cell_size(sim_size: f32) -> f32 {
    (sim_size / 32.0).max(32.0)
}

/// Bounds-checked little-endian reader for checkpoint extension payloads.
struct CheckpointReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> CheckpointReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, len: usize) -> crate::error::Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| crate::error::Error::invalid_data("checkpoint length overflow"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| crate::error::Error::invalid_data("truncated checkpoint section"))?;
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> crate::error::Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> crate::error::Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self) -> crate::error::Result<u64> {
        let bytes = self.take(8)?;
        Ok(u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn f32(&mut self) -> crate::error::Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn vec2(&mut self) -> crate::error::Result<Vec2> {
        Ok(Vec2::new(self.f32()?, self.f32()?))
    }

    fn zone(&mut self) -> crate::error::Result<Option<ZoneId>> {
        if self.u8()? == 1 {
            Ok(Some(ZoneId::from_handle(crate::arena::Handle::new(
                self.u32()?,
                self.u32()?,
            ))))
        } else {
            Ok(None)
        }
    }
}

/// Cumulative runtime-only conservation terms for pellet matter.
///
/// These are never serialized and never influence the simulation; they are the
/// Rust side of `docs/design/FEEDING_METRICS.md` §3. Energy terms are in E,
/// matter terms in u². Body-owned corpse/rip/attack meat creation is folded
/// into `produced_meat_energy` by the body/egg/physics phase hooks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ConservationTotals {
    /// Energy created by initial zone seeding (plant).
    pub seeded_plant_energy: f64,
    /// Energy created by initial zone seeding (meat).
    pub seeded_meat_energy: f64,
    /// Energy added by zone production (plant).
    pub produced_plant_energy: f64,
    /// Energy added by zone production (meat).
    pub produced_meat_energy: f64,
    /// Energy removed by over-cap recycling (plant).
    pub recycled_plant_energy: f64,
    /// Energy removed by over-cap recycling (meat).
    pub recycled_meat_energy: f64,
    /// Energy removed by pellet decay (plant).
    pub decayed_plant_energy: f64,
    /// Energy removed by pellet decay (meat).
    pub decayed_meat_energy: f64,
    /// Energy removed by out-of-bounds culling (plant).
    pub culled_plant_energy: f64,
    /// Energy removed by out-of-bounds culling (meat).
    pub culled_meat_energy: f64,
    /// Energy removed by explicit `World::despawn_pellet` (plant).
    pub removed_plant_energy: f64,
    /// Energy removed by explicit `World::despawn_pellet` (meat).
    pub removed_meat_energy: f64,
    /// Plant matter consumed by bibites (body `FeedingCounters` deltas).
    pub consumed_plant_u2: f64,
    /// Meat matter consumed by bibites.
    pub consumed_meat_u2: f64,
    /// Plant consumed energy (`consumed_plant_u2 × plant density`).
    pub consumed_plant_energy: f64,
    /// Meat consumed energy.
    pub consumed_meat_energy: f64,
}

impl ConservationTotals {
    /// Plant energy residual over an interval:
    /// `Δstock − (Δseeded + Δproduced − Δconsumed − Δdecayed − Δculled −
    /// Δremoved − Δrecycled)`. `created_meat` is not part of the plant identity.
    #[must_use]
    pub fn plant_energy_residual(&self, start: &Self, stock_start: f64, stock_end: f64) -> f64 {
        let produced = (self.seeded_plant_energy - start.seeded_plant_energy)
            + (self.produced_plant_energy - start.produced_plant_energy);
        let removed = (self.consumed_plant_energy - start.consumed_plant_energy)
            + (self.decayed_plant_energy - start.decayed_plant_energy)
            + (self.culled_plant_energy - start.culled_plant_energy)
            + (self.removed_plant_energy - start.removed_plant_energy)
            + (self.recycled_plant_energy - start.recycled_plant_energy);
        (stock_end - stock_start) - (produced - removed)
    }

    /// Meat energy residual (diagnostic; corpse/meat creation is not captured).
    #[must_use]
    pub fn meat_energy_residual(&self, start: &Self, stock_start: f64, stock_end: f64) -> f64 {
        let produced = (self.seeded_meat_energy - start.seeded_meat_energy)
            + (self.produced_meat_energy - start.produced_meat_energy);
        let removed = (self.consumed_meat_energy - start.consumed_meat_energy)
            + (self.decayed_meat_energy - start.decayed_meat_energy)
            + (self.culled_meat_energy - start.culled_meat_energy)
            + (self.removed_meat_energy - start.removed_meat_energy)
            + (self.recycled_meat_energy - start.recycled_meat_energy);
        (stock_end - stock_start) - (produced - removed)
    }
}

/// Snapshot of conservation counters + live pellet stock energy at a sample.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ConservationSnapshot {
    /// Cumulative counters at the sample.
    pub totals: ConservationTotals,
    /// Live plant pellet energy (`PelletCounts::plant_biomass`).
    pub stock_plant_energy: f64,
    /// Live meat pellet energy.
    pub stock_meat_energy: f64,
    /// `created_meat` is not tracked yet (corpse path is body-owned).
    pub terms_missing: bool,
}

/// Result of a template placement (cursor spawn).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateSpawn {
    /// Template placed as a live bibite at the requested growth.
    Bibite(BibiteId),
    /// Template placed as an incubating egg (game `GrowthAtSpawn::Egg`).
    Egg(EggId),
}

fn normalize_tag(tag: Option<&str>) -> Option<String> {
    tag.map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
}

fn summary_entry<'a>(summaries: &'a mut Vec<TagSummary>, tag: &str) -> &'a mut TagSummary {
    if let Some(index) = summaries.iter().position(|summary| summary.tag == tag) {
        return &mut summaries[index];
    }
    summaries.push(TagSummary {
        tag: tag.to_owned(),
        ..TagSummary::default()
    });
    summaries.last_mut().expect("summary just pushed")
}

/// Aggregated live-bibite/egg group for one species tag (`TagsManager`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TagSummary {
    /// Tag string.
    pub tag: String,
    /// Live bibites carrying the tag.
    pub bibites: u32,
    /// Incubating eggs carrying the tag.
    pub eggs: u32,
    /// Sum of body+stored energy and egg energy (game `BibiteTag.energy`).
    pub energy: f32,
}

/// In-world challenge session state (`ChallengeManager`/`ChallengeTrackerPanel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChallengeState {
    /// Still running; checks happen once per simulated second.
    Running,
    /// Exit condition met (or explicit end).
    Ended,
}

/// Outcome of an ended challenge (`ChallengeEndPopup`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChallengeOutcome {
    /// Still running.
    Running,
    /// Ended with at least one star.
    Completed,
    /// Ended with zero stars.
    Failed,
}

/// High-score record for a challenge (`ChallengeScoreInfo`); wall-clock
/// timestamp is intentionally represented as simulated completion time.
#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeScoreInfo {
    /// Challenge name/key.
    pub challenge_name: String,
    /// Stars attained (0..=3).
    pub star_attained: u8,
    /// Final scoring-metric value.
    pub score: f32,
    /// Simulated time at completion (s).
    pub elapsed_s: f64,
    /// Champion template display name.
    pub champion_name: String,
    /// Champion template path.
    pub champion_path: String,
}

impl ChallengeScoreInfo {
    /// `ChallengesProgress.NameToKey`: the key under which a challenge's best
    /// result is stored (spaces removed, lower case).
    #[must_use]
    pub fn name_to_key(name: &str) -> String {
        name.replace(' ', "").to_lowercase()
    }

    /// `ChallengesProgress.TrySetHighScoreOfChallenge` decision (cs:54-89): a
    /// result replaces the stored best only if it is not NaN, does not have
    /// fewer stars than the stored best, and (when a stored score exists) is
    /// strictly better according to `highIsBetter`. `other` is the stored best,
    /// `None` when the challenge was never completed.
    #[must_use]
    pub fn beats(&self, other: Option<&Self>, high_is_better: bool) -> bool {
        if self.score.is_nan() {
            return false;
        }
        let Some(other) = other else {
            return true;
        };
        if other.star_attained > self.star_attained {
            return false;
        }
        if other.score.is_nan() {
            return true;
        }
        if high_is_better {
            self.score > other.score
        } else {
            self.score < other.score
        }
    }
}

/// Running challenge session: parameters, timer, score, stars, outcome and
/// champion identity for the viewer's tracker/end popup.
#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeSession {
    /// Challenge definition.
    pub parameters: ChallengeParameters,
    /// Display name (`challengeName`).
    pub challenge_name: String,
    /// Description text.
    pub description: String,
    /// Star description strings shown by the tracker.
    pub star_descriptions: [String; 3],
    /// Champion template display name.
    pub champion_name: String,
    /// Champion template path.
    pub champion_path: String,
    /// Simulated time when the challenge started.
    pub started_time: f64,
    /// Elapsed simulated seconds since start.
    pub elapsed_s: f64,
    /// Current score (`scoringMetric.Evaluate`).
    pub score: f32,
    /// Current stars (0..=3).
    pub stars: u8,
    /// Running/ended state.
    pub state: ChallengeState,
    /// Final outcome once ended.
    pub outcome: ChallengeOutcome,
    /// Game checks once per simulated second.
    check_accumulator: f32,
}

impl ChallengeSession {
    /// Creates a running session starting at `started_time` (usually
    /// `world.simulated_time` when the scenario starts).
    #[must_use]
    pub fn new(
        parameters: ChallengeParameters,
        challenge_name: impl Into<String>,
        description: impl Into<String>,
        champion_name: impl Into<String>,
        champion_path: impl Into<String>,
        started_time: f64,
    ) -> Self {
        Self {
            parameters,
            challenge_name: challenge_name.into(),
            description: description.into(),
            star_descriptions: [String::new(), String::new(), String::new()],
            champion_name: champion_name.into(),
            champion_path: champion_path.into(),
            started_time,
            elapsed_s: 0.0,
            score: 0.0,
            stars: 0,
            state: ChallengeState::Running,
            outcome: ChallengeOutcome::Running,
            check_accumulator: 0.0,
        }
    }

    /// Evaluates score/stars/exit immediately.
    pub fn update(&mut self, world: &World) {
        if self.state == ChallengeState::Ended {
            return;
        }
        self.elapsed_s = (world.simulated_time - self.started_time).max(0.0);
        self.score = world.challenge_metric(&self.parameters.scoring_metric);
        self.stars = world.challenge_stars(&self.parameters);
        let exit = self
            .parameters
            .exit_condition
            .evaluate(&|metric, arg| match metric {
                // The game starts a challenge in a fresh world, so its `Time`
                // metric counts from the challenge start.
                SimMetric::Time => (world.simulated_time - self.started_time).max(0.0) as f32,
                _ => world.metric_value(metric, arg),
            });
        if exit {
            self.state = ChallengeState::Ended;
            self.outcome = if self.stars > 0 {
                ChallengeOutcome::Completed
            } else {
                ChallengeOutcome::Failed
            };
        }
    }

    /// Advances the once-per-second tracker check. Returns true on the tick the
    /// challenge transitions to ended.
    pub fn tick(&mut self, world: &World, dt: f32) -> bool {
        if self.state == ChallengeState::Ended || dt <= 0.0 {
            return false;
        }
        self.check_accumulator += dt;
        let mut ended_now = false;
        while self.check_accumulator >= 1.0 {
            self.check_accumulator -= 1.0;
            self.update(world);
            if self.state == ChallengeState::Ended {
                ended_now = true;
                break;
            }
        }
        ended_now
    }

    /// Builds the final high-score record.
    #[must_use]
    pub fn score_info(&self) -> ChallengeScoreInfo {
        ChallengeScoreInfo {
            challenge_name: self.challenge_name.clone(),
            star_attained: self.stars,
            score: self.score,
            elapsed_s: self.elapsed_s,
            champion_name: self.champion_name.clone(),
            champion_path: self.champion_path.clone(),
        }
    }
}

/// Hatches kept for [`World::take_hatched_children`] when nothing takes them.
const HATCH_LOG_CAP: usize = 1024;

/// Chunks of the sensing jobs per worker of the pool (see [`World::step_sensing`]).
const SENSING_CHUNKS_PER_WORKER: usize = 4;

/// The canonical world container.
///
/// Holds every store the simulation phases touch; [`World::tick`] is being
/// extended phase-by-phase (W4 adds the body/physics phases).
pub struct World {
    /// Effective simulation settings (authoritative at runtime).
    pub settings: SimSettings,
    /// Simulation bounds and shade constants.
    pub bounds: WorldBounds,
    /// Zones (ordered; save/processing order).
    pub zones: ZoneStore,
    /// Bibites (body/organ/brain state; populated after construction by loaders
    /// or the spawner).
    pub bibites: BibiteStore,
    /// Eggs.
    pub eggs: EggStore,
    /// Pellets.
    pub pellets: PelletStore,
    /// Pheromone spots.
    pub pheromones: PheromoneStore,
    /// Spatial hash (bibites/pellets/pheromone spots/eggs).
    pub hash: SpatialHash,
    /// Scenario world tools (towers, colour killers) and the Red Death bloom.
    pub tools: ToolStore,
    /// Species registry (owned by the world; populated as bibites spawn).
    pub species: SpeciesRegistry,
    /// Scenario name as stored in the scene (save round-trip metadata).
    pub scenario_name: String,
    /// Scenario version string (save round-trip metadata).
    pub scenario_version: String,
    /// Scenario tags (save round-trip metadata).
    pub tags: Vec<String>,
    /// Bibite spawn rows (template paths + counts; the world W4 spawner consumes
    /// them, io reads them back for save round-trip).
    pub bibite_spawns: Vec<SpawnRow>,
    /// Zone group definitions the world was built from (scenario round-trip).
    pub zone_groups: Vec<settings::ZoneGroupSettings>,
    /// Settings animators (`settingsChangers`; drive phase 2 of the tick).
    pub settings_changers: Vec<SettingsChanger>,
    /// Challenge definition carried through load/export (`ScenarioSettings.challengeParameters`).
    pub challenge: Option<ChallengeParameters>,
    /// Decoded templates available to the spawner (`TemplateSource` contract).
    pub templates: Vec<TemplateSource>,
    /// Spawner cadence accumulator (1 s scaled coroutine in the game).
    pub spawner_accumulator: f32,
    /// Per-row `spawnProgress` for the fresh-scenario spawner coroutine.
    spawn_progress: Vec<f32>,
    /// Species founded by each fresh-scenario spawn row (descendant counts).
    spawn_row_species: Vec<Option<crate::ids::SpeciesId>>,
    /// RNG seed the world was constructed with (io supplies it on load).
    pub seed: u64,
    /// Opaque `data.bin` history blob (M1 pass-through; core never parses it).
    pub data_bin: Vec<u8>,
    /// Fixed-tick clock.
    pub clock: FixedClock,
    /// Simulated time in seconds (save `simulatedTime`; advanced by the clock).
    pub simulated_time: f64,
    /// World-level RNG stream (derived from the run seed).
    pub rng: Rng,
    /// Material decay period in ticks (`decayTPS`).
    pub decay_tps: u32,
    /// Statistics collector (parity §6.1 schema).
    pub(crate) stats: SimStats,
    /// Multi-resolution biomass/count history for the Graphs panel
    /// (`DataLogger`). Not part of checkpoints or the state fingerprint.
    pub data_logger: crate::datalog::DataLogger,
    /// Runtime-only cumulative pellet conservation counters.
    accounting: ConservationTotals,
    /// Previous per-bibite feeding counters (slot → (generation, counters)).
    feeding_prev: Vec<Option<(u32, crate::body::FeedingCounters)>>,
    /// Feeding-counter deltas since the last stats sample.
    pub(crate) feeding_interval: FeedingInterval,
    /// Per-tick phase wall-time breakdown (observational only).
    phase_timings: PhaseTimings,
    /// Work counters of the ticks (observational, like the timings; never saved).
    load_stats: crate::sim::LoadStats,
    /// Requested sensing worker count (1 = serial).
    threads: usize,
    /// Persistent sensing pool (`None` while serial, and during the ticks of a world too small for the pool: with no handle to it
    /// no stage can hand work over, so every stage runs inline).
    sensing_pool: Option<ThreadPool>,
    /// Whether the pool may be used: [`World::tick`] sets it from the way the tick runs (inline or on the pool, see `pool_tuner`);
    /// true until the first tick, for the stages the tests call by themselves.
    pool_wanted: bool,
    /// Sizes from which each stage of the tick runs on the worker pool (the gates the world was given: the tuner's levels of the pool are made from them).
    parallel_gates: crate::sim::ParallelGates,
    /// The sizes the tick that runs (or ran last) goes by: those of `parallel_gates` or of the level of the pool the tick runs at.
    active_gates: crate::sim::ParallelGates,
    /// Chooses, by timing the world's own ticks, whether a tick runs inline or on the pool ([`World::tick`]); idle in a world of one
    /// thread and with gates that are not `adaptive`.
    pool_tuner: PoolTuner,
    /// Reused per-worker query scratch for parallel sensing.
    sensing_worker_scratch: Vec<QueryScratch>,
    /// Reused per-stretch due-id partitions for parallel sensing.
    sensing_stretch_ids: Vec<Vec<BibiteId>>,
    /// Reused per-chunk result buffers.
    sensing_chunks: Vec<Vec<SensingOutcome>>,
    /// Reused list of bibites whose senses are due this tick.
    sensing_due_ids: Vec<BibiteId>,
    /// Reused list of the bibites the store removed since the last hash sync.
    bibite_removed_scratch: Vec<BibiteId>,
    /// `true` once any live/spawned bibite has `meta.is_source`; lets the
    /// pellet-producer phase skip its full population scan in source-free
    /// worlds (the synthetic benchmarks).
    has_sources: bool,
    /// Persistent result channel for parallel sensing jobs.
    #[allow(dead_code)]
    sensing_result_tx: Sender<(usize, QueryScratch, Vec<SensingOutcome>)>,
    #[allow(dead_code)]
    sensing_result_rx: Receiver<(usize, QueryScratch, Vec<SensingOutcome>)>,
    decay: DecayThrottle,
    // ---- W4 per-tick scratch (allocation-free after warm-up) ----
    bibite_scratch: BibiteScratch,
    events: Vec<BibiteEvent>,
    zone_circles: Vec<ZoneCircle>,
    senses_scratch: Vec<SensingOutcome>,
    query_scratch: QueryScratch,
    hatched: Vec<EggId>,
    /// Eggs that hatched, with the bibite each became (`EggHatching.newBornBody`), until a viewer
    /// takes them; bounded so unwatched runs do not grow it.
    hatched_children: Vec<(EggId, BibiteId)>,
    /// Natural births of a bibite whose brain has 100 hidden nodes or more since a viewer took the count (`ACH_BIBITE_EINSTEIN`).
    einstein_births: u32,
    aborted: Vec<(EggId, f32)>,
    egg_positions: Vec<(EggId, Vec2, f32)>,
    rad_targets: Vec<BibiteTarget>,
    color_candidates: Vec<ColorCandidate>,
    red_bibite_acc: Vec<(BibiteId, f32)>,
    red_pellet_acc: Vec<(PelletId, f32)>,
    producer_progress: Vec<(BibiteId, f32)>,
    ids_scratch: Vec<BibiteId>,
    pellet_ids_scratch: Vec<PelletId>,
    /// The pellet slots one hash sync visits (reused).
    pellet_dirty_scratch: Vec<u32>,
    animator_progress: f32,
    animator_started: Vec<bool>,
    animator_ended: Vec<bool>,
    /// Simulation speed (`Time.timeScale`, [`MIN_SPEED`] to [`MAX_SPEED`]); below 1, in [`SlowMotionMode::Vanilla`], a tick runs several
    /// `FixedUpdate`s of `base * speed` seconds (SPEC-001 D2).
    speed: f32,
    /// What a tick does below 1x (SPEC-035; run-time state like `speed`, not part of the game's save).
    slow_motion: SlowMotionMode,
    /// Slow-motion accumulator, in ticks: each tick adds 1 and each step takes `speed` (always 0 at `speed >= 1`).
    slow_step_acc: f64,
    /// `FixedUpdate`s the last tick ran (observational: not in checkpoints or the fingerprint).
    steps_last_tick: u32,
}

impl World {
    /// Creates an empty ecology world with game-default settings, then replaces
    /// the settings-derived state.
    ///
    /// Prefer [`World::new`] for scenario/load construction; this low-level
    /// constructor stays for tests and for callers that build stores manually.
    pub fn new_ecology(bounds: WorldBounds, globals: ZoneGlobals, seed: u64) -> Self {
        let extent = bounds.shade_end() + HASH_EXTENT_MARGIN;
        let hash = SpatialHash::new(
            Vec2::splat(-extent),
            Vec2::splat(extent),
            default_cell_size(bounds.sim_size()),
        );
        let (sensing_result_tx, sensing_result_rx) = mpsc::channel();
        let mut world = Self {
            settings: SimSettings::game_defaults(),
            bounds,
            zones: ZoneStore::new(bounds, globals, seed),
            bibites: BibiteStore::new(),
            eggs: EggStore::new(),
            pellets: PelletStore::new(),
            pheromones: PheromoneStore::new(),
            hash,
            tools: ToolStore::new(bounds.shade_end()),
            species: SpeciesRegistry::new(),
            scenario_name: String::new(),
            scenario_version: String::new(),
            tags: Vec::new(),
            bibite_spawns: Vec::new(),
            zone_groups: Vec::new(),
            settings_changers: Vec::new(),
            challenge: None,
            templates: Vec::new(),
            spawner_accumulator: 0.0,
            spawn_progress: Vec::new(),
            spawn_row_species: Vec::new(),
            seed,
            data_bin: Vec::new(),
            clock: FixedClock::default_rate(),
            simulated_time: 0.0,
            rng: Rng::derive(seed, domain::WORLD, 0),
            decay_tps: DEFAULT_DECAY_TPS,
            stats: SimStats::new(),
            data_logger: crate::datalog::DataLogger::new(),
            accounting: ConservationTotals::default(),
            feeding_prev: Vec::new(),
            feeding_interval: FeedingInterval::default(),
            phase_timings: PhaseTimings::new(),
            load_stats: crate::sim::LoadStats::default(),
            threads: 1,
            sensing_pool: None,
            pool_wanted: true,
            parallel_gates: crate::sim::ParallelGates::calibrated(),
            active_gates: crate::sim::ParallelGates::calibrated(),
            pool_tuner: PoolTuner::new(crate::sim::ParallelGates::calibrated().pool_prior()),
            sensing_worker_scratch: Vec::new(),
            sensing_stretch_ids: Vec::new(),
            sensing_chunks: Vec::new(),
            sensing_due_ids: Vec::new(),
            bibite_removed_scratch: Vec::new(),
            has_sources: false,
            sensing_result_tx,
            sensing_result_rx,
            decay: DecayThrottle::new(DEFAULT_DECAY_TPS),
            bibite_scratch: BibiteScratch::new(),
            events: Vec::new(),
            zone_circles: Vec::new(),
            senses_scratch: Vec::new(),
            query_scratch: QueryScratch::new(),
            hatched: Vec::new(),
            hatched_children: Vec::new(),
            einstein_births: 0,
            aborted: Vec::new(),
            egg_positions: Vec::new(),
            rad_targets: Vec::new(),
            color_candidates: Vec::new(),
            red_bibite_acc: Vec::new(),
            red_pellet_acc: Vec::new(),
            producer_progress: Vec::new(),
            ids_scratch: Vec::new(),
            pellet_ids_scratch: Vec::new(),
            pellet_dirty_scratch: Vec::new(),
            animator_progress: 0.0,
            animator_started: Vec::new(),
            animator_ended: Vec::new(),
            speed: 1.0,
            slow_motion: SlowMotionMode::Constant,
            slow_step_acc: 0.0,
            steps_last_tick: 0,
        };
        // Worlds start serial; `World::set_threads` propagates the current
        // setting to the body store's parallel-brain path.
        world.bibites.set_brain_threads(1);
        world
    }

    /// Canonical constructor for a new or loaded world.
    ///
    /// Builds every store from `settings` + `scenario`:
    ///
    /// 1. validates settings and scenario data (invalid data → [`Error`]),
    /// 2. derives `WorldBounds` from `independents.simulationSize` and the zone
    ///    globals from the settings (biomass density, fertility, pellet energy,
    ///    initial seeding, global zone speed, pellet-energy floor),
    /// 3. applies the settings material table to the pellet store,
    /// 4. builds the zone list (explicit zones first, then generated zone
    ///    groups, deterministic RNG from `seed`),
    /// 5. creates tools (rad/phero/killers; phero spots are emitted by the
    ///    first [`World::step_tools`] call),
    /// 6. spawns the scenario's initial pellets (hash-registered),
    /// 7. records scenario metadata (`name`/`version`/`tags`/`bibite_spawns`).
    ///
    /// # Load sequence for `bibites-io`
    ///
    /// Bibite and species content is **not** part of this call (it needs
    /// templates/genome decoding from io). After construction the loader must,
    /// in this order:
    /// 1. `world.bibites.set_settings(settings.clone())` is already done;
    /// 2. spawn saved bibites through the B2 save path (`BibiteStore::spawn_loaded`,
    ///    one `body::BibiteSave` per saved bibite) and eggs through
    ///    `EggStore::spawn_loaded`, then insert their hash entries via
    ///    `World::sync_bibite_hash` / egg equivalents;
    /// 3. restore the species registry through its io constructors
    ///    (`SpeciesRegistry` load accessors) and per-bibite `SpeciesId` links;
    /// 4. for a *new* scenario (not a save), call [`World::initial_seeding`]
    ///    explicitly when `settings.scenario.initial_seeding > 0` (the game seeds
    ///    a fresh world but never re-seeds on load).
    ///
    /// # Errors
    ///
    /// Returns [`Error::invalid_data`] when the settings or any scenario row is
    /// invalid (non-finite numbers, out-of-range zone/killer parameters, invalid
    /// pellet material/amount).
    pub fn new(settings: SimSettings, scenario: ScenarioData, seed: u64) -> Result<Self> {
        settings.validate()?;
        scenario.validate()?;
        let sim_size = settings.independents.simulation_size;
        if !sim_size.is_finite() || sim_size <= 0.0 {
            return Err(Error::invalid_data(
                "simulationSize is not a positive number",
            ));
        }
        let bounds = WorldBounds::new(sim_size);
        let globals = ZoneGlobals::from_settings(&settings);
        let mut world = Self::new_ecology(bounds, globals.clone(), seed);

        // Settings-derived state.
        world.settings = settings.clone();
        // Every pellet the world creates starts through `MatterPellet.StartPellet` -> `ToggleCollision(pelletCollision)`.
        world
            .pellets
            .set_spawn_rotation_frozen(!settings.scenario.pellet_collision);
        world.bibites = BibiteStore::with_settings(settings.clone());
        world.clock = FixedClock::new(settings.sim_tps);
        world.decay_tps = settings.decay_tps;
        world.decay = DecayThrottle::new(settings.decay_tps);
        // Red Death (`RedDeathBloomManager` subscribes to the loaded settings and starts as they say): a world made from a save or a scenario with the bloom
        // switched on has it from its first tick. Only an edit of the settings panel (`apply_settings`) set it before, so a loaded bloom hurt nothing, was
        // not smelled and drew nothing until some setting was touched.
        world.tools.red_death.base_damage = settings.scenario.red_death_base_damages;
        world.tools.red_death.damage_velocity = settings.scenario.red_death_damage_velocity;
        world
            .tools
            .red_death
            .set_enabled(settings.scenario.enable_red_death);
        world
            .tools
            .red_death
            .set_fill(settings.scenario.red_death_fill);

        // Material table from settings (spec §7: settings overrides defaults).
        let mut materials = MaterialTable::default();
        for kind in settings::MaterialKind::ALL {
            let runtime_kind = material_kind_from_settings(kind);
            *materials.get_mut(runtime_kind) =
                material_properties_from_settings(settings.materials.get(kind));
        }
        *world.pellets.materials_mut() = materials;
        world.pellets.recompute_counts();

        // Zones: explicit first, then generated groups.
        let explicit: Vec<crate::zone::ZoneConfig> = scenario
            .zones
            .iter()
            .map(crate::zone::ZoneConfig::from_settings)
            .collect();
        let groups: Vec<crate::zone::ZoneGroupConfig> = scenario
            .zone_groups
            .iter()
            .map(crate::zone::ZoneGroupConfig::from_settings)
            .collect();
        world.zones = ZoneStore::from_scenario(explicit, &groups, bounds, globals, seed);

        // Tools.
        for mut tower in scenario.rad_towers {
            tower.base.loaded = true;
            world.tools.add_rad_tower(tower);
        }
        for mut tower in scenario.phero_towers {
            tower.base.loaded = true;
            world.tools.add_phero_tower(tower);
        }
        for mut killer in scenario.color_killers {
            killer.base.loaded = true;
            world.tools.add_color_killer(killer);
        }

        // Initial pellets (material amount/pos already validated).
        for spawn in scenario.initial_pellets {
            world
                .spawn_pellet(spawn)
                .ok_or_else(|| Error::invalid_data("failed to spawn an initial pellet"))?;
        }
        world.pellets.recompute_counts();

        // Scenario round-trip metadata.
        world.scenario_name = scenario.name;
        world.scenario_version = scenario.version;
        world.tags = scenario.tags;
        world.bibite_spawns = scenario.bibite_spawns;
        // The zones a group generated live in the zone store (each tagged with its group); the group keeps no copy of them.
        world.zone_groups = scenario.zone_groups;
        for group in &mut world.zone_groups {
            group.zones.clear();
        }
        world.settings_changers = scenario.settings_changers;
        world.challenge = scenario.challenge;
        world
            .animator_started
            .resize(world.settings_changers.len(), false);
        world
            .animator_ended
            .resize(world.settings_changers.len(), false);
        Ok(world)
    }

    /// Creates a world around an already-built zone store (legacy load helper).
    ///
    /// Prefer [`World::new`]; this helper keeps game-default settings around the
    /// supplied zone store.
    pub fn from_zone_store(bounds: WorldBounds, zones: ZoneStore, seed: u64) -> Self {
        assert_eq!(
            bounds.sim_size(),
            zones.bounds.sim_size(),
            "zone store bounds must match world bounds"
        );
        let globals = zones.globals.clone();
        let mut world = Self::new_ecology(bounds, globals, seed);
        world.zones = zones;
        world
    }

    /// World-scope zone globals (TEMP model; settings land in W3).
    #[inline]
    pub fn globals(&self) -> &ZoneGlobals {
        &self.zones.globals
    }

    // -----------------------------------------------------------------------
    // Save/load accessor surface (io I4; no serde in core)
    // -----------------------------------------------------------------------

    /// Reads the world-owned scene metadata for `scene.bb8scene` (save path).
    #[must_use]
    pub fn scene(&self) -> WorldScene {
        WorldScene {
            name: self.scenario_name.clone(),
            version: self.scenario_version.clone(),
            simulated_time: self.simulated_time,
            tags: self.tags.clone(),
            bibite_spawns: self.bibite_spawns.clone(),
        }
    }

    /// Restores world-owned scene metadata (load path); does not touch entities.
    pub fn restore_scene(&mut self, scene: WorldScene) {
        self.scenario_name = scene.name;
        self.scenario_version = scene.version;
        self.simulated_time = scene.simulated_time;
        self.tags = scene.tags;
        self.bibite_spawns = scene.bibite_spawns;
    }

    /// Simulated time in seconds (`simulatedTime` round-trip).
    #[inline]
    pub fn simulated_time(&self) -> f64 {
        self.simulated_time
    }

    /// Sets simulated time (load path).
    #[inline]
    pub fn set_simulated_time(&mut self, seconds: f64) {
        self.simulated_time = seconds;
    }

    /// Replaces the whole zone store (load path; keeps the world's settings).
    pub fn set_zones(&mut self, zones: ZoneStore) {
        assert_eq!(
            zones.bounds.sim_size(),
            self.bounds.sim_size(),
            "zone store bounds must match world bounds"
        );
        self.zones = zones;
    }

    /// Replaces the whole tool store (load path; phero spots are re-created by
    /// the next [`Self::step_tools`] call).
    pub fn set_tools(&mut self, tools: ToolStore) {
        self.tools = tools;
        self.sync_pheromone_hash();
    }

    /// Species registry accessor (io read path).
    #[inline]
    pub fn species_registry(&self) -> &SpeciesRegistry {
        &self.species
    }

    /// Replaces the species registry (load path).
    #[inline]
    pub fn set_species_registry(&mut self, registry: SpeciesRegistry) {
        self.species = registry;
    }
}

#[cfg(test)]
mod animated_settings_guard;
mod fov;
mod io_surface;
mod pool_init;
mod spatial;
mod spawner;
mod step;
#[cfg(test)]
mod tests;

pub(crate) use fov::*;
pub use io_surface::*;
pub use pool_init::install_global_pool;
pub use spatial::*;
pub use step::random_inside_unit_circle;
