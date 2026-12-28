use super::*;

/// An egg (`EggHatching`) plus the child's genome/brain/meta.
#[derive(Clone, Debug)]
pub struct EggRecord {
    /// Typed id.
    pub id: EggId,
    /// Position.
    pub pos: Vec2,
    /// Velocity.
    pub vel: Vec2,
    /// Rotation (radians).
    pub rot: f32,
    /// Angular velocity (rad/s).
    pub ang_vel: f32,
    /// Child genome.
    pub genome: Genome,
    /// Child metadata (parents live here).
    pub meta: GenomeMeta,
    /// Child brain.
    pub brain: Brain,
    /// Incubation state (energy/hatch time/required energy/progress).
    pub hatch: Egg,
    /// Birth orientation (`−parent.up` for laid eggs).
    pub birth_orientation: Vec2,
    /// Child 1-D size gene at birth (physics scale).
    pub size_gene: f32,
}

impl EggRecord {
    /// Read-only snapshot of the game's egg Stats panel fields.
    #[must_use]
    pub fn stats_view(&self, settings: &crate::settings::SimSettings) -> EggStatsView {
        EggStatsView {
            generation: self.meta.generation,
            egg_area: 5.0 * self.size_gene * self.size_gene,
            egg_mass: self.genome.area_at_birth() * settings.scenario.bibite_mass_density,
            energy: self.hatch.energy,
            hatch_progress: self.hatch.hatch_progress,
            free_energy: self.hatch.free_energy(),
            hatch_time: self.hatch.hatch_time,
            total_required_energy: self.hatch.total_required_energy,
        }
    }
}

/// Request to spawn an egg.
#[derive(Clone)]
pub struct EggSpawn {
    /// Position.
    pub pos: Vec2,
    /// Velocity.
    pub vel: Vec2,
    /// Rotation.
    pub rot: f32,
    /// Angular velocity.
    pub ang_vel: f32,
    /// Child genome.
    pub genome: Genome,
    /// Child metadata.
    pub meta: GenomeMeta,
    /// Child brain.
    pub brain: Brain,
    /// Stored energy (E).
    pub energy: f32,
    /// Hatch time (gene).
    pub hatch_time: f32,
    /// Total required energy (body-at-birth + brain upkeep × SizeRatio).
    pub total_required_energy: f32,
    /// Birth orientation.
    pub birth_orientation: Vec2,
}

/// Everything the world needs to spawn the child when an egg hatches.
#[derive(Clone)]
pub struct HatchPayload {
    /// Child genome.
    pub genome: Genome,
    /// Child metadata (parents/generation).
    pub meta: GenomeMeta,
    /// Child brain.
    pub brain: Brain,
    /// Egg energy available to the newborn.
    pub energy: f32,
    /// Egg position.
    pub pos: Vec2,
    /// Egg rotation.
    pub rot: f32,
    /// Birth orientation for the child (egg `birthOrientation`).
    pub birth_orientation: Vec2,
    /// Child 1-D size gene (physics scale).
    pub size_gene: f32,
}

/// Serialized egg state (spec 02 §9.3).
#[derive(Clone, Debug, PartialEq)]
pub struct EggSave {
    /// Position.
    pub pos: Vec2,
    /// Velocity.
    pub vel: Vec2,
    /// Rotation in game transform degrees (see [`BibiteSave::rot`]).
    pub rot: f32,
    /// Angular velocity.
    pub ang_vel: f32,
    /// Genome.
    pub genome: Genome,
    /// Metadata.
    pub meta: GenomeMeta,
    /// Brain.
    pub brain: Brain,
    /// Energy.
    pub energy: f32,
    /// Incubation progress.
    pub hatch_progress: f32,
    /// Hatch time.
    pub hatch_time: f32,
    /// Total required energy.
    pub total_required_energy: f32,
    /// Hatching flag.
    pub is_hatching: bool,
    /// Aborting flag.
    pub aborting: bool,
    /// Birth orientation.
    pub birth_orientation: Vec2,
    /// Child size gene.
    pub size_gene: f32,
}

/// Egg store (generational slots, dense iteration, reused scratch for ticking so
/// the hot path does not allocate).
#[derive(Clone, Debug, Default)]
pub struct EggStore {
    pub(super) records: Vec<Option<EggRecord>>,
    pub(super) generations: Vec<u32>,
    pub(super) free: Vec<u32>,
    pub(super) dense: Vec<u32>,
    pub(super) aborted: Vec<(EggId, f32)>,
    pub(super) tick_ids: Vec<EggId>,
}

impl EggStore {
    /// Captures the egg slot layout, persistent saves and runtime incubation
    /// state for checkpointing.
    #[must_use]
    pub fn capture_checkpoint(&self) -> EggCheckpointArena {
        let mut records = Vec::with_capacity(self.records.len());
        for slot in 0..self.records.len() {
            records.push(self.records[slot].as_ref().map(|record| {
                EggCheckpointRecord {
                    rot_radians: record.rot,
                    save: self
                        .to_save(record.id)
                        .expect("live egg has a save representation"),
                    is_hatching: record.hatch.is_hatching,
                    aborting: record.hatch.aborting,
                    birth_orientation: record.birth_orientation,
                    size_gene: record.size_gene,
                }
            }));
        }
        EggCheckpointArena {
            generations: self.generations.clone(),
            free: self.free.clone(),
            dense: self.dense.clone(),
            records,
        }
    }

    /// Replaces this store with a captured egg checkpoint.
    ///
    /// # Errors
    ///
    /// Returns an error for mismatched arena lengths or invalid dense/free slots.
    pub fn restore_checkpoint(
        &mut self,
        checkpoint: EggCheckpointArena,
    ) -> crate::error::Result<()> {
        validate_checkpoint_layout(
            &checkpoint.records,
            &checkpoint.generations,
            &checkpoint.dense,
            &checkpoint.free,
        )?;
        let mut rebuilt: Vec<Option<EggRecord>> = vec![None; checkpoint.records.len()];
        for (slot, entry) in checkpoint.records.iter().enumerate() {
            let Some(entry) = entry else {
                continue;
            };
            let mut temp = EggStore::new();
            let temp_id = temp.spawn_loaded(entry.save.clone());
            let Some(mut record) = temp.remove(temp_id) else {
                return Err(crate::error::Error::invalid_data(
                    "checkpoint egg vanished while rebuilding",
                ));
            };
            record.id = EggId::from_handle(Handle::new(slot as u32, checkpoint.generations[slot]));
            record.rot = entry.rot_radians;
            record.hatch.is_hatching = entry.is_hatching;
            record.hatch.aborting = entry.aborting;
            record.birth_orientation = entry.birth_orientation;
            record.size_gene = entry.size_gene;
            rebuilt[slot] = Some(record);
        }
        self.records = rebuilt;
        self.generations = checkpoint.generations;
        self.free = checkpoint.free;
        self.dense = checkpoint.dense;
        self.aborted.clear();
        self.tick_ids.clear();
        Ok(())
    }
}

impl EggStore {
    /// Creates an empty egg store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of eggs.
    pub fn len(&self) -> usize {
        self.dense.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.dense.is_empty()
    }

    pub(super) fn id_at_slot(&self, slot: usize) -> EggId {
        EggId::from_handle(Handle::new(slot as u32, self.generations[slot]))
    }

    pub(super) fn slot_of(&self, id: EggId) -> Option<usize> {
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

    /// Live egg ids in dense order.
    pub fn ids(&self) -> impl Iterator<Item = EggId> + '_ {
        self.dense
            .iter()
            .map(move |slot| self.id_at_slot(*slot as usize))
    }

    /// Egg access.
    pub fn get(&self, id: EggId) -> Option<&EggRecord> {
        self.records[self.slot_of(id)?].as_ref()
    }

    /// Mutable egg access.
    pub fn get_mut(&mut self, id: EggId) -> Option<&mut EggRecord> {
        let slot = self.slot_of(id)?;
        self.records[slot].as_mut()
    }

    /// Spawns an egg (starts incubation).
    pub fn spawn(&mut self, spec: EggSpawn) -> EggId {
        let slot = match self.free.pop() {
            Some(slot) => {
                let slot = slot as usize;
                self.generations[slot] = self.generations[slot].wrapping_add(1);
                slot
            }
            None => {
                let slot = self.records.len();
                self.records.push(None);
                self.generations.push(0);
                slot
            }
        };
        let id = self.id_at_slot(slot);
        let size_gene = spec.genome.d1_size_at_birth();
        let mut hatch = Egg::new(spec.hatch_time, spec.total_required_energy, spec.energy);
        let _ = hatch.start_hatch();
        self.records[slot] = Some(EggRecord {
            id,
            pos: spec.pos,
            vel: spec.vel,
            rot: spec.rot,
            ang_vel: spec.ang_vel,
            genome: spec.genome,
            meta: spec.meta,
            brain: spec.brain,
            hatch,
            birth_orientation: spec.birth_orientation,
            size_gene,
        });
        self.dense.push(slot as u32);
        id
    }

    /// Removes and returns an egg.
    pub fn remove(&mut self, id: EggId) -> Option<EggRecord> {
        let slot = self.slot_of(id)?;
        let record = self.records[slot].take();
        if let Some(index) = self.dense.iter().position(|s| *s as usize == slot) {
            self.dense.swap_remove(index);
        }
        self.free.push(slot as u32);
        record
    }

    /// Advances incubation; hatched ids are pushed to `out` in dense order.
    /// Eggs that abort are removed and their remaining energy is queued for
    /// [`EggStore::drain_aborted`] (the world spawns the meat pile).
    pub fn tick(&mut self, dt: f32, settings: &SimSettings, out: &mut Vec<EggId>) {
        let _ = settings;
        self.tick_ids.clear();
        for index in 0..self.dense.len() {
            let slot = self.dense[index] as usize;
            self.tick_ids.push(EggId::from_handle(Handle::new(
                slot as u32,
                self.generations[slot],
            )));
        }
        let mut aborted = Vec::new();
        for index in 0..self.tick_ids.len() {
            let id = self.tick_ids[index];
            let Some(egg) = self.get_mut(id) else {
                continue;
            };
            if !egg.hatch.is_hatching {
                if egg.hatch.aborting {
                    aborted.push(id);
                }
                continue;
            }
            match egg.hatch.tick(dt) {
                EggTick::Hatched => out.push(id),
                EggTick::Aborted => aborted.push(id),
                _ => {}
            }
        }
        for id in aborted {
            if let Some(record) = self.remove(id) {
                self.aborted.push((id, record.hatch.energy));
            }
        }
    }

    /// Drains energies of eggs that aborted.
    pub fn drain_aborted(&mut self) -> impl Iterator<Item = (EggId, f32)> + '_ {
        self.aborted.drain(..)
    }

    /// Payload for spawning the child of a hatched egg (call after `tick`
    /// reported the id, then `remove` it).
    pub fn hatch_payload(&self, id: EggId) -> Option<HatchPayload> {
        let egg = self.get(id)?;
        Some(HatchPayload {
            genome: egg.genome.clone(),
            meta: egg.meta.clone(),
            brain: egg.brain.clone(),
            energy: egg.hatch.energy,
            pos: egg.pos,
            rot: egg.rot,
            birth_orientation: egg.birth_orientation,
            size_gene: egg.size_gene,
        })
    }

    /// Stored energy of an egg (meat value when it aborts).
    pub fn stored_energy(&self, id: EggId) -> Option<f32> {
        self.get(id).map(|egg| egg.hatch.energy)
    }

    /// Serialized egg state.
    pub fn to_save(&self, id: EggId) -> Option<EggSave> {
        let egg = self.get(id)?;
        Some(EggSave {
            pos: egg.pos,
            vel: egg.vel,
            rot: egg.rot.to_degrees(),
            ang_vel: egg.ang_vel,
            genome: egg.genome.clone(),
            meta: egg.meta.clone(),
            brain: egg.brain.clone(),
            energy: egg.hatch.energy,
            hatch_progress: egg.hatch.hatch_progress,
            hatch_time: egg.hatch.hatch_time,
            total_required_energy: egg.hatch.total_required_energy,
            is_hatching: egg.hatch.is_hatching,
            aborting: egg.hatch.aborting,
            birth_orientation: egg.birth_orientation,
            size_gene: egg.size_gene,
        })
    }

    /// Loads an egg from serialized state.
    pub fn spawn_loaded(&mut self, save: EggSave) -> EggId {
        let id = self.spawn(EggSpawn {
            pos: save.pos,
            vel: save.vel,
            rot: save.rot.to_radians(),
            ang_vel: save.ang_vel,
            genome: save.genome,
            meta: save.meta,
            brain: save.brain,
            energy: save.energy,
            hatch_time: save.hatch_time,
            total_required_energy: save.total_required_energy,
            birth_orientation: save.birth_orientation,
        });
        if let Some(egg) = self.get_mut(id) {
            egg.hatch.hatch_progress = save.hatch_progress;
            egg.hatch.is_hatching = save.is_hatching;
            egg.hatch.aborting = save.aborting;
            egg.size_gene = save.size_gene;
        }
        id
    }
}

/// `BibiteStomach.OnBodyDestroyed` (cs:227-255): when a body is destroyed
/// by explosion every stomach slot above `minPelletSize` is released as a
/// pellet at the body position.
pub(super) fn spill_stomach(
    record: &BibiteRecord,
    motion: &BodyMotion,
    pellets: &mut PelletStore,
    settings: &SimSettings,
) {
    let min_size = settings.scenario.min_pellet_size;
    for content in record.stomach.contents() {
        if content.amount <= min_size {
            continue;
        }
        let (kind, density) = match content.material {
            StomachMaterial::Plant => {
                (MaterialKind::Plant, settings.materials.plant.energy_density)
            }
            StomachMaterial::Meat => (MaterialKind::Meat, settings.materials.meat.energy_density),
        };
        let _ = pellets.spawn_with_energy(kind, content.amount * density, motion.pos);
    }
}

/// `BibiteMouth.Vomit` (cs:864-901): removes `|eat/0.95|` of every stomach
/// slot above `minPelletSize`, spawns pellets at the mouth and throws them
/// along the bibite's up axis with an impulse split by pellet mass.
pub(super) fn vomit(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    ctx: &mut BibiteTickCtx<'_>,
    want_eat: f32,
) {
    if record.stomach.is_empty() {
        return;
    }
    let settings = ctx.settings;
    let min_size = settings.scenario.min_pellet_size;
    let fraction = crate::organs::vomit_fraction(want_eat);
    let slots: Vec<(StomachMaterial, f32)> = record
        .stomach
        .contents()
        .map(|content| (content.material, content.amount))
        .collect();
    let mut spawned: Vec<PelletId> = Vec::new();
    for (material, amount) in slots {
        if amount <= min_size {
            continue;
        }
        let removed = record.stomach.remove_matter(material, amount * fraction);
        let (kind, density) = match material {
            StomachMaterial::Plant => {
                (MaterialKind::Plant, settings.materials.plant.energy_density)
            }
            StomachMaterial::Meat => (MaterialKind::Meat, settings.materials.meat.energy_density),
        };
        if let Some(id) = ctx
            .pellets
            .spawn_with_energy(kind, removed * density, motion.pos)
        {
            spawned.push(id);
        }
    }
    let total_mass: f32 = spawned.iter().filter_map(|id| ctx.pellets.mass(*id)).sum();
    if total_mass <= 0.0 {
        return;
    }
    let magnitude = crate::organs::vomit_throw_magnitude(
        settings.scenario.throwing_force_factor,
        record.mouth_derived.jaw_strength,
        fraction,
        total_mass,
        record.mouth_derived.jaw_mass,
    );
    // Impulse `up * magnitude * m / total` on a pellet of mass `m` is a
    // velocity change of `up * magnitude / total` for every pellet.
    let velocity = crate::math::unity::transform_up(motion.rot) * (magnitude / total_mass);
    for id in spawned {
        let _ = ctx.pellets.set_velocity(id, velocity);
    }
}

pub(super) fn release_grab(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    ctx: &mut BibiteTickCtx<'_>,
) {
    let count = record.n_held_targets as usize;
    if count == 0 {
        return;
    }
    // `desireToGrab > -0.25` lets go without a throw.
    if record.mouth.desire_grab <= -0.25 {
        ctx.scratch.throws.push(PendingThrow {
            holder: record.id,
            prey: (0..count)
                .filter_map(|index| bibite_id_from_tag(record.held_targets[index]))
                .collect(),
            pellets: (0..count)
                .filter_map(|index| pellet_id_from_tag(record.held_targets[index]))
                .collect(),
            up: crate::math::unity::transform_up(motion.rot),
            n_held: count as f32,
            throwing_force_factor: ctx.settings.scenario.throwing_force_factor,
            jaw_strength: record.mouth_derived.jaw_strength,
            desire: record.mouth.desire_grab,
            jaw_mass: record.mouth_derived.jaw_mass,
        });
    }
    for index in 0..count {
        ctx.scratch
            .pending_releases
            .push((bibite_tag(record.id), record.held_targets[index]));
        if let Some(id) = pellet_id_from_tag(record.held_targets[index]) {
            ctx.pellets.set_held(id, false);
        }
    }
    record.n_held_targets = 0;
    record.mouth.n_held = 0;
}
