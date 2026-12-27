use super::*;

// ---------------------------------------------------------------------------
// B2a: BibiteStore / BibiteView / spawn and save accessors, EggStore
// ---------------------------------------------------------------------------

/// Physics tag kind for a bibite.
pub const TAG_KIND_BIBITE: u8 = 1;
/// Physics tag kind for an egg.
pub const TAG_KIND_EGG: u8 = 2;
/// Bibite main-body capsule collider index.
pub const COLLIDER_BODY: u8 = 0;
/// Bibite tail capsule collider index.
pub const COLLIDER_TAIL: u8 = 1;
/// Bibite mouth trigger collider index.
pub const COLLIDER_MOUTH: u8 = 2;

/// Packs an entity kind and arena handle into a physics tag.
pub fn encode_tag(kind: u8, handle: Handle) -> u64 {
    (u64::from(kind) << 56) | (u64::from(handle.generation()) << 32) | u64::from(handle.slot())
}

/// Returns the kind byte of a physics tag.
pub fn tag_kind(tag: u64) -> u8 {
    (tag >> 56) as u8
}

/// Returns the arena handle encoded in a physics tag.
pub fn decode_tag(tag: u64) -> Handle {
    Handle::new(
        (tag & 0xFFFF_FFFF) as u32,
        ((tag >> 32) & 0x00FF_FFFF) as u32,
    )
}

/// Physics tag of a bibite.
pub fn bibite_tag(id: BibiteId) -> u64 {
    encode_tag(TAG_KIND_BIBITE, id.handle())
}

/// Physics tag of an egg.
pub fn egg_tag(id: EggId) -> u64 {
    encode_tag(TAG_KIND_EGG, id.handle())
}

impl BodySettings {
    /// Builds the pure-math body settings from the aggregated simulation
    /// settings (`docs/INTERFACES.md` §3) using fmt-dev's field mapping.
    pub fn from_sim_settings(s: &SimSettings) -> Self {
        let sc = &s.scenario;
        Self {
            health_per_area: sc.health_per_area,
            storable_energy_per_area: sc.storable_energy_per_area,
            bibite_mass_density: sc.bibite_mass_density,
            base_body_growth_cost: sc.base_body_growth_cost,
            view_angle_added_cost: sc.view_angle_added_cost,
            view_radius_added_cost: sc.view_radius_added_cost,
            armor_energy_density: s.materials.armor.energy_density,
            health_energy_factor: sc.health_energy_factor,
            base_metabolism_cost: sc.base_metabolism_cost,
            energy_usage_efficiency: sc.energy_usage_efficiency,
            heal_rate: sc.heal_rate,
            heal_power_factor: sc.heal_power_factor,
            heal_efficiency: sc.heal_efficiency,
            base_aging_threshold: sc.ageing_threshold,
            age_strength_penalties: sc.age_strength_penalties,
            age_metabolism_penalties: sc.age_metabolism_penalties,
            corpse_decay_factor: sc.corpse_decay_factor,
            drag_coefficient: sc.drag_coefficient,
            collision_damage_constant: sc.collision_damage_constant,
            collision_damage_threshold: sc.collision_damage_threshold,
            biting_damage_factor: sc.biting_damage_factor,
            energy_material_density: 1.0,
            health_material_density: 0.25,
        }
    }
}

/// Converts a settings-side material into the organ-math form.
pub fn organ_material(m: &crate::settings::MaterialSetting) -> MaterialParams {
    MaterialParams {
        cohesiveness: m.cohesiveness,
        reactivity: m.reactivity,
        energy_density: m.energy_density,
        mass_density: m.mass_density,
        min_efficiency: m.min_efficiency,
        max_efficiency: m.max_efficiency,
    }
}

pub(super) fn mouth_settings(s: &SimSettings) -> MouthSettings {
    MouthSettings {
        bibite_mass_density: s.scenario.bibite_mass_density,
        biting_pressure: s.scenario.biting_pressure,
        jaw_muscles_sizing_power: s.scenario.jaw_muscles_sizing_power,
        bite_period_factor: s.scenario.bite_period_factor,
    }
}

pub(super) fn propulsion_settings(s: &SimSettings) -> PropulsionSettings {
    PropulsionSettings {
        arm_muscle_pressure: s.scenario.arm_muscle_pressure,
        forward_force_size_power: s.scenario.forward_force_size_power,
        turn_force_size_power: s.scenario.turn_force_size_power,
        backward_fraction: s.scenario.backward_fraction,
        move_muscles_cost: s.scenario.move_muscles_cost,
    }
}

pub(super) fn growth_genes_of(genome: &Genome) -> GrowthGenes {
    GrowthGenes {
        growth_at_mature: genome.growth_at_mature(),
        size_ratio: genome.gene(Gene::SizeRatio),
        growth_scale: genome.gene(Gene::GrowthScale),
        growth_maturity_factor: genome.gene(Gene::GrowthMaturityFactor),
        growth_maturity_exponent: genome.gene(Gene::GrowthMaturityExponent),
        metabolic_rate: genome.metabolic_rate(),
        herd_velocity_weight: genome.gene(Gene::HerdVelocityWeight),
    }
}

pub(super) fn brain_upkeep_per_second(brain: &Brain, s: &SimSettings) -> f32 {
    brain.upkeep().energy_per_second(
        s.scenario.synapse_upkeep_cost,
        s.scenario.neuron_upkeep_cost,
    )
}

/// Vitals mode of a [`BibiteSpawn`] (game `GrowthAtSpawn`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpawnVitals {
    /// Hatch from an egg: birth size, egg energy (the `Egg` mode resolves to an
    /// egg in the spawner, and the hatched child then uses this mode).
    #[default]
    FromEgg,
    /// Spawn just after hatching (`Baby`: growth at birth).
    Baby,
    /// Spawn as an adult (`Adult`: growth at mature).
    Adult,
    /// Spawn at twice the mature growth (`Elder`).
    Elder,
}

impl SpawnVitals {
    /// Maps a scenario `GrowthAtSpawn` mode.
    #[must_use]
    pub fn from_growth_at_spawn(mode: GrowthAtSpawn) -> Self {
        match mode {
            GrowthAtSpawn::Egg => Self::FromEgg,
            GrowthAtSpawn::Baby => Self::Baby,
            GrowthAtSpawn::Adult => Self::Adult,
            GrowthAtSpawn::Elder => Self::Elder,
        }
    }

    /// Target growth value for this mode (`None` for egg birth size).
    #[must_use]
    pub fn target_growth(self, genome: &Genome) -> Option<f32> {
        match self {
            Self::FromEgg => None,
            Self::Baby => Some(genome.growth_at_birth()),
            Self::Adult => Some(genome.growth_at_mature()),
            Self::Elder => Some(2.0 * genome.growth_at_mature()),
        }
    }
}

/// Request to spawn a bibite into the store.
#[derive(Clone, Debug)]
pub struct BibiteSpawn {
    /// World position.
    pub pos: Vec2,
    /// World rotation (radians).
    pub rot: f32,
    /// Initial linear velocity.
    pub vel: Vec2,
    /// Initial angular velocity (rad/s).
    pub ang_vel: f32,
    /// Genome.
    pub genome: Genome,
    /// Genome metadata.
    pub meta: GenomeMeta,
    /// Brain.
    pub brain: Brain,
    /// Vitals mode.
    pub vitals: SpawnVitals,
    /// Energy override (`None`: egg energy for `FromEgg`, full energy otherwise).
    pub energy: Option<f32>,
    /// Health override (`None`: full health).
    pub health: Option<f32>,
}

impl BibiteSpawn {
    /// Creates a resting spawn with default vitals (adult, full energy).
    pub fn new(genome: Genome, meta: GenomeMeta, brain: Brain) -> Self {
        Self {
            pos: Vec2::ZERO,
            rot: 0.0,
            vel: Vec2::ZERO,
            ang_vel: 0.0,
            genome,
            meta,
            brain,
            vitals: SpawnVitals::Adult,
            energy: None,
            health: None,
        }
    }
}

/// Why a bibite died (world-visible; B2b consumes this for meat/removal).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeathCause {
    /// Energy debt.
    #[default]
    Starvation,
    /// Killed by a bite.
    Bitten,
    /// Swallowed whole.
    Swallowed,
    /// Collision damage.
    Collision,
    /// World hazard (red death, tools).
    Hazard,
    /// Removed by a load/tool path.
    Removed,
}

/// Per-bibite brain sense-throttle counters (to be advanced by the B2b tick).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SenseThrottle {
    /// Ticks since the last brain update.
    pub brain_counter: u32,
    /// Brain updates since the last field-of-view entity lookup.
    pub lookup_counter: u32,
    /// Brain updates since the last sense refresh.
    pub sense_counter: u32,
}

/// Body-owned steering inputs written by the world's FOV/zone phase.
///
/// The body never computes FOV itself (`docs/INTERFACES.md` §5). The world
/// derives these from `senses::FovResult.herd` plus its zone pass and calls
/// `BibiteStore::set_steering` before [`BibiteStore::tick`]. Fields not yet
/// produced by the world (`herd_velocity_match`, `nearest_separation_distance`,
/// `void_avoidance`) are reserved and currently unused by the motion organ.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteeringInputs {
    /// `FieldOfView.hasHerd`.
    pub has_herd: bool,
    /// `FieldOfView.herdSumDirection`, signed degrees.
    pub herd_sum_direction_degrees: f32,
    /// `FieldOfView.herdSeparationProjection`.
    pub herd_separation_projection: f32,
    /// Reserved: herd velocity-matching vector (world FOV alignment term).
    pub herd_velocity_match: Vec2,
    /// Reserved: nearest herd-neighbour distance.
    pub nearest_separation_distance: f32,
    /// Reserved: optional void-avoidance direction supplied by the world.
    pub void_avoidance: Vec2,
}

impl SteeringInputs {
    /// Builds the input from world FOV herd metrics.
    #[must_use]
    pub fn from_fov(herd: &crate::senses::HerdState) -> Self {
        Self {
            has_herd: herd.has_herd,
            herd_sum_direction_degrees: herd.sum_direction,
            herd_separation_projection: herd.separation_projection,
            ..Self::default()
        }
    }
}

/// Derived per-bibite cache (recomputed on spawn/load/growth).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BibiteDerived {
    /// `body.mass` including mass-bearing organs (g).
    pub mass: f32,
    /// `rb2d.inertia` (mass·u²).
    pub inertia: f32,
    /// `rb2d.linearDamping`.
    pub linear_damping: f32,
    /// `rb2d.angularDamping`.
    pub angular_damping: f32,
    /// 1-D size.
    pub d1_size: f32,
    /// 2-D size.
    pub d2_size: f32,
    /// `80 * d2Size`.
    pub base_body_area: f32,
    /// `12.5 * d1Size`.
    pub body_length: f32,
    /// Brain upkeep rate (E/s).
    pub brain_upkeep: f32,
}

/// UI-facing snapshot of the fields shown by the game's Bibite Stats panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BibiteStatsView {
    /// `BibiteGenes.generation`.
    pub generation: u32,
    /// `BibiteBody.bodyLength`.
    pub body_length: f32,
    /// `BibiteBody.realBodyArea`.
    pub real_body_area: f32,
    /// Current rigid-body mass including organs.
    pub mass: f32,
    /// `BibitePropulsion.SignedVelocity`.
    pub speed: f32,
    /// `InternalClock.timeAlive` (seconds).
    pub time_alive: f32,
    /// `BibitePropulsion.totalTravel`.
    pub travelled: f32,
    /// `BibiteEggLayingOrgan.nEggsLaid`.
    pub eggs_laid: u32,
    /// Live children in the egg layer's child list.
    pub alive_children: u32,
    /// `BibiteMouth.bibitesBitten` (first bites).
    pub bibites_bitten: u32,
    /// `BibiteMouth.totalDamageDealt`.
    pub damage_dealt: f32,
    /// `BibiteBody.timesAttacked`.
    pub times_attacked: u32,
    /// `BibiteBody.totalDamageSuffered`.
    pub damage_received: f32,
    /// Species tag (`BibiteGenes.speciesTag`).
    pub species_tag: Option<String>,
    /// Species id (`BibiteGenes.species`).
    pub species: Option<crate::ids::SpeciesId>,
    /// First parent id.
    pub parent1: Option<BibiteId>,
    /// Second parent id.
    pub parent2: Option<BibiteId>,
    /// Easter-egg radiation flag.
    pub is_rad: bool,
    /// Easter-egg rainbow flag.
    pub is_rain: bool,
    /// Easter-egg pellet-source flag.
    pub is_source: bool,
    /// Easter-egg reaper flag.
    pub is_killer: bool,
    /// `BibiteBody.dead`.
    pub dead: bool,
    /// Corpse record retained for revive/meat.
    pub is_corpse: bool,
}

/// UI-facing snapshot of an incubating egg's Stats panel fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EggStatsView {
    /// `BibiteGenes.generation`.
    pub generation: u32,
    /// Display egg area (`5·sizeGene²`).
    pub egg_area: f32,
    /// Egg mass (`areaAtBirth · bibiteMassDensity`).
    pub egg_mass: f32,
    /// Stored egg energy (`EggHatching.energy`).
    pub energy: f32,
    /// Incubation progress (seconds).
    pub hatch_progress: f32,
    /// Remaining free energy (`freeEnergy`).
    pub free_energy: f32,
    /// Required incubation time (seconds).
    pub hatch_time: f32,
    /// Energy the newborn's body and brain need (`totalRequiredEnergy`); the egg's health bar is the share of it
    /// already spent (`HatchRatio() * totalRequiredEnergy`).
    pub total_required_energy: f32,
}

/// Cheap read-only copy of the fields sensing/tools need
/// (`docs/INTERFACES.md` §5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BibiteView {
    /// Typed id.
    pub id: BibiteId,
    /// Position.
    pub pos: Vec2,
    /// Velocity.
    pub vel: Vec2,
    /// Rotation (radians).
    pub rot: f32,
    /// Angular velocity (rad/s).
    pub ang_vel: f32,
    /// 1-D size.
    pub d1_size: f32,
    /// 2-D size.
    pub d2_size: f32,
    /// Base body area.
    pub base_body_area: f32,
    /// Maximum health.
    pub max_health: f32,
    /// Health / max health.
    pub health_ratio: f32,
    /// Dead flag.
    pub dead: bool,
    /// Corpse flag.
    pub is_corpse: bool,
    /// Genome/brain ready.
    pub is_ready: bool,
    /// Body colour genes `(R, G, B)`.
    pub color: [f32; 3],
    /// Eye hue offset gene.
    pub eye_offset: f32,
    /// Easter-egg rainbow rendering flag (`GenomeMeta.is_rain`).
    pub is_rain: bool,
}

impl BibiteView {
    /// Forward unit vector (`transform.up`, see [`crate::math::unity::transform_up`]).
    #[must_use]
    pub fn up(&self) -> Vec2 {
        crate::math::unity::transform_up(self.rot)
    }

    /// Alias of [`BibiteView::up`] for sensing code that calls it "forward".
    #[must_use]
    pub fn forward(&self) -> Vec2 {
        self.up()
    }

    /// FOV bounding radius of the body (`BibiteBody.sideRadius = 4.5 * d1Size`).
    #[must_use]
    pub fn side_radius(&self) -> f32 {
        4.5 * self.d1_size
    }
}

/// Serialized stomach content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StomachContentSave {
    /// Material: `0` = Plant, `1` = Meat.
    pub material: u8,
    /// Amount (u²).
    pub amount: f32,
    /// Average chunk amount (u²).
    pub average_chunk_amount: f32,
}

/// Serialized body/organ/clock state (spec 02 §9). io fills this from JSON and
/// converts back through [`BibiteStore::spawn_loaded`].
#[derive(Clone, Debug, PartialEq)]
pub struct BibiteSave {
    /// Position.
    pub pos: Vec2,
    /// Velocity.
    pub vel: Vec2,
    /// Rotation in game transform degrees (Unity `transform.rotation.z`,
    /// serialized as degrees). [`BibiteStore::spawn_loaded`] converts to the
    /// record's radians; [`BibiteStore::to_save`] converts back.
    pub rot: f32,
    /// Angular velocity.
    pub ang_vel: f32,
    /// Genome (`genes` object).
    pub genome: Genome,
    /// Genome metadata (`genes` fields).
    pub meta: GenomeMeta,
    /// Brain (`brain` object).
    pub brain: Brain,
    /// Active energy (E).
    pub energy: f32,
    /// Health (HP).
    pub health: f32,
    /// `d2Size`.
    pub d2_size: f32,
    /// `dying`.
    pub dying: bool,
    /// `dead`.
    pub dead: bool,
    /// `attackedDmg`.
    pub attacked_dmg: f32,
    /// `timesAttacked`.
    pub times_attacked: u32,
    /// `totalDamageSuffered`.
    pub total_damage_suffered: f32,
    /// `brainTicksCount`.
    pub brain_ticks: f32,
    /// `visionLookupCount`.
    pub vision_lookup: f32,
    /// `visionSensingCount`.
    pub vision_sensing: f32,
    /// `corpseEnergyOffset`.
    pub corpse_energy_offset: f32,
    /// Growth (`growth` value; derived from `d2Size / SizeRatio²` on load).
    pub growth: f32,
    /// Stomach slots (`stomach.content`, at most 2 entries).
    pub stomach: [StomachContentSave; STOMACH_SLOTS],
    /// Occupied stomach slots.
    pub n_stomach: u8,
    /// Mouth `biteProgress`.
    pub bite_progress: f32,
    /// Mouth `attackedLastFrame`.
    pub attacked_last_frame: bool,
    /// Mouth `bibitesBitten`.
    pub bibites_bitten: u32,
    /// Mouth `totalDamageDealt`.
    pub total_damage_dealt: f32,
    /// Mouth `totalMurders`.
    pub total_murders: u32,
    /// Mouth `murderedArea`.
    pub murdered_area: f32,
    /// Egg-layer `eggProgress`.
    pub egg_progress: f32,
    /// Egg-layer `nEggsLaid`.
    pub n_eggs_laid: u32,
    /// Egg-layer `children` (id list).
    pub children: Vec<BibiteId>,
    /// Fat `fatReservesAmount` (u²).
    pub fat_amount: f32,
    /// Pheromone organ `progress`.
    pub phero_progress: f32,
    /// Clock `tic`.
    pub tic: u8,
    /// Clock `ticProgress`.
    pub tic_progress: f32,
    /// Clock `timeAlive`.
    pub time_alive: f32,
    /// Clock `chronoTime`.
    pub chrono_time: f32,
    /// Propulsion `totalTravel`.
    pub total_travel: f32,
}

/// Cached FOV seen-entity ids from the last `FindSeenEntities` pass.
///
/// The game refreshes this list only on the vision-lookup cadence and then runs
/// `ComputeSenses` from it on the faster sense cadence; after a save load the
/// list starts empty. Positions/radii are resolved live by the world when
/// senses are computed, so only ids are stored here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FovSeenCache {
    /// Seen plant/meat pellets in deterministic query order.
    pub pellets: Vec<PelletId>,
    /// Seen bibites in deterministic query order.
    pub bibites: Vec<BibiteId>,
}

/// One live bibite record. Field groups mirror the game components; the B2b
/// tick operates on these fields.
/// Runtime-only feeding/energy counters (never serialized into saves or
/// included in state fingerprints). Units: `u2` = pellet/stomach matter,
/// `e` = energy, counts are cumulative event counts. See
/// `docs/design/FEEDING_METRICS.md` §2.1/§2.2/§2.3.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FeedingCounters {
    // ---- Counters that only a bibite with something in its mouth touches come first, so that the 48 bytes the turn of every
    // bibite writes every tick are the last of the struct, next to the organs that change every tick (see `BibiteRecord`).
    /// Ticks with at least one object inside the mouth trigger.
    pub mouth_contact_ticks: u64,
    /// Ticks with at least one plant pellet inside the mouth trigger.
    pub plant_contact_ticks: u64,
    /// Transitions from no mouth target to at least one.
    pub mouth_contact_enter_events: u64,
    /// Successful plant-pellet chunk bites / whole-swallow-neutral bites.
    pub plant_bite_events: u64,
    /// Successful meat-pellet chunk bites.
    pub meat_bite_events: u64,
    /// First bites on another bibite (game `bibitesBitten`).
    pub bibite_bite_events: u64,
    /// Whole plant pellets swallowed.
    pub plant_swallow_events: u64,
    /// Whole meat pellets swallowed.
    pub meat_swallow_events: u64,
    /// Whole bibites swallowed.
    pub bibite_swallow_events: u64,
    /// Plant matter transferred to the stomach.
    pub plant_consumed_u2: f64,
    /// Meat matter transferred to the stomach.
    pub meat_consumed_u2: f64,
    /// Meat+stomach matter gained by swallowing whole bibites.
    pub bibite_consumed_u2: f64,
    /// Plant matter ripped into a new ground pellet.
    pub plant_ripped_u2: f64,
    /// Meat matter ripped into a new ground pellet.
    pub meat_ripped_u2: f64,
    /// Sum of bite damage dealt to bibites.
    pub bibite_damage_dealt: f64,
    /// Bibites killed by bites.
    pub bibite_kills: u64,
    // ---- Written by the turn of every bibite, every tick or whenever it digests.
    /// Latched previous-tick contact state (diagnostics only).
    pub contact_latched: bool,
    /// Energy accepted through `BodyState::gain_energy`.
    pub energy_gained_e: f64,
    /// Matter dissolved by digestion.
    pub stomach_digested_u2: f64,
    /// Energy gained from digestion (after conversion efficiency).
    pub stomach_energy_gain_e: f64,
    /// Energy removed through `BodyState::use_energy`.
    pub energy_spent_e: f64,
    /// Living bibite-time.
    pub live_seconds: f64,
}

/// `RadioZone.effect.probabilityIncrease`.
pub const RAD_ZONE_PROBABILITY: f32 = 10.0;
/// `RadioZone.effect.intensityIncrease`.
pub const RAD_ZONE_INTENSITY: f32 = 0.35;
/// `RadioZone` prefab trigger radius: `CircleCollider2D.radius` 0.5 x transform
/// scale 500 (`sharedassets2.assets`, GameObject "RadioZone").
pub const RAD_ZONE_RADIUS: f32 = 250.0;

/// What the scans over the records ask of a slot, kept in a dense array of the store so that a scan reads eight bytes a slot
/// instead of two or three lines of a record (see [`BibiteStore::refresh_summaries`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SlotSummary {
    /// The species of a bibite that is not dead (meaningful with [`SlotSummary::HAS_SPECIES`]).
    pub(crate) species: u32,
    pub(crate) bits: u8,
}

impl SlotSummary {
    /// The slot holds a record whose body is not dead.
    pub(crate) const LIVE: u8 = 1;
    /// Live and `meta.is_rad`.
    pub(crate) const RAD: u8 = 2;
    /// Live and `is_ready`: the first test of the sensing prefilter.
    pub(crate) const SENSIBLE: u8 = 4;
    /// The record's brain asks for pheromone sensing (`Brain::needs_pheromone_sensing`).
    pub(crate) const PHERO: u8 = 8;
    /// Live and the bibite has a species.
    pub(crate) const HAS_SPECIES: u8 = 16;

    /// The summary of a record.
    pub(crate) fn of(record: &BibiteRecord) -> Self {
        let mut bits = 0;
        let mut species = 0;
        if !record.body.dead && !record.is_corpse {
            bits |= Self::LIVE;
            if record.meta.is_rad {
                bits |= Self::RAD;
            }
            if record.is_ready {
                bits |= Self::SENSIBLE;
            }
            if let Some(id) = record.meta.species {
                bits |= Self::HAS_SPECIES;
                species = id.value();
            }
        }
        if record.brain.needs_pheromone_sensing() {
            bits |= Self::PHERO;
        }
        Self { species, bits }
    }
}

/// The HUD's per-slot inputs, maintained alongside the scanning summaries.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct HudSlotStats {
    pub(super) population: bool,
    pub(super) corpse: bool,
    pub(super) generation: u32,
    pub(super) age_seconds: f32,
}

impl HudSlotStats {
    pub(super) fn of(record: Option<&BibiteRecord>) -> Self {
        let Some(record) = record else {
            return Self::default();
        };
        let population = !record.is_corpse;
        Self {
            population,
            corpse: record.is_corpse,
            generation: if population {
                record.meta.generation
            } else {
                0
            },
            age_seconds: if population {
                record.clock.time_alive
            } else {
                0.0
            },
        }
    }
}

/// The marker that makes `Option<BibiteRecord>` keep "this slot is empty" in a hot line of the record. A single-variant enum
/// with a `u64` representation has every other value of its eight bytes as a niche, more than any `Vec` capacity has, so rustc
/// stores `None` here: without it the niche was the capacity of the last `Vec` field, on the coldest line of the record, and
/// every sweep and scan that asked whether a slot is empty pulled that line through memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum SlotMarker {
    /// The only value: the record is a live record.
    Occupied = 0,
}

/// One live bibite record. Field groups mirror the game components.
///
/// The fields are laid out in the order they are declared (`repr(C)`, aligned to a cache line so that a record's lines are its
/// own), hot ones first, because the passes over the records
/// (the organs' turns, the physics bridge's build and sweep, the scans) are limited by the cache lines they pull through the
/// cores, not by arithmetic, and the compiler's own order scattered the fields of one pass over twenty lines of a 33-line
/// record. Lines 0-1 are what the physics bridge reads and writes for every bibite every tick (the sweep after the step of a
/// bibite with no contacts touches nothing else), lines 2-3 what the build of the physics body also reads, then come the
/// organs and the body, the lists of contacts and targets (touched when there are any), and last what nothing touches per
/// tick. `print_the_layout_of_a_bibite_record` prints the map.
#[derive(Clone, Debug)]
#[repr(C, align(64))]
pub struct BibiteRecord {
    // ---- Line 0: the pose and the rigid body the physics body is made of.
    /// Derived mass/inertia/drag/size/brain-upkeep cache.
    pub derived: BibiteDerived,
    /// Position.
    pub pos: Vec2,
    /// Velocity.
    pub vel: Vec2,
    /// Rotation (radians).
    pub rot: f32,
    /// Angular velocity (rad/s).
    pub ang_vel: f32,
    /// The epoch of the body tick whose turn left `derived` (mass, inertia, drag, sizes) as the physics body and the sweep after
    /// the step want it; `0`, or an older epoch, when anything may have touched the record since (see
    /// [`BibiteRecord::refresh_physics_cache`]).
    pub(crate) phys_stamp: u32,
    // ---- Line 1: the forces, the id, the last step's contact counters and the counts of the lists below.
    /// Pending force accumulated by the B2b movement organ.
    pub pending_force: Vec2,
    /// Makes `None` of an `Option<BibiteRecord>` live here (see [`SlotMarker`]).
    pub(crate) slot_marker: SlotMarker,
    /// Pending torque accumulated by the B2b movement organ.
    pub pending_torque: f32,
    /// Typed id.
    pub id: BibiteId,
    /// Solid contacts touching this bibite in the last physics step (debug trace).
    pub last_contact_count: u16,
    /// Solid contacts with another bibite in the last physics step.
    pub last_contact_bibite: u16,
    /// Solid contacts with a pellet in the last physics step.
    pub last_contact_pellet: u16,
    /// Solid contacts with an egg in the last physics step.
    pub last_contact_egg: u16,
    /// Solid contacts on Body/Tail/Mouth colliders this step.
    pub last_contact_collider: [u16; 3],
    /// New solid contacts (Unity OnCollisionEnter2D analogue) this step.
    pub last_contact_enter_count: u16,
    /// Number of valid `prev_contact_tags`.
    pub n_prev_contact_tags: u8,
    /// Number of valid mouth target tags.
    pub n_mouth_targets: u8,
    /// Number of held tags.
    pub n_held_targets: u8,
    /// Ready flag.
    pub is_ready: bool,
    /// Born flag.
    pub born: bool,
    /// Corpse flag.
    pub is_corpse: bool,
    /// Touched an `isRad` bibite's `RadioZone` (`AddMutationFactor(.., "RadZone")`,
    /// keyed so it applies once). Not part of checkpoints: re-detected on contact.
    pub rad_zone: bool,
    /// Death cause once [`BibiteStore::kill`] was called (`None` while alive).
    pub death_cause: Option<DeathCause>,
    /// Sense throttle counters (the sensing prefilter reads them with the flags above).
    pub throttle: SenseThrottle,
    /// Which set of colliders `colliders` holds: a new number from [`next_collider_generation`] each time they are made again. A
    /// physics body that has this number has these colliders (see `step_physics_inner`).
    pub(crate) colliders_gen: u32,
    /// Per-target missed-physics-tick ages for mouth contact grace retention.
    pub mouth_target_ages: [u8; 10],
    /// Cached `mouth.desire_grab >= MOUTH_DEAD_ZONE`, stamped with `phys_stamp` so `build-bibites`
    /// stays on lines 0-1 instead of pulling `mouth` from a cold cache line.
    pub(crate) cached_wants_grab: bool,
    // ---- Lines 2-3: what the physics body is built from besides the pose.
    /// Cached local collider shapes (scaled by the current `d1Size`), refreshed
    /// when the body size changes; hot path for the physics bridge mirror.
    pub colliders: [phys::Collider; 3],
    /// Eye hue offset. Cold; it fills the four bytes up to the line boundary where the run of the organs' turn starts.
    pub eye_offset: f32,
    // ---- The organs' turn: everything that the turn of a bibite touches every tick lies in one run of 640 bytes, from the
    // fourth to the last of `feeding`'s lines (line 6) to line 15, ten lines in all, instead of the twenty-two lines the organs
    // were spread over. What the turn writes every tick comes first (the last 48 bytes of `feeding`, the clock, the propulsion,
    // the pheromone emitter, the growth, the womb, the fat, and the start of the body), so that it dirties five lines, not ten.
    /// Runtime-only feeding/energy counters (the first 128 bytes are counters that only a bibite with something in its mouth
    /// touches; they come before the run).
    pub feeding: FeedingCounters,
    /// Clock.
    pub clock: InternalClock,
    /// Propulsion kinematics.
    pub propulsion: PropulsionState,
    /// Pheromone emitter.
    pub pheromone: PheromoneOrgan,
    /// Growth/maturity state.
    pub growth: GrowthState,
    /// Womb.
    pub egg_layer: EggLayer,
    /// Fat organ.
    pub fat: FatOrgan,
    /// Body state.
    pub body: BodyState,
    /// Stomach.
    pub stomach: Stomach,
    /// Mouth state.
    pub mouth: MouthState,
    /// Propulsion-derived cache.
    pub propulsion_derived: PropulsionDerived,
    /// Mouth-derived cache.
    pub mouth_derived: MouthDerived,
    /// Growth gene cache.
    pub growth_genes: GrowthGenes,
    /// Steering inputs written by the world FOV/zone phase.
    pub steering: SteeringInputs,
    /// Armor organ (read every tick by `refresh_physics_cache`, kept inside the hot organs run).
    pub armor: ArmorOrgan,
    /// Cached brain outputs inline in the hot organs run (avoids touching `Brain` + heap `runtime` on ~93% of ticks).
    pub(crate) cached_outputs: [f32; N_OUTPUTS],
    /// Whether `cached_outputs` matches `brain.output_values_copy()` (invalidated by `get_mut`/`for_each_mut`).
    pub(crate) cached_outputs_valid: bool,
    // ---- Touched on the ticks a bibite senses or thinks, or by an event.
    /// World senses (written by the world sensing phase in B2b).
    pub senses: SenseOutputs,
    // ---- The lists of contacts and targets: touched by the bibites that have any.
    /// Other-body tags active in the previous step (enter-event detection).
    pub prev_contact_tags: [u64; 8],
    /// Tags currently inside the mouth trigger (updated by the physics bridge).
    pub mouth_targets: [u64; 10],
    /// Tags currently held by the mouth.
    pub held_targets: [u64; 10],
    /// Sum of |normal impulse| of the contacts counted in `last_contact_count` (debug trace; zero when none was counted).
    pub last_contact_impulse: f32,
    /// Sum of |normal impulse| of new solid contacts this step (zero when none was counted).
    pub last_contact_enter_impulse: f32,
    /// Body colour genes.
    pub color: [f32; 3],
    /// Accumulated environmental mutation pressure.
    pub mutation_factor: MutationFactor,
    /// Brain.
    pub brain: Brain,
    // ---- What nothing reads every tick.
    /// Genome.
    pub genome: Genome,
    /// Metadata.
    pub meta: GenomeMeta,
    /// Cached FOV seen ids (vision-lookup cadence; empty after load).
    pub fov_seen: FovSeenCache,
    /// Egg-layer children ids (serialized by the game world save).
    pub children: Vec<BibiteId>,
}

impl BibiteRecord {
    /// Mutation pressure including the permanent `RadZone` factor
    /// (`RadioZone.effect`: +10 count, +0.35 intensity) once touched.
    #[must_use]
    pub fn effective_mutation_factor(&self) -> MutationFactor {
        let mut factor = self.mutation_factor;
        if self.rad_zone {
            factor.probability_increase += RAD_ZONE_PROBABILITY;
            factor.intensity_increase += RAD_ZONE_INTENSITY;
        }
        factor
    }

    /// Recomputes every derived cache from the body/organs and settings.
    pub fn recompute_derived(&mut self, settings: &SimSettings) {
        let bs = BodySettings::from_sim_settings(settings);
        let genome = self.genome.clone();
        let area = self.body.geometry.base_body_area;
        let metabolic_rate = genome.metabolic_rate();
        self.growth_genes = growth_genes_of(&genome);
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
            metabolic_rate,
            &mouth_settings(settings),
        );
        self.propulsion_derived = propulsion_derived(
            area * genome.organ_area_portion(Gene::MoveMusclesWAG),
            metabolic_rate,
            &propulsion_settings(settings),
        );
        self.derived.brain_upkeep = brain_upkeep_per_second(&self.brain, settings);
        self.egg_layer.egg_energy = egg_energy_investment(
            genome.lay_body_energy(settings),
            self.derived.brain_upkeep,
            genome.gene(Gene::SizeRatio),
        );
        self.color = [
            genome.gene(Gene::ColorR),
            genome.gene(Gene::ColorG),
            genome.gene(Gene::ColorB),
        ];
        self.eye_offset = genome.gene(Gene::EyeOffset);
        let organ_masses = OrganMasses {
            stomach: self.stomach.mass(
                &organ_material(&settings.materials.plant),
                &organ_material(&settings.materials.meat),
            ),
            egg_layer: settings.scenario.bibite_mass_density
                * self.egg_layer.egg_size
                * self.egg_layer.progress,
            fat: self.fat.mass(&organ_material(&settings.materials.fat)),
            armor: self.armor.mass(
                area * self.armor.portion,
                &organ_material(&settings.materials.armor),
            ),
        };
        let rb = self.body.rigid_body(organ_masses, &bs);
        self.derived.mass = rb.mass;
        self.derived.inertia = rb.inertia;
        self.derived.linear_damping = rb.linear_damping;
        self.derived.angular_damping = rb.angular_damping;
        self.derived.d1_size = self.body.geometry.d1_size;
        self.derived.d2_size = self.body.geometry.d2_size;
        self.derived.base_body_area = area;
        self.derived.body_length = self.body.geometry.body_length;
        self.refresh_colliders();
    }

    /// Refreshes the derived rigid-body cache from the current geometry and
    /// organ masses. The game overwrites `rb2d.mass/inertia/damping` every
    /// FixedUpdate; keeping this in sync is required for collision damage,
    /// bite knockback, stats and sensing after growth/fat/stomach changes.
    pub fn update_derived_rigid_body(&mut self, settings: &SimSettings) {
        let bs = BodySettings::from_sim_settings(settings);
        let area = self.body.geometry.base_body_area;
        let organ_masses = OrganMasses {
            stomach: self.stomach.mass(
                &organ_material(&settings.materials.plant),
                &organ_material(&settings.materials.meat),
            ),
            egg_layer: settings.scenario.bibite_mass_density
                * self.egg_layer.egg_size
                * self.egg_layer.progress,
            fat: self.fat.mass(&organ_material(&settings.materials.fat)),
            armor: self.armor.mass(
                area * self.armor.portion,
                &organ_material(&settings.materials.armor),
            ),
        };
        let rb = self.body.rigid_body(organ_masses, &bs);
        self.derived.mass = rb.mass;
        self.derived.inertia = rb.inertia;
        self.derived.linear_damping = rb.linear_damping;
        self.derived.angular_damping = rb.angular_damping;
        self.derived.d1_size = self.body.geometry.d1_size;
        self.derived.d2_size = self.body.geometry.d2_size;
        self.derived.base_body_area = area;
        self.derived.body_length = self.body.geometry.body_length;
    }

    /// Cheap geometry-derived cache sync used after growth; the full
    /// mass/inertia/damping cache is refreshed once per tick in the physics
    /// bridge (where the rigid body is already computed), avoiding a duplicate
    /// per-record rigid-body build in the body phase.
    pub(super) fn sync_derived_geometry(&mut self) {
        self.derived.d1_size = self.body.geometry.d1_size;
        self.derived.d2_size = self.body.geometry.d2_size;
        self.derived.base_body_area = self.body.geometry.base_body_area;
        self.derived.body_length = self.body.geometry.body_length;
    }

    /// The rigid body of the record from its organs and its body, the way the physics body is made of it.
    pub(super) fn rigid_body_now(
        &self,
        settings: &SimSettings,
        bs: &BodySettings,
        fat: &MaterialParams,
        armor: &MaterialParams,
    ) -> RigidBodyProperties {
        let organ_masses = OrganMasses {
            stomach: self.stomach.mass(
                &organ_material(&settings.materials.plant),
                &organ_material(&settings.materials.meat),
            ),
            egg_layer: settings.scenario.bibite_mass_density
                * self.egg_layer.egg_size
                * self.egg_layer.progress,
            fat: self.fat.mass(fat),
            armor: self.armor.mass(
                self.body.geometry.base_body_area * self.armor.portion,
                armor,
            ),
        };
        self.body.rigid_body(organ_masses, bs)
    }

    /// Returns the 11 brain outputs from the inline hot cache when valid, otherwise populates from `brain`.
    #[inline]
    pub(super) fn outputs_cached(&mut self) -> [f32; N_OUTPUTS] {
        if !self.cached_outputs_valid {
            self.cached_outputs = self.brain.output_values_copy();
            self.cached_outputs_valid = true;
        }
        self.cached_outputs
    }

    /// Leaves in `derived` what the physics body will be built from and what the sweep after the step would write there (the
    /// rigid body, as the body gets it, and the copies of the geometry), and stamps the record with the epoch. It runs at the
    /// end of the bibite's turn, with the organs in the cache, so that the build does not have to pull nine lines of every
    /// record through memory again to do the same arithmetic.
    ///
    /// The stamp is only believed while nothing could have changed the record since: every mutable access that is not a turn
    /// ([`BibiteStore::get_mut`], [`BibiteStore::for_each_mut`], a change of settings) clears it, and the next epoch needs a
    /// new turn. A record without a current stamp is handled the old way.
    pub(super) fn refresh_physics_cache(&mut self, env: &OrganEnv<'_>) {
        let rb = self.rigid_body_now(env.settings, env.bs, env.fat_params, env.armor_params);
        self.derived.mass = rb.mass.max(0.000_1);
        self.derived.inertia = rb.inertia.max(0.000_1);
        self.derived.linear_damping = rb.linear_damping;
        self.derived.angular_damping = rb.angular_damping;
        self.sync_derived_geometry();
        self.cached_wants_grab = self.mouth.desire_grab >= MOUTH_DEAD_ZONE;
        self.phys_stamp = env.epoch;
    }

    /// `BibiteMouth.OnDeathStatusChange` on death: `mouthTrigger.enabled = alive` and `nInMouth = 0`. The physics body is made again
    /// without the mouth trigger (a new collider generation; see `build_bibite_physics_body`), and nothing is in the mouth (SPEC-041 etapa 6).
    pub(super) fn mouth_off_on_death(&mut self) {
        if self.body.dead {
            self.n_mouth_targets = 0;
            self.mouth.n_in_mouth = 0;
            self.colliders_gen = next_collider_generation();
        }
    }

    /// Revives a dead corpse (`BibiteBody.Revive`), restoring max health/energy
    /// and clearing corpse/decay state. Returns `false` for a live bibite.
    pub fn revive(&mut self) -> bool {
        if !self.body.dead && !self.is_corpse {
            return false;
        }
        self.body.dead = false;
        self.body.dying = false;
        self.is_corpse = false;
        self.death_cause = None;
        self.body.corpse_energy_offset = 0.0;
        // `Revival` (a coroutine every 0.1 s): while `corpseDecay > 0` health is `maxHealth * (1 - decay / 1.1)`, energy is full and the decay falls by 1/150;
        // `revival_step` does it (the first step now, the others from the tick).
        self.revival_step();
        self.n_mouth_targets = 0;
        self.mouth.n_in_mouth = 0;
        self.n_held_targets = 0;
        // Alive again, the mouth trigger is back (`OnDeathStatusChange`): the physics body is made again with it.
        self.colliders_gen = next_collider_generation();
        true
    }

    /// One iteration of `BibiteBody.Revival`: a live bibite whose `corpseDecay` is still above 0 is being revived.
    pub fn revival_step(&mut self) {
        let decay = self.body.corpse_decay;
        if decay > 0.0 {
            self.body.health.amount = self.body.health.max_amount * (1.0 - decay / 1.1);
            self.body.energy.amount = self.body.energy.max_amount;
            self.body.corpse_decay = (decay - 1.0 / 150.0).max(0.0);
        } else {
            self.body.health.amount = self.body.health.max_amount;
            self.body.energy.amount = self.body.energy.max_amount;
        }
    }

    /// `Physics2D.OverlapCircleNonAlloc`: whether a circle touches any collider of the bibite (body, tail, mouth box, ...), triggers included.
    #[must_use]
    pub fn touches_circle(&self, center: Vec2, radius: f32) -> bool {
        let pose = phys::Pose::new(self.pos, self.rot);
        let circle = phys::Shape::circle(radius.max(1e-4));
        let at = phys::Pose::new(center, 0.0);
        self.colliders().iter().any(|collider| {
            phys::collide(&circle, at, &collider.shape, collider.world_pose(pose)).is_some()
        })
    }

    /// Read-only snapshot of the game's Bibite Stats panel fields.
    #[must_use]
    pub fn stats_view(&self) -> BibiteStatsView {
        BibiteStatsView {
            generation: self.meta.generation,
            body_length: self.body.geometry.body_length,
            real_body_area: self.body.geometry.real_body_area,
            mass: self.derived.mass,
            speed: self.propulsion.signed_velocity,
            time_alive: self.clock.time_alive,
            travelled: self.propulsion.total_travel,
            eggs_laid: self.egg_layer.n_laid,
            alive_children: self.children.len() as u32,
            bibites_bitten: self.mouth.bibites_bitten,
            damage_dealt: self.mouth.total_damage_dealt,
            times_attacked: self.body.times_attacked,
            damage_received: self.body.total_damage_suffered,
            species_tag: self.meta.species_tag.clone(),
            species: self.meta.species,
            parent1: self.meta.parent1,
            parent2: self.meta.parent2,
            is_rad: self.meta.is_rad,
            is_rain: self.meta.is_rain,
            is_source: self.meta.is_source,
            is_killer: self.meta.is_killer,
            dead: self.body.dead,
            is_corpse: self.is_corpse,
        }
    }

    /// Current rigid-body mass from live organ masses, computed on demand for
    /// the rare bite-knockback path (not cached every tick).
    pub(super) fn current_mass(&self, settings: &SimSettings) -> f32 {
        let bs = BodySettings::from_sim_settings(settings);
        let organ_masses = OrganMasses {
            stomach: self.stomach.mass(
                &organ_material(&settings.materials.plant),
                &organ_material(&settings.materials.meat),
            ),
            egg_layer: settings.scenario.bibite_mass_density
                * self.egg_layer.egg_size
                * self.egg_layer.progress,
            fat: self.fat.mass(&organ_material(&settings.materials.fat)),
            armor: self.armor.mass(
                self.body.geometry.base_body_area * self.armor.portion,
                &organ_material(&settings.materials.armor),
            ),
        };
        self.body.rigid_body(organ_masses, &bs).mass
    }

    /// Collider shape descriptors for the physics hookup (B2b): main-body
    /// capsule, tail capsule (the game's `BibiteBody.bodyCollider`, which the
    /// inflate code overwrites) and the mouth trigger box. Sizes/offsets are
    /// already scaled by `d1Size` and cached until the size changes.
    #[must_use]
    pub fn colliders(&self) -> [phys::Collider; 3] {
        self.colliders
    }

    /// Recomputes the cached collider shapes from the current `d1Size`.
    pub fn refresh_colliders(&mut self) {
        let d1 = self.body.geometry.d1_size;
        self.colliders = [
            phys::Collider::solid(phys::Shape::capsule_from_size(
                phys::prefab::BODY_CAPSULE_SIZE * d1,
            ))
            .with_offset(phys::prefab::body_capsule_offset(d1))
            .with_rotation(phys::prefab::PART_ROTATION)
            .with_material(
                phys::prefab::CORPS_FRICTION,
                phys::prefab::CORPS_RESTITUTION,
            ),
            phys::Collider::solid(phys::Shape::capsule_from_size(
                phys::prefab::tail_capsule_size(self.body.geometry.inflate_factor) * d1,
            ))
            .with_offset(phys::prefab::tail_capsule_offset(self.body.geometry.inflate_factor) * d1)
            .with_material(
                phys::prefab::CORPS_FRICTION,
                phys::prefab::CORPS_RESTITUTION,
            ),
            phys::Collider::sensor(phys::Shape::box_from_size(
                phys::prefab::mouth_box_size(self.genome.gene(Gene::Diet)) * d1,
            ))
            .with_offset(phys::prefab::mouth_offset(d1))
            .with_rotation(phys::prefab::PART_ROTATION),
        ];
        self.colliders_gen = next_collider_generation();
    }
}

impl BibiteRecord {
    /// `BibiteBody.EnergyFlowRate` (E/s): what the Biology panel's Flow bar shows. A living bibite gains what the stomach and the fat give and pays
    /// the fat's upkeep, growth, healing, metabolism, movement, the brain and the egg being made (all through the metabolic efficiency); a corpse only pays the fat
    /// upkeep and its metabolism.
    #[must_use]
    pub fn energy_flow_rate(&self, settings: &SimSettings) -> f32 {
        let efficiency = self.body.params.metabolic_efficiency;
        if self.body.dead {
            return -(self.fat.last_energy_sustain_rate + self.body.metabolism) / efficiency;
        }
        self.stomach.energy_gain_rate(
            &organ_material(&settings.materials.plant),
            &organ_material(&settings.materials.meat),
        ) + self.fat.last_energy_gain_rate
            - (self.fat.last_energy_sustain_rate
                + self.growth.growth_cost_rate
                + self.body.healing_rate_energy_cost
                + self.body.metabolism
                + self.body.movement_cost
                + self.derived.brain_upkeep
                + self.egg_layer.energy_consumption)
                / efficiency
    }
}

impl InternalSenseSource for BibiteRecord {
    fn energy_ratio(&self) -> f32 {
        // `Nodes[0].Value = body.Energy.Amount / body.Energy.MaxAmount` (no floor at 0).
        self.body.brain_energy_ratio()
    }
    fn maturity(&self) -> f32 {
        // Game brain input `Maturity` is the **raw** growth value
        // (`NEATBrain.cs:577` `Nodes[1].Value = growth.growth`), not the
        // growth/growthAtMature ratio used for display.
        self.growth.growth
    }
    fn life_ratio(&self) -> f32 {
        self.body.brain_health_ratio()
    }
    fn fullness(&self) -> f32 {
        self.stomach.fullness()
    }
    fn speed(&self) -> f32 {
        self.propulsion.normalized_velocity
    }
    fn rotation_speed(&self) -> f32 {
        self.propulsion.angular_velocity
    }
    fn is_grabbing(&self) -> f32 {
        // `NEATBrain.cs:582`: `Nodes[6].Value = body.mouth.nHeld`.
        f32::from(self.n_held_targets)
    }
    fn attacked_damage(&self) -> f32 {
        attacked_dmg_brain_input(self.body.attacked_dmg, self.body.health.amount)
    }
    fn egg_stored(&self) -> f32 {
        self.egg_layer.n_eggs() as f32
    }
    fn tic(&self) -> f32 {
        f32::from(self.clock.tic)
    }
    fn minute(&self) -> f32 {
        self.clock.chrono_time / 60.0
    }
    fn time_alive(&self) -> f32 {
        self.clock.time_alive / 60.0
    }
}

/// The bibite store: a generational slot vector with a dense iteration list.
///
/// Storage is one [`BibiteRecord`] per slot (record-per-slot rather than fully
/// split SoA): the fields of a record are contiguous for the B2b tick, and the
/// store still provides dense, deterministic iteration and `BibiteId`
/// generation semantics identical to [`crate::arena::Arena`].
/// Slot-aligned persistent+runtime snapshot of a [`BibiteStore`] for
/// checkpoint/restore (world checkpoint extension 0x0101/0x0102).
#[derive(Clone, Debug, PartialEq)]
pub struct BibiteCheckpointArena {
    /// Slot → generation.
    pub generations: Vec<u32>,
    /// Free-list order.
    pub free: Vec<u32>,
    /// Dense slot order.
    pub dense: Vec<u32>,
    /// Slot-aligned records (`None` = free slot).
    pub records: Vec<Option<BibiteCheckpointRecord>>,
}

/// One slot's persistent save + runtime-only body state.
#[derive(Clone, Debug, PartialEq)]
pub struct BibiteCheckpointRecord {
    /// Persistent body/genome/brain state.
    pub save: BibiteSave,
    /// Raw internal rotation in radians (save stores lossy degrees).
    pub rot_radians: f32,
    /// Sense throttle counters.
    pub throttle: SenseThrottle,
    /// World senses.
    pub senses: SenseOutputs,
    /// Steering inputs.
    pub steering: SteeringInputs,
    /// Cached FOV seen ids.
    pub fov_seen: FovSeenCache,
    /// Pending force for the next physics step.
    pub pending_force: Vec2,
    /// Pending torque for the next physics step.
    pub pending_torque: f32,
    /// Mouth target tags.
    pub mouth_targets: [u64; 10],
    /// Number of mouth targets.
    pub n_mouth_targets: u8,
    /// Per-target missed-physics-tick ages for mouth contact grace retention.
    pub mouth_target_ages: [u8; 10],
    /// Held target tags.
    pub held_targets: [u64; 10],
    /// Number of held targets.
    pub n_held_targets: u8,
    /// Pending death cause.
    pub death_cause: Option<DeathCause>,
    /// Corpse flag.
    pub is_corpse: bool,
    /// Born flag.
    pub born: bool,
    /// Ready flag.
    pub is_ready: bool,
    /// Accumulated mutation pressure.
    pub mutation_factor: MutationFactor,
    /// Brain node innovation high-water mark.
    pub brain_node_max_innovation: i64,
    /// Brain connection innovation high-water mark.
    pub brain_connection_max_innovation: i64,
    /// Live body geometry (inflate/armor/max pools), which a save/load
    /// recomputation is not guaranteed to reproduce bit-identically.
    pub body_geometry: BodyGeometry,
    /// Live body parameters (metabolic efficiency etc).
    pub body_params: BodyParams,
    /// Live base metabolism (E/s).
    pub body_metabolism: f32,
    /// Live derived mass/inertia/drag/size cache.
    pub derived: BibiteDerived,
    /// Live cached collider shapes (physics mirror input).
    pub colliders: [phys::Collider; 3],
    /// Live propulsion-derived movement constants.
    pub propulsion_derived: organs::PropulsionDerived,
    /// Live mouth-derived jaw/cooldown constants.
    pub mouth_derived: organs::MouthDerived,
    /// Live propulsion kinematics state.
    pub propulsion: organs::PropulsionState,
    /// Live growth timer/maturity state.
    pub growth: GrowthState,
    /// Live clock accumulators.
    pub clock: organs::InternalClock,
    /// Live fat organ caches.
    pub fat: organs::FatOrgan,
    /// Live armor organ thickness/strength.
    pub armor: organs::ArmorOrgan,
    /// Live womb organ caches.
    pub egg_layer: organs::EggLayer,
    /// Live stomach area and last-tick caches (contents come from `save`).
    /// Live stomach organ area/capacity.
    pub stomach_area: f32,
    /// Live stomach total content cache.
    pub stomach_total_content: f32,
    /// Live stomach acid level cache.
    pub stomach_acid_level: f32,
    /// Live stomach acid/fullness ratio cache.
    pub stomach_acid_ratio: f32,
    /// Live stomach digestion effectiveness cache.
    pub stomach_digestion_effectiveness: f32,
    /// Live stomach digestion potential bonus cache.
    pub stomach_digestion_potential_bonus: f32,
    /// Live stomach efficiency malus cache.
    pub stomach_efficiency_malus: f32,
    /// Exact runtime stomach slots (amounts, mean chunk, digestion caches).
    pub stomach_contents: Vec<StomachContent>,
    /// Live pheromone accumulator.
    pub pheromone_progress: f32,
    /// Live mouth state (desire/opening/counters).
    pub mouth: organs::MouthState,
    /// Full live body state (pools/healing/corpse/energy-flow caches).
    pub body: BodyState,
    /// Live colour genes.
    pub color: [f32; 3],
    /// Live eye hue offset.
    pub eye_offset: f32,
    /// Runtime feeding/energy diagnostic counters.
    pub feeding: FeedingCounters,
}

/// Slot-aligned snapshot of an [`EggStore`].
#[derive(Clone, Debug, PartialEq)]
pub struct EggCheckpointArena {
    /// Slot → generation.
    pub generations: Vec<u32>,
    /// Free-list order.
    pub free: Vec<u32>,
    /// Dense slot order.
    pub dense: Vec<u32>,
    /// Slot-aligned records (`None` = free slot).
    pub records: Vec<Option<EggCheckpointRecord>>,
}

/// One egg slot's persistent save + runtime-only incubation state.
#[derive(Clone, Debug, PartialEq)]
pub struct EggCheckpointRecord {
    /// Persistent egg state.
    pub save: EggSave,
    /// Raw internal rotation in radians (save stores lossy degrees).
    pub rot_radians: f32,
    /// Incubation active flag.
    pub is_hatching: bool,
    /// Aborting flag.
    pub aborting: bool,
    /// Birth orientation.
    pub birth_orientation: Vec2,
    /// Child size gene (physics scale).
    pub size_gene: f32,
}

/// What `BibiteBody.ExplodeToMeat` asks the particle master for (`BloodSplatterAtPosition`): a burst of blood over a disc of `radius` at `pos`, `count`
/// particles five times, 0.05 s apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BloodBurst {
    /// Where the body was.
    pub pos: Vec2,
    /// `bodyLength / 2`.
    pub radius: f32,
    /// `(int)baseBodyArea / 20`.
    pub count: i32,
}

/// The most recent bursts are kept for the viewer (it only draws them); older ones are dropped.
pub(super) const BLOOD_LOG_CAP: usize = 256;

pub(super) static BLOOD_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Maximum number of targets a bibite mouth can hold simultaneously (matches `BibiteRecord::held_targets`).
pub(super) const MAX_HELD_TARGETS: u8 = 10;

/// Bitmask for `n_held_targets` (0..=10) inside [`BibiteStore::pose_flags`].
pub(super) const POSE_HELD_MASK: u16 = 0x00FF;
/// Bit flag for `BibiteRecord::cached_wants_grab` inside [`BibiteStore::pose_flags`].
pub(super) const POSE_WANTS_GRAB: u16 = 1 << 8;
/// Bit flag for `BibiteRecord::is_corpse` inside [`BibiteStore::pose_flags`].
pub(super) const POSE_IS_CORPSE: u16 = 1 << 9;
/// Bit flag meaning `poses[slot].{pos, rot, d1_size}` and `throttles[slot]` match `records[slot]`
/// (cleared by any external mutable borrow so hot readers fall back to `records[slot]`).
pub(super) const POSE_POSE_VALID: u16 = 1 << 10;

/// Hot 64-byte pose + physics-body mirror stored per slot in [`BibiteStore`].
///
/// Fits in a single cache line (`64 B`, 1.28 MB at 20k bibites, 6.4 MB at 100k bibites) so
/// `build-bibites`, `refresh_bibite_hash`, and `bibites-view` culling scan contiguous 64-byte
/// entries instead of touching 2.3 KB [`BibiteRecord`]s.
///
/// Validity invariants:
/// - `pose_flags[slot] & POSE_POSE_VALID != 0`: `pos`, `rot`, `d1_size`, and `throttles[slot]`
///   match `records[slot]` bit-for-bit.
/// - `pose.phys_stamp == store.epoch`: every field of `BibitePose` and `pose_flags[slot]`
///   matches `records[slot]` for `build-bibites`.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(64))]
pub struct BibitePose {
    /// Position.
    pub pos: Vec2,
    /// Velocity.
    pub vel: Vec2,
    /// Rotation (radians).
    pub rot: f32,
    /// Angular velocity (rad/s).
    pub ang_vel: f32,
    /// Pending movement force for the next physics step.
    pub pending_force: Vec2,
    /// Pending movement torque for the next physics step.
    pub pending_torque: f32,
    /// Cached rigid-body mass.
    pub mass: f32,
    /// Cached rigid-body moment of inertia.
    pub inertia: f32,
    /// Cached linear damping.
    pub linear_damping: f32,
    /// Cached angular damping.
    pub angular_damping: f32,
    /// Cached `derived.d1_size` (for spatial-hash radius and viewer frustum culling).
    pub d1_size: f32,
    /// Epoch when the rigid-body cache was stamped (`0` = invalidated).
    pub phys_stamp: u32,
    /// Collider generation matching `records[slot].colliders_gen`.
    pub colliders_gen: u32,
}

const _: () = assert!(std::mem::size_of::<BibitePose>() == 64);

#[inline(always)]
pub(super) fn sync_pose_from_record(
    pose: &mut BibitePose,
    flags: &mut u16,
    throttle: &mut SenseThrottle,
    record: &BibiteRecord,
) {
    *pose = BibitePose {
        pos: record.pos,
        vel: record.vel,
        rot: record.rot,
        ang_vel: record.ang_vel,
        pending_force: record.pending_force,
        pending_torque: record.pending_torque,
        mass: record.derived.mass,
        inertia: record.derived.inertia,
        linear_damping: record.derived.linear_damping,
        angular_damping: record.derived.angular_damping,
        d1_size: record.derived.d1_size,
        phys_stamp: record.phys_stamp,
        colliders_gen: record.colliders_gen,
    };
    let mut f = POSE_POSE_VALID | (u16::from(record.n_held_targets) & POSE_HELD_MASK);
    if record.cached_wants_grab {
        f |= POSE_WANTS_GRAB;
    }
    if record.is_corpse {
        f |= POSE_IS_CORPSE;
    }
    *flags = f;
    *throttle = record.throttle;
}

/// The bibite store: a generational slot vector with a dense iteration list.
#[derive(Clone, Debug)]
pub struct BibiteStore {
    /// The blood bursts of the bodies that exploded, each with a number that only grows (across stores too), for the viewer's particles.
    pub(super) blood: Vec<(u64, BloodBurst)>,
    pub(super) records: Vec<Option<BibiteRecord>>,
    /// Hot 64-byte pose + physics mirror indexed by slot (always same length as `records`).
    pub(super) poses: Vec<BibitePose>,
    /// Compact per-slot flags (`n_held_targets`, `cached_wants_grab`, `is_corpse`, `POSE_POSE_VALID`), indexed by slot.
    pub(super) pose_flags: Vec<u16>,
    /// Compact 12-byte sense throttle mirror indexed by slot (for `step_sensing` prefilter).
    pub(super) throttles: Vec<SenseThrottle>,
    pub(super) generations: Vec<u32>,
    pub(super) free: Vec<u32>,
    pub(super) dense: Vec<u32>,
    pub(super) settings: SimSettings,
    pub(super) collision_sign: CollisionSign,
    pub(super) pending_kills: Vec<BibiteId>,
    pub(super) brain_threads: usize,
    /// Sizes from which each stage runs on the worker pool.
    pub(super) gates: crate::sim::ParallelGates,
    /// Bibites removed since the world's spatial hash last drained the log (it drops their entries at the end of the tick).
    pub(super) removed: Vec<BibiteId>,
    /// Something the log does not cover happened (a checkpoint was restored, or the log overflowed): the hash has to look at
    /// every entry.
    pub(super) removed_unknown: bool,
    /// A death was queued ([`BibiteStore::kill`]), or may have been (a restored checkpoint), since the pending kills were last
    /// looked for: without it the scan over every record finds nothing and is skipped.
    pub(super) kills_queued: bool,
    /// The number of the body tick under way or last run (it starts at 1): a record's `phys_stamp` is current if it equals it.
    pub(super) epoch: u32,
    /// The slots of the bibites that had mouth targets when the sweep after the last physics step ended, in slot order, if
    /// `mouth_candidates_valid`: the next body tick looks at these records instead of at every record. Only that sweep gives a
    /// bibite mouth targets (and a spawn or a restore with some invalidates the list), so no other can have any.
    pub(super) mouth_candidates: Vec<u32>,
    pub(super) mouth_candidates_valid: bool,
    /// The summary of every slot (see [`SlotSummary`]); right after [`BibiteStore::refresh_summaries`].
    pub(super) summaries: Vec<SlotSummary>,
    /// The slots whose record may have changed since the last refresh (every `get_mut` adds its slot), and which are in the list.
    pub(super) summary_touched: Vec<u32>,
    pub(super) summary_listed: Vec<bool>,
    /// Everything may have changed (a checkpoint was restored, or `for_each_mut` ran): the next refresh looks at every slot.
    pub(super) summaries_all: bool,
    /// How many summaries carry [`SlotSummary::RAD`], right after [`BibiteStore::refresh_summaries`].
    pub(super) rad_live: usize,
    /// Last HUD fields seen per slot; independent of the compact sensing summary.
    pub(super) hud_slot_stats: Vec<HudSlotStats>,
    /// Cached live population and corpses (HUD population semantics).
    pub(super) hud_population: u32,
    pub(super) hud_corpses: u32,
    /// Cached generation and age totals for the non-corpse population.
    pub(super) hud_generation_sum: u64,
    pub(super) hud_age_seconds_sum: f64,
    /// The position of every slot in `dense` (`u32::MAX` for a slot with no live record): `remove` finds the slot to move in one
    /// step, and the rank of every slot (the order the serial passes visit the bibites in) is a copy of this.
    pub(super) dense_pos: Vec<u32>,
    /// Weak-reference interner used when loading saves so identical species brains share one `Arc<BrainTopology>`.
    pub(super) brain_interner: crate::brain::BrainTopologyInterner,
}

/// Removals the log keeps before the hash is told to look at every entry instead.
pub(super) const REMOVED_LOG_LIMIT: usize = 65_536;

/// The last generation number given to a set of cached colliders (see [`BibiteRecord::colliders_gen`]).
pub(super) static COLLIDER_GENERATION: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(1);

/// A generation number nobody has had before (and never 0): equal numbers on a record and on its physics body mean that the body has
/// the record's colliders. Only equality is ever asked of it, so which number a record gets cannot change a result.
pub(super) fn next_collider_generation() -> u32 {
    loop {
        let generation = COLLIDER_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if generation != 0 {
            return generation;
        }
    }
}

/// The lines of a record that a bibite's turn reads: the pose and the forces (lines 0 and 1), the organs' run, and the first
/// lines of the brain (the headers a read of its output values goes through).
#[cfg(feature = "prefetch")]
pub(super) const RUN_FIRST_LINE: usize = (std::mem::offset_of!(BibiteRecord, feeding) + 128) / 64;
#[cfg(feature = "prefetch")]
pub(super) const RUN_LAST_LINE: usize =
    (std::mem::offset_of!(BibiteRecord, steering) + std::mem::size_of::<SteeringInputs>() - 1) / 64;
#[cfg(feature = "prefetch")]
pub(super) const BRAIN_FIRST_LINE: usize = std::mem::offset_of!(BibiteRecord, brain) / 64;

/// Asks the caches for the lines of the record at `record` that the turn of its bibite touches. A hint: it changes nothing a
/// program can observe (with the `prefetch` feature off it does nothing at all).
#[inline(always)]
pub(super) fn prefetch_turn(record: *const u8) {
    #[cfg(feature = "prefetch")]
    {
        let lines = [0, 1, BRAIN_FIRST_LINE, BRAIN_FIRST_LINE + 1]
            .into_iter()
            .chain(RUN_FIRST_LINE..=RUN_LAST_LINE);
        for line in lines {
            bibites_prefetch::read_l2(record.wrapping_add(line * 64));
        }
    }
    #[cfg(not(feature = "prefetch"))]
    let _ = record;
}

impl BibiteStore {
    /// Creates an empty store with vanilla settings.
    pub fn new() -> Self {
        Self::with_settings(SimSettings::game_defaults())
    }

    /// Creates an empty store with explicit settings (used for spawn vitals).
    pub fn with_settings(settings: SimSettings) -> Self {
        Self {
            records: Vec::new(),
            poses: Vec::new(),
            pose_flags: Vec::new(),
            throttles: Vec::new(),
            generations: Vec::new(),
            free: Vec::new(),
            dense: Vec::new(),
            settings,
            collision_sign: CollisionSign::AsIs,
            pending_kills: Vec::new(),
            brain_threads: 0,
            gates: crate::sim::ParallelGates::default(),
            removed: Vec::new(),
            removed_unknown: false,
            blood: Vec::new(),
            kills_queued: false,
            epoch: 1,
            mouth_candidates: Vec::new(),
            mouth_candidates_valid: false,
            summaries: Vec::new(),
            summary_touched: Vec::new(),
            summary_listed: Vec::new(),
            summaries_all: false,
            rad_live: 0,
            hud_slot_stats: Vec::new(),
            hud_population: 0,
            hud_corpses: 0,
            hud_generation_sum: 0,
            hud_age_seconds_sum: 0.0,
            dense_pos: Vec::new(),
            brain_interner: crate::brain::BrainTopologyInterner::default(),
        }
    }

    /// Replaces the settings snapshot (e.g. scenario load or animated settings).
    pub fn set_settings(&mut self, settings: SimSettings) {
        use crate::genome::GenomeSettings;
        let old_bs = BodySettings::from_sim_settings(&self.settings);
        let old_body_energy_key = (
            self.settings.base_body_growth_cost().to_bits(),
            self.settings.view_angle_added_cost().to_bits(),
            self.settings.view_radius_added_cost().to_bits(),
            self.settings.armor_energy_density().to_bits(),
        );
        let old_phys_key = (
            old_bs.bibite_mass_density.to_bits(),
            old_bs.drag_coefficient.to_bits(),
            self.settings
                .scenario
                .stomach_content_contribution
                .to_bits(),
            self.settings.materials.fat.mass_density.to_bits(),
            self.settings.materials.armor.mass_density.to_bits(),
        );
        self.settings = settings;
        let bs = BodySettings::from_sim_settings(&self.settings);
        let new_body_energy_key = (
            self.settings.base_body_growth_cost().to_bits(),
            self.settings.view_angle_added_cost().to_bits(),
            self.settings.view_radius_added_cost().to_bits(),
            self.settings.armor_energy_density().to_bits(),
        );
        let new_phys_key = (
            bs.bibite_mass_density.to_bits(),
            bs.drag_coefficient.to_bits(),
            self.settings
                .scenario
                .stomach_content_contribution
                .to_bits(),
            self.settings.materials.fat.mass_density.to_bits(),
            self.settings.materials.armor.mass_density.to_bits(),
        );
        // `MetabolismCost` changes re-run `UpdateMetabolism` (`BibiteBody.cs:511`).
        let metabolism_changed =
            bs.base_metabolism_cost.to_bits() != old_bs.base_metabolism_cost.to_bits();
        let body_params_changed = metabolism_changed
            || bs.energy_usage_efficiency.to_bits() != old_bs.energy_usage_efficiency.to_bits()
            || bs.health_energy_factor.to_bits() != old_bs.health_energy_factor.to_bits()
            || bs.health_material_density.to_bits() != old_bs.health_material_density.to_bits()
            || new_body_energy_key != old_body_energy_key;
        let phys_cache_changed = new_phys_key != old_phys_key;
        if !body_params_changed && !phys_cache_changed {
            return;
        }
        if !body_params_changed {
            if self.records.len() >= 512 {
                use rayon::prelude::*;
                self.records
                    .par_chunks_mut(256)
                    .zip(self.poses.par_chunks_mut(256))
                    .for_each(|(chunk, poses)| {
                        for (entry, pose) in chunk.iter_mut().zip(poses.iter_mut()) {
                            if let Some(record) = entry.as_mut() {
                                record.phys_stamp = 0;
                                pose.phys_stamp = 0;
                            }
                        }
                    });
            } else {
                for (entry, pose) in self.records.iter_mut().zip(self.poses.iter_mut()) {
                    if let Some(record) = entry.as_mut() {
                        record.phys_stamp = 0;
                        pose.phys_stamp = 0;
                    }
                }
            }
            return;
        }
        // `MetabolicEfficiency` is re-read on `energyUsageEfficiency` changes
        // (`BibiteBody.cs:384`) and `HealthEnergyRatio` /
        // `SumBodyAndHealthEnergyRatio` are live properties of the genome
        // (`BibiteGenes.cs:119-123`), so existing bibites follow settings
        // edits. `baseEnergyDensity` stays cached, as in the game.
        let settings_ref = &self.settings;
        let update_one = |record: &mut BibiteRecord, pose: &mut BibitePose| {
            record.phys_stamp = 0;
            pose.phys_stamp = 0;
            if metabolism_changed {
                record
                    .body
                    .update_metabolism(age_hours(record.clock.time_alive), &bs);
            }
            let density = record.genome.body_energy_density(settings_ref);
            let params = &mut record.body.params;
            params.metabolic_efficiency = bs.energy_usage_efficiency.powf(params.metabolic_rate);
            params.health_energy_ratio = density * bs.health_energy_factor;
            params.sum_body_health_energy_ratio = density * (1.0 + bs.health_energy_factor);
            params.health_material_density = bs.health_material_density;
        };
        if self.records.len() >= 512 {
            use rayon::prelude::*;
            self.records
                .par_chunks_mut(256)
                .zip(self.poses.par_chunks_mut(256))
                .for_each(|(chunk, poses)| {
                    for (entry, pose) in chunk.iter_mut().zip(poses.iter_mut()) {
                        if let Some(record) = entry.as_mut() {
                            update_one(record, pose);
                        }
                    }
                });
        } else {
            for (entry, pose) in self.records.iter_mut().zip(self.poses.iter_mut()) {
                if let Some(record) = entry.as_mut() {
                    update_one(record, pose);
                }
            }
        }
    }

    /// Settings snapshot.
    pub fn settings(&self) -> &SimSettings {
        &self.settings
    }

    /// Collision-normal sign policy for B2b collision damage (BQ-4).
    pub fn set_collision_sign(&mut self, sign: CollisionSign) {
        self.collision_sign = sign;
    }

    /// Worker threads for the parallel brain pass (`0` = auto-detect).
    ///
    /// Results are bit-identical for any thread count; the world should set
    /// this from its `--threads` option (1 forces the serial path).
    pub fn set_brain_threads(&mut self, threads: usize) {
        self.brain_threads = threads;
    }

    /// Worker-thread setting for the parallel brain pass (`0` = auto).
    pub fn brain_threads(&self) -> usize {
        self.brain_threads
    }

    /// Sets the sizes from which each stage runs on the worker pool.
    pub fn set_parallel_gates(&mut self, gates: crate::sim::ParallelGates) {
        self.gates = gates;
    }

    /// Number of live bibites.
    pub fn len(&self) -> usize {
        self.dense.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.dense.is_empty()
    }

    /// Number of slots ever allocated (diagnostics).
    pub fn slot_capacity(&self) -> usize {
        self.records.len()
    }

    pub(super) fn id_at_slot(&self, slot: usize) -> BibiteId {
        BibiteId::from_handle(Handle::new(slot as u32, self.generations[slot]))
    }

    pub(super) fn slot_of(&self, id: BibiteId) -> Option<usize> {
        let handle = id.handle();
        let slot = handle.slot() as usize;
        if slot < self.records.len()
            && self.generations[slot] == handle.generation()
            && self.records[slot].is_some()
        {
            Some(slot)
        } else {
            None
        }
    }

    /// Where the live bibite `id` is in the dense order (its physics body's place in a step), `None` for an id that is not a live
    /// bibite: a body that is gone and a newcomer in its slot are two bodies, and a tag from the past must not find the newcomer.
    pub(super) fn dense_position_of(&self, id: BibiteId) -> Option<usize> {
        let slot = self.slot_of(id)?;
        self.dense_pos
            .get(slot)
            .copied()
            .filter(|at| *at != u32::MAX)
            .map(|at| at as usize)
    }

    /// Record access.
    pub fn get(&self, id: BibiteId) -> Option<&BibiteRecord> {
        self.records[self.slot_of(id)?].as_ref()
    }

    /// Mutable record access.
    pub fn get_mut(&mut self, id: BibiteId) -> Option<&mut BibiteRecord> {
        let slot = self.slot_of(id)?;
        self.touch_summary(slot);
        self.poses[slot].phys_stamp = 0;
        self.pose_flags[slot] = 0;
        let record = self.records[slot].as_mut()?;
        // Whatever the caller does, the physics cache is not known to hold afterwards (see `refresh_physics_cache`).
        record.phys_stamp = 0;
        record.cached_outputs_valid = false;
        Some(record)
    }

    /// Syncs the hot SoA pose/flags/throttle mirror for `slot` from `self.records[slot]`.
    #[inline(always)]
    pub(super) fn sync_pose_slot(&mut self, slot: usize) {
        if let Some(record) = self.records[slot].as_ref() {
            sync_pose_from_record(
                &mut self.poses[slot],
                &mut self.pose_flags[slot],
                &mut self.throttles[slot],
                record,
            );
        } else {
            self.poses[slot].phys_stamp = 0;
            self.pose_flags[slot] = 0;
        }
    }

    /// Dense iteration over live ids.
    pub fn ids(&self) -> impl Iterator<Item = BibiteId> + '_ {
        self.dense
            .iter()
            .map(move |slot| self.id_at_slot(*slot as usize))
    }

    /// `BibiteEggLayingOrgan.LayEgg` called directly (`GUIManager.LayEggIfBibite`,
    /// the LAY button / Insert key): one egg is created for a living, ready
    /// bibite without consuming egg progress or energy; only `nEggsLaid` grows.
    pub fn lay_single_egg(&mut self, id: BibiteId, ctx: &mut BibiteTickCtx<'_>) -> u32 {
        let Some(record) = self.get_mut(id) else {
            return 0;
        };
        if !record.born || !record.is_ready || record.body.dead {
            return 0;
        }
        let laid = lay_eggs(record, ctx, 1);
        record.egg_layer.n_laid += laid;
        laid
    }

    /// Forces every completed egg in a bibite's womb to be laid now.
    /// Returns the number laid.
    pub fn force_lay_eggs(&mut self, id: BibiteId, ctx: &mut BibiteTickCtx<'_>) -> u32 {
        let Some(record) = self.get_mut(id) else {
            return 0;
        };
        if !record.born || !record.is_ready || record.body.dead {
            return 0;
        }
        let count = record.egg_layer.n_eggs();
        if count == 0 {
            return 0;
        }
        let laid = lay_eggs(record, ctx, count);
        if laid > 0 {
            record.egg_layer.on_eggs_laid(laid);
        }
        laid
    }

    /// Live (non-corpse) bibite ids in dense order. UI selection helpers.
    pub fn live_ids(&self) -> impl Iterator<Item = BibiteId> + '_ {
        self.iter()
            .filter(|(_, record)| !record.body.dead)
            .map(|(id, _)| id)
    }

    /// Number of live bibites.
    #[must_use]
    pub fn live_count(&self) -> usize {
        self.live_ids().count()
    }

    /// Next live bibite after `current`, wrapping in dense order.
    #[must_use]
    pub fn next_live_bibite(&self, current: Option<BibiteId>) -> Option<BibiteId> {
        let live: Vec<BibiteId> = self.live_ids().collect();
        if live.is_empty() {
            return None;
        }
        let next = current
            .and_then(|id| live.iter().position(|candidate| *candidate == id))
            .map_or(0, |index| (index + 1) % live.len());
        Some(live[next])
    }

    /// Previous live bibite before `current`, wrapping in dense order.
    #[must_use]
    pub fn previous_live_bibite(&self, current: Option<BibiteId>) -> Option<BibiteId> {
        let live: Vec<BibiteId> = self.live_ids().collect();
        if live.is_empty() {
            return None;
        }
        let previous = current
            .and_then(|id| live.iter().position(|candidate| *candidate == id))
            .map_or(0, |index| (index + live.len() - 1) % live.len());
        Some(live[previous])
    }

    /// Oldest live bibite (`SelectOldestBibite`).
    #[must_use]
    pub fn oldest_live_bibite(&self) -> Option<BibiteId> {
        self.iter()
            .filter(|(_, record)| !record.body.dead)
            .max_by(|(_, a), (_, b)| a.clock.time_alive.total_cmp(&b.clock.time_alive))
            .map(|(id, _)| id)
    }

    /// Live bibite with the highest generation (`SelectHighGenBibite`).
    #[must_use]
    pub fn highest_generation_live_bibite(&self) -> Option<BibiteId> {
        self.iter()
            .filter(|(_, record)| !record.body.dead)
            .max_by_key(|(_, record)| record.meta.generation)
            .map(|(id, _)| id)
    }

    /// Nearest live bibite to a world position (`SelectClosestEntity` subset).
    #[must_use]
    pub fn nearest_live_bibite(&self, position: Vec2) -> Option<BibiteId> {
        self.iter()
            .filter(|(_, record)| !record.body.dead)
            .min_by(|(_, a), (_, b)| {
                a.pos
                    .distance_sq(position)
                    .total_cmp(&b.pos.distance_sq(position))
            })
            .map(|(id, _)| id)
    }

    /// Dense iteration over `(id, record)` pairs.
    pub fn iter(&self) -> impl Iterator<Item = (BibiteId, &BibiteRecord)> + '_ {
        self.dense.iter().map(move |slot| {
            let slot = *slot as usize;
            (self.id_at_slot(slot), self.records[slot].as_ref().unwrap())
        })
    }

    /// Dense mutable iteration (record-level; no cross-record access).
    pub fn for_each_mut(&mut self, mut f: impl FnMut(BibiteId, &mut BibiteRecord)) {
        self.summaries_all = true;
        for index in 0..self.dense.len() {
            let slot = self.dense[index] as usize;
            let id = self.id_at_slot(slot);
            self.poses[slot].phys_stamp = 0;
            self.pose_flags[slot] = 0;
            if let Some(record) = self.records[slot].as_mut() {
                record.phys_stamp = 0;
                record.cached_outputs_valid = false;
                f(id, record);
            }
        }
    }

    /// Cheap view for sensing/tools.
    pub fn view(&self, id: BibiteId) -> Option<BibiteView> {
        self.get(id).map(|r| BibiteView {
            id: r.id,
            pos: r.pos,
            vel: r.vel,
            rot: r.rot,
            ang_vel: r.ang_vel,
            d1_size: r.derived.d1_size,
            d2_size: r.derived.d2_size,
            base_body_area: r.derived.base_body_area,
            max_health: r.body.geometry.max_health,
            health_ratio: r.body.health_ratio(),
            dead: r.body.dead,
            is_corpse: r.is_corpse,
            is_ready: r.is_ready,
            color: r.color,
            eye_offset: r.eye_offset,
            is_rain: r.meta.is_rain,
        })
    }

    /// Genome of a bibite.
    pub fn genome(&self, id: BibiteId) -> Option<&Genome> {
        self.get(id).map(|r| &r.genome)
    }

    /// Brain of a bibite.
    pub fn brain(&self, id: BibiteId) -> Option<&Brain> {
        self.get(id).map(|r| &r.brain)
    }

    /// Last world senses written for a bibite.
    pub fn senses(&self, id: BibiteId) -> Option<&SenseOutputs> {
        self.get(id).map(|r| &r.senses)
    }

    /// Writes the world senses (called by the world sensing phase before B2b's
    /// tick).
    pub fn set_senses(&mut self, id: BibiteId, senses: SenseOutputs) {
        if let Some(record) = self.get_mut(id) {
            record.senses = senses;
        }
    }

    /// Writes the results of the sensing phase into the records (`results` are in dense order). Every result is for a record of
    /// its own, so with enough of them the pool takes the records by stretches of slots; the records end up as when the results
    /// are written one by one ([`BibiteStore::set_senses`], [`BibiteStore::set_steering`], and the refreshed FOV cache).
    pub(crate) fn apply_senses(
        &mut self,
        results: &[crate::world::SensingOutcome],
        executor: crate::sim::ParallelExecutor<'_>,
    ) {
        let workers = crate::sim::ParallelGates::workers_for(
            results.len(),
            self.gates.due_brains,
            executor.threads(),
        );
        if workers <= 1 {
            for (id, senses, cache) in results {
                if let Some((senses, steering)) = senses {
                    self.set_senses(*id, *senses);
                    if let Some(steering) = steering {
                        self.set_steering(*id, *steering);
                    }
                }
                if let Some(cache) = cache
                    && let Some(record) = self.get_mut(*id)
                {
                    record.fov_seen.clone_from(cache);
                }
            }
            return;
        }
        let chunk_len = self.records.len().div_ceil(workers * 4).max(1);
        let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); self.records.len().div_ceil(chunk_len)];
        for (index, (id, _, _)) in results.iter().enumerate() {
            buckets[id.handle().slot() as usize / chunk_len].push(index as u32);
        }
        self.records
            .par_chunks_mut(chunk_len)
            .zip(buckets.par_iter())
            .enumerate()
            .for_each(|(chunk_index, (chunk, bucket))| {
                for &index in bucket {
                    let (id, senses, cache) = &results[index as usize];
                    let offset = id.handle().slot() as usize - chunk_index * chunk_len;
                    let Some(record) = chunk[offset].as_mut() else {
                        continue;
                    };
                    if record.id != *id {
                        continue;
                    }
                    if let Some((senses, steering)) = senses {
                        record.senses = *senses;
                        if let Some(steering) = steering {
                            record.steering = *steering;
                        }
                    }
                    if let Some(cache) = cache {
                        record.fov_seen.clone_from(cache);
                    }
                }
            });
    }

    /// Number of record slots in the arena (used to partition sensing chunks directly by slot stretch).
    #[inline]
    pub(crate) fn record_slots_len(&self) -> usize {
        self.records.len()
    }

    /// Direct stretch-partitioned write-back for `step_sensing`: `chunks[s]` contains only outcomes
    /// whose handle slot falls in `s * stretch_len .. (s + 1) * stretch_len`, eliminating the
    /// 1,024-`Vec` bucket sort, `FovSeenCache::clone_from`, spurious `phys_stamp = 0`, and 2 Rayon barriers.
    pub(crate) fn apply_senses_by_stretch(
        &mut self,
        stretch_len: usize,
        chunks: &mut [Vec<crate::world::SensingOutcome>],
        parallel: bool,
    ) {
        if !parallel {
            for results in chunks.iter_mut() {
                for (id, senses, cache) in results.drain(..) {
                    let Some(record) = self
                        .records
                        .get_mut(id.handle().slot() as usize)
                        .and_then(Option::as_mut)
                    else {
                        continue;
                    };
                    if record.id != id {
                        continue;
                    }
                    if let Some((senses, steering)) = senses {
                        record.senses = senses;
                        if let Some(steering) = steering {
                            record.steering = steering;
                        }
                    }
                    if let Some(cache) = cache {
                        record.fov_seen = cache;
                    }
                }
            }
            return;
        }
        self.records
            .par_chunks_mut(stretch_len)
            .zip(chunks.par_iter_mut())
            .enumerate()
            .for_each(|(stretch, (records, results))| {
                let base = stretch * stretch_len;
                for (id, senses, cache) in results.drain(..) {
                    let offset = id.handle().slot() as usize - base;
                    let Some(record) = records[offset].as_mut() else {
                        continue;
                    };
                    if record.id != id {
                        continue;
                    }
                    if let Some((senses, steering)) = senses {
                        record.senses = senses;
                        if let Some(steering) = steering {
                            record.steering = steering;
                        }
                    }
                    if let Some(cache) = cache {
                        record.fov_seen = cache;
                    }
                }
            });
    }

    /// [`BibiteStore::apply_senses`] for the results as the sensing jobs left them, one buffer each: the pool cuts every buffer into
    /// the records' stretches in parallel, takes the records by stretches and applies what is for them, and empties the buffers
    /// (the drop of the results' caches is the pool's too). No bibite has more than one result, so the order in which they are
    /// applied cannot show.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn apply_senses_chunks(
        &mut self,
        chunks: &mut [Vec<crate::world::SensingOutcome>],
        executor: crate::sim::ParallelExecutor<'_>,
    ) {
        let total: usize = chunks.iter().map(Vec::len).sum();
        let workers = crate::sim::ParallelGates::workers_for(
            total,
            self.gates.due_brains,
            executor.threads(),
        );
        if workers <= 1 {
            for chunk in chunks.iter_mut() {
                self.apply_senses(chunk, executor);
                chunk.clear();
            }
            return;
        }
        let chunk_len = self.records.len().div_ceil(workers * 4).max(1);
        let stretches = self.records.len().div_ceil(chunk_len);
        // For every buffer, the indices of its results by the stretch of the record they are for.
        let buckets: Vec<Vec<Vec<u32>>> = chunks
            .par_iter()
            .map(|results| {
                let mut by_stretch: Vec<Vec<u32>> = vec![Vec::new(); stretches];
                for (index, (id, _, _)) in results.iter().enumerate() {
                    by_stretch[id.handle().slot() as usize / chunk_len].push(index as u32);
                }
                by_stretch
            })
            .collect();
        let chunks_ref: &[Vec<crate::world::SensingOutcome>] = chunks;
        self.records
            .par_chunks_mut(chunk_len)
            .zip(self.poses.par_chunks_mut(chunk_len))
            .zip(self.pose_flags.par_chunks_mut(chunk_len))
            .enumerate()
            .for_each(|(stretch, ((records, poses), flags))| {
                for (job, results) in chunks_ref.iter().enumerate() {
                    for &index in &buckets[job][stretch] {
                        let (id, senses, cache) = &results[index as usize];
                        let offset = id.handle().slot() as usize - stretch * chunk_len;
                        let Some(record) = records[offset].as_mut() else {
                            continue;
                        };
                        if record.id != *id {
                            continue;
                        }
                        record.phys_stamp = 0;
                        poses[offset].phys_stamp = 0;
                        flags[offset] = 0;
                        if let Some((senses, steering)) = senses {
                            record.senses = *senses;
                            if let Some(steering) = steering {
                                record.steering = *steering;
                            }
                        }
                        if let Some(cache) = cache {
                            record.fov_seen.clone_from(cache);
                        }
                    }
                }
            });
        chunks.par_iter_mut().for_each(Vec::clear);
    }

    /// Sense throttle counters.
    pub fn sense_throttle(&self, id: BibiteId) -> Option<SenseThrottle> {
        self.get(id).map(|r| r.throttle)
    }

    /// Mutable sense throttle counters.
    pub fn sense_throttle_mut(&mut self, id: BibiteId) -> Option<&mut SenseThrottle> {
        self.get_mut(id).map(|r| &mut r.throttle)
    }

    /// Writes the steering inputs for a bibite (world FOV/zone phase).
    pub fn set_steering(&mut self, id: BibiteId, steering: SteeringInputs) {
        if let Some(record) = self.get_mut(id) {
            record.steering = steering;
        }
    }

    /// Steering inputs of a bibite.
    pub fn steering(&self, id: BibiteId) -> Option<SteeringInputs> {
        self.get(id).map(|record| record.steering)
    }

    /// Adds a mutation count/sigma increase (convenience wrapper around
    /// [`BibiteStore::add_mutation_factor`] for rad towers/red death; `count`
    /// maps to `probability_increase`, `sigma` to `intensity_increase`).
    pub fn add_mutation_increase(&mut self, id: BibiteId, count: f32, sigma: f32) {
        self.add_mutation_factor(
            id,
            MutationFactor {
                probability_increase: count,
                intensity_increase: sigma,
            },
        );
    }

    /// Marks a bibite as touched by a `RadioZone` (idempotent, like the game's
    /// keyed `mutationFactors["RadZone"]`).
    pub fn mark_rad_zone(&mut self, id: BibiteId) {
        if let Some(record) = self.get_mut(id) {
            record.rad_zone = true;
        }
    }

    /// Adds environmental mutation pressure to a bibite.
    pub fn add_mutation_factor(&mut self, id: BibiteId, factor: MutationFactor) {
        if let Some(record) = self.get_mut(id) {
            record.mutation_factor.probability_increase += factor.probability_increase;
            record.mutation_factor.intensity_increase += factor.intensity_increase;
        }
    }

    pub(super) fn insert_record(&mut self, mut record: BibiteRecord) -> BibiteId {
        let slot = match self.free.pop() {
            Some(slot) => {
                let slot = slot as usize;
                self.generations[slot] = self.generations[slot].wrapping_add(1);
                slot
            }
            None => {
                let slot = self.records.len();
                self.records.push(None);
                self.poses.push(BibitePose::default());
                self.pose_flags.push(0);
                self.throttles.push(SenseThrottle::default());
                self.generations.push(0);
                slot
            }
        };
        self.touch_summary(slot);
        record.id = self.id_at_slot(slot);
        if record.n_mouth_targets > 0 {
            self.mouth_candidates_valid = false;
        }
        sync_pose_from_record(
            &mut self.poses[slot],
            &mut self.pose_flags[slot],
            &mut self.throttles[slot],
            &record,
        );
        self.records[slot] = Some(record);
        self.dense.push(slot as u32);
        if self.dense_pos.len() <= slot {
            self.dense_pos.resize(slot + 1, u32::MAX);
        }
        self.dense_pos[slot] = (self.dense.len() - 1) as u32;
        self.id_at_slot(slot)
    }

    /// Notes the blood of a body that bursts into meat (`ParticlesMaster.BloodSplatterAtPosition`).
    pub(super) fn log_blood(&mut self, burst: BloodBurst) {
        if self.blood.len() >= BLOOD_LOG_CAP {
            self.blood.remove(0);
        }
        let number = BLOOD_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.blood.push((number, burst));
    }

    /// The bursts of blood noted so far (oldest first) with their numbers.
    #[must_use]
    pub fn blood_log(&self) -> &[(u64, BloodBurst)] {
        &self.blood
    }

    /// Removes a bibite from the store and returns its record.
    pub fn remove(&mut self, id: BibiteId) -> Option<BibiteRecord> {
        let slot = self.slot_of(id)?;
        self.touch_summary(slot);
        self.poses[slot].phys_stamp = 0;
        self.pose_flags[slot] = 0;
        let record = self.records[slot].take();
        let index = self.dense_pos.get(slot).copied().unwrap_or(u32::MAX) as usize;
        if self.dense.get(index) == Some(&(slot as u32)) {
            self.dense.swap_remove(index);
            if let Some(&moved) = self.dense.get(index) {
                self.dense_pos[moved as usize] = index as u32;
            }
        }
        if let Some(position) = self.dense_pos.get_mut(slot) {
            *position = u32::MAX;
        }
        self.free.push(slot as u32);
        if self.removed.len() < REMOVED_LOG_LIMIT {
            self.removed.push(id);
        } else {
            self.removed_unknown = true;
        }
        record
    }

    /// Moves the ids removed since the last call into `out` (replacing its contents) and says whether the log is incomplete
    /// (then every spatial-hash entry has to be looked at, not only these).
    pub fn drain_removed(&mut self, out: &mut Vec<BibiteId>) -> bool {
        out.clear();
        out.append(&mut self.removed);
        std::mem::take(&mut self.removed_unknown)
    }

    /// Whether `id` names a live record. This is the question only: [`BibiteStore::get`] hands out the record.
    #[must_use]
    pub fn is_live(&self, id: BibiteId) -> bool {
        self.slot_of(id).is_some()
    }

    /// Appends to `out`, in dense order, what `f` makes of each live record (`None` skips it).
    ///
    /// With a pool and enough bibites the dense list is cut into stretches that the workers read, and the stretches' answers are
    /// joined in order, so the result is the one a plain loop gives. `f` only reads: this is for the scans that look at every
    /// record and keep a few, each of which costs a cache miss on a 2 KB record that the pool takes in parallel.
    pub fn filter_map_dense_into<R, F>(
        &self,
        executor: crate::sim::ParallelExecutor<'_>,
        out: &mut Vec<R>,
        f: F,
    ) where
        R: Send,
        F: Fn(BibiteId, &BibiteRecord) -> Option<R> + Sync,
    {
        let workers = crate::sim::ParallelGates::workers_for(
            self.dense.len(),
            self.gates.records,
            executor.threads(),
        );
        if workers <= 1 {
            out.extend(self.iter().filter_map(|(id, record)| f(id, record)));
            return;
        }
        let records = &self.records;
        let generations = &self.generations;
        let min_len =
            crate::sim::ParallelGates::chunk_len(self.dense.len(), self.gates.records, workers, 4);
        out.par_extend(
            self.dense
                .par_iter()
                .with_min_len(min_len)
                .filter_map(|slot| {
                    let slot = *slot as usize;
                    let record = records[slot].as_ref()?;
                    f(
                        BibiteId::from_handle(Handle::new(slot as u32, generations[slot])),
                        record,
                    )
                }),
        );
    }

    /// Copies the dense position of every slot into `rank` (`u32::MAX` for the slots with no live record).
    pub(super) fn copy_dense_ranks(&self, rank: &mut Vec<u32>) {
        #[cfg(test)]
        {
            let mut fresh = vec![u32::MAX; self.records.len()];
            for (index, slot) in self.dense.iter().enumerate() {
                fresh[*slot as usize] = index as u32;
            }
            let mut mirrored = self.dense_pos.clone();
            mirrored.resize(self.records.len(), u32::MAX);
            assert_eq!(
                mirrored, fresh,
                "dense_pos is not the position of the slots in dense"
            );
        }
        rank.clear();
        rank.extend_from_slice(&self.dense_pos);
        rank.resize(self.records.len(), u32::MAX);
    }

    /// Notes that the record in `slot` may be changed by whoever holds it (see [`BibiteStore::refresh_summaries`]).
    pub(super) fn touch_summary(&mut self, slot: usize) {
        if self.summaries_all {
            return;
        }
        if slot >= self.summary_listed.len() {
            // A slot the mirrors have not met yet (the store grew by one).
            self.summary_listed.resize(slot + 1, false);
            self.summaries.resize(slot + 1, SlotSummary::default());
        }
        if !self.summary_listed[slot] {
            self.summary_listed[slot] = true;
            self.summary_touched.push(slot as u32);
        }
    }

    /// Brings the summaries of the slots up to date: the ones `get_mut` handed out, that were inserted or removed, or all of
    /// them after a restore or a `for_each_mut`. A scan over the summaries ([`BibiteStore::filter_map_dense_summaries_into`])
    /// is right if it follows this. (The fields summarized - dead, ready, rad, species, the brain's pheromone sensing - are
    /// changed through `get_mut` or by building or removing a record, and by nothing else: the sweeps do not touch them.)
    pub(crate) fn refresh_summaries(&mut self) {
        let count = self.records.len();
        self.summaries.resize(count, SlotSummary::default());
        self.summary_listed.resize(count, false);
        self.hud_slot_stats.resize(count, HudSlotStats::default());
        if self.summaries_all {
            let mut rad = 0;
            self.hud_population = 0;
            self.hud_corpses = 0;
            self.hud_generation_sum = 0;
            self.hud_age_seconds_sum = 0.0;
            for slot in 0..count {
                let summary = self.records[slot]
                    .as_ref()
                    .map_or_else(SlotSummary::default, SlotSummary::of);
                rad += usize::from(summary.bits & SlotSummary::RAD != 0);
                self.summaries[slot] = summary;
                let hud = HudSlotStats::of(self.records[slot].as_ref());
                self.apply_hud_slot_stats(hud);
                self.hud_slot_stats[slot] = hud;
            }
            self.rad_live = rad;
            self.summary_listed.fill(false);
            self.summary_touched.clear();
            self.summaries_all = false;
        } else {
            let touched = std::mem::take(&mut self.summary_touched);
            for &slot in &touched {
                let slot = slot as usize;
                self.summary_listed[slot] = false;
                let summary = self.records[slot]
                    .as_ref()
                    .map_or_else(SlotSummary::default, SlotSummary::of);
                self.rad_live -= usize::from(self.summaries[slot].bits & SlotSummary::RAD != 0);
                self.rad_live += usize::from(summary.bits & SlotSummary::RAD != 0);
                self.summaries[slot] = summary;
                let hud = HudSlotStats::of(self.records[slot].as_ref());
                self.remove_hud_slot_stats(self.hud_slot_stats[slot]);
                self.apply_hud_slot_stats(hud);
                self.hud_slot_stats[slot] = hud;
            }
            self.summary_touched = touched;
            self.summary_touched.clear();
        }
        #[cfg(test)]
        self.assert_summaries_current();
    }

    pub(super) fn apply_hud_slot_stats(&mut self, stats: HudSlotStats) {
        self.hud_population += u32::from(stats.population);
        self.hud_corpses += u32::from(stats.corpse);
        self.hud_generation_sum += u64::from(stats.generation);
        self.hud_age_seconds_sum += f64::from(stats.age_seconds);
    }

    pub(super) fn remove_hud_slot_stats(&mut self, stats: HudSlotStats) {
        self.hud_population = self
            .hud_population
            .saturating_sub(u32::from(stats.population));
        self.hud_corpses = self.hud_corpses.saturating_sub(u32::from(stats.corpse));
        self.hud_generation_sum = self
            .hud_generation_sum
            .saturating_sub(u64::from(stats.generation));
        self.hud_age_seconds_sum -= f64::from(stats.age_seconds);
        if self.hud_population == 0 {
            self.hud_generation_sum = 0;
            self.hud_age_seconds_sum = 0.0;
        }
    }

    /// Cached population and mean vitals used by the HUD. Refresh summaries first.
    pub(crate) fn hud_population_stats(&self) -> (u32, u32, f32, f32) {
        if self.hud_population == 0 {
            return (0, self.hud_corpses, 0.0, 0.0);
        }
        let count = f64::from(self.hud_population);
        (
            self.hud_population,
            self.hud_corpses,
            (self.hud_generation_sum as f64 / count) as f32,
            (self.hud_age_seconds_sum / count / 3600.0) as f32,
        )
    }

    /// Test oracle: every summary equals the one made from its record now. A write to a summarized field that does not go
    /// through `get_mut`, `insert_record`, `remove` or a restore makes this fail in whichever test ticks the world.
    #[cfg(test)]
    pub(crate) fn assert_summaries_current(&self) {
        assert_eq!(self.summaries.len(), self.records.len());
        assert_eq!(
            self.rad_live,
            self.summaries
                .iter()
                .filter(|summary| summary.bits & SlotSummary::RAD != 0)
                .count(),
            "the count of rad bibites is not the summaries'"
        );
        for (slot, record) in self.records.iter().enumerate() {
            let fresh = record
                .as_ref()
                .map_or_else(SlotSummary::default, SlotSummary::of);
            assert_eq!(
                self.summaries[slot], fresh,
                "the summary of slot {slot} is stale"
            );
        }
    }

    /// How many live bibites carry the rad flag (needs [`BibiteStore::refresh_summaries`] first).
    pub(crate) fn rad_bibites(&self) -> usize {
        debug_assert!(
            self.summary_touched.is_empty() && !self.summaries_all,
            "the count is read before the summaries were refreshed"
        );
        self.rad_live
    }

    /// Like [`BibiteStore::filter_map_dense_into`] for scans that ask the summary of a slot and only some of them the record:
    /// `f` gets the id, the summary, the slots and the slot number, and takes `slots[slot]` only when it must. Needs
    /// [`BibiteStore::refresh_summaries`] first.
    pub(crate) fn filter_map_dense_summaries_into<R, F>(
        &self,
        executor: crate::sim::ParallelExecutor<'_>,
        out: &mut Vec<R>,
        f: F,
    ) where
        R: Send,
        F: Fn(BibiteId, SlotSummary, &[Option<BibiteRecord>], usize) -> Option<R> + Sync,
    {
        debug_assert!(
            self.summary_touched.is_empty()
                && !self.summaries_all
                && self.summaries.len() == self.records.len(),
            "the summaries are read before they were refreshed"
        );
        let pool = executor.threads();
        let records = &self.records[..];
        let summaries = &self.summaries;
        let generations = &self.generations;
        let ask = |slot: u32| {
            let slot = slot as usize;
            f(
                BibiteId::from_handle(Handle::new(slot as u32, generations[slot])),
                summaries[slot],
                records,
                slot,
            )
        };
        let workers =
            crate::sim::ParallelGates::workers_for(self.dense.len(), self.gates.scans, pool);
        if workers <= 1 {
            out.extend(self.dense.iter().filter_map(|slot| ask(*slot)));
            return;
        }
        let min_len =
            crate::sim::ParallelGates::chunk_len(self.dense.len(), self.gates.scans, workers, 4);
        out.par_extend(
            self.dense
                .par_iter()
                .with_min_len(min_len)
                .filter_map(|slot| ask(*slot)),
        );
    }

    /// Visits every live bibite's `(id, pos, 4.5 * d1_size)` in dense order from the compact 64-byte
    /// [`BibitePose`] mirror (falling back to `records[slot]` only when invalidated), avoiding 2.3 KB
    /// record cache misses during [`crate::world::World::refresh_bibite_hash`].
    pub(crate) fn for_each_hash_place(&self, mut f: impl FnMut(BibiteId, Vec2, f32)) {
        for &slot in &self.dense {
            let slot = slot as usize;
            let id = self.id_at_slot(slot);
            if self.pose_flags[slot] & POSE_POSE_VALID != 0 {
                let pose = &self.poses[slot];
                #[cfg(test)]
                {
                    let record = self.records[slot]
                        .as_ref()
                        .expect("every dense slot holds a record");
                    assert_eq!(
                        pose.pos.x.to_bits(),
                        record.pos.x.to_bits(),
                        "BibitePose.pos.x drifted from BibiteRecord at slot {slot}"
                    );
                    assert_eq!(
                        pose.pos.y.to_bits(),
                        record.pos.y.to_bits(),
                        "BibitePose.pos.y drifted from BibiteRecord at slot {slot}"
                    );
                    assert_eq!(
                        pose.d1_size.to_bits(),
                        record.derived.d1_size.to_bits(),
                        "BibitePose.d1_size drifted from BibiteRecord at slot {slot}"
                    );
                }
                f(id, pose.pos, 4.5 * pose.d1_size);
            } else if let Some(record) = self.records[slot].as_ref() {
                f(id, record.pos, 4.5 * record.derived.d1_size);
            }
        }
    }

    /// Collects the ids of live bibites due for sensing in dense order, reading only the compact
    /// `summaries` (8 B), `pose_flags` (2 B), and `throttles` (12 B) slices when valid instead of
    /// touching 2.3 KB [`BibiteRecord`]s. Needs [`BibiteStore::refresh_summaries`] first.
    pub(crate) fn collect_due_senses_into<F>(
        &self,
        executor: crate::sim::ParallelExecutor<'_>,
        out: &mut Vec<BibiteId>,
        pred: F,
    ) where
        F: Fn(&SenseThrottle, bool) -> bool + Sync,
    {
        debug_assert!(
            self.summary_touched.is_empty()
                && !self.summaries_all
                && self.summaries.len() == self.records.len(),
            "the summaries are read before they were refreshed"
        );
        let pool = executor.threads();
        let records = &self.records[..];
        let summaries = &self.summaries;
        let pose_flags = &self.pose_flags;
        let throttles = &self.throttles;
        let generations = &self.generations;
        let ask = |slot: u32| -> Option<BibiteId> {
            let slot = slot as usize;
            let summary = summaries[slot];
            if summary.bits & SlotSummary::SENSIBLE == 0 {
                return None;
            }
            let has_phero = summary.bits & SlotSummary::PHERO != 0;
            let due = if pose_flags[slot] & POSE_POSE_VALID != 0 {
                pred(&throttles[slot], has_phero)
            } else {
                let record = records[slot].as_ref()?;
                pred(&record.throttle, has_phero)
            };
            due.then(|| BibiteId::from_handle(Handle::new(slot as u32, generations[slot])))
        };
        let workers =
            crate::sim::ParallelGates::workers_for(self.dense.len(), self.gates.scans, pool);
        if workers <= 1 {
            out.extend(self.dense.iter().filter_map(|slot| ask(*slot)));
            return;
        }
        let min_len =
            crate::sim::ParallelGates::chunk_len(self.dense.len(), self.gates.scans, workers, 4);
        out.par_extend(
            self.dense
                .par_iter()
                .with_min_len(min_len)
                .filter_map(|slot| ask(*slot)),
        );
    }

    /// Visits every live bibite whose conservative bounding box overlaps `[view_min, view_max]`
    /// in dense order. Off-screen bibites are rejected using the compact 64-byte [`BibitePose`]
    /// slice without touching their 2.3 KB [`BibiteRecord`].
    pub fn for_each_visible_render(
        &self,
        view_min: Vec2,
        view_max: Vec2,
        radius_scale: f32,
        mut f: impl FnMut(BibiteId, &BibiteRecord),
    ) {
        for &slot in &self.dense {
            let slot = slot as usize;
            if self.pose_flags[slot] & POSE_POSE_VALID != 0 {
                let pose = &self.poses[slot];
                let d1 = pose.d1_size;
                if !d1.is_finite() || d1 <= 0.0 {
                    continue;
                }
                let r = d1 * radius_scale;
                if pose.pos.x + r < view_min.x
                    || pose.pos.x - r > view_max.x
                    || pose.pos.y + r < view_min.y
                    || pose.pos.y - r > view_max.y
                {
                    continue;
                }
            }
            if let Some(record) = self.records[slot].as_ref() {
                f(self.id_at_slot(slot), record);
            }
        }
    }

    /// The bibites that hold something, in dense order: the physics step pins what they hold to their mouths.
    ///
    /// Telling takes one line of every record, a cache miss each: 17 ms for 100,000 bibites on one thread, where the pool takes
    /// them in parallel.
    pub(crate) fn holders(&self, executor: crate::sim::ParallelExecutor<'_>) -> Vec<BibiteId> {
        let mut holders = Vec::new();
        self.filter_map_dense_into(executor, &mut holders, |id, record| {
            (record.n_held_targets > 0).then_some(id)
        });
        holders
    }

    /// Spawns a bibite, computing vitals/geometry from its genes.
    ///
    /// # Errors
    ///
    /// Returns an error for a non-positive/non-finite spawn size.
    pub fn spawn(&mut self, spawn: BibiteSpawn) -> crate::error::Result<BibiteId> {
        let record = Self::build_record(spawn, &self.settings, None)?;
        Ok(self.insert_record(record))
    }

    /// [`Self::spawn`] for a template spawn: the size a growth mode asks for is read from `basis`, the TEMPLATE's genes, not from the genes the
    /// bibite is spawned with (`WorldObjectsSpawner.SpawnBibiteFromTemplate`: `StartBodyAtGrowthAndNormalize(GrowthAtMature(template.genes))`).
    /// It matters when the genes were randomised: a random womb share makes the spawned genome's own `GrowthAtMature` huge.
    ///
    /// # Errors
    ///
    /// Returns an error for a non-positive/non-finite spawn size.
    pub fn spawn_with_growth_basis(
        &mut self,
        spawn: BibiteSpawn,
        basis: &Genome,
    ) -> crate::error::Result<BibiteId> {
        let record = Self::build_record(spawn, &self.settings, Some(basis))?;
        Ok(self.insert_record(record))
    }

    /// Spawns a bibite from serialized body/organ state.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid saved size.
    pub fn spawn_loaded(&mut self, save: BibiteSave) -> crate::error::Result<BibiteId> {
        let settings = self.settings.clone();
        let spawn = BibiteSpawn {
            pos: save.pos,
            rot: save.rot.to_radians(),
            vel: save.vel,
            ang_vel: save.ang_vel,
            genome: save.genome.clone(),
            meta: save.meta.clone(),
            // A save the port wrote while children kept their parents' running node values can hold a stale value in a node nothing feeds (a constant pheromone or herding
            // output with the synapse disabled): put it back to what the game would hold there (`Brain::heal_unfed_nodes`; a game save is not touched).
            brain: {
                let mut brain = save.brain.clone();
                brain.heal_unfed_nodes();
                self.brain_interner.intern(&mut brain);
                brain
            },
            vitals: SpawnVitals::Baby,
            energy: Some(save.energy.max(0.0)),
            health: Some(save.health.max(0.0)),
        };
        let id = self.spawn(spawn)?;
        let bs = BodySettings::from_sim_settings(&settings);
        if let Some(record) = self.get_mut(id) {
            record.body.set_2d_size(save.d2_size, true, 0.0, &bs);
            // Organs are derived from the saved body size, not the birth size
            // used by build_record; refresh their areas/caps before restoring
            // saved amounts (fat/womb/armor/mouth/propulsion).
            record.refresh_organs(&settings);
            record.refresh_colliders();
            record.update_derived_rigid_body(&settings);
            record.body.energy.amount = save.energy;
            record.body.health.amount = save.health;
            record.body.dying = save.dying;
            record.body.dead = save.dead;
            record.body.attacked_dmg = save.attacked_dmg;
            record.body.times_attacked = save.times_attacked;
            record.body.total_damage_suffered = save.total_damage_suffered;
            record.body.corpse_energy_offset = save.corpse_energy_offset;
            record.throttle = SenseThrottle {
                brain_counter: save.brain_ticks as u32,
                lookup_counter: save.vision_lookup as u32,
                sense_counter: save.vision_sensing as u32,
            };
            record.growth.growth = save.growth;
            record.growth.applied_growth = save.growth;
            record.growth.mature = save.growth >= record.growth_genes.growth_at_mature;
            record.egg_layer.is_mature = record.growth.mature;
            record.mouth.bite_progress = save.bite_progress;
            record.mouth.attacked_last_frame = save.attacked_last_frame;
            record.mouth.bibites_bitten = save.bibites_bitten;
            record.mouth.total_damage_dealt = save.total_damage_dealt;
            record.mouth.total_murders = save.total_murders;
            record.mouth.murdered_area = save.murdered_area;
            record.egg_layer.progress = save.egg_progress;
            record.egg_layer.n_laid = save.n_eggs_laid;
            record.children = save.children.clone();
            // `fat.fatReserves.Amount = state["fatReservesAmount"]` is a plain field: a save may hold more than the organ's capacity.
            record.fat.amount = save.fat_amount.max(0.0);
            // The fat the save holds inflates the body from the start (`CheckInflateFactor` at load): the sprite, the collider and the armour follow.
            record.fat.refresh_inflate();
            if record.fat.inflate_factor > 0.0 {
                let body_settings = BodySettings::from_sim_settings(&settings);
                record
                    .body
                    .set_inflate_factor(record.fat.inflate_factor, &body_settings);
                record.refresh_organs(&settings);
                record.refresh_colliders();
            }
            record.pheromone.progress = save.phero_progress;
            record.clock.tic = save.tic;
            record.clock.tic_progress = save.tic_progress;
            record.clock.time_alive = save.time_alive;
            record.clock.chrono_time = save.chrono_time;
            record.propulsion.total_travel = save.total_travel;
            record.is_corpse = save.dead;
            let mut stomach = record.stomach;
            let plant = organ_material(&settings.materials.plant);
            let meat = organ_material(&settings.materials.meat);
            let saved_slots = &save.stomach[..save.n_stomach as usize];
            for content in saved_slots {
                let material = if content.material == 0 {
                    StomachMaterial::Plant
                } else {
                    StomachMaterial::Meat
                };
                stomach.add_matter(material, content.amount, &plant, &meat);
            }
            // `add_matter` only carries amounts and groups by material; restore
            // the saved slot order and the mean chunk size verbatim.
            let slots: Vec<(StomachMaterial, f32, f32)> = saved_slots
                .iter()
                .map(|content| {
                    let material = if content.material == 0 {
                        StomachMaterial::Plant
                    } else {
                        StomachMaterial::Meat
                    };
                    (material, content.amount, content.average_chunk_amount)
                })
                .collect();
            stomach.restore_contents(&slots);
            record.stomach = stomach;
            record.recompute_derived(&settings);
        }
        Ok(id)
    }

    /// Kills a bibite with the default [`DeathCause::Hazard`] (tools that do not
    /// care about the cause); see [`BibiteStore::kill`] for an explicit cause.
    pub fn kill_default(&mut self, id: BibiteId) {
        self.kill(id, DeathCause::Hazard);
    }

    /// Queues a death (world tools, color killers, red death).
    ///
    /// Sets the intent fields only: [`BibiteStore::resolve_pending_deaths`]
    /// performs the actual corpse/meat/event transition. Calling it before
    /// [`BibiteStore::tick`] resolves at the start of that tick; calling
    /// `resolve_pending_deaths` directly resolves on the same tick.
    pub fn kill(&mut self, id: BibiteId, cause: DeathCause) {
        if let Some(record) = self.get_mut(id) {
            if record.death_cause.is_none() {
                record.body.dying = true;
                record.death_cause = Some(cause);
                record.n_mouth_targets = 0;
                record.mouth.n_in_mouth = 0;
                self.kills_queued = true;
            }
        }
    }

    /// Resolves every queued [`BibiteStore::kill`] through the shared death
    /// path (corpse creation, meat pellet, `DeathEvent`).
    pub fn resolve_pending_deaths(
        &mut self,
        pellets: &mut PelletStore,
        eggs: &mut EggStore,
        population: usize,
        settings: &SimSettings,
        rng: &mut crate::rng::Rng,
        events: &mut Vec<BibiteEvent>,
    ) {
        // Nothing was queued since the last look, so the scan over every record would find nothing (a death is only queued by
        // `kill`, which raises the flag; a restored checkpoint raises it too).
        if !self.kills_queued {
            #[cfg(test)]
            assert!(
                self.dense.iter().all(|slot| self.records[*slot as usize]
                    .as_ref()
                    .is_none_or(|record| record.death_cause.is_none() || record.body.dead)),
                "a death was queued without raising the flag"
            );
            return;
        }
        self.kills_queued = false;
        let mut pending = std::mem::take(&mut self.pending_kills);
        pending.clear();
        for index in 0..self.dense.len() {
            let slot = self.dense[index] as usize;
            if let Some(record) = self.records[slot].as_ref() {
                if record.death_cause.is_some() && !record.body.dead {
                    let id =
                        BibiteId::from_handle(Handle::new(slot as u32, self.generations[slot]));
                    pending.push(id);
                }
            }
        }
        for id in &pending {
            let cause = self
                .get(*id)
                .and_then(|record| record.death_cause)
                .unwrap_or(DeathCause::Hazard);
            self.die_now(
                *id, cause, false, pellets, eggs, population, rng, settings, events,
            );
        }
        self.pending_kills = pending;
    }

    /// Reads serialized body/organ/clock state for io.
    pub fn to_save(&self, id: BibiteId) -> Option<BibiteSave> {
        let r = self.get(id)?;
        let mut stomach = [StomachContentSave::default(); STOMACH_SLOTS];
        for (index, content) in r.stomach.contents().enumerate() {
            stomach[index] = StomachContentSave {
                material: match content.material {
                    StomachMaterial::Plant => 0,
                    StomachMaterial::Meat => 1,
                },
                amount: content.amount,
                average_chunk_amount: content.average_chunk_amount,
            };
        }
        Some(BibiteSave {
            pos: r.pos,
            vel: r.vel,
            rot: r.rot.to_degrees(),
            ang_vel: r.ang_vel,
            genome: r.genome.clone(),
            meta: r.meta.clone(),
            brain: r.brain.clone(),
            energy: r.body.energy.amount,
            health: r.body.health.amount,
            d2_size: r.body.geometry.d2_size,
            dying: r.body.dying,
            dead: r.body.dead,
            attacked_dmg: r.body.attacked_dmg,
            times_attacked: r.body.times_attacked,
            total_damage_suffered: r.body.total_damage_suffered,
            brain_ticks: r.throttle.brain_counter as f32,
            vision_lookup: r.throttle.lookup_counter as f32,
            vision_sensing: r.throttle.sense_counter as f32,
            corpse_energy_offset: r.body.corpse_energy_offset,
            growth: r.growth.growth,
            stomach,
            n_stomach: r.stomach.n_content() as u8,
            bite_progress: r.mouth.bite_progress,
            attacked_last_frame: r.mouth.attacked_last_frame,
            bibites_bitten: r.mouth.bibites_bitten,
            total_damage_dealt: r.mouth.total_damage_dealt,
            total_murders: r.mouth.total_murders,
            murdered_area: r.mouth.murdered_area,
            egg_progress: r.egg_layer.progress,
            n_eggs_laid: r.egg_layer.n_laid,
            children: r.children.clone(),
            fat_amount: r.fat.amount,
            phero_progress: r.pheromone.progress,
            tic: r.clock.tic,
            tic_progress: r.clock.tic_progress,
            time_alive: r.clock.time_alive,
            chrono_time: r.clock.chrono_time,
            total_travel: r.propulsion.total_travel,
        })
    }

    pub(super) fn build_record(
        spawn: BibiteSpawn,
        settings: &SimSettings,
        growth_basis: Option<&Genome>,
    ) -> crate::error::Result<BibiteRecord> {
        let bs = BodySettings::from_sim_settings(settings);
        let genome = spawn.genome;
        let metabolic_rate = genome.metabolic_rate();
        let size_ratio = genome.gene(Gene::SizeRatio);
        let params = BodyParams::new(metabolic_rate, genome.body_energy_density(settings), &bs);
        let growth_genes = growth_genes_of(&genome);
        let d2_birth = genome.d2_size_at_birth();
        let d2 = match spawn.vitals.target_growth(growth_basis.unwrap_or(&genome)) {
            Some(growth) => growth * size_ratio * size_ratio,
            None => {
                // `StartBody`: a newborn with less energy than `BodyEnergyAtBirth` is only as big as that share (`newSize = Energy / bodyEnergyAtBirth`).
                let energy = spawn
                    .energy
                    .unwrap_or_else(|| genome.lay_body_energy(settings));
                let needed = genome.body_energy_at_birth(settings);
                if energy < needed && needed > 0.0 {
                    energy / needed
                } else {
                    d2_birth
                }
            }
        };
        if !(d2.is_finite() && d2 > 0.0) {
            return Err(crate::error::Error::invalid_data(
                "bibite spawn size is not positive/finite",
            ));
        }
        let mut body = BodyState::new(params, &bs);
        let growth = if matches!(spawn.vitals, SpawnVitals::FromEgg) {
            body.energy.amount = spawn
                .energy
                .unwrap_or_else(|| genome.lay_body_energy(settings));
            body.birth(d2, &bs);
            genome.growth_at_birth()
        } else {
            body.set_2d_size(d2, true, 0.0, &bs);
            body.health.amount = spawn.health.unwrap_or(body.geometry.max_health);
            body.energy.amount = spawn.energy.unwrap_or(body.geometry.max_energy);
            d2 / (size_ratio * size_ratio)
        };
        body.update_metabolism(0.0, &bs);
        let brain_upkeep = brain_upkeep_per_second(&spawn.brain, settings);
        let egg_energy =
            egg_energy_investment(genome.lay_body_energy(settings), brain_upkeep, size_ratio);
        let area = body.geometry.base_body_area;
        let mature = growth >= growth_genes.growth_at_mature;
        let armor_params = organ_material(&settings.materials.armor);
        let armor = ArmorOrgan::new(
            genome.organ_area_portion(Gene::ArmorWAG),
            body.geometry.d1_size,
            0.0,
            armor_params.cohesiveness,
        );
        body.set_armor_thickness(armor.thickness);
        let mut record = BibiteRecord {
            id: BibiteId::from_handle(Handle::new(0, 0)),
            pos: spawn.pos,
            vel: spawn.vel,
            rot: spawn.rot,
            ang_vel: spawn.ang_vel,
            meta: spawn.meta,
            brain: spawn.brain,
            body,
            growth: GrowthState::new(growth, &growth_genes),
            growth_genes,
            stomach: Stomach::new(
                area * genome.organ_area_portion(Gene::StomachWAG),
                genome.gene(Gene::Diet),
                settings.scenario.plant_affinity_power_factor,
                settings.scenario.meat_affinity_power_factor,
                settings.scenario.stomach_content_contribution,
            ),
            fat: FatOrgan::new(
                genome.organ_area_portion(Gene::FatWAG),
                area,
                genome.gene(Gene::FatStorageThreshold),
                genome.gene(Gene::FatStorageDeadband),
            ),
            armor,
            egg_layer: EggLayer::new(
                area * genome.organ_area_portion(Gene::WombWAG),
                genome.area_at_birth(),
                egg_energy,
                genome.gene(Gene::LayTime),
                mature,
            ),
            mouth: MouthState::new(),
            feeding: FeedingCounters::default(),
            clock: InternalClock::new(genome.gene(Gene::ClockSpeed)),
            pheromone: PheromoneOrgan::new(),
            propulsion: PropulsionState::new(spawn.pos),
            mouth_derived: MouthDerived::default(),
            propulsion_derived: PropulsionDerived::default(),
            derived: BibiteDerived::default(),
            colliders: [
                phys::Collider::solid(phys::Shape::circle(0.0)),
                phys::Collider::solid(phys::Shape::circle(0.0)),
                phys::Collider::solid(phys::Shape::circle(0.0)),
            ],
            colliders_gen: next_collider_generation(),
            senses: SenseOutputs::zeroed(),
            throttle: SenseThrottle::default(),
            steering: SteeringInputs::default(),
            fov_seen: FovSeenCache::default(),
            last_contact_count: 0,
            last_contact_impulse: 0.0,
            last_contact_bibite: 0,
            last_contact_pellet: 0,
            last_contact_egg: 0,
            last_contact_collider: [0; 3],
            last_contact_enter_count: 0,
            last_contact_enter_impulse: 0.0,
            prev_contact_tags: [0; 8],
            n_prev_contact_tags: 0,
            mutation_factor: MutationFactor::default(),
            rad_zone: false,
            color: [0.0; 3],
            eye_offset: 0.0,
            is_ready: true,
            born: true,
            is_corpse: false,
            death_cause: None,
            children: Vec::new(),
            pending_force: Vec2::ZERO,
            pending_torque: 0.0,
            mouth_targets: [0; 10],
            n_mouth_targets: 0,
            mouth_target_ages: [0; 10],
            cached_wants_grab: false,
            cached_outputs: [0.0; N_OUTPUTS],
            cached_outputs_valid: false,
            held_targets: [0; 10],
            n_held_targets: 0,
            phys_stamp: 0,
            slot_marker: SlotMarker::Occupied,
            genome,
        };
        record.recompute_derived(settings);
        Ok(record)
    }
}

impl BibiteStore {
    /// Captures the slot layout, persistent saves and runtime-only body state
    /// for checkpointing (world snapshot extension 0x0101/0x0102).
    #[must_use]
    pub fn capture_checkpoint(&self) -> BibiteCheckpointArena {
        let mut records = Vec::with_capacity(self.records.len());
        for slot in 0..self.records.len() {
            records.push(self.records[slot].as_ref().map(|record| {
                let save = self
                    .to_save(record.id)
                    .expect("live record has a save representation");
                BibiteCheckpointRecord {
                    save,
                    rot_radians: record.rot,
                    throttle: record.throttle,
                    senses: record.senses,
                    steering: record.steering,
                    fov_seen: record.fov_seen.clone(),
                    pending_force: record.pending_force,
                    pending_torque: record.pending_torque,
                    mouth_targets: record.mouth_targets,
                    n_mouth_targets: record.n_mouth_targets,
                    mouth_target_ages: record.mouth_target_ages,
                    held_targets: record.held_targets,
                    n_held_targets: record.n_held_targets,
                    death_cause: record.death_cause,
                    is_corpse: record.is_corpse,
                    born: record.born,
                    is_ready: record.is_ready,
                    mutation_factor: record.mutation_factor,
                    brain_node_max_innovation: record.brain.node_max_innovation(),
                    brain_connection_max_innovation: record.brain.connection_max_innovation(),
                    body_geometry: record.body.geometry,
                    body_params: record.body.params,
                    body_metabolism: record.body.metabolism,
                    derived: record.derived,
                    colliders: record.colliders(),
                    propulsion_derived: record.propulsion_derived,
                    mouth_derived: record.mouth_derived,
                    propulsion: record.propulsion,
                    growth: record.growth.clone(),
                    clock: record.clock,
                    fat: record.fat,
                    armor: record.armor,
                    egg_layer: record.egg_layer,
                    stomach_area: record.stomach.area,
                    stomach_total_content: record.stomach.total_content,
                    stomach_acid_level: record.stomach.acid_level,
                    stomach_acid_ratio: record.stomach.acid_ratio,
                    stomach_digestion_effectiveness: record.stomach.digestion_effectiveness,
                    stomach_digestion_potential_bonus: record.stomach.digestion_potential_bonus,
                    stomach_efficiency_malus: record.stomach.efficiency_malus,
                    stomach_contents: record.stomach.contents().copied().collect(),
                    pheromone_progress: record.pheromone.progress,
                    mouth: record.mouth,
                    body: record.body.clone(),
                    color: record.color,
                    eye_offset: record.eye_offset,
                    feeding: record.feeding,
                }
            }));
        }
        BibiteCheckpointArena {
            generations: self.generations.clone(),
            free: self.free.clone(),
            dense: self.dense.clone(),
            records,
        }
    }

    /// Replaces this store with a captured checkpoint. Records are rebuilt from
    /// their persistent saves, then runtime-only fields are applied; derived
    /// caches are recomputed by the normal save-load path. Invalid layouts are
    /// rejected without modifying the store.
    ///
    /// # Errors
    ///
    /// Returns an error for mismatched arena lengths, out-of-range dense/free
    /// slots, or a save that cannot be rebuilt.
    pub fn restore_checkpoint(
        &mut self,
        checkpoint: BibiteCheckpointArena,
    ) -> crate::error::Result<()> {
        self.mouth_candidates_valid = false;
        validate_checkpoint_layout(
            &checkpoint.records,
            &checkpoint.generations,
            &checkpoint.dense,
            &checkpoint.free,
        )?;
        let mut rebuilt: Vec<Option<BibiteRecord>> = vec![None; checkpoint.records.len()];
        for (slot, entry) in checkpoint.records.iter().enumerate() {
            let Some(entry) = entry else {
                continue;
            };
            let mut temp = BibiteStore::with_settings(self.settings.clone());
            let temp_id = temp.spawn_loaded(entry.save.clone())?;
            let Some(mut record) = temp.remove(temp_id) else {
                return Err(crate::error::Error::invalid_data(
                    "checkpoint record vanished while rebuilding",
                ));
            };
            record.id =
                BibiteId::from_handle(Handle::new(slot as u32, checkpoint.generations[slot]));
            apply_bibite_checkpoint(&mut record, entry);
            rebuilt[slot] = Some(record);
        }
        self.records = rebuilt;
        let slot_count = self.records.len();
        self.poses = vec![BibitePose::default(); slot_count];
        self.pose_flags = vec![0; slot_count];
        self.throttles = vec![SenseThrottle::default(); slot_count];
        for (slot, entry) in self.records.iter().enumerate() {
            if let Some(record) = entry.as_ref() {
                sync_pose_from_record(
                    &mut self.poses[slot],
                    &mut self.pose_flags[slot],
                    &mut self.throttles[slot],
                    record,
                );
            }
        }
        self.summaries = vec![SlotSummary::default(); slot_count];
        self.summary_listed = vec![false; slot_count];
        self.summary_touched.clear();
        self.summaries_all = true;
        self.generations = checkpoint.generations;
        self.free = checkpoint.free;
        self.dense = checkpoint.dense;
        self.dense_pos = vec![u32::MAX; self.records.len()];
        for (index, slot) in self.dense.iter().enumerate() {
            self.dense_pos[*slot as usize] = index as u32;
        }
        self.pending_kills.clear();
        self.removed.clear();
        self.removed_unknown = true;
        self.kills_queued = true;
        Ok(())
    }
}

pub(super) fn apply_bibite_checkpoint(
    record: &mut BibiteRecord,
    checkpoint: &BibiteCheckpointRecord,
) {
    record.throttle = checkpoint.throttle;
    record.senses = checkpoint.senses;
    record.steering = checkpoint.steering;
    record.fov_seen = checkpoint.fov_seen.clone();
    record.pending_force = checkpoint.pending_force;
    record.pending_torque = checkpoint.pending_torque;
    record.mouth_targets = checkpoint.mouth_targets;
    record.n_mouth_targets = checkpoint.n_mouth_targets;
    record.mouth_target_ages = checkpoint.mouth_target_ages;
    record.held_targets = checkpoint.held_targets;
    record.n_held_targets = checkpoint.n_held_targets;
    record.death_cause = checkpoint.death_cause;
    record.is_corpse = checkpoint.is_corpse;
    record.born = checkpoint.born;
    record.is_ready = checkpoint.is_ready;
    record.mutation_factor = checkpoint.mutation_factor;
    record.brain.set_innovations(
        checkpoint.brain_node_max_innovation,
        checkpoint.brain_connection_max_innovation,
    );
    record.body.geometry = checkpoint.body_geometry;
    record.body.params = checkpoint.body_params;
    record.body.metabolism = checkpoint.body_metabolism;
    record.derived = checkpoint.derived;
    record.colliders = checkpoint.colliders;
    record.colliders_gen = next_collider_generation();
    record.propulsion_derived = checkpoint.propulsion_derived;
    record.mouth_derived = checkpoint.mouth_derived;
    record.propulsion = checkpoint.propulsion;
    record.growth = checkpoint.growth.clone();
    record.clock = checkpoint.clock;
    record.fat = checkpoint.fat;
    record.armor = checkpoint.armor;
    record.egg_layer = checkpoint.egg_layer;
    record.stomach.area = checkpoint.stomach_area;
    record.stomach.acid_level = checkpoint.stomach_acid_level;
    record.stomach.acid_ratio = checkpoint.stomach_acid_ratio;
    record.stomach.digestion_effectiveness = checkpoint.stomach_digestion_effectiveness;
    record.stomach.digestion_potential_bonus = checkpoint.stomach_digestion_potential_bonus;
    record.stomach.efficiency_malus = checkpoint.stomach_efficiency_malus;
    record.stomach.set_contents(&checkpoint.stomach_contents);
    // `set_contents` recomputes total_content from the slot amounts; restore the
    // saved live cache afterwards so the checkpoint remains bit-exact.
    record.stomach.total_content = checkpoint.stomach_total_content;
    record.pheromone.progress = checkpoint.pheromone_progress;
    record.mouth = checkpoint.mouth;
    record.rot = checkpoint.rot_radians;
    record.body = checkpoint.body.clone();
    record.color = checkpoint.color;
    record.eye_offset = checkpoint.eye_offset;
    record.feeding = checkpoint.feeding;
}

pub(super) fn validate_checkpoint_layout(
    records: &[Option<impl Sized>],
    generations: &[u32],
    dense: &[u32],
    free: &[u32],
) -> crate::error::Result<()> {
    let slots = records.len();
    if generations.len() != slots {
        return Err(crate::error::Error::invalid_data(
            "checkpoint generations length does not match records",
        ));
    }
    let mut seen = vec![false; slots];
    for slot in dense {
        let index = *slot as usize;
        if index >= slots || seen[index] {
            return Err(crate::error::Error::invalid_data(
                "checkpoint dense order has an invalid slot",
            ));
        }
        seen[index] = true;
    }
    for slot in free {
        if *slot as usize >= slots {
            return Err(crate::error::Error::invalid_data(
                "checkpoint free list has an invalid slot",
            ));
        }
    }
    Ok(())
}

impl Default for BibiteStore {
    fn default() -> Self {
        Self::new()
    }
}
