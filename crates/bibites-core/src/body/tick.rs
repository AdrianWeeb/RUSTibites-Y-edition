use super::*;

// ---------------------------------------------------------------------------
// B2b: per-bibite tick, brain/senses wiring, feeding, death/corpse
// ---------------------------------------------------------------------------

/// Physics tag kind for a pellet.
pub const TAG_KIND_PELLET: u8 = 3;

/// Physics tag of a pellet.
pub fn pellet_tag(id: PelletId) -> u64 {
    encode_tag(TAG_KIND_PELLET, id.handle())
}

/// Decodes a bibite id from a tag.
pub fn bibite_id_from_tag(tag: u64) -> Option<BibiteId> {
    (tag_kind(tag) == TAG_KIND_BIBITE).then(|| BibiteId::from_handle(decode_tag(tag)))
}

/// Decodes a pellet id from a tag.
pub fn pellet_id_from_tag(tag: u64) -> Option<PelletId> {
    (tag_kind(tag) == TAG_KIND_PELLET).then(|| PelletId::from_handle(decode_tag(tag)))
}

/// Decodes an egg id from a tag.
pub fn egg_id_from_tag(tag: u64) -> Option<EggId> {
    (tag_kind(tag) == TAG_KIND_EGG).then(|| EggId::from_handle(decode_tag(tag)))
}

/// Minimal zone geometry for void avoidance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoneCircle {
    /// Zone id.
    pub id: ZoneId,
    /// Centre.
    pub pos: Vec2,
    /// Radius.
    pub radius: f32,
    /// Rectangular zone.
    pub is_rect: bool,
    /// Rectangle half extents.
    pub half_extents: Vec2,
}

/// World-visible body events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BibiteEvent {
    /// A bite landed.
    Bitten {
        /// Biter.
        by: BibiteId,
        /// Victim.
        target: BibiteId,
        /// Damage applied.
        damage: f32,
    },
    /// A pellet was swallowed whole.
    Swallowed {
        /// Eater.
        by: BibiteId,
        /// Pellet.
        pellet: PelletId,
    },
    /// An egg was laid.
    EggLaid {
        /// Parent.
        by: BibiteId,
        /// Egg.
        egg: EggId,
    },
    /// A bibite died.
    Death {
        /// Victim.
        bibite: BibiteId,
        /// Cause.
        cause: DeathCause,
    },
}

/// What the body tick needs from the world (frozen `docs/INTERFACES.md` §5).
pub struct BibiteTickCtx<'a> {
    /// Pellets (feeding).
    pub pellets: &'a mut PelletStore,
    /// Pheromone spots (emission).
    pub pheromones: &'a mut PheromoneStore,
    /// Eggs (laying/hatching).
    pub eggs: &'a mut EggStore,
    /// Zone geometry (void avoidance; reserved until steering lands).
    pub zones: &'a [ZoneCircle],
    /// Live settings.
    pub settings: &'a SimSettings,
    /// Deterministic RNG.
    pub rng: &'a mut crate::rng::Rng,
    /// Reused scratch.
    pub scratch: &'a mut BibiteScratch,
    /// Events drained by the world.
    pub events: &'a mut Vec<BibiteEvent>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PendingBite {
    pub(super) by: BibiteId,
    pub(super) target: BibiteId,
    pub(super) damage: f32,
    pub(super) drain: bool,
    pub(super) knockback: f32,
    pub(super) direction: Vec2,
}

/// A holder let go of bibites with a strong negative grab (`ReleaseAndMaybeThrowAllHeldObjects`): they are thrown along its up vector, it recoils.
#[derive(Clone, Debug)]
pub(super) struct PendingThrow {
    pub(super) holder: BibiteId,
    pub(super) prey: Vec<BibiteId>,
    /// The held pellets: they share the force with the bibites (the game sums the masses of everything held).
    pub(super) pellets: Vec<PelletId>,
    pub(super) up: Vec2,
    /// `n_held` of the holder (pellets included): the share each object gets.
    pub(super) n_held: f32,
    pub(super) throwing_force_factor: f32,
    pub(super) jaw_strength: f32,
    pub(super) desire: f32,
    pub(super) jaw_mass: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PendingDeath {
    pub(super) id: BibiteId,
    pub(super) cause: DeathCause,
    pub(super) swallowed: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PendingSwallow {
    pub(super) predator: BibiteId,
    pub(super) prey: BibiteId,
}

impl PendingSwallow {
    pub(super) fn prey_tag(&self) -> u64 {
        bibite_tag(self.prey)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TargetSnapshot {
    pub(super) tag: u64,
    pub(super) is_pellet: bool,
    pub(super) is_egg: bool,
    pub(super) pos: Vec2,
    pub(super) radius: f32,
    pub(super) amount: f32,
    pub(super) material: u8,
    pub(super) max_health: f32,
    pub(super) real_body_area: f32,
    pub(super) internals_radius: f32,
    pub(super) effective_radius: f32,
    pub(super) armor_strength: f32,
    pub(super) body_length: f32,
    pub(super) meat_amount: f32,
    pub(super) stomach_amount: f32,
}

/// Reusable scratch buffers for the bibite phase.
#[derive(Clone, Debug, Default)]
pub struct BibiteScratch {
    /// Wall time of the body and bridge stages (observational only; the world drains it into its phase timings).
    pub clock: crate::sim::StageClock,
    pub(super) ids: Vec<BibiteId>,
    pub(super) bites: Vec<PendingBite>,
    pub(super) throws: Vec<PendingThrow>,
    pub(super) deaths: Vec<PendingDeath>,
    pub(super) swallows: Vec<PendingSwallow>,
    /// The relative pose of each held body at the grab, by the held body's tag and the holder's (a pellet may be held by several bibites at once): `(held tag, holder tag, the held body's origin in the holder's frame, the relative rotation)`.
    pub(super) weld_frames: Vec<(u64, u64, Vec2, f32)>,
    /// O(1) lookup from pellet handle slot -> index in `pellet_ids` (validated against `pellet_ids[idx] == pellet_id`).
    pub(super) pellet_body_offset: Vec<u32>,
    /// The grabs let go of this tick, `(holder tag, held tag)`: the game destroys a `FixedJoint2D` at the end of the frame, so the joint is still there for the physics
    /// steps of the tick in which the mouth lets go (the recoil of a throw is added to a holder that is still welded to what it held).
    pub(super) pending_releases: Vec<(u64, u64)>,
    /// Collider pairs in contact on the previous physics step; damage only
    /// fires for pairs that are new (`OnCollisionEnter2D`, `BibitePart.cs:47`).
    pub(super) prev_collisions: CollisionSet,
    /// Set after a checkpoint restore: the next physics step only records the
    /// pairs already touching (they are not new `OnCollisionEnter2D` events)
    /// and must not deal impact damage. A fresh world starts with `false`
    /// because its first contacts really are new.
    pub(super) suppress_collision_damage: bool,
    /// Bibite count at the start of the current tick (egg-limit check).
    pub(super) population: usize,
    pub(super) cur_collisions: CollisionSet,
    pub(super) physics_bodies: Vec<phys::PhysicsBody>,
    /// The first `kept_bibite_bodies` of `physics_bodies` are the bibites' bodies of the last step, in dense order: `bibite_ids` says
    /// whose, and their tags and colliders hold, but the motion of one the step did not need is an old one (SPEC-077, D6).
    pub(super) kept_bibite_bodies: usize,
    /// By dense position: what the kept body has that its motion does not change.
    pub(super) bibite_body_parts: Vec<phys::BodyParts>,
    /// The eggs' bodies, until the step's places are known.
    pub(super) egg_bodies: Vec<phys::PhysicsBody>,
    /// What is kept of each pellet for the step (see `pellet_rows`).
    pub(super) pellet_rows: super::pellet_rows::PelletRows,
    /// By place among the step's pellets: where each is when it starts.
    pub(super) pellet_starts: Vec<PelletPose>,
    pub(super) physics: phys::PhysicsScratch,
    pub(super) bibite_ids: Vec<BibiteId>,
    pub(super) pellet_ids: Vec<PelletId>,
    pub(super) egg_ids: Vec<EggId>,
    pub(super) due_ids: Vec<BibiteId>,
    pub(super) due_slots: Vec<u32>,
    pub(super) due_inputs: Vec<BrainInputs>,
    pub(super) due_outputs: Vec<BrainOutputs>,
    /// Dense rank of every record slot (`u32::MAX` for a slot without a live bibite): the order of the serial pass B.
    /// Built by the parallel pass A, for the split pass B.
    pub(super) rank: Vec<u32>,
    /// Slots of the records that have mouth targets (the parallel pass A lists them for the split pass B).
    pub(super) mouth_lane: Vec<u32>,
    /// The split pass B is in its dense-order stretch: a bibite looking at a target that comes after it in dense order reads
    /// the target's `pre_snapshots` entry (its state before pass B), as the serial order would.
    pub(super) split: bool,
    /// `(tag, snapshot)` of the bibite targets that a mouth-bearing bibite looks at before their own turn, sorted by tag.
    pub(super) pre_snapshots: Vec<(u64, Option<TargetSnapshot>)>,
    /// Per record slot: the sweep takes a snapshot of the bibite here before its pass-B turn (it is the bibite target of
    /// a bibite that comes before it in dense order).
    pub(super) snapshot_slots: Vec<bool>,
    /// Per record slot: the bibite is a mouth target of a bibite that comes after it in dense order, which reads its state as it
    /// stands after its own turn: that turn must be whole by the time the other's comes, so the rest of it is not left for the pool
    /// (see [`BibiteStore::pass_b_dense`]).
    pub(super) viewed_slots: Vec<bool>,
    /// How the pass-B turns were shared out between the pool and the calling thread.
    pub(super) lanes: PassBLanes,
    /// The pellets at rest that the physics bridge keeps out of the step.
    pub(super) sleep: PelletSleep,
    /// The coasting pellets due this tick (reused; see `pellet_sleep`).
    pub(super) coast_due: Vec<u32>,
    /// The corpses at rest that the physics bridge keeps out of the step (see `corpse_sleep`).
    pub(super) corpse_sleep: super::corpse_sleep::CorpseSleep,
    /// Per dense position of the last build: whether the corpse there sleeps (`corpse_sleep::ASLEEP`) (reused).
    pub(super) corpse_state: Vec<u8>,
    /// The step's contacts and triggers cut into rows per bibite, for the sweep after the step.
    pub(super) bridge: BridgeRows,
    /// Tests: `(viewer tag, target tag, snapshot)` of every mouth target a dense-order turn looked at, in order; a parallel
    /// tick must show exactly what the serial tick shows.
    #[cfg(test)]
    pub(crate) snapshot_log: Vec<(u64, u64, String)>,
    /// Tests: corpse turns the serial pass B took without `get_mut` (the pool counts its own in [`PassBLanes`]).
    #[cfg(test)]
    pub(crate) serial_corpse_turns: u64,
}

/// How the bibites' pass-B turns were shared between the worker pool and the calling thread over a run (observational).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassBLanes {
    /// Ticks on which the split pass B ran.
    pub ticks: u64,
    /// Turns that ran on the pool: bibites that touch nothing but themselves.
    pub light: u64,
    /// Turns that ran in dense order on the calling thread (a bibite with several reasons is counted once here).
    pub heavy: u64,
    /// Heavy turns of dead bodies (a corpse that bursts, or lays the eggs of its womb as it dies).
    pub dead: u64,
    /// Corpses whose decay the sweep took on the pool (the ones that did not burst are among the `light` turns too).
    pub corpses_in_sweep: u64,
    /// Heavy turns of bibites with something in the mouth.
    pub mouth: u64,
    /// Heavy turns of bibites holding a pellet.
    pub held: u64,
    /// Heavy turns of bibites that could vomit.
    pub vomit: u64,
    /// Heavy turns of bibites laying eggs.
    pub eggs: u64,
    /// Heavy turns of bibites emitting pheromone.
    pub emit: u64,
    /// Heavy turns whose head (the stomach, the womb, the fat, the movement) the sweep took on the pool.
    pub head_in_sweep: u64,
    /// Heavy turns whose last part (growth, healing, the clock) the pool took after the dense-order stretch.
    pub post_on_pool: u64,
}

/// What one stretch of records hands back from the pool in the body sweep.
#[derive(Default)]
pub(super) struct PoolPart {
    /// Slots whose turn needs the world's stores, with what the sweep already did of it (a mask of [`turn`] bits).
    pub(super) heavy: Vec<(u32, u8)>,
    /// `(dense rank, death)` of bibites whose health went non-finite in their pass-B turn on the pool.
    pub(super) deaths: Vec<(u32, PendingDeath)>,
    /// `(dense rank, death)` of the bibites pass A found starved.
    pub(super) starved: Vec<(u32, PendingDeath)>,
    /// `(tag, snapshot)` of the bibites that a mouth-bearing bibite before them in dense order looks at, taken before their turn.
    pub(super) snapshots: Vec<(u64, Option<TargetSnapshot>)>,
    pub(super) lanes: PassBLanes,
}

/// Records a pool worker takes through pass A, the brains and pass B together before it moves on to the next block, so that
/// the lines of a record that the three have in common are fetched from memory once and are still in the core's own cache for
/// the next (64 records with their hot lines are well under the 512 KB of a core's L2). Measured at 20,000 bibites, any block
/// from 16 to 1,024 records runs the same: the gain over three passes is in the memory trips and the three fork-joins saved.
pub(super) const SWEEP_BLOCK: usize = 24;

/// How many stretches of records each worker's share of a sweep over the records is cut into: the stretches are taken by whichever
/// worker is free, so the more of them there are, the less the slowest one holds the others up at the end of the sweep.
pub(super) const SWEEP_CHUNKS_PER_THREAD: usize = 16;

impl PassBLanes {
    pub(super) fn add_reasons(&mut self, reasons: u8) {
        self.heavy += 1;
        self.mouth += u64::from(reasons & heavy::MOUTH != 0);
        self.held += u64::from(reasons & heavy::HELD != 0);
        self.vomit += u64::from(reasons & heavy::VOMIT != 0);
        self.eggs += u64::from(reasons & heavy::EGGS != 0);
        self.emit += u64::from(reasons & heavy::EMIT != 0);
    }

    pub(super) fn merge(&mut self, other: &PassBLanes) {
        self.light += other.light;
        self.heavy += other.heavy;
        self.dead += other.dead;
        self.corpses_in_sweep += other.corpses_in_sweep;
        self.mouth += other.mouth;
        self.held += other.held;
        self.vomit += other.vomit;
        self.eggs += other.eggs;
        self.emit += other.emit;
        self.head_in_sweep += other.head_in_sweep;
        self.post_on_pool += other.post_on_pool;
    }
}

impl BibiteScratch {
    /// See [`phys::PhysicsScratch::forget_contact_impulses`].
    pub fn forget_contact_impulses(&mut self) {
        self.physics.forget_contact_impulses();
    }

    /// New scratch.
    pub fn new() -> Self {
        Self::default()
    }

    /// The copies of bodies and the hand-offs to the pool of the physics steps since [`BibiteScratch::reset_physics_work`].
    #[must_use]
    pub fn physics_work(&self) -> crate::sim::PhysicsWork {
        self.physics.work
    }

    /// Zeroes [`BibiteScratch::physics_work`].
    pub fn reset_physics_work(&mut self) {
        self.physics.work = crate::sim::PhysicsWork::default();
    }

    /// Moves the stage times of the body tick and of the physics step into `timings`.
    pub fn drain_clocks(
        &mut self,
        timings: &mut crate::sim::PhaseTimings,
        load: &mut crate::sim::LoadStats,
    ) {
        self.clock.drain_into(timings);
        self.physics.clock.drain_into(timings);
        self.physics.load.drain_into(load);
    }

    /// Forgets which collider pairs were touching (call after restoring a
    /// checkpoint or loading a scene into a running world).
    pub fn reset_collision_tracking(&mut self) {
        self.prev_collisions.clear();
        self.cur_collisions.clear();
        self.suppress_collision_damage = true;
    }

    /// The pass-B lane counters since the world was built.
    #[must_use]
    pub fn pass_b_lanes(&self) -> PassBLanes {
        self.lanes
    }

    /// What the resting-pellet layer of the physics bridge did.
    #[must_use]
    pub fn pellet_sleep_stats(&self) -> crate::pellet_sleep::SleepStats {
        self.sleep.stats()
    }

    /// Tests: lets the resting-pellet layer coast pellets or not.
    #[cfg(test)]
    pub(crate) fn set_pellet_coasting(&mut self, on: bool) {
        self.sleep.set_coasting(on);
    }

    /// Tests: what the resting-corpse layer of the physics bridge did.
    #[cfg(test)]
    pub(crate) fn corpse_sleep_stats(&self) -> super::corpse_sleep::CorpseSleepStats {
        self.corpse_sleep.stats()
    }

    /// Tests: lets the resting-corpse layer put corpses to sleep or not.
    #[cfg(test)]
    pub(crate) fn set_corpse_sleep(&mut self, on: bool) {
        self.corpse_sleep.off = !on;
    }

    /// Tests: makes the body of everything in the step, touched or not (SPEC-077, D6).
    #[cfg(test)]
    pub(crate) fn set_make_all_bodies(&mut self, on: bool) {
        self.physics.make_all = on;
    }

    /// Dense rank of the record `id` names (`u32::MAX` when it has no live record).
    pub(super) fn rank_of(&self, id: BibiteId) -> u32 {
        self.rank
            .get(id.handle().slot() as usize)
            .copied()
            .unwrap_or(u32::MAX)
    }

    /// Clears per-tick state.
    pub fn clear(&mut self) {
        self.ids.clear();
        self.bites.clear();
        self.throws.clear();
        self.pending_releases.clear();
        self.deaths.clear();
        self.swallows.clear();
        self.due_ids.clear();
        self.due_slots.clear();
        self.due_inputs.clear();
        self.due_outputs.clear();
    }

    /// Clears only the physics-bridge scratch lists.
    pub fn clear_physics(&mut self) {
        self.physics_bodies.clear();
        self.kept_bibite_bodies = 0;
        self.bibite_body_parts.clear();
        self.bibite_ids.clear();
        self.pellet_ids.clear();
        self.egg_ids.clear();
    }
}

impl BibiteRecord {
    /// Recomputes the derived organ constants for the current geometry.
    pub fn refresh_organs(&mut self, settings: &SimSettings) {
        let area = self.body.geometry.base_body_area;
        let genome = self.genome.clone();
        let rate = genome.metabolic_rate();
        self.stomach
            .set_area(area * genome.organ_area_portion(Gene::StomachWAG));
        self.fat
            .on_growth(genome.organ_area_portion(Gene::FatWAG), area);
        self.armor.update(
            genome.organ_area_portion(Gene::ArmorWAG),
            self.body.geometry.d1_size,
            self.body.geometry.inflate_factor,
            settings.materials.armor.cohesiveness,
        );
        self.body.set_armor_thickness(self.armor.thickness);
        self.egg_layer
            .set_area(area * genome.organ_area_portion(Gene::WombWAG));
        self.mouth_derived = mouth_derived(
            area,
            genome.organ_area_portion(Gene::MouthMusclesWAG),
            area * genome.organ_area_portion(Gene::ThroatWAG),
            rate,
            &mouth_settings(settings),
        );
        self.propulsion_derived = propulsion_derived(
            area * genome.organ_area_portion(Gene::MoveMusclesWAG),
            rate,
            &propulsion_settings(settings),
        );
        self.derived.brain_upkeep = brain_upkeep_per_second(&self.brain, settings);
        self.egg_layer.egg_energy = egg_energy_investment(
            genome.lay_body_energy(settings),
            self.derived.brain_upkeep,
            genome.gene(Gene::SizeRatio),
        );
    }
}

/// What a bibite showing its mouth targets sees of another bibite `r`, whose tag is `tag`.
///
/// `meat_amount` is `Meat.AmountOfEnergy(totalEnergy)` with the live fat and meat energy densities (`BibiteMouth.cs:479`), the same
/// expression `resolve_swallow` adds to the predator's stomach.
pub(super) fn bibite_snapshot(
    tag: u64,
    r: &BibiteRecord,
    motion: &BodyMotion,
    settings: &SimSettings,
) -> TargetSnapshot {
    TargetSnapshot {
        tag,
        pos: motion.pos,
        radius: r.derived.d1_size * 4.5,
        max_health: r.body.geometry.max_health,
        real_body_area: r.body.geometry.real_body_area,
        internals_radius: r.body.geometry.internals_radius,
        effective_radius: r.body.geometry.effective_radius,
        armor_strength: r.armor.effective_strength(),
        body_length: r.body.geometry.body_length,
        meat_amount: r.body.corpse_meat_energy(
            r.egg_layer.progress * r.egg_layer.egg_energy
                + r.fat.amount * settings.materials.fat.energy_density,
        ) / settings.materials.meat.energy_density,
        stomach_amount: r.stomach.total_amount(),
        ..TargetSnapshot::default()
    }
}

impl BibiteStore {
    pub(super) fn snapshot_target(
        &self,
        tag: u64,
        pellets: &PelletStore,
        settings: &SimSettings,
    ) -> Option<TargetSnapshot> {
        if let Some(id) = bibite_id_from_tag(tag) {
            let (r, motion) = self.get_with_motion(id)?;
            return Some(bibite_snapshot(tag, r, motion, settings));
        }
        if let Some(id) = pellet_id_from_tag(tag) {
            let view = pellets.get(id)?;
            return Some(TargetSnapshot {
                tag,
                is_pellet: true,
                pos: view.pos,
                radius: view.radius,
                amount: view.amount,
                material: match view.material {
                    MaterialKind::Plant => 0,
                    MaterialKind::Meat => 1,
                    _ => 0,
                },
                ..TargetSnapshot::default()
            });
        }
        egg_id_from_tag(tag).map(|_| TargetSnapshot {
            tag,
            is_egg: true,
            ..TargetSnapshot::default()
        })
    }

    /// Per-bibite phase-5 tick (body spec §2.3/§2.6).
    ///
    /// Two passes so the brain cadence can run as one batch (optionally on
    /// worker threads): pass A does energy/metabolism and assembles
    /// `BrainInputs` for due records; the batch steps every due brain; pass B
    /// runs organs/movement/mouth/growth/death in dense order, reading live
    /// brain node values. Serial and parallel batches are bit-identical.
    pub fn tick(&mut self, ctx: &mut BibiteTickCtx<'_>) {
        self.tick_inner(ctx, None);
    }

    /// Per-bibite phase-5 tick with a world-owned executor.
    ///
    /// Pass A (metabolism/cadence) runs over disjoint record chunks when the
    /// executor is parallel; due-brain collection is sorted by slot afterwards
    /// and deaths are merged in dense order, so the result is bit-identical to
    /// [`BibiteStore::tick`]. Pass B remains serial because organ/mouth effects
    /// touch shared pellet/egg stores and event order.
    pub fn tick_with_executor(
        &mut self,
        ctx: &mut BibiteTickCtx<'_>,
        executor: crate::sim::ParallelExecutor<'_>,
    ) {
        self.tick_inner(ctx, Some(executor));
    }

    pub(super) fn tick_inner(
        &mut self,
        ctx: &mut BibiteTickCtx<'_>,
        executor: Option<crate::sim::ParallelExecutor<'_>>,
    ) {
        ctx.scratch.population = self.len();
        self.epoch = self.epoch.wrapping_add(1).max(1);
        let mut lap = std::time::Instant::now();
        self.resolve_pending_deaths(
            ctx.pellets,
            ctx.eggs,
            ctx.scratch.population,
            ctx.settings,
            ctx.rng,
            ctx.events,
        );
        ctx.scratch
            .clock
            .lap(crate::sim::Stage::BodyDeaths, &mut lap);
        ctx.scratch.clear();
        let bs = BodySettings::from_sim_settings(ctx.settings);
        let dt = ctx.settings.step_dt();
        let plant_material = organ_material(&ctx.settings.materials.plant);
        let meat_material = organ_material(&ctx.settings.materials.meat);
        let fat_material = organ_material(&ctx.settings.materials.fat);
        let armor_material = organ_material(&ctx.settings.materials.armor);
        let env = OrganEnv {
            settings: ctx.settings,
            zones: ctx.zones,
            bs: &bs,
            dt,
            attacked_dmg_decay_factor: ATTACKED_DMG_DECAY_BASE.powf(dt),
            plant: &plant_material,
            meat: &meat_material,
            fat_params: &fat_material,
            armor_params: &armor_material,
            epoch: self.epoch,
        };
        // A world on the pool takes pass A, the brains and pass B through the records in one sweep (see `fused_body_tick`); the
        // others run the three passes one after the other, in dense order.
        let parallel = executor.is_some_and(|executor| {
            executor.is_parallel()
                && crate::sim::ParallelGates::workers_for(
                    self.records.len(),
                    self.gates.sweep,
                    executor.threads(),
                ) > 1
        });
        if parallel {
            let executor = executor.expect("parallel executor");
            self.fused_body_tick(ctx, &env, executor, &mut lap);
        } else {
            // The serial passes walk the ids of the start of the tick (the sweep takes slots, and ranks for the order).
            ctx.scratch.ids.extend(self.ids());
            let id_count = ctx.scratch.ids.len();
            for index in 0..id_count {
                let id = ctx.scratch.ids[index];
                self.tick_brain_pre(id, ctx);
            }
            ctx.scratch
                .clock
                .lap(crate::sim::Stage::BodyPassA, &mut lap);
            self.assemble_due_brain_inputs(ctx, executor);
            ctx.scratch
                .clock
                .lap(crate::sim::Stage::BodyAssemble, &mut lap);
            self.step_due_brains(ctx);
            ctx.scratch
                .clock
                .lap(crate::sim::Stage::BodyBrains, &mut lap);
            for index in 0..id_count {
                if let Some(ahead_id) = ctx.scratch.ids.get(index + 4)
                    && let Some(entry) = self.records.get(ahead_id.handle().slot() as usize)
                    && let Some(motion) = self.motions.get(ahead_id.handle().slot() as usize)
                {
                    prefetch_turn(
                        (entry as *const Option<BibiteRecord>).cast::<u8>(),
                        (motion as *const BodyMotion).cast::<u8>(),
                    );
                }
                let id = ctx.scratch.ids[index];
                self.tick_brain_post(id, ctx, &env);
            }
        }
        ctx.scratch
            .clock
            .lap(crate::sim::Stage::BodyPassB, &mut lap);
        let bite_count = ctx.scratch.bites.len();
        for index in 0..bite_count {
            let bite = ctx.scratch.bites[index];
            self.resolve_bite(
                bite,
                ctx.pellets,
                ctx.eggs,
                ctx.scratch.population,
                ctx.rng,
                ctx.settings,
                ctx.events,
            );
        }
        let throws = std::mem::take(&mut ctx.scratch.throws);
        for throw in &throws {
            self.resolve_throw(throw, ctx.pellets, ctx.settings);
        }
        ctx.scratch.throws = throws;
        let swallow_count = ctx.scratch.swallows.len();
        for index in 0..swallow_count {
            let swallow = ctx.scratch.swallows[index];
            self.resolve_swallow(swallow, ctx);
        }
        let death_count = ctx.scratch.deaths.len();
        for index in 0..death_count {
            let death = ctx.scratch.deaths[index];
            self.resolve_death(death, ctx);
        }
        ctx.scratch
            .clock
            .lap(crate::sim::Stage::BodyTails, &mut lap);
    }

    /// The body tick of a world on the pool, with the same result as pass A, the brains and pass B one after the other in
    /// dense order.
    ///
    /// Pass A, the brain steps and the part of pass B that touches nothing but the bibite itself each read and write one
    /// record (see [`OrganShared`] and [`pass_b_heavy_reasons`]), so a worker takes its stretch of records through all three
    /// block by block: the lines of a record that the three have in common are pulled in from memory once and are in the core's
    /// own cache for the others. What crosses records is kept as it was:
    /// - a bibite's turn changes its own record and, only when it has something in its mouth or held, lays an egg, vomits or
    ///   emits pheromone, the world's stores; it reads another bibite only through its mouth targets. The turns that reach no
    ///   store run in the sweep, in any order; the others run afterwards in dense order ([`Self::pass_b_dense`]), exactly as
    ///   they would have among the rest;
    /// - what a dense-order turn reads of the others must be what the serial order shows it: a target before it in dense order
    ///   has had its turn in both orders (live read); a target after it has not had it yet in the serial order but may have had
    ///   it in the sweep, so its state after pass A and its brain step and before its turn is taken in the sweep, by the worker
    ///   that has the target's record (a bibite is only a mouth target of another when they touch, so there are few), and
    ///   kept in `pre_snapshots`; pellets and eggs are only changed by dense-order turns (live read);
    /// - the starvation deaths pass A finds are queued in dense order, and then those of pass B (in the sweep or not), in dense
    ///   order.
    pub(super) fn fused_body_tick(
        &mut self,
        ctx: &mut BibiteTickCtx<'_>,
        env: &OrganEnv<'_>,
        executor: crate::sim::ParallelExecutor<'_>,
        lap: &mut std::time::Instant,
    ) {
        // Dense rank of every slot: the order the serial passes visit the bibites in (a copy: the dense-order turns may remove
        // records, and the ranks are those of the start of the tick).
        self.copy_dense_ranks(&mut ctx.scratch.rank);
        let workers = crate::sim::ParallelGates::workers_for(
            self.records.len(),
            self.gates.sweep,
            executor.threads(),
        );
        let chunk_len = crate::sim::ParallelGates::chunk_len(
            self.records.len(),
            self.gates.sweep,
            workers,
            SWEEP_CHUNKS_PER_THREAD,
        );
        // The bibites with something in their mouth, in slot order (almost none have), and the bibite targets among theirs
        // that come after them in dense order: those are the ones whose state before their own turn is wanted.
        let mut mouth_lane = std::mem::take(&mut ctx.scratch.mouth_lane);
        mouth_lane.clear();
        if self.mouth_candidates_valid {
            // The sweep after the last step listed the bibites with mouth targets (and nothing gives a bibite any since): the
            // list is for this tick only, and each record is looked at again, as the scan would have.
            for &slot in &self.mouth_candidates {
                if self
                    .records
                    .get(slot as usize)
                    .and_then(|entry| entry.as_ref())
                    .is_some_and(|record| record.n_mouth_targets > 0)
                {
                    mouth_lane.push(slot);
                }
            }
            #[cfg(test)]
            {
                let scanned: Vec<u32> = self
                    .records
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.as_ref().is_some_and(|r| r.n_mouth_targets > 0))
                    .map(|(slot, _)| slot as u32)
                    .collect();
                assert_eq!(
                    mouth_lane, scanned,
                    "the list of bibites with mouth targets differs from a scan over every record"
                );
            }
        } else {
            let lanes: Vec<Vec<u32>> = self
                .records
                .par_chunks(chunk_len)
                .enumerate()
                .map(|(index, chunk)| {
                    let base = index * chunk_len;
                    chunk
                        .iter()
                        .enumerate()
                        .filter_map(|(offset, entry)| {
                            entry
                                .as_ref()
                                .filter(|record| record.n_mouth_targets > 0)
                                .map(|_| (base + offset) as u32)
                        })
                        .collect()
                })
                .collect();
            for lane in lanes {
                mouth_lane.extend(lane);
            }
        }
        self.mouth_candidates_valid = false;
        let mut wanted: Vec<u64> = Vec::new();
        let mut snapshot_slots = std::mem::take(&mut ctx.scratch.snapshot_slots);
        snapshot_slots.clear();
        snapshot_slots.resize(self.records.len(), false);
        let mut viewed_slots = std::mem::take(&mut ctx.scratch.viewed_slots);
        viewed_slots.clear();
        viewed_slots.resize(self.records.len(), false);
        for &slot in &mouth_lane {
            let Some(record) = self
                .records
                .get(slot as usize)
                .and_then(|entry| entry.as_ref())
            else {
                continue;
            };
            let own_rank = ctx.scratch.rank_of(record.id);
            for &tag in &record.mouth_targets[..record.n_mouth_targets as usize] {
                let Some(target) = bibite_id_from_tag(tag) else {
                    continue;
                };
                if ctx.scratch.rank_of(target) <= own_rank {
                    // A target before the viewer in dense order is read as it stands after its own turn (a target after it is read
                    // from the snapshot the sweep took before that turn), so that turn must be whole when the viewer's comes.
                    if let Some(flag) = viewed_slots.get_mut(target.handle().slot() as usize) {
                        *flag = true;
                    }
                }
                if ctx.scratch.rank_of(target) > own_rank {
                    wanted.push(tag);
                    if let Some(flag) = snapshot_slots.get_mut(target.handle().slot() as usize) {
                        *flag = true;
                    }
                }
            }
        }
        wanted.sort_unstable();
        wanted.dedup();

        // The sweep.
        let settings = ctx.settings;
        let period = settings.brain_tps as f32 / settings.sim_tps.max(1) as f32;
        let rank: &[u32] = &ctx.scratch.rank;
        let wanted_tags: &[u64] = &wanted;
        let wanted_slots: &[bool] = &snapshot_slots;
        let pellets_ref: &PelletStore = &*ctx.pellets;
        let split_turns = split_turns_enabled();
        let parts: Vec<PoolPart> = self
            .records
            .par_chunks_mut(chunk_len)
            .zip(self.motions.par_chunks_mut(chunk_len))
            .zip(self.pose_flags.par_chunks_mut(chunk_len))
            .zip(self.throttles.par_chunks_mut(chunk_len))
            .map_init(
                || Vec::with_capacity(SWEEP_BLOCK),
                |due, (((chunk, motion_chunk), flag_chunk), throttle_chunk)| {
                    let mut part = PoolPart::default();
                    for (((block, motion_block), flag_block), throttle_block) in chunk
                        .chunks_mut(SWEEP_BLOCK)
                        .zip(motion_chunk.chunks_mut(SWEEP_BLOCK))
                        .zip(flag_chunk.chunks_mut(SWEEP_BLOCK))
                        .zip(throttle_chunk.chunks_mut(SWEEP_BLOCK))
                    {
                        // Pass A: metabolism and upkeep, the cadences, who is due for a brain step.
                        due.clear();
                        for (offset, (entry, throttle)) in
                            block.iter_mut().zip(throttle_block.iter_mut()).enumerate()
                        {
                            let Some(record) = entry.as_mut() else {
                                continue;
                            };
                            let (is_due, death) =
                                Self::tick_brain_pre_record(record, throttle, settings);
                            if is_due {
                                due.push(offset);
                            }
                            if let Some(death) = death {
                                part.starved
                                    .push((rank[record.id.handle().slot() as usize], death));
                            }
                        }
                        // The brains that are due (batched in 8/4-wide SIMD groups when >= 4 are due in the block).
                        if due.len() >= 4 {
                            let n_due = due.len();
                            let mut due_inputs = [BrainInputs::new(); SWEEP_BLOCK];
                            let mut due_brains: Vec<&mut Brain> = Vec::with_capacity(n_due);
                            let mut due_outs: Vec<&mut [f32; N_OUTPUTS]> =
                                Vec::with_capacity(n_due);
                            let mut cursor = 0usize;
                            for (offset, entry) in block.iter_mut().enumerate() {
                                if cursor >= n_due {
                                    break;
                                }
                                if offset != due[cursor] {
                                    continue;
                                }
                                if let Some(record) = entry.as_mut() {
                                    due_inputs[cursor] = Self::assemble_record_inputs(record);
                                    record.cached_outputs_valid = true;
                                    due_brains.push(&mut record.brain);
                                    due_outs.push(&mut record.cached_outputs);
                                }
                                cursor += 1;
                            }
                            let len = due_brains.len();
                            Brain::step_batch_into(
                                &mut due_brains,
                                &due_inputs[..len],
                                period,
                                &mut due_outs,
                            );
                        } else {
                            for &offset in due.iter() {
                                if let Some(record) = block[offset].as_mut() {
                                    let inputs = Self::assemble_record_inputs(record);
                                    record.brain.step_into(
                                        &inputs,
                                        period,
                                        &mut record.cached_outputs,
                                    );
                                    record.cached_outputs_valid = true;
                                }
                            }
                        }
                        // Pass B for the turns that touch nothing but their own record.
                        for ((entry, motion), flags) in block
                            .iter_mut()
                            .zip(motion_block.iter_mut())
                            .zip(flag_block.iter_mut())
                        {
                            let Some(record) = entry.as_mut() else {
                                continue;
                            };
                            let slot = record.id.handle().slot();
                            if wanted_slots.get(slot as usize).copied().unwrap_or(false) {
                                let tag = bibite_tag(record.id);
                                if wanted_tags.binary_search(&tag).is_ok() {
                                    part.snapshots.push((
                                        tag,
                                        Some(bibite_snapshot(tag, record, motion, settings)),
                                    ));
                                }
                            }
                            if record.body.dead {
                                // A corpse's turn is its decay, which touches nothing but its own record (`corpse_tick`), unless the body died
                                // this tick with eggs in its womb (`OnDeathStatusChange` lays them into the world's egg store: that turn stays
                                // whole in dense order). A corpse the decay bursts leaves the meat pile, the spilled stomach and its removal to
                                // its place in the dense order (they reach the pellets, the random numbers and the store). What the others see
                                // of it is as before: a mouth before it in dense order reads the snapshot taken above, before the decay; one
                                // after it reads the record, decayed, or finds it gone; bites and swallows are applied after every turn.
                                // (Most bodies of an old world are corpses: 18,000 of Ringworld's 32,765, every one of them a turn in a row on
                                // one thread before this.)
                                let lays_eggs = record.body.dying
                                    && record.born
                                    && record.egg_layer.n_eggs() > 0;
                                if !split_turns || lays_eggs {
                                    motion.phys_stamp = 0;
                                    *flags = 0;
                                    part.heavy.push((slot, 0));
                                    part.lanes.dead += 1;
                                    part.lanes.heavy += 1;
                                    continue;
                                }
                                part.lanes.corpses_in_sweep += 1;
                                if record.body.corpse_tick(env.dt, env.bs).exploded {
                                    motion.phys_stamp = 0;
                                    *flags = 0;
                                    part.heavy.push((slot, turn::CORPSE_DONE));
                                    part.lanes.dead += 1;
                                    part.lanes.heavy += 1;
                                } else {
                                    // `corpse_tick` only mutates health/energy/decay, never geometry or organ masses;
                                    // compute the rigid-body cache once after spawn/bite/settings change and re-stamp on
                                    // subsequent ticks so corpses also hit the 64-byte motion column path in `build-bibites`.
                                    if motion.phys_stamp == 0 {
                                        record.refresh_physics_cache(motion, env);
                                    } else {
                                        motion.phys_stamp = env.epoch;
                                    }
                                    motion.describe(flags, record);
                                    part.lanes.light += 1;
                                }
                                continue;
                            }
                            if !record.born || !record.is_ready {
                                motion.describe(flags, record);
                                continue;
                            }
                            let outputs = record.outputs_cached();
                            let reasons =
                                pass_b_heavy_reasons(record, &outputs, env.settings, env.dt);
                            if reasons != 0 {
                                let mut done = 0;
                                // The head of the turn (the counters, the stomach, the womb, the fat, the movement, the mouth's latching of
                                // the outputs) touches nothing but this record when no egg is to be laid, so it is taken here whatever else
                                // the turn will do. (A revival step comes before it in the dense order: those turns stay whole.)
                                #[allow(clippy::neg_cmp_op_on_partial_ord)]
                                if split_turns
                                    && reasons & heavy::EGGS == 0
                                    && !(record.body.corpse_decay > 0.0)
                                {
                                    let up =
                                        pass_b_head(record, motion, &mut LocalOnly, env, &outputs);
                                    // Most bibites with mouth/held targets are idle this tick (in bite cooldown,
                                    // not releasing, not grabbing a new target, and no live plant pellet in mouth):
                                    // finish `pass_b_post` right here in the parallel sweep with `record` hot in L1.
                                    if !cfg!(test)
                                        && reasons & heavy::EMIT == 0
                                        && mouth_is_idle(record, &outputs, pellets_ref)
                                    {
                                        part.lanes.light += 1;
                                        if pass_b_post(
                                            record,
                                            motion,
                                            &mut LocalOnly,
                                            env,
                                            &outputs,
                                            up,
                                        ) {
                                            part.deaths.push((
                                                rank[slot as usize],
                                                PendingDeath {
                                                    id: record.id,
                                                    cause: DeathCause::Starvation,
                                                    swallowed: false,
                                                },
                                            ));
                                        }
                                        motion.describe(flags, record);
                                        continue;
                                    }
                                    part.lanes.head_in_sweep += 1;
                                    done = turn::HEAD_DONE;
                                    if reasons & heavy::EMIT != 0 {
                                        done |= turn::EMITS;
                                    }
                                }
                                motion.phys_stamp = 0;
                                *flags = 0;
                                part.heavy.push((slot, done));
                                part.lanes.add_reasons(reasons);
                                continue;
                            }
                            part.lanes.light += 1;
                            if pass_b_live(record, motion, &mut LocalOnly, env, &outputs, &[]) {
                                part.deaths.push((
                                    rank[slot as usize],
                                    PendingDeath {
                                        id: record.id,
                                        cause: DeathCause::Starvation,
                                        swallowed: false,
                                    },
                                ));
                            }
                            motion.describe(flags, record);
                        }
                    }
                    part
                },
            )
            .collect();
        let mut heavy_slots: Vec<(u32, u8)> = Vec::new();
        let mut pool_deaths: Vec<(u32, PendingDeath)> = Vec::new();
        let mut starved: Vec<(u32, PendingDeath)> = Vec::new();
        let mut snapshots: Vec<(u64, Option<TargetSnapshot>)> = Vec::new();
        for part in parts {
            heavy_slots.extend(part.heavy);
            pool_deaths.extend(part.deaths);
            starved.extend(part.starved);
            snapshots.extend(part.snapshots);
            ctx.scratch.lanes.merge(&part.lanes);
        }
        ctx.scratch.lanes.ticks += 1;
        // Pass A's starvation deaths, in dense order.
        starved.sort_unstable_by_key(|(rank, _)| *rank);
        ctx.scratch
            .deaths
            .extend(starved.into_iter().map(|(_, death)| death));
        // A first look at every bibite target that comes after its viewer: the sweep took the state of the ones that exist, and
        // the others (gone, or a slot another bibite has) read as nothing.
        snapshots.sort_unstable_by_key(|(tag, _)| *tag);
        let mut pre = std::mem::take(&mut ctx.scratch.pre_snapshots);
        pre.clear();
        for &tag in &wanted {
            match snapshots.binary_search_by_key(&tag, |(entry, _)| *entry) {
                Ok(index) => pre.push(snapshots[index]),
                Err(_) => pre.push((tag, None)),
            }
        }
        ctx.scratch.pre_snapshots = pre;
        ctx.scratch.mouth_lane = mouth_lane;
        ctx.scratch.snapshot_slots = snapshot_slots;
        ctx.scratch.viewed_slots = viewed_slots;
        ctx.scratch.clock.lap(crate::sim::Stage::BodySweep, lap);
        self.pass_b_dense(ctx, env, executor, heavy_slots, pool_deaths);
    }

    /// The pass-B turns that need the world's stores, in dense order (see [`Self::fused_body_tick`]), and the starvation
    /// deaths of the pass-B turns that ran in the sweep merged with theirs in dense order.
    pub(super) fn pass_b_dense(
        &mut self,
        ctx: &mut BibiteTickCtx<'_>,
        env: &OrganEnv<'_>,
        executor: crate::sim::ParallelExecutor<'_>,
        mut heavy_slots: Vec<(u32, u8)>,
        mut pool_deaths: Vec<(u32, PendingDeath)>,
    ) {
        heavy_slots.sort_unstable_by_key(|(slot, _)| ctx.scratch.rank[*slot as usize]);
        let first_death = ctx.scratch.deaths.len();
        // The turns whose head the sweep took have only the mouth left that reaches the world's stores. With enough of them the pool
        // takes the rest of those turns too, after this stretch (the growth, the healing, the clock, the propulsion bookkeeping: one
        // record each), except for the bibites a later turn of this stretch may look at (they are whole when it comes) and the ones
        // that have a pheromone puff to make.
        let split_turns = heavy_slots
            .iter()
            .filter(|(_, done)| done & turn::HEAD_DONE != 0)
            .count();
        let leave_to_pool = executor.is_parallel() && split_turns >= self.gates.brains.max(1);
        let mut deferred: Vec<u32> = Vec::new();
        ctx.scratch.split = true;
        for position in 0..heavy_slots.len() {
            // The records of the turns a few places ahead are asked for now: these are the bibites with something in their
            // mouths, a few in a hundred, and their records are in memory (the sweep went through all the others since).
            for ahead in [position + 3, position + 6] {
                if let Some((slot, _)) = heavy_slots.get(ahead)
                    && let Some(entry) = self.records.get(*slot as usize)
                    && let Some(motion) = self.motions.get(*slot as usize)
                {
                    prefetch_turn(
                        (entry as *const Option<BibiteRecord>).cast::<u8>(),
                        (motion as *const BodyMotion).cast::<u8>(),
                    );
                }
            }
            let (slot, done) = heavy_slots[position];
            let Some(id) = self
                .records
                .get(slot as usize)
                .and_then(|entry| entry.as_ref())
                .map(|record| record.id)
            else {
                continue;
            };
            if done & turn::CORPSE_DONE != 0 {
                self.burst_corpse(id, ctx);
            } else if done & turn::HEAD_DONE != 0 {
                let leave = leave_to_pool
                    && done & turn::EMITS == 0
                    && !ctx
                        .scratch
                        .viewed_slots
                        .get(slot as usize)
                        .copied()
                        .unwrap_or(true);
                if self.tick_brain_post_split(id, ctx, env, leave) {
                    deferred.push(slot);
                }
            } else {
                self.tick_brain_post(id, ctx, env);
            }
        }
        ctx.scratch.split = false;
        if !deferred.is_empty() {
            // The rest of the left turns, on the pool: a worker takes a stretch of the slots and does the turns of the left ones in it.
            deferred.sort_unstable();
            let workers = crate::sim::ParallelGates::workers_for(
                deferred.len(),
                self.gates.brains.max(1),
                executor.threads(),
            );
            let chunk_len = self.records.len().div_ceil(workers.max(1) * 4).max(1);
            let rank: &[u32] = &ctx.scratch.rank;
            let slots: &[u32] = &deferred;
            let parts: Vec<Vec<(u32, PendingDeath)>> = self
                .records
                .par_chunks_mut(chunk_len)
                .zip(self.motions.par_chunks_mut(chunk_len))
                .zip(self.pose_flags.par_chunks_mut(chunk_len))
                .enumerate()
                .map(|(index, ((chunk, motion_chunk), flag_chunk))| {
                    let base = index * chunk_len;
                    let first = slots.partition_point(|slot| (*slot as usize) < base);
                    let end = slots.partition_point(|slot| (*slot as usize) < base + chunk.len());
                    let mut deaths = Vec::new();
                    for &slot in &slots[first..end] {
                        let offset = slot as usize - base;
                        let Some(record) = chunk[offset].as_mut() else {
                            continue;
                        };
                        let motion = &mut motion_chunk[offset];
                        let outputs = record.outputs_cached();
                        let up = crate::math::unity::transform_up(motion.rot);
                        if pass_b_post(record, motion, &mut LocalOnly, env, &outputs, up) {
                            deaths.push((
                                rank[slot as usize],
                                PendingDeath {
                                    id: record.id,
                                    cause: DeathCause::Starvation,
                                    swallowed: false,
                                },
                            ));
                        }
                        motion.describe(&mut flag_chunk[offset], record);
                    }
                    deaths
                })
                .collect();
            for part in parts {
                pool_deaths.extend(part);
            }
            ctx.scratch.lanes.post_on_pool += deferred.len() as u64;
        }
        if !pool_deaths.is_empty() {
            let dense_deaths: Vec<PendingDeath> = ctx.scratch.deaths.drain(first_death..).collect();
            pool_deaths.extend(
                dense_deaths
                    .into_iter()
                    .map(|death| (ctx.scratch.rank_of(death.id), death)),
            );
            pool_deaths.sort_unstable_by_key(|(rank, _)| *rank);
            ctx.scratch
                .deaths
                .extend(pool_deaths.into_iter().map(|(_, death)| death));
        }
    }

    /// Pass A for one record. Returns `(due_for_brain, starvation_death)`.
    pub(super) fn tick_brain_pre_record(
        record: &mut BibiteRecord,
        throttle: &mut SenseThrottle,
        settings: &SimSettings,
    ) -> (bool, Option<PendingDeath>) {
        let dt = settings.step_dt();
        if record.body.dead || !record.born || !record.is_ready {
            return (false, None);
        }
        // `UseEnergy((metabolism + brain.brainUpkeepCost) * Time.fixedDeltaTime)`: the argument is one double expression rounded once.
        let upkeep = ((f64::from(record.body.metabolism) + f64::from(record.derived.brain_upkeep))
            * f64::from(dt)) as f32;
        // A new frame of the game: the `Hurting` calls of the last one are over (see `BodyState::lethal_hurt`).
        record.body.lethal_hurt = false;
        let spend = record.body.use_energy(upkeep, true);
        let mut death = None;
        if spend.died {
            death = Some(PendingDeath {
                id: record.id,
                cause: DeathCause::Starvation,
                swallowed: false,
            });
        }
        throttle.brain_counter += 1;
        let mut due = false;
        // The game SUBTRACTS the period (`brainTicksCount -= brainTickFactor`, `visionLookupCount -= visionLookupPeriod`, `visionSensingCount -= visionSensingPeriod`), so a counter
        // that is above its period (the setting was lowered while the world ran) stays above it; resetting to 0 gave the same schedule only while the counters were below it.
        let brain_period = settings.brain_tps.max(1);
        if throttle.brain_counter >= brain_period {
            throttle.brain_counter -= brain_period;
            throttle.lookup_counter += 1;
            let lookup_period = settings.vision_lookup_updates.max(1);
            if throttle.lookup_counter >= lookup_period {
                throttle.lookup_counter -= lookup_period;
            }
            throttle.sense_counter += 1;
            let sense_period = settings.vision_sense_updates.max(1);
            if throttle.sense_counter >= sense_period {
                throttle.sense_counter -= sense_period;
            }
            due = true;
        }
        (due, death)
    }

    /// Pass A: base metabolism/upkeep spend, sense-throttle cadence and due
    /// collection. No organ/movement/energy-side cross-record effects.
    #[inline]
    pub(super) fn tick_brain_pre(&mut self, id: BibiteId, ctx: &mut BibiteTickCtx<'_>) {
        // Pass A does nothing to a corpse, and `get_mut` would mark its summary for a rebuild.
        if self.get(id).is_some_and(|record| record.body.dead) {
            return;
        }
        let Some(slot) = self.slot_of(id) else {
            return;
        };
        let mut throttle = self.throttles[slot];
        let Some(record) = self.get_mut(id) else {
            return;
        };
        let (due, death) = Self::tick_brain_pre_record(record, &mut throttle, ctx.settings);
        self.throttles[slot] = throttle;
        if due {
            ctx.scratch.due_ids.push(id);
        }
        if let Some(death) = death {
            ctx.scratch.deaths.push(death);
        }
    }

    /// Builds `BrainInputs` for every due record in slot order, rebuilding any
    /// stale execution plan on the owning thread.
    pub(super) fn assemble_due_brain_inputs(
        &mut self,
        ctx: &mut BibiteTickCtx<'_>,
        executor: Option<crate::sim::ParallelExecutor<'_>>,
    ) {
        let mut ids = std::mem::take(&mut ctx.scratch.due_ids);
        ids.sort_unstable_by_key(|id| id.handle().slot());
        ctx.scratch.due_slots.clear();
        ctx.scratch.due_inputs.clear();
        let workers = crate::sim::ParallelGates::workers_for(
            ids.len(),
            self.gates.due_brains,
            executor.map_or(1, |executor| executor.threads()),
        );
        if workers > 1 {
            // Each due record only reads and rebuilds itself: cut the slots into stretches, one per worker, and join the
            // stretches' inputs in slot order (the order the serial loop has).
            let chunk_len = self.records.len().div_ceil(workers).max(1);
            let due: &[BibiteId] = &ids;
            let parts: Vec<(Vec<u32>, Vec<BrainInputs>)> = self
                .records
                .par_chunks_mut(chunk_len)
                .enumerate()
                .map(|(index, chunk)| {
                    let start = index * chunk_len;
                    let end = start + chunk.len();
                    let first = due.partition_point(|id| (id.handle().slot() as usize) < start);
                    let last = due.partition_point(|id| (id.handle().slot() as usize) < end);
                    let mut slots = Vec::with_capacity(last - first);
                    let mut inputs = Vec::with_capacity(last - first);
                    for id in &due[first..last] {
                        let slot = id.handle().slot() as usize;
                        let Some(record) = chunk[slot - start].as_mut() else {
                            continue;
                        };
                        slots.push(slot as u32);
                        inputs.push(Self::assemble_record_inputs(record));
                    }
                    (slots, inputs)
                })
                .collect();
            for (slots, inputs) in parts {
                ctx.scratch.due_slots.extend(slots);
                ctx.scratch.due_inputs.extend(inputs);
            }
        } else {
            for id in &ids {
                let slot = id.handle().slot() as usize;
                let Some(record) = self.records.get_mut(slot).and_then(|entry| entry.as_mut())
                else {
                    continue;
                };
                ctx.scratch.due_slots.push(slot as u32);
                ctx.scratch
                    .due_inputs
                    .push(Self::assemble_record_inputs(record));
            }
        }
        ctx.scratch.due_ids = ids;
    }

    /// The brain inputs of one due record (its brain's plan is rebuilt first when it changed).
    pub(super) fn assemble_record_inputs(record: &mut BibiteRecord) -> BrainInputs {
        if record.brain.plan_dirty() {
            record.brain.rebuild();
        }
        let mut inputs = BrainInputs::new();
        inputs.write_internal(record);
        record.senses.write_into(&mut inputs);
        inputs
    }

    /// Steps all due brains with one `Brain::step_batch` call (parallel above
    /// the gate). Results are independent of chunking/thread count.
    pub(super) fn step_due_brains(&mut self, ctx: &mut BibiteTickCtx<'_>) {
        let due_count = ctx.scratch.due_slots.len();
        if due_count == 0 {
            return;
        }
        let period = ctx.settings.brain_tps as f32 / ctx.settings.sim_tps.max(1) as f32;
        ctx.scratch.due_outputs.clear();
        ctx.scratch
            .due_outputs
            .resize(due_count, BrainOutputs::default());
        let configured = self.brain_threads;
        let threads = if configured == 0 {
            std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(1)
        } else {
            configured
        };
        let chunk_count =
            crate::sim::ParallelGates::workers_for(due_count, self.gates.brains, threads);
        if chunk_count > 1 && self.records.len() > 1 {
            let chunk_len = self.records.len().div_ceil(chunk_count).max(1);
            let inputs = std::mem::take(&mut ctx.scratch.due_inputs);
            let mut outputs = std::mem::take(&mut ctx.scratch.due_outputs);
            let slots = std::mem::take(&mut ctx.scratch.due_slots);
            let records = &mut self.records;
            rayon::scope(|scope| {
                let mut in_rest: &[BrainInputs] = &inputs;
                let mut out_rest: &mut [BrainOutputs] = &mut outputs;
                let mut slot_cursor = 0usize;
                let mut slot_start = 0usize;
                for chunk in records.chunks_mut(chunk_len) {
                    let slot_end = slot_start + chunk.len();
                    let d0 = slots.partition_point(|slot| (*slot as usize) < slot_start);
                    let d1 = slots.partition_point(|slot| (*slot as usize) < slot_end);
                    let take = d1 - d0;
                    if take > 0 {
                        let (inputs_part, in_next) = in_rest.split_at(take);
                        in_rest = in_next;
                        let (outputs_part, out_next) = out_rest.split_at_mut(take);
                        out_rest = out_next;
                        let slots_part = &slots[slot_cursor..slot_cursor + take];
                        slot_cursor += take;
                        let chunk_base = slot_start;
                        scope.spawn(move |_| {
                            let mut brains: Vec<&mut Brain> = Vec::with_capacity(inputs_part.len());
                            for (offset, entry) in chunk.iter_mut().enumerate() {
                                let slot = (chunk_base + offset) as u32;
                                if slots_part.binary_search(&slot).is_ok() {
                                    if let Some(record) = entry.as_mut() {
                                        record.cached_outputs_valid = false;
                                        brains.push(&mut record.brain);
                                    }
                                }
                            }
                            Brain::step_batch(&mut brains, inputs_part, period, outputs_part);
                        });
                    }
                    slot_start = slot_end;
                }
            });
            ctx.scratch.due_inputs = inputs;
            ctx.scratch.due_outputs = outputs;
            ctx.scratch.due_slots = slots;
        } else {
            let BibiteScratch {
                due_slots,
                due_inputs,
                due_outputs,
                ..
            } = &mut ctx.scratch;
            let mut brains: Vec<&mut Brain> = Vec::with_capacity(due_count);
            for (slot, entry) in self.records.iter_mut().enumerate() {
                if due_slots.binary_search(&(slot as u32)).is_ok() {
                    if let Some(record) = entry.as_mut() {
                        record.cached_outputs_valid = false;
                        brains.push(&mut record.brain);
                    }
                }
            }
            Brain::step_batch(&mut brains, due_inputs, period, due_outputs);
        }
    }

    /// Pass B: corpse decay/removal, organ updates, clock, NaN check and
    /// propulsion kinematics, in dense iteration order.
    pub(super) fn tick_brain_post(
        &mut self,
        id: BibiteId,
        ctx: &mut BibiteTickCtx<'_>,
        env: &OrganEnv<'_>,
    ) {
        let (bs, dt) = (env.bs, env.dt);
        let Some(slot) = self.slot_of(id) else {
            return;
        };
        // A corpse decays without being taken through `get_mut`, which would mark its summary for a rebuild: its turn
        // changes nothing the summaries or the HUD read, and whatever changed it from outside a turn has marked it already.
        // The cache and the pose are renewed as `get_mut` would have forced. A corpse that lays the eggs of its womb as it
        // dies takes the whole turn below.
        if let Some(record) = self.records[slot].as_mut()
            && record.body.dead
            && !(record.body.dying && record.born && record.egg_layer.n_eggs() > 0)
        {
            #[cfg(test)]
            {
                ctx.scratch.serial_corpse_turns += 1;
            }
            if record.body.corpse_tick(dt, bs).exploded {
                // The burst takes the record as every other change from outside a turn does.
                if self.get_mut(id).is_some() {
                    self.burst_corpse(id, ctx);
                }
            } else {
                record.refresh_physics_cache(&mut self.motions[slot], env);
                self.describe_slot(slot);
            }
            return;
        }
        {
            let Some((record, motion)) = self.get_with_motion_mut(id) else {
                return;
            };
            if record.body.dead {
                // `BibiteEggLayingOrgan.OnDeathStatusChange` (cs:215-231):
                // completed eggs are laid when the bibite dies, subject to
                // the same population limit.
                // `dying` is true only on the first tick after death (the corpse tick
                // below clears it), which is the single `OnDeathStatusChange` moment.
                if record.body.dying
                    && record.born
                    && record.egg_layer.n_eggs() > 0
                    && !birth_limit_reached(ctx)
                {
                    let count = record.egg_layer.n_eggs();
                    let laid = lay_eggs(record, motion, ctx, count);
                    if laid > 0 {
                        record.egg_layer.on_eggs_laid(laid);
                    }
                }
                let tick = record.body.corpse_tick(dt, bs);
                if tick.exploded {
                    self.burst_corpse(id, ctx);
                } else {
                    record.refresh_physics_cache(motion, env);
                    self.describe_slot(slot);
                }
                return;
            }
            if !record.born || !record.is_ready {
                self.describe_slot(slot);
                return;
            }
            // `Revival`'s 0.1 s steps (a live bibite with a corpse decay left is being revived).
            if record.body.corpse_decay > 0.0 {
                let now = record.clock.time_alive;
                if ((now - dt) * 10.0).floor() != (now * 10.0).floor() {
                    record.revival_step();
                }
            }
            // Fast path (~90%+ of bibites): when the mouth has no targets, stay inside this
            // single `record` borrow and skip `mouth_snapshots` (avoids 3 handle lookups,
            // `[TargetSnapshot::default(); 10]` stack zeroing, and `sort_by`).
            if record.n_mouth_targets == 0 {
                let outputs = record.outputs_cached();
                let non_finite = pass_b_live(
                    record,
                    motion,
                    &mut CtxShared(&mut *ctx),
                    env,
                    &outputs,
                    &[],
                );
                if non_finite {
                    ctx.scratch.deaths.push(PendingDeath {
                        id,
                        cause: DeathCause::Starvation,
                        swallowed: false,
                    });
                }
                self.describe_slot(slot);
                return;
            }
        }
        let Some((snapshots, count)) = self.mouth_snapshots(id, ctx) else {
            return;
        };
        let Some((record, motion)) = self.get_with_motion_mut(id) else {
            return;
        };
        let outputs = record.outputs_cached();
        let non_finite = pass_b_live(
            record,
            motion,
            &mut CtxShared(&mut *ctx),
            env,
            &outputs,
            &snapshots[..count],
        );
        if non_finite {
            ctx.scratch.deaths.push(PendingDeath {
                id,
                cause: DeathCause::Starvation,
                swallowed: false,
            });
        }
        self.describe_slot(slot);
    }

    /// The burst of a corpse whose decay ([`BodyState::corpse_tick`]) took its health below zero this tick: the meat pile, the spilled
    /// stomach, the blood and the removal. They reach the pellets, the random numbers and the store, so they come at the corpse's place
    /// in the dense order (the decay itself may have run in the sweep, see [`turn::CORPSE_DONE`]).
    pub(super) fn burst_corpse(&mut self, id: BibiteId, ctx: &mut BibiteTickCtx<'_>) {
        let Some((record, motion)) = self.get_with_motion_mut(id) else {
            return;
        };
        let energy = corpse_burst_energy(record, ctx.settings);
        let pos = motion.pos;
        let radius = record.body.geometry.body_length / 2.0;
        let min_size = ctx.settings.scenario.min_pellet_size;
        let _ = ctx
            .pellets
            .spawn_meat_pile_with_radius(pos, energy, radius, ctx.rng, min_size);
        spill_stomach(record, motion, ctx.pellets, ctx.settings);
        let count = (record.body.geometry.base_body_area as i32) / 20;
        self.log_blood(BloodBurst { pos, radius, count });
        self.remove(id);
    }

    /// What the bibite `id` sees of each of its mouth targets at its turn, nearest first, and how many there are.
    pub(super) fn mouth_snapshots(
        &mut self,
        id: BibiteId,
        ctx: &mut BibiteTickCtx<'_>,
    ) -> Option<([TargetSnapshot; 10], usize)> {
        let record = self.get(id)?;
        let (targets, count) = (record.mouth_targets, record.n_mouth_targets as usize);
        let mut snapshots = [TargetSnapshot::default(); 10];
        if count == 0 {
            return Some((snapshots, 0));
        }
        for index in 0..count {
            snapshots[index] = self
                .target_snapshot(id, targets[index], ctx)
                .unwrap_or_default();
            #[cfg(test)]
            ctx.scratch.snapshot_log.push((
                bibite_tag(id),
                targets[index],
                format!("{:?}", snapshots[index]),
            ));
        }
        // `BibiteMouth.cs:359-394`: `objectsInMouth` is sorted by distance
        // from the mouth transform (the bibite origin) every update, so the
        // nearest target is bitten/swallowed first. Stable sort keeps
        // trigger order as the tie-break.
        if count > 1 {
            let origin = self.motion(id)?.pos;
            snapshots[..count].sort_by(|a, b| {
                (a.pos - origin)
                    .length_sq()
                    .total_cmp(&(b.pos - origin).length_sq())
            });
        }
        Some((snapshots, count))
    }

    /// The dense-order part of a heavy turn whose head the sweep took ([`turn::HEAD_DONE`]): the mouth's work with the world's stores,
    /// and then the rest of the turn, unless `leave` says the pool takes that after the dense-order stretch ([`Self::pass_b_dense`]).
    /// Returns whether it was left.
    pub(super) fn tick_brain_post_split(
        &mut self,
        id: BibiteId,
        ctx: &mut BibiteTickCtx<'_>,
        env: &OrganEnv<'_>,
        leave: bool,
    ) -> bool {
        let Some((snapshots, count)) = self.mouth_snapshots(id, ctx) else {
            return false;
        };
        let Some(slot) = self.slot_of(id) else {
            return false;
        };
        let Some(record) = self.records[slot].as_mut() else {
            return false;
        };
        let motion = &mut self.motions[slot];
        let outputs = record.outputs_cached();
        organs_hooks(
            record,
            motion,
            &mut CtxShared(&mut *ctx),
            &outputs,
            &snapshots[..count],
        );
        if leave {
            motion.phys_stamp = 0;
            self.pose_flags[slot] = 0;
            return true;
        }
        let up = crate::math::unity::transform_up(motion.rot);
        if pass_b_post(record, motion, &mut CtxShared(&mut *ctx), env, &outputs, up) {
            ctx.scratch.deaths.push(PendingDeath {
                id,
                cause: DeathCause::Starvation,
                swallowed: false,
            });
        }
        self.describe_slot(slot);
        false
    }

    /// The snapshot of a mouth target as the serial pass B sees it when `viewer` takes its turn. In the split pass B the
    /// bibites that touch nothing but themselves have already had their turn, so a bibite target that comes after the viewer in
    /// dense order is read from `pre_snapshots` (taken before any turn); everything else is read live: the targets before the
    /// viewer have had their turn in both orders, the pellets and eggs are only changed by dense-order turns.
    pub(super) fn target_snapshot(
        &self,
        viewer: BibiteId,
        tag: u64,
        ctx: &BibiteTickCtx<'_>,
    ) -> Option<TargetSnapshot> {
        if ctx.scratch.split {
            if let Some(target) = bibite_id_from_tag(tag) {
                if ctx.scratch.rank_of(target) > ctx.scratch.rank_of(viewer) {
                    return match ctx
                        .scratch
                        .pre_snapshots
                        .binary_search_by_key(&tag, |(entry, _)| *entry)
                    {
                        Ok(index) => ctx.scratch.pre_snapshots[index].1,
                        Err(_) => {
                            lane_violation("a target nobody took a first snapshot of");
                            self.snapshot_target(tag, ctx.pellets, ctx.settings)
                        }
                    };
                }
            }
        }
        self.snapshot_target(tag, ctx.pellets, ctx.settings)
    }

    /// `BibiteBody.ExplodeToMeat` (cs:847-863): bursts a body into a meat
    /// pile, spills its stomach and destroys it. Returns `false` if the id is
    /// unknown.
    pub fn explode_corpse(
        &mut self,
        id: BibiteId,
        pellets: &mut PelletStore,
        rng: &mut crate::rng::Rng,
        settings: &SimSettings,
    ) -> bool {
        let Some((target, motion)) = self.get_with_motion(id) else {
            return false;
        };
        let energy = corpse_burst_energy(target, settings);
        let radius = target.body.geometry.body_length / 2.0;
        let _ = pellets.spawn_meat_pile_with_radius(
            motion.pos,
            energy,
            radius,
            rng,
            settings.scenario.min_pellet_size,
        );
        spill_stomach(target, motion, pellets, settings);
        let burst = BloodBurst {
            pos: motion.pos,
            radius: target.body.geometry.body_length / 2.0,
            count: (target.body.geometry.base_body_area as i32) / 20,
        };
        self.log_blood(burst);
        self.remove(id);
        true
    }

    /// `BibiteMouth.ReleaseAndMaybeThrowAllHeldObjects` (cs:777-810), the throwing half: the force comes from the mass of everything held
    /// (`links.Sum(mass)`), every held body gets `up * force / nHeld` as an impulse (its velocity changes by impulse / mass, on top of the
    /// velocity it has), and the holder is pushed back by the whole force when the grab is below -0.25.
    pub(super) fn resolve_throw(
        &mut self,
        throw: &PendingThrow,
        pellets: &mut PelletStore,
        settings: &SimSettings,
    ) {
        let masses: Vec<(BibiteId, f32)> = throw
            .prey
            .iter()
            .filter_map(|id| {
                self.get(*id)
                    .map(|record| (*id, record.current_mass(settings).max(0.001)))
            })
            .collect();
        let pellet_masses: Vec<(PelletId, f32, PelletPose)> = throw
            .pellets
            .iter()
            .filter_map(|id| {
                let view = pellets.get(*id)?;
                let density = pellets.materials().get(view.material).mass_density;
                Some((
                    *id,
                    (view.amount * density).max(0.000_1),
                    pellets.pose(*id)?,
                ))
            })
            .collect();
        let total: f32 = masses.iter().map(|(_, mass)| *mass).sum::<f32>()
            + pellet_masses.iter().map(|(_, mass, _)| *mass).sum::<f32>();
        if total <= 0.0 {
            return;
        }
        let force = crate::organs::throw_force_magnitude(
            throw.throwing_force_factor,
            throw.jaw_strength,
            throw.desire,
            total,
            throw.jaw_mass,
        );
        // The game's arithmetic overflows for a mass that big (a held wall of the maze save weighs infinity, plant density 1e35: infinity over infinity is NaN, and a few
        // thousand times the jaw's strength of mass makes the product infinite, `BibiteMouth.cs:792`): a force that is not a number moves nothing here (what Unity's
        // `AddForce` does with one was not found out). Added to the velocities it made them NaN, and a bibite with a NaN pose dies as a hazard.
        if !force.is_finite() {
            return;
        }
        for (id, mass) in masses {
            if let Some(motion) = self.motion_mut(id) {
                motion.vel += throw.up * (force / throw.n_held / mass);
            }
        }
        for (id, mass, pose) in pellet_masses {
            let _ = pellets.set_pose(
                id,
                PelletPose {
                    velocity: pose.velocity + throw.up * (force / throw.n_held / mass),
                    ..pose
                },
            );
        }
        if throw.desire < -0.25 {
            if let Some((holder, motion)) = self.get_with_motion_mut(throw.holder) {
                let mass = holder.current_mass(settings).max(0.001);
                motion.vel -= throw.up * (force / mass);
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // the death path it ends in takes the stores a dying body lays eggs into
    pub(super) fn resolve_bite(
        &mut self,
        bite: PendingBite,
        pellets: &mut PelletStore,
        eggs: &mut EggStore,
        population: usize,
        rng: &mut crate::rng::Rng,
        settings: &SimSettings,
        events: &mut Vec<BibiteEvent>,
    ) {
        // `BibiteMouth.cs:725-728`: a reaper (`instaKill`, set by the killer
        // flag / `BecomeReaper`) deals `health + 0.01` per bite.
        let insta_kill = self.get(bite.by).is_some_and(|by| by.meta.is_killer);
        let (report, target_pos, victim_dying, victim_area) =
            match self.get_with_motion_mut(bite.target) {
                Some((target, motion)) => {
                    let damage = if insta_kill {
                        target.body.health.amount + 0.01
                    } else {
                        bite.damage
                    };
                    let report = target.body.attack(damage, bite.drain);
                    let pos = motion.pos;
                    // `BibiteMouth.MaybeAttack` (cs:651): skip knockback when the
                    // victim's health is `<= 0` after the bite.
                    if bite.knockback > 0.0 && target.body.health.amount > 0.0 {
                        let mass = target.current_mass(settings).max(0.001);
                        motion.vel += bite.direction * (bite.knockback / mass);
                    }
                    // `otherBody.dying` (`BibiteMouth.cs:730`): set when death starts and
                    // cleared again by the first corpse tick, so biting a corpse does
                    // not count.
                    let dying = report.died || target.body.dying;
                    (report, pos, dying, target.body.geometry.base_body_area)
                }
                None => return,
            };
        if report.died {
            if let Some(by) = self.get_mut(bite.by) {
                by.feeding.bibite_kills += 1;
            }
            if settings.scenario.corpses_enabled {
                // `Hurting` calls `Die` at once (`BibiteBody.cs:736-764`): a second bite in the same step meets the
                // corpse at full health and is no new kill. With corpses off the death is queued and leaves one meat pile
                // at the end of the step, however many bites follow (deviation D33).
                self.die_now(
                    bite.target,
                    DeathCause::Bitten,
                    false,
                    pellets,
                    eggs,
                    population,
                    rng,
                    settings,
                    events,
                );
            } else {
                self.kill(bite.target, DeathCause::Bitten);
            }
        }
        // `BibiteBody.Hurting` (cs:767-776): a hit that takes a corpse below
        // zero health bursts it into meat immediately.
        if report.exploded {
            self.explode_corpse(bite.target, pellets, rng, settings);
        }
        // `BibiteMouth.cs:730-738`: every bite that leaves the target dying
        // (including repeat bites of an already dead body) counts as a murder;
        // 50 murders worth >= 50x the biter's own base area make a reaper when
        // easter eggs are allowed (SPEC-027).
        if victim_dying {
            if let Some(by) = self.get_mut(bite.by) {
                let own_area = by.body.geometry.base_body_area;
                if by.mouth.record_murder(victim_area, own_area) && settings.allow_easter_eggs {
                    by.meta.is_killer = true;
                }
            }
        }
        events.push(BibiteEvent::Bitten {
            by: bite.by,
            target: bite.target,
            damage: report.dealt,
        });
        if let Some((by, by_motion)) = self.get_with_motion_mut(bite.by) {
            let meat_amount = report.energy_value / settings.materials.meat.energy_density;
            if meat_amount > 0.0 {
                let plant = organ_material(&settings.materials.plant);
                let meat = organ_material(&settings.materials.meat);
                let added =
                    by.stomach
                        .add_matter(StomachMaterial::Meat, meat_amount, &plant, &meat);
                if added < meat_amount - settings.scenario.min_pellet_size {
                    let pos = (by_motion.pos + target_pos) * 0.5;
                    let _ = pellets.spawn_with_energy(
                        MaterialKind::Meat,
                        report.energy_value - added * settings.materials.meat.energy_density,
                        pos,
                    );
                }
            }
        }
    }

    pub(super) fn resolve_swallow(&mut self, swallow: PendingSwallow, ctx: &mut BibiteTickCtx<'_>) {
        let settings = ctx.settings;
        let plant = organ_material(&settings.materials.plant);
        let meat = organ_material(&settings.materials.meat);
        let Some(prey) = self.get(swallow.prey) else {
            return;
        };
        let meat_amount = prey.body.corpse_meat_energy(
            prey.egg_layer.progress * prey.egg_layer.egg_energy
                + prey.fat.amount * settings.materials.fat.energy_density,
        ) / settings.materials.meat.energy_density;
        let prey_length = prey.body.geometry.body_length;
        let mut prey_contents: [Option<(StomachMaterial, f32)>; STOMACH_SLOTS] =
            [None; STOMACH_SLOTS];
        for (content_count, content) in prey.stomach.contents().enumerate() {
            prey_contents[content_count] = Some((content.material, content.amount));
        }
        if prey_length <= 0.0 {
            return;
        }
        if self.get(swallow.prey).is_none() {
            return;
        }
        self.die_now(
            swallow.prey,
            DeathCause::Swallowed,
            true,
            ctx.pellets,
            ctx.eggs,
            ctx.scratch.population,
            ctx.rng,
            settings,
            ctx.events,
        );
        // A prey bitten to death earlier in the step is already a corpse: swallowing still destroys it.
        if self.get(swallow.prey).is_some_and(|prey| prey.body.dead) {
            self.remove(swallow.prey);
        }
        if let Some(predator) = self.get_mut(swallow.predator) {
            // `BibiteMouth.cs:583-590`: the prey's stomach contents are added
            // first, then the body meat (slot order matters for digestion).
            for content in prey_contents.iter().flatten() {
                predator
                    .stomach
                    .add_matter(content.0, content.1, &plant, &meat);
            }
            if meat_amount > 0.0 {
                predator
                    .stomach
                    .add_matter(StomachMaterial::Meat, meat_amount, &plant, &meat);
            }
            predator.release_tag(swallow.prey_tag(), ctx);
        }
    }

    pub(super) fn resolve_death(&mut self, death: PendingDeath, ctx: &mut BibiteTickCtx<'_>) {
        let settings = ctx.settings;
        let (report, pos, radius) = {
            let Some((record, motion)) = self.get_with_motion_mut(death.id) else {
                return;
            };
            if record.body.dead && !death.swallowed {
                return;
            }
            let extra = record.egg_layer.progress * record.egg_layer.egg_energy
                + record.fat.amount * settings.materials.fat.energy_density;
            let had_numbers = body_has_numbers(&record.body);
            let report = record.body.die(
                settings.scenario.corpses_enabled,
                record.born,
                death.swallowed,
                extra,
            );
            let report = report_for_numbers(report, had_numbers);
            record.let_go_on_death(ctx.pellets);
            record.mouth_off_on_death();
            (report, motion.pos, record.body.geometry.body_length / 2.0)
        };
        if let Some(energy) = report.meat_energy {
            // One burst per death, however many hurts the body took this tick (deviation D33).
            let _ = ctx.pellets.spawn_meat_pile_with_radius(
                pos,
                energy,
                radius,
                ctx.rng,
                settings.scenario.min_pellet_size,
            );
            if !death.swallowed
                && let Some((record, motion)) = self.get_with_motion(death.id)
            {
                spill_stomach(record, motion, ctx.pellets, settings);
            }
        }
        ctx.events.push(BibiteEvent::Death {
            bibite: death.id,
            cause: death.cause,
        });
        if report.swallowed_and_destroyed || report.unborn_no_meat || report.meat_energy.is_some() {
            self.remove(death.id);
        } else if let Some(record) = self.get_mut(death.id) {
            record.is_corpse = true;
            record.n_mouth_targets = 0;
            record.mouth.n_in_mouth = 0;
        }
    }
}

/// Energy of the meat pile a corpse leaves when it bursts: its body, its unlaid egg and its fat.
fn corpse_burst_energy(record: &BibiteRecord, settings: &SimSettings) -> f32 {
    let extra = record.egg_layer.progress * record.egg_layer.egg_energy
        + record.fat.amount * settings.materials.fat.energy_density;
    record.body.corpse_meat_energy(extra)
}

/// What a corpse leaves when it bursts (one meat pellet and one stomach spill, see [`BibiteStore::explode_corpse`]), put at its place without
/// jitter or random numbers. The corpse itself is not touched.
pub(crate) fn leave_remains(
    corpse: &BibiteRecord,
    motion: &BodyMotion,
    pellets: &mut PelletStore,
    settings: &SimSettings,
) {
    let _ = pellets.spawn_meat_pile_at(
        motion.pos,
        corpse_burst_energy(corpse, settings),
        settings.scenario.min_pellet_size,
    );
    spill_stomach(corpse, motion, pellets, settings);
}

/// A body whose size, health bar or energy is not a number (a negative growth with a fractional exponent is a NaN size; the game kills a bibite whose
/// health is NaN, `BibiteBody.FixedUpdate`) leaves nothing to put in the world when it dies: no corpse (its mass would be the smallest a body can have, NaN
/// being the other number of a `max`, and a pellet of NaN energy is NaN for good), and no meat pile. It is destroyed.
pub(super) fn body_has_numbers(body: &BodyState) -> bool {
    body.geometry.d2_size.is_finite()
        && body.energy.amount.is_finite()
        && body.health.max_amount.is_finite()
}

/// The report of a death of a body that [`body_has_numbers`] (asked before `die`, which empties the energy) says has none: destroyed.
pub(super) fn report_for_numbers(report: DeathReport, had_numbers: bool) -> DeathReport {
    if had_numbers {
        report
    } else {
        DeathReport {
            swallowed_and_destroyed: true,
            ..DeathReport::default()
        }
    }
}

/// What an organs tick reads and never changes: the same for every bibite of a tick, and `Sync`, so the pool's workers share
/// one.
#[derive(Clone, Copy)]
pub(super) struct OrganEnv<'a> {
    pub(super) settings: &'a SimSettings,
    pub(super) zones: &'a [ZoneCircle],
    pub(super) bs: &'a BodySettings,
    pub(super) dt: f32,
    /// Precomputed `ATTACKED_DMG_DECAY_BASE.powf(dt)` once per tick instead of per bitten bibite.
    pub(super) attacked_dmg_decay_factor: f32,
    pub(super) plant: &'a MaterialParams,
    pub(super) meat: &'a MaterialParams,
    pub(super) fat_params: &'a MaterialParams,
    pub(super) armor_params: &'a MaterialParams,
    /// The epoch of the body tick (see [`BibiteRecord::refresh_physics_cache`]).
    pub(super) epoch: u32,
}

/// `BibiteMouth.cs:348`: a `Want2Eat` below this with a loaded jaw vomits.
pub(super) const VOMIT_WANT_EAT: f32 = -0.15;

/// The few things an organs tick does outside the bibite's own record: looking at the pellets, counting the eggs, laying them,
/// vomiting, letting go of held pellets, the mouth's targets and emitting pheromone. A bibite whose turn cannot reach any of
/// them this tick (see [`pass_b_heavy_reasons`]) runs on a worker thread with [`LocalOnly`]; every other turn runs in dense
/// order with [`CtxShared`], the world's stores. The organs' own code is the same for both.
pub(super) trait OrganShared {
    /// Whether any of the bibite's mouth targets is a plant pellet.
    fn plant_in_mouth(&self, record: &BibiteRecord) -> bool;
    /// `BibiteEggLayingOrgan.cs:148-150`.
    fn birth_limit_reached(&self) -> bool;
    /// Lays `count` eggs; returns how many were laid.
    fn lay_eggs(&mut self, record: &mut BibiteRecord, motion: &BodyMotion, count: u32) -> u32;
    /// `BibiteMouth.Vomit`.
    fn vomit(&mut self, record: &mut BibiteRecord, motion: &BodyMotion, want_eat: f32);
    /// Lets go of every held pellet.
    fn release_grab(&mut self, record: &mut BibiteRecord, motion: &BodyMotion);
    /// Bites, swallows and grabs what is in the mouth.
    fn tick_mouth(
        &mut self,
        record: &mut BibiteRecord,
        motion: &BodyMotion,
        targets: &[TargetSnapshot],
    );
    /// Emits the bibite's pheromone spot; returns the energy it cost.
    fn emit_pheromone(
        &mut self,
        pos: Vec2,
        heading: Vec2,
        out: [f32; 3],
        settings: &SimSettings,
    ) -> f32;
}

/// The world's stores: the turns that run in dense order.
pub(super) struct CtxShared<'c, 'a>(&'c mut BibiteTickCtx<'a>);

impl OrganShared for CtxShared<'_, '_> {
    fn plant_in_mouth(&self, record: &BibiteRecord) -> bool {
        for tag in &record.mouth_targets[..record.n_mouth_targets as usize] {
            let Some(pellet_id) = pellet_id_from_tag(*tag) else {
                continue;
            };
            if let Some(view) = self.0.pellets.get(pellet_id) {
                if matches!(view.material, MaterialKind::Plant) {
                    return true;
                }
            }
        }
        false
    }

    fn birth_limit_reached(&self) -> bool {
        birth_limit_reached(self.0)
    }

    fn lay_eggs(&mut self, record: &mut BibiteRecord, motion: &BodyMotion, count: u32) -> u32 {
        lay_eggs(record, motion, self.0, count)
    }

    fn vomit(&mut self, record: &mut BibiteRecord, motion: &BodyMotion, want_eat: f32) {
        vomit(record, motion, self.0, want_eat);
    }

    fn release_grab(&mut self, record: &mut BibiteRecord, motion: &BodyMotion) {
        release_grab(record, motion, self.0);
    }

    fn tick_mouth(
        &mut self,
        record: &mut BibiteRecord,
        motion: &BodyMotion,
        targets: &[TargetSnapshot],
    ) {
        tick_mouth(record, motion, self.0, targets);
    }

    fn emit_pheromone(
        &mut self,
        pos: Vec2,
        heading: Vec2,
        out: [f32; 3],
        settings: &SimSettings,
    ) -> f32 {
        self.0
            .pheromones
            .emit_bibite(
                pos,
                heading,
                out,
                settings.scenario.pheromone_production_strength,
                settings.scenario.pheromone_production_cost,
            )
            .cost
    }
}

/// No stores at all: the turns that run on the pool. Every hook is what the organs' code does for a bibite with nothing in the
/// mouth, nothing held, an empty stomach when it would vomit, no egg to lay and no pheromone to emit this tick (the case
/// [`pass_b_heavy_reasons`] picks out), so each does nothing; a hook reached with work to do means that test and the organs
/// disagree, which stops the tests.
pub(super) struct LocalOnly;

/// A pool turn reached a thing only a dense-order turn may do (see [`LocalOnly`]). Tests stop here; a normal build carries on
/// without the effect.
#[cold]
pub(super) fn lane_violation(what: &str) {
    if cfg!(test) {
        panic!("a bibite on the worker pool reached {what}");
    }
}

impl OrganShared for LocalOnly {
    fn plant_in_mouth(&self, _record: &BibiteRecord) -> bool {
        lane_violation("the pellets in its mouth");
        false
    }

    fn birth_limit_reached(&self) -> bool {
        // The limit only decides whether the eggs the womb reports are laid; the womb's own progress is the same either way,
        // and a turn on the pool has no egg to report (the heavy test probes the womb with the limit off).
        false
    }

    fn lay_eggs(&mut self, _record: &mut BibiteRecord, _motion: &BodyMotion, _count: u32) -> u32 {
        lane_violation("an egg to lay");
        0
    }

    fn vomit(&mut self, record: &mut BibiteRecord, _motion: &BodyMotion, _want_eat: f32) {
        if !record.stomach.is_empty() {
            lane_violation("a stomach to vomit");
        }
    }

    fn release_grab(&mut self, record: &mut BibiteRecord, _motion: &BodyMotion) {
        if record.n_held_targets > 0 {
            lane_violation("a held pellet");
        }
        record.n_held_targets = 0;
        record.mouth.n_held = 0;
    }

    fn tick_mouth(
        &mut self,
        _record: &mut BibiteRecord,
        _motion: &BodyMotion,
        targets: &[TargetSnapshot],
    ) {
        if !targets.is_empty() {
            lane_violation("a mouth target");
        }
    }

    fn emit_pheromone(
        &mut self,
        _pos: Vec2,
        _heading: Vec2,
        out: [f32; 3],
        settings: &SimSettings,
    ) -> f32 {
        let sum = bibite_emission_sum(out, settings.scenario.pheromone_production_strength);
        if bibite_emission_triggers(sum) {
            lane_violation("a pheromone to emit");
        }
        0.0
    }
}

/// What the sweep did of a heavy turn before it handed it to the dense-order stretch (the bits of the flags that go with its slot).
pub(super) mod turn {
    /// The head of the turn ([`super::pass_b_head`]) was taken in the sweep: the dense-order stretch does the rest.
    pub const HEAD_DONE: u8 = 1;
    /// A pheromone puff is due this tick: the rest of the turn reaches the pheromone store, so it stays in dense order to the end.
    pub const EMITS: u8 = 2;
    /// A corpse's decay ([`super::BodyState::corpse_tick`]) was taken in the sweep and took its health below zero: the dense-order stretch
    /// bursts it ([`super::BibiteStore::burst_corpse`]) at its place in that order.
    pub const CORPSE_DONE: u8 = 4;
}

/// Whether a bibite's heavy turn is cut in parts ([`pass_b_head`], [`organs_hooks`], [`pass_b_post`]) so that the pool takes the parts
/// that touch nothing but the record. `RUSTIBITES_NOSPLIT` (any value) puts the whole turn in dense order, as it was (the results do not
/// depend on it; it is there to time the two against each other and for the tests).
pub(super) fn split_turns_enabled() -> bool {
    static SPLIT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SPLIT.get_or_init(|| std::env::var_os("RUSTIBITES_NOSPLIT").is_none())
}

/// Bits of [`pass_b_heavy_reasons`].
pub(super) mod heavy {
    /// Something is in the mouth.
    pub const MOUTH: u8 = 1;
    /// A pellet is held.
    pub const HELD: u8 = 2;
    /// The jaw may vomit a loaded stomach.
    pub const VOMIT: u8 = 4;
    /// The womb reports eggs to lay.
    pub const EGGS: u8 = 8;
    /// A pheromone spot is to be emitted.
    pub const EMIT: u8 = 16;
}

/// The brain's three pheromone outputs after the scenario's "prevent production" switches.
pub(super) fn pheromone_channels(settings: &SimSettings, outputs: &[f32; N_OUTPUTS]) -> [f32; 3] {
    [
        if settings.scenario.prevent_red_phero_production {
            0.0
        } else {
            outputs[Output::PhereOut1.index()]
        },
        if settings.scenario.prevent_green_phero_production {
            0.0
        } else {
            outputs[Output::PhereOut2.index()]
        },
        if settings.scenario.prevent_blue_phero_production {
            0.0
        } else {
            outputs[Output::PhereOut3.index()]
        },
    ]
}

/// Why the pass-B turn of a live, born and ready bibite with these brain outputs may need the world's stores (a mask of
/// [`heavy`] bits; zero = the turn touches nothing but the bibite's own record and can run on a worker thread):
/// - mouth targets: it reads the pellets and the other bibites, and bites, swallows or grabs;
/// - held pellets: it may let go of them;
/// - vomiting: a loaded stomach spawns pellets (an empty one has nothing to spit out, and digestion only ever empties it);
/// - eggs: the womb, probed on a copy with the birth limit off (the limit only suppresses laying), reports eggs to lay;
/// - pheromone: this tick's emission is above the threshold.
///
/// Everything here is decided from the state at the start of the turn by the same expressions the organs use.
pub(super) fn pass_b_heavy_reasons(
    record: &BibiteRecord,
    outputs: &[f32; N_OUTPUTS],
    settings: &SimSettings,
    dt: f32,
) -> u8 {
    let mut reasons = 0;
    if record.n_mouth_targets > 0 {
        reasons |= heavy::MOUTH;
    }
    if record.n_held_targets > 0 {
        reasons |= heavy::HELD;
    }
    if outputs[Output::Want2Eat.index()] < VOMIT_WANT_EAT && !record.stomach.is_empty() {
        reasons |= heavy::VOMIT;
    }
    let want_to_lay = outputs[Output::Want2Lay.index()];
    if want_to_lay >= LAYING_THRESHOLD {
        let mut womb = record.egg_layer;
        let rate = record.body.params.metabolic_rate;
        let probe = womb.update(
            dt,
            outputs[Output::EggProduction.index()],
            rate,
            want_to_lay,
            false,
        );
        if probe.eggs_to_lay > 0 {
            reasons |= heavy::EGGS;
        }
    }
    if record.pheromone.progress + dt >= PHEROMONE_EMIT_PERIOD {
        let out = pheromone_channels(settings, outputs);
        let sum = bibite_emission_sum(out, settings.scenario.pheromone_production_strength);
        if bibite_emission_triggers(sum) {
            reasons |= heavy::EMIT;
        }
    }
    reasons
}

/// Returns `true` when `organs_hooks` (`plant_in_mouth`, `vomit`, `release_grab`, `tick_mouth`)
/// is guaranteed to be a complete no-op for `record` after `pass_b_head` has already latched
/// `record.mouth` outputs and incremented `bite_progress`.
#[inline]
pub(super) fn mouth_is_idle(
    record: &BibiteRecord,
    outputs: &[f32; N_OUTPUTS],
    pellets: &PelletStore,
) -> bool {
    let bite_period = record.mouth_derived.bite_period;
    // 1. Vomit (`organs_hooks`): runs whenever `want_eat < VOMIT_WANT_EAT && bite_progress >= bite_period`.
    if outputs[Output::Want2Eat.index()] < VOMIT_WANT_EAT
        && record.mouth.bite_progress >= bite_period
    {
        return false;
    }
    let n_held = record.n_held_targets as usize;
    let n_mouth = record.n_mouth_targets as usize;
    // 2. Explicit release (`organs_hooks`): runs when `desire_grab <= -MOUTH_DEAD_ZONE` and holding something.
    if n_held > 0 && record.mouth.desire_grab <= -MOUTH_DEAD_ZONE {
        return false;
    }
    // 3. Held-target exit (`tick_mouth`): any held target not still inside `mouth_targets` with `age == 0` is released.
    for h in 0..n_held {
        let tag = record.held_targets[h];
        let still_inside = (0..n_mouth)
            .any(|m| record.mouth_targets[m] == tag && record.mouth_target_ages[m] == 0);
        if !still_inside {
            return false;
        }
    }
    // 4. Mouth targets (`plant_in_mouth` + `tick_mouth` grab/swallow/attack/bite).
    if n_mouth > 0 {
        let self_tag = bibite_tag(record.id);
        let wants_new_grab =
            record.mouth.desire_grab >= MOUTH_DEAD_ZONE && n_held < record.held_targets.len();
        let bite_or_ongoing =
            record.mouth.attacked_last_frame || record.mouth.bite_ready(bite_period);
        let can_attack = record.mouth.desire_attack > MOUTH_DEAD_ZONE && bite_or_ongoing;
        let can_chew_pellet = (record.mouth.desire_attack > MOUTH_DEAD_ZONE
            || record.mouth.desire_eat > MOUTH_DEAD_ZONE)
            && bite_or_ongoing;
        for m in 0..n_mouth {
            let tag = record.mouth_targets[m];
            if tag == self_tag || egg_id_from_tag(tag).is_some() {
                continue;
            }
            // Any live plant pellet could increment `plant_contact_ticks` (unless eaten earlier in dense order).
            if let Some(pid) = pellet_id_from_tag(tag) {
                if pellets.material(pid) == Some(MaterialKind::Plant) || can_chew_pellet {
                    return false;
                }
            }
            let grabbed = record.is_held(tag);
            if wants_new_grab && !grabbed {
                return false;
            }
            if record.mouth.can_swallow
                && if grabbed {
                    record.mouth.desire_eat >= record.mouth.desire_grab
                } else {
                    record.mouth.desire_eat > MOUTH_DEAD_ZONE
                }
            {
                return false;
            }
            if can_attack {
                return false;
            }
        }
    }
    true
}

/// A live, born and ready bibite's pass-B turn after its mouth targets were looked at: the attacked-damage decay, the organs,
/// the clock, and the propulsion bookkeeping. Returns whether its health went non-finite (a starvation death for the caller
/// to queue in dense order).
pub(super) fn pass_b_live<S: OrganShared>(
    record: &mut BibiteRecord,
    motion: &mut BodyMotion,
    shared: &mut S,
    env: &OrganEnv<'_>,
    outputs: &[f32; N_OUTPUTS],
    snapshots: &[TargetSnapshot],
) -> bool {
    let up = pass_b_head(record, motion, shared, env, outputs);
    organs_hooks(record, motion, shared, outputs, snapshots);
    pass_b_post(record, motion, shared, env, outputs, up)
}

/// The first part of [`pass_b_live`]: the attacked-damage decay and [`organs_head`]. Returns the forward vector.
pub(super) fn pass_b_head<S: OrganShared>(
    record: &mut BibiteRecord,
    motion: &mut BodyMotion,
    shared: &mut S,
    env: &OrganEnv<'_>,
    outputs: &[f32; N_OUTPUTS],
) -> Vec2 {
    // `BibiteBody.cs:622-625`: after the brain step and before the
    // organs, `attackedDmg` decays every fixed update.
    if record.body.attacked_dmg > 0.0 {
        record.body.attacked_dmg = (record.body.attacked_dmg * env.attacked_dmg_decay_factor
            - ATTACKED_DMG_DECAY_LINEAR * env.dt)
            .max(0.0);
    }
    organs_head(record, motion, shared, env, outputs)
}

/// The last part of [`pass_b_live`], after the mouth: [`organs_post`], the clock and the propulsion bookkeeping. Returns whether the
/// health went non-finite (a starvation death for the caller to queue in dense order). `up` is what [`pass_b_head`] returned (the
/// rotation does not change in a turn: the forward vector is not worked out a second time).
pub(super) fn pass_b_post<S: OrganShared>(
    record: &mut BibiteRecord,
    motion: &mut BodyMotion,
    shared: &mut S,
    env: &OrganEnv<'_>,
    outputs: &[f32; N_OUTPUTS],
    up: Vec2,
) -> bool {
    let (bs, dt) = (env.bs, env.dt);
    organs_post(record, motion, shared, env, outputs, up);
    let clock_tick = record.clock.tick(dt, outputs[Output::ClkReset.index()]);
    if clock_tick.aged {
        // `clock.OnAging` -> `UpdateMetabolism` every 120 s alive
        // (`BibiteBody.cs:510`, `InternalClock.cs:86-89`).
        record
            .body
            .update_metabolism(age_hours(record.clock.time_alive), bs);
    }
    // A spend this turn that took the health below zero (the egg layer's, the fat's, the muscles', the healing's) is the game's
    // `UseEnergy` -> `Hurting` -> `Die()` on the spot; the results of those spends are not looked at one by one, so the turn ends
    // with the check: without it a bibite whose fat refills the energy before the next metabolism spend lives on at negative health.
    // The death stands whatever the rest of the turn did to the health (`lethal_hurt` marks a lethal spend): the healing runs
    // last and adds `hp` after its own spend, and a Want2Heal output that is NaN makes `hp` the whole missing health (`min` of a NaN
    // is the other number, in the game's `Mathf.Min` as here), which brought a bibite without energy back from every lethal spend:
    // it lived on, and laid eggs, on health alone (the glitch save of 2026-11-13: 257,000 of them).
    let non_finite = !record.body.health.amount.is_finite()
        || record.body.health.amount < 0.0
        || record.body.lethal_hurt;
    let last_pos = record.propulsion.last_pos;
    record.propulsion.total_travel += motion.pos.distance(last_pos);
    record.propulsion.last_pos = motion.pos;
    record.propulsion.angular_velocity = motion.ang_vel.to_degrees() / 360.0;
    // `SignedVelocity = Vector2.Dot(linearVelocity, transform.up)`: the sum in double, rounded once.
    record.propulsion.signed_velocity = crate::math::unity::dot(motion.vel, up);
    record.propulsion.normalized_velocity = if record.body.geometry.body_length > 0.0 {
        record.propulsion.signed_velocity / record.body.geometry.body_length
    } else {
        0.0
    };
    record.refresh_physics_cache(motion, env);
    non_finite
}

/// The first part of a bibite's organs turn: the feeding counters, the stomach, the womb, the fat, the movement and the mouth's latching of
/// the brain's outputs. Returns the forward vector. It reads and writes the bibite's own record and nothing else when no egg is to be
/// laid (see [`pass_b_heavy_reasons`]), so a bibite whose turn has to reach the world's stores later (the mouth's targets, a held pellet,
/// a loaded stomach to vomit, a pheromone to emit) can still take this part in the worker pool's sweep ([`pass_b_head`]).
pub(super) fn organs_head<S: OrganShared>(
    record: &mut BibiteRecord,
    motion: &mut BodyMotion,
    shared: &mut S,
    env: &OrganEnv<'_>,
    outputs: &[f32; N_OUTPUTS],
) -> Vec2 {
    let OrganEnv {
        settings,
        zones,
        bs,
        dt,
        plant,
        meat,
        fat_params,
        ..
    } = *env;
    record.feeding.live_seconds += f64::from(dt);
    let had_contact = record.n_mouth_targets > 0;
    if had_contact {
        record.feeding.mouth_contact_ticks += 1;
        if !record.feeding.contact_latched {
            record.feeding.mouth_contact_enter_events += 1;
        }
    }
    record.feeding.contact_latched = had_contact;
    // The genes the turn reads every tick come from `growth_genes` (on a line the turn reads anyway), not from the genome's lines.
    #[cfg(test)]
    assert!(
        record.growth_genes.metabolic_rate.to_bits() == record.genome.metabolic_rate().to_bits()
            && record.growth_genes.herd_velocity_weight.to_bits()
                == record.genome.gene(Gene::HerdVelocityWeight).to_bits(),
        "the genes cached for the turn are not the genome's"
    );
    let rate = record.growth_genes.metabolic_rate;
    // Stomach.
    if !record.stomach.is_empty() {
        let stomach_before = record.stomach.total_amount();
        let digest =
            record
                .stomach
                .update(dt, outputs[Output::Digestion.index()], rate, plant, meat);
        record.feeding.stomach_digested_u2 +=
            f64::from((stomach_before - record.stomach.total_amount()).max(0.0));
        record.feeding.stomach_energy_gain_e += f64::from(digest.energy_gain);
        record.body.gain_energy(digest.energy_gain);
    }
    // Egg layer.
    let egg_tick = record.egg_layer.update(
        dt,
        outputs[Output::EggProduction.index()],
        rate,
        outputs[Output::Want2Lay.index()],
        shared.birth_limit_reached(),
    );
    if egg_tick.spends {
        // `BibiteEggLayingOrgan.UpdateOrgan`: `num >= 0` spends, even when the egg tray is full and `num` is 0.
        record.body.use_energy(egg_tick.energy_cost, true);
    } else if egg_tick.energy_gain > 0.0 {
        record.body.gain_energy(egg_tick.energy_gain);
    }
    if egg_tick.eggs_to_lay > 0 {
        let laid = shared.lay_eggs(record, motion, egg_tick.eggs_to_lay);
        if laid > 0 {
            record.egg_layer.on_eggs_laid(laid);
        }
    }
    // Fat.
    let fat_tick = record.fat.update(
        dt,
        record.body.energy_ratio(),
        record.body.geometry.d2_size,
        rate,
        settings.scenario.fat_sustain,
        fat_params,
    );
    record.body.gain_energy(fat_tick.energy_gain);
    record.body.use_energy(fat_tick.sustain_cost, true);
    if fat_tick.inflate_changed {
        record.body.set_inflate_factor(fat_tick.inflate_factor, bs);
        record.refresh_organs(settings);
        record.refresh_colliders();
    }
    // Movement.
    let ageing = ageing_factor(
        age_hours(record.clock.time_alive),
        settings.scenario.ageing_threshold,
        rate,
    );
    let strength_penalty = age_strength_penalty_factor(ageing, bs);
    let health_fullness = record.body.health.fullness();
    let movement = MovementInput {
        accelerate: outputs[Output::Accelerate.index()],
        rotate: outputs[Output::Rotate.index()],
        herding: outputs[Output::Herding.index()],
        has_herd: record.steering.has_herd && !settings.scenario.disable_herding,
        herd_sum_direction_degrees: record.steering.herd_sum_direction_degrees,
        herd_separation_projection: record.steering.herd_separation_projection,
        herd_velocity_weight: record.growth_genes.herd_velocity_weight,
        health_fullness,
        age_strength_penalty: strength_penalty,
    };
    let up = crate::math::unity::transform_up(motion.rot);
    let command = compute_movement(
        &record.propulsion_derived,
        &movement,
        up,
        settings.scenario.backward_fraction,
    );
    let penalty = movement_penalty(health_fullness, strength_penalty);
    let command = apply_environment_steering(record, motion, settings, zones, command, up, penalty);
    motion.pending_force += command.force;
    motion.pending_torque += command.torque;
    record.body.movement_cost = command.movement_cost;
    record.body.use_energy(command.movement_cost * dt, true);
    // Mouth.
    record
        .mouth
        .begin_tick(dt, record.mouth_derived.bite_period);
    record.mouth.latch_outputs(
        outputs[Output::Want2Attack.index()],
        outputs[Output::Want2Eat.index()],
        outputs[Output::Grab.index()],
        &record.mouth_derived,
    );
    up
}

/// The middle of a bibite's organs turn, the part that reaches the world's stores when the mouth has anything to do: the plant pellets
/// in the mouth are counted, and the mouth vomits, lets go, bites, swallows and grabs.
pub(super) fn organs_hooks<S: OrganShared>(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    shared: &mut S,
    outputs: &[f32; N_OUTPUTS],
    targets: &[TargetSnapshot],
) {
    // (This was the top of the turn: what it counts is read by nothing in the head, so a turn that took its head in the sweep counts
    // here, with the pellets as the turns before it in dense order left them, which is what the serial order shows it.)
    if record.n_mouth_targets > 0 && shared.plant_in_mouth(record) {
        record.feeding.plant_contact_ticks += 1;
    }
    // `BibiteMouth.cs:348-352`: a strong negative Want2Eat with a loaded jaw
    // vomits and skips the rest of the mouth update for this tick.
    let want_eat = outputs[Output::Want2Eat.index()];
    if want_eat < VOMIT_WANT_EAT && record.mouth.bite_progress >= record.mouth_derived.bite_period {
        shared.vomit(record, motion, want_eat);
        record.mouth.bite_progress -= record.mouth_derived.bite_period;
    } else {
        if record.mouth.desire_grab <= -MOUTH_DEAD_ZONE {
            shared.release_grab(record, motion);
        }
        shared.tick_mouth(record, motion, targets);
    }
}

/// The last part of a bibite's organs turn: the pheromone puff, growth and healing, and the totals. `up` is the forward vector
/// [`organs_head`] returned. With no puff to emit (see [`pass_b_heavy_reasons`]) it reads and writes the bibite's own record and nothing
/// else, and it needs no more of the world than the turn's own results so far, so a bibite that nobody looks at later this tick can take
/// it in the worker pool after the mouth was dealt with ([`pass_b_post`]).
pub(super) fn organs_post<S: OrganShared>(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    shared: &mut S,
    env: &OrganEnv<'_>,
    outputs: &[f32; N_OUTPUTS],
    up: Vec2,
) {
    let OrganEnv {
        settings, bs, dt, ..
    } = *env;
    // Pheromone.
    record.pheromone.progress += dt;
    if record.pheromone.progress >= PHEROMONE_EMIT_PERIOD {
        record.pheromone.progress -= PHEROMONE_EMIT_PERIOD;
        let out = pheromone_channels(settings, outputs);
        let cost = shared.emit_pheromone(motion.pos, up, out, settings);
        record.pheromone.cost = cost;
        if cost > 0.0 {
            // `BibitePheromoneOrgan.UpdateOrgan`: only a puff that is made costs energy.
            record.body.use_energy(cost, true);
        }
    }
    // Growth (record ref stored separately because it is a third-party type).
    let mut growth = record.growth.clone();
    let genes = record.growth_genes;
    if let Some(step) = growth.tick(dt, outputs[Output::Want2Grow.index()], &genes) {
        record.growth = growth;
        record.refresh_organs(settings);
        let application =
            record
                .body
                .apply_growth_step(&step, age_hours(record.clock.time_alive), bs);
        record.growth.record_cost_rate(application.growth_cost_rate);
        record.sync_derived_geometry();
        record.refresh_colliders();
        if step.became_mature {
            record.egg_layer.is_mature = true;
        }
    } else {
        record.growth = growth;
    }
    // Healing.
    record.body.heal(outputs[Output::Want2Heal.index()], dt, bs);
    // BodyState energy totals are runtime-only monotonic counters.
    record.feeding.energy_gained_e = record.body.energy_gained_total;
    record.feeding.energy_spent_e = record.body.energy_spent_total;
}

/// Applies shade/void steering to the movement command after the herding
/// blend (`BibitePropulsion.cs:290-306`). `turn` is recovered from the command
/// torque, blended toward the avoidance direction, then re-clamped and the
/// energy cost recomputed so force/torque/cost stay consistent.
pub(super) fn apply_environment_steering(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    settings: &SimSettings,
    zones: &[ZoneCircle],
    mut command: organs::MovementCommand,
    up: Vec2,
    penalty: f32,
) -> organs::MovementCommand {
    let no_void = !settings.scenario.void_avoidance || zones.is_empty();
    if !settings.scenario.shade_avoidance && no_void {
        return command;
    }
    let derived = record.propulsion_derived;
    if derived.muscle_turn_strength <= f32::EPSILON {
        return command;
    }
    // `command.torque` is `clamp(turn) * penalty * strength`; the game blends
    // the avoidance terms into the raw turn and applies the penalty once at
    // the end (`BibitePropulsion.cs:308-309`), so undo the penalty here.
    let mut turn = if penalty > f32::EPSILON {
        command.torque / derived.muscle_turn_strength / penalty
    } else {
        0.0
    };
    let sim_size = settings.independents.simulation_size;
    if settings.scenario.void_avoidance && !zones.is_empty() {
        // `BibitePropulsion.cs:272-292`: the zone whose edge is nearest (every zone is a circle of its `radius`, a rectangle's being half of its longer side),
        // and the bibite steers for ITS centre when it is outside that one. The scan keeps a vector `val4` to the chosen zone's edge: a zone replaces the
        // chosen one when `distance - radius` (negative inside it) is less than the length of that vector (infinite at first), so the last zone the bibite is
        // inside wins over the ones before it.
        let mut chosen: Option<(Vec2, f32, f32)> = None;
        let mut reach = f32::INFINITY;
        for zone in zones {
            let to_centre = zone.pos - motion.pos;
            let distance = to_centre.length();
            if distance - zone.radius < reach {
                // `val5 - radius * val5.normalized`: along the line to the centre, `|distance - radius|` long (nothing when the bibite is at the centre of a zero-radius zone).
                reach = if distance > 0.0 {
                    (distance - zone.radius).abs()
                } else {
                    0.0
                };
                chosen = Some((to_centre, distance, zone.radius));
            }
        }
        if let Some((to_centre, distance, radius)) = chosen {
            if distance > radius {
                let weight = void_avoidance_weight(
                    distance - radius,
                    settings.scenario.void_avoidance_distance,
                );
                // `Mathf.Tanh(Vector2.SignedAngle(up, val4))`: the angle in degrees.
                let angle = up.cross(to_centre).atan2(up.dot(to_centre)).to_degrees();
                turn = blend_turn_towards(turn, angle, weight);
            }
        }
    }
    // Void avoidance runs before shade avoidance in the game (cs:272-307).
    if settings.scenario.shade_avoidance && settings.scenario.shade_outside_of_bounds {
        let out2 = out_of_bound_dist_sq(sim_size);
        let dist_sq = motion.pos.length_sq();
        if dist_sq > out2 {
            let to_origin = -motion.pos;
            let angle = up.cross(to_origin).atan2(up.dot(to_origin)).to_degrees();
            turn = shade_avoidance_steering(turn, dist_sq, out2, angle);
        }
    }
    turn = clamp(turn, -1.0, 1.0) * penalty;
    let accelerate = if derived.muscle_move_strength > f32::EPSILON {
        command.force.dot(up) / derived.muscle_move_strength
    } else {
        0.0
    };
    command.torque = turn * derived.muscle_turn_strength;
    command.movement_cost =
        derived.base_acceleration_cost * accelerate.abs() + derived.base_turn_cost * turn.abs();
    command
}

/// `BibiteEggLayingOrgan.cs:148-150`: laying is blocked when the shared
/// bibite/egg holder's child count reaches `bibiteLimit` (only with
/// `limitBibiteBirth`).
pub(super) fn birth_limit_reached(ctx: &BibiteTickCtx<'_>) -> bool {
    birth_limit_hit(ctx.settings, ctx.scratch.population, ctx.eggs.len())
}

/// The birth limit (`limitBibiteBirth` / `bibiteLimit`) against the bibites and eggs of the world.
pub(super) fn birth_limit_hit(settings: &SimSettings, population: usize, eggs: usize) -> bool {
    let independents = &settings.independents;
    independents.limit_bibite_birth
        && (population + eggs) as f32 >= independents.bibite_limit as f32
}

pub(super) fn lay_eggs(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    ctx: &mut BibiteTickCtx<'_>,
    count: u32,
) -> u32 {
    lay_eggs_into(
        record,
        motion,
        ctx.eggs,
        ctx.rng,
        ctx.settings,
        ctx.events,
        count,
    )
}

/// `BibiteEggLayingOrgan.LayEgg` for `count` eggs, from the stores alone (a dying body lays its eggs inside `die_now`, where there is no tick
/// context).
pub(super) fn lay_eggs_into(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    eggs: &mut EggStore,
    rng: &mut crate::rng::Rng,
    settings: &SimSettings,
    events: &mut Vec<BibiteEvent>,
    count: u32,
) -> u32 {
    let mut laid = 0;
    for _ in 0..count {
        // Seed the child meta from the parent so generation, species,
        // lineage tag and easter-egg/mutant flags are inherited; only the
        // parent ids are set here (`Genome::child` increments generation and
        // clears parent ids itself).
        let mut parent_meta = record.meta.clone();
        parent_meta.parent1 = Some(record.id);
        parent_meta.parent2 = None;
        let (genome, mut meta) = record.genome.child(
            &parent_meta,
            rng,
            settings,
            &record.effective_mutation_factor(),
        );
        meta.parent1 = Some(record.id);
        meta.parent2 = None;
        let mut brain = record.brain.clone();
        brain.mutate(rng, settings, &genome, &record.effective_mutation_factor());
        // `eggBrain.CopyBrain(brain.Nodes, brain.Synapses, mutate: true)`: the egg's brain is built from the parent's structure, its nodes start fresh.
        brain.reset_runtime_state(settings.brain_period());
        let upkeep = brain_upkeep_per_second(&brain, settings);
        let required = egg_required_energy(
            genome.body_energy_at_birth(settings),
            upkeep,
            genome.gene(Gene::SizeRatio),
        );
        let hatch_time = genome.gene(Gene::HatchTime);
        let up = crate::math::unity::transform_up(motion.rot);
        let pos = motion.pos - up * (8.0 * record.body.geometry.d1_size);
        let egg = eggs.spawn(EggSpawn {
            pos,
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome,
            meta,
            brain,
            energy: record.egg_layer.egg_energy,
            hatch_time,
            total_required_energy: required,
            birth_orientation: -up,
        });
        events.push(BibiteEvent::EggLaid { by: record.id, egg });
        laid += 1;
    }
    laid
}
