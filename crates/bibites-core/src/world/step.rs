use super::*;

impl World {
    /// Phase 2: applies the settings animators every 0.1 s of simulated time.
    ///
    /// Mirrors `SettingsChangerManager.FixedUpdate` (spec 04 §7.1): accumulate
    /// fixed time, evaluate every 0.1 s, drop animators that set `ended`.
    pub fn step_settings_animators(&mut self, dt: f32) {
        if self.settings_changers.is_empty() {
            return;
        }
        self.animator_progress += dt;
        let mut iterations = 0u32;
        while self.animator_progress >= 0.1 && iterations < 64 {
            self.animator_progress -= 0.1;
            iterations += 1;
            self.apply_settings_animators();
        }
    }

    pub(super) fn apply_settings_animators(&mut self) {
        let mut settings_dirty = false;
        let mut zones_dirty = false;
        for index in 0..self.settings_changers.len() {
            if self.animator_ended.get(index).copied().unwrap_or(false) {
                continue;
            }
            let changer = core::mem::take(&mut self.settings_changers[index]);
            let mut started = self.animator_started.get(index).copied().unwrap_or(false);
            let mut ended = false;
            let factor = animator_factor(
                &changer,
                self.simulated_time as f32,
                &mut started,
                &mut ended,
            );
            self.animator_started
                .resize(self.settings_changers.len(), false);
            if let Some(factor) = factor {
                for base in &changer.settings_bases {
                    let (wrote_settings, wrote_zone) =
                        self.apply_animated_setting(&base.key, base.base * factor);
                    settings_dirty |= wrote_settings;
                    zones_dirty |= wrote_zone;
                }
            }
            self.animator_started[index] = started;
            self.animator_ended[index] = ended;
            self.settings_changers[index] = changer;
        }
        if zones_dirty {
            self.refresh_zone_circles();
        }
        if settings_dirty {
            self.propagate_animated_settings();
        }
        // `SettingsChangerManager.FixedUpdate` (cs:55-75): finished non-repeating
        // animators are cleared and removed from the scenario.
        let finished: Vec<usize> = (0..self.settings_changers.len())
            .filter(|index| self.animator_ended.get(*index).copied().unwrap_or(false))
            .collect();
        for index in finished.into_iter().rev() {
            self.remove_settings_changer(index);
        }
    }

    /// Applies one animated setting: `Zone(<id>).<field>`, then a scenario
    /// setting key, then an independent setting key (spec 04 §7.1 key order).
    /// Returns `(wrote_settings, wrote_zone)` so propagation runs once per step.
    pub(super) fn apply_animated_setting(&mut self, key: &str, value: f32) -> (bool, bool) {
        if !value.is_finite() {
            return (false, false);
        }
        if let Some((zone_id, field)) = parse_zone_setting_key(key) {
            let bounds = &self.bounds;
            let globals = self.zones.globals.clone();
            if let Some(zone) = self
                .zones
                .zones
                .iter_mut()
                .find(|zone| zone.config.runtime_zone_id() == zone_id)
            {
                if apply_zone_setting(&mut zone.config, field, value) {
                    zone.refresh(bounds, &globals);
                    if field == "posX" || field == "posY" {
                        // `Zone.UpdatePosition` (Zone.cs:548-569), including
                        // its quirk of clamping the *fraction* against a
                        // world-unit limit.
                        let sim_size = bounds.sim_size();
                        let (limit_x, limit_y) = zone.centre_bounds(sim_size);
                        let clamp = |v: f32, limit: f32| v.abs().min(limit) * v.signum();
                        zone.pos = Vec2::new(
                            sim_size * clamp(zone.config.pos_x, limit_x),
                            sim_size * clamp(zone.config.pos_y, limit_y),
                        );
                    }
                }
            }
            return (false, true);
        }
        let int_value = value as i32;
        if let Some(meta) = settings::ScenarioSettings::SETTINGS
            .iter()
            .find(|meta| meta.key == key)
        {
            if meta.animatable {
                let setting = match meta.kind {
                    SettingKind::Int => SettingValue::Int(int_value),
                    _ => SettingValue::Float(value),
                };
                self.settings.scenario.set_raw(key, setting);
                return (true, false);
            }
            return (false, false);
        }
        if let Some(meta) = settings::IndependentSettings::SETTINGS
            .iter()
            .find(|meta| meta.key == key)
        {
            if meta.animatable {
                let setting = match meta.kind {
                    SettingKind::Int => SettingValue::Int(int_value),
                    _ => SettingValue::Float(value),
                };
                self.settings.independents.set_raw(key, setting);
                return (true, false);
            }
        }
        (false, false)
    }

    /// `SettingsChanger` writes through `SetFromFloat`, which fires the
    /// setting's subscribers (`Zone.UpdateBiomass/Fertility/AvgPelletEnergy/
    /// UpdateSpeed`, bibite organ parameters, Red Death). Mirror that by
    /// refreshing the derived runtime state after an animated write; unlike
    /// [`World::apply_settings`] this keeps materials and the decay throttle.
    pub(super) fn propagate_animated_settings(&mut self) {
        self.settings.sync_rates_from_independents();
        let globals = ZoneGlobals::from_settings(&self.settings);
        let bounds = self.bounds;
        self.zones.globals = globals.clone();
        for zone in &mut self.zones.zones {
            zone.refresh(&bounds, &globals);
        }
        self.bibites.set_settings(self.settings.clone());
        self.tools.red_death.base_damage = self.settings.scenario.red_death_base_damages;
        self.tools.red_death.damage_velocity = self.settings.scenario.red_death_damage_velocity;
        self.tools
            .red_death
            .set_enabled(self.settings.scenario.enable_red_death);
        self.tools
            .red_death
            .set_fill(self.settings.scenario.red_death_fill);
    }

    /// Rebuilds the [`ZoneCircle`] list consumed by the body tick.
    pub(super) fn refresh_zone_circles(&mut self) {
        self.zone_circles.clear();
        for zone in &self.zones.zones {
            self.zone_circles.push(ZoneCircle {
                id: zone.id,
                pos: zone.pos,
                // `Zone.radius` is set for circular zones only (`Zone.UpdateSize`): a rectangle's is 0 for the void avoidance, which treats it as its centre.
                radius: if zone.is_rect { 0.0 } else { zone.radius },
                is_rect: zone.is_rect,
                half_extents: zone.half_extents,
            });
        }
    }

    /// Phase 5a: fills each live bibite's `SenseOutputs` from the spatial hash.
    ///
    /// Serial and parallel paths call exactly `compute_senses` once per due
    /// bibite; the parallel path only splits the dense-slot id list into chunks,
    /// computes into per-chunk buffers with a per-job `QueryScratch`, then applies
    /// the buffers in dense slot order. The simulation state is identical by
    /// construction (same per-bibite function, same write order).
    pub fn step_sensing(&mut self) {
        let mut lap = std::time::Instant::now();
        self.senses_scratch.clear();
        // Prefilter before moving any store out of the world: most ticks have no
        // bibite due (sense cadence is 1/10 ticks), and moving the spatial hash
        // out/in allocates its cell grid, which would otherwise dominate those
        // ticks. The due list is reused between ticks.
        let mut ids = core::mem::take(&mut self.sensing_due_ids);
        ids.clear();
        if self.threads > 1 {
            self.ensure_sensing_pool();
        }
        self.bibites.refresh_summaries();
        {
            let settings = &self.settings;
            self.bibites.collect_due_senses_into(
                self.executor(),
                &mut ids,
                |throttle, has_phero| senses_due_from(throttle, has_phero, settings),
            );
        }
        #[cfg(test)]
        assert_eq!(
            ids,
            self.bibites
                .iter()
                .filter(|(id, record)| {
                    let throttle = self.bibites.sense_throttle(*id).expect("throttle");
                    bibite_senses_due(record, &throttle, &self.settings)
                })
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
            "the parallel prefilter for due senses differs from the plain one"
        );
        self.load_stats.sense_due += ids.len() as u64;
        self.lap_sensing(crate::sim::Stage::SenseDue, &mut lap);
        if ids.is_empty() {
            self.sensing_due_ids = ids;
            return;
        }
        // The vision lookups ask the spatial hash where the bibites are *now* (`Physics2D.Overlap*` reads the colliders' current places): a
        // bibite's entry moves with it. (Without this, an entry stayed where its bibite was spawned or loaded and the others stopped seeing it.)
        self.refresh_bibite_hash();
        self.lap_sensing(crate::sim::Stage::SenseHash, &mut lap);
        // The prefilter above tells us how many bibites are due: from `ParallelGates::sensing` of them (in a world that is on the
        // pool at all) a worker for every quarter of that, at most the pool. Below it the serial path (bit-identical to --threads 1) runs.
        let sensing_workers = crate::sim::ParallelGates::workers_for(
            ids.len(),
            self.active_gates.sensing,
            self.pool_threads(),
        );
        let use_parallel = sensing_workers > 1 && self.sensing_pool.is_some();
        if use_parallel {
            use rayon::prelude::*;
            let record_slots = self.bibites.record_slots_len().max(1);
            let chunk_count = (sensing_workers * SENSING_CHUNKS_PER_WORKER)
                .min(record_slots)
                .max(1);
            let stretch_len = record_slots.div_ceil(chunk_count).max(1);
            let stretches = record_slots.div_ceil(stretch_len);
            // Partition due `ids` directly by record stretch using persistent per-stretch buffers
            // and persistent per-stretch `QueryScratch`, avoiding per-tick heap allocations.
            let mut stretch_ids = core::mem::take(&mut self.sensing_stretch_ids);
            if stretch_ids.len() < stretches {
                stretch_ids.resize_with(stretches, Vec::new);
            }
            for buf in &mut stretch_ids[..stretches] {
                buf.clear();
            }
            let due_count = ids.len();
            for &id in &ids {
                stretch_ids[id.handle().slot() as usize / stretch_len].push(id);
            }
            let mut chunk_results = core::mem::take(&mut self.sensing_chunks);
            if chunk_results.len() < stretches {
                chunk_results.resize_with(stretches, Vec::new);
            }
            let mut worker_scratch = core::mem::take(&mut self.sensing_worker_scratch);
            if worker_scratch.len() < stretches {
                worker_scratch.resize_with(stretches, QueryScratch::default);
            }
            {
                let data = SensingData {
                    bibites: &self.bibites,
                    pellets: &self.pellets,
                    pheromones: &self.pheromones,
                    hash: &self.hash,
                    settings: &self.settings,
                    red_death: self.tools.red_death,
                };
                stretch_ids[..stretches]
                    .par_iter()
                    .zip(chunk_results[..stretches].par_iter_mut())
                    .zip(worker_scratch[..stretches].par_iter_mut())
                    .for_each(|((s_ids, results), scratch)| {
                        results.clear();
                        if results.capacity() < s_ids.len() {
                            results.reserve(s_ids.len() - results.capacity());
                        }
                        for &id in s_ids {
                            if let Some((senses, steering)) = compute_senses(&data, id, scratch) {
                                results.push((id, senses, steering));
                            }
                        }
                    });
            }
            self.sensing_due_ids = ids;
            self.sensing_stretch_ids = stretch_ids;
            self.sensing_worker_scratch = worker_scratch;
            let write_parallel = due_count >= self.active_gates.records.max(1);
            self.bibites.apply_senses_by_stretch(
                stretch_len,
                &mut chunk_results[..stretches],
                write_parallel,
            );
            self.sensing_chunks = chunk_results;
        } else {
            let mut scratch = core::mem::take(&mut self.query_scratch);
            let mut results = core::mem::take(&mut self.senses_scratch);
            results.clear();
            {
                let data = SensingData {
                    bibites: &self.bibites,
                    pellets: &self.pellets,
                    pheromones: &self.pheromones,
                    hash: &self.hash,
                    settings: &self.settings,
                    red_death: self.tools.red_death,
                };
                for &id in &ids {
                    if let Some((senses, cache)) = compute_senses(&data, id, &mut scratch) {
                        results.push((id, senses, cache));
                    }
                }
            }
            self.query_scratch = scratch;
            self.sensing_due_ids = ids;
            let executor = crate::sim::ParallelExecutor::new(self.sensing_pool.as_ref());
            self.bibites.apply_senses(&results, executor);
            results.clear();
            self.senses_scratch = results;
        }
        self.lap_sensing(crate::sim::Stage::SenseQuery, &mut lap);
    }

    /// Adds the time since `since` to a stage of the sensing phase and restarts the lap.
    fn lap_sensing(&mut self, stage: crate::sim::Stage, since: &mut std::time::Instant) {
        let now = std::time::Instant::now();
        let slot = &mut self.phase_timings.stage_nanos[stage as usize];
        *slot = slot.saturating_add(now.duration_since(*since).as_nanos() as u64);
        *since = now;
    }

    /// Phase 5b: the body tick (`base metabolism → brain → organs → propulsion →
    /// UseEnergy`, body spec §2.3/§2.6).
    pub fn step_body(&mut self, dt: f32) {
        // Every stage of the body tick runs on the pool when the world is big enough for it and the stage has the work (see
        // `ParallelGates`; with no pool handle, or one thread, every stage is inline, and the brain batches are serial too).
        let parallel = self.threads > 1;
        if parallel {
            self.ensure_sensing_pool();
        }
        self.bibites.set_brain_threads(self.pool_threads());
        let executor = if parallel {
            crate::sim::ParallelExecutor::new(self.sensing_pool.as_ref())
        } else {
            crate::sim::ParallelExecutor::Serial
        };
        let meat_before = self.pellets.counts().meat_biomass;
        let mut ctx = BibiteTickCtx {
            pellets: &mut self.pellets,
            pheromones: &mut self.pheromones,
            eggs: &mut self.eggs,
            zones: &self.zone_circles,
            settings: &self.settings,
            rng: &mut self.rng,
            scratch: &mut self.bibite_scratch,
            events: &mut self.events,
        };
        self.bibites.tick_with_executor(&mut ctx, executor);
        self.account_body_meat_creation(meat_before);
        let _ = dt;
    }

    /// The eggs that hatched since the last call, each with the bibite it became
    /// (`EggHatching.newBornBody`); the selection follows a hatching egg to its newborn.
    pub fn take_hatched_children(&mut self) -> Vec<(EggId, BibiteId)> {
        std::mem::take(&mut self.hatched_children)
    }

    /// How many bibites were born with a brain of 100 hidden nodes or more since the last call (`BibiteBody.Born`: `naturalBirth`
    /// and `Nodes.Length - NInputs - NOutputs >= 100` is the `ACH_BIBITE_EINSTEIN` trigger). Not part of the simulation's state.
    pub fn take_einstein_births(&mut self) -> u32 {
        std::mem::take(&mut self.einstein_births)
    }

    /// Phase 6: egg incubation, hatching (spawn child) and aborts (meat pile).
    pub fn step_eggs(&mut self, dt: f32) {
        self.egg_positions.clear();
        for id in self.eggs.ids() {
            if let Some(egg) = self.eggs.get(id) {
                self.egg_positions
                    .push((id, egg.pos, egg.size_gene.max(0.0)));
            }
        }
        self.hatched.clear();
        {
            let settings = &self.settings;
            self.eggs.tick(dt, settings, &mut self.hatched);
        }
        for index in 0..self.hatched.len() {
            let id = self.hatched[index];
            let Some(mut payload) = self.eggs.hatch_payload(id) else {
                self.eggs.remove(id);
                continue;
            };
            // `newBornBrain.CopyBrain(eggBrain.Nodes, eggBrain.Synapses, mutate: false)`: the newborn's nodes start fresh.
            payload
                .brain
                .reset_runtime_state(self.settings.brain_period());
            self.eggs.remove(id);
            self.hash.remove(id.handle(), SpatialClass::Egg);
            let mut meta = payload.meta.clone();
            let parent = meta.species;
            // `GlobalLineageManager.CheckNewSpecies` (cs:235-246): a new species
            // is founded from the *parent* body (the child itself when the
            // parent is gone) and the parent moves into it too.
            let parent_id = meta.parent1;
            let species_before = self.species.records().len();
            let species = {
                let founder = parent_id
                    .and_then(|pid| self.bibites.get(pid))
                    .map(|record| (&record.genome, &record.brain));
                self.species.assign_with_founder(
                    &payload.genome,
                    &payload.brain,
                    &mut meta,
                    founder,
                    &self.settings,
                )
            };
            if self.species.records().len() > species_before
                && let Some(pid) = parent_id
                && let Some(parent_record) = self.bibites.get_mut(pid)
            {
                // `bibiteBody.gene.species = species3` always; the member list
                // and the mutant flag only change for living bodies.
                parent_record.meta.species = Some(species);
                if !parent_record.body.dead {
                    parent_record.meta.is_mutant = false;
                }
            }
            self.species
                .on_birth(species, parent.unwrap_or(species), meta.generation);
            // `EggHatching.Hatch` (cs:185-194): the newborn's `up` is the egg's
            // `birthOrientation` (= -parent.up); with no orientation it gets a
            // random 1..359 degree rotation.
            let birth_dir = payload.birth_orientation;
            let rot = if birth_dir.length() > 0.01 {
                (-birth_dir.x).atan2(birth_dir.y)
            } else {
                (1 + self.rng.usize_below(359)) as f32 * std::f32::consts::PI / 180.0
            };
            let einstein = payload.brain.hidden_count() >= 100;
            let spawn = BibiteSpawn {
                pos: payload.pos,
                rot,
                vel: Vec2::ZERO,
                ang_vel: 0.0,
                genome: payload.genome,
                meta,
                brain: payload.brain,
                vitals: SpawnVitals::FromEgg,
                energy: Some(payload.energy),
                health: None,
            };
            if let Ok(child) = self.bibites.spawn(spawn) {
                if einstein {
                    self.einstein_births = self.einstein_births.saturating_add(1);
                }
                if self.hatched_children.len() >= HATCH_LOG_CAP {
                    self.hatched_children.remove(0);
                }
                self.hatched_children.push((id, child));
                self.randomize_sense_phase(child);
                self.data_logger.hatches_since_log += 1;
                self.register_bibite(child);
                self.stats.births_since_sample += 1;
                self.stats.births_total += 1;
            }
        }
        let meat_before = self.pellets.counts().meat_biomass;
        self.aborted.clear();
        self.aborted.extend(self.eggs.drain_aborted());
        for index in 0..self.aborted.len() {
            let (id, energy) = self.aborted[index];
            let (pos, size) = self
                .egg_positions
                .iter()
                .find(|(egg_id, _, _)| *egg_id == id)
                .map_or((Vec2::ZERO, 0.0), |(_, pos, size)| (*pos, *size));
            // `EggHatching.Abort` (cs:217): the pile spreads over `scale.x / 2`.
            let _ = self.pellets.spawn_meat_pile_with_radius(
                pos,
                energy,
                size / 2.0,
                &mut self.rng,
                self.settings.scenario.min_pellet_size,
            );
        }
        self.account_body_meat_creation(meat_before);
    }

    /// Phase 13: body physics bridge (also routes collision damage and rebuilds
    /// mouth target lists).
    pub fn step_physics(&mut self) {
        let parallel = self.threads > 1;
        if parallel {
            self.ensure_sensing_pool();
        }
        let executor = if parallel {
            crate::sim::ParallelExecutor::new(self.sensing_pool.as_ref())
        } else {
            crate::sim::ParallelExecutor::Serial
        };
        let meat_before = self.pellets.counts().meat_biomass;
        self.bibites.step_physics_with_executor(
            &mut self.pellets,
            &mut self.eggs,
            &self.settings,
            &mut self.rng,
            &mut self.bibite_scratch,
            &mut self.events,
            executor,
        );
        self.account_body_meat_creation(meat_before);
    }

    /// Resolves world-inflicted kills (`kill` queues death intent) into corpses
    /// and `Death` events in the same tick.
    pub fn step_death_resolution(&mut self) {
        let population = self.bibites.len();
        self.bibites.resolve_pending_deaths(
            &mut self.pellets,
            &mut self.eggs,
            population,
            &self.settings,
            &mut self.rng,
            &mut self.events,
        );
    }

    /// `RadioZone`: every live `isRad` bibite carries a 250-unit trigger; any other
    /// bibite whose body overlaps it gets the permanent `RadZone` mutation factor.
    pub fn step_rad_zones(&mut self) {
        // Which bibites carry a zone is found by the pool (a scan over every record, almost always finding none).
        if self.threads > 1 {
            self.ensure_sensing_pool();
        }
        let mut rad: Vec<BibiteId> = Vec::new();
        self.bibites.refresh_summaries();
        // The store counts them as it refreshes: with none, there is nothing to scan for (almost always).
        if self.bibites.rad_bibites() > 0 {
            self.bibites.filter_map_dense_summaries_into(
                self.executor(),
                &mut rad,
                |id, summary, _, _| (summary.bits & SlotSummary::RAD != 0).then_some(id),
            );
        }
        #[cfg(test)]
        assert_eq!(
            rad,
            self.bibites
                .iter()
                .filter(|(_, record)| record.meta.is_rad && !record.body.dead)
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
            "the parallel scan for rad bibites differs from the plain one"
        );
        let mut touched: Vec<BibiteId> = Vec::new();
        for id in rad {
            let Some(motion) = self.bibites.motion(id) else {
                continue;
            };
            let hits = self.hash.query_circle(
                motion.pos,
                crate::body::RAD_ZONE_RADIUS,
                ClassMask::BIBITE,
                &mut self.query_scratch,
            );
            for hit in hits.hits {
                let other = BibiteId::from_handle(hit.handle);
                if other != id {
                    touched.push(other);
                }
            }
        }
        for id in touched {
            self.bibites.mark_rad_zone(id);
        }
    }

    /// Phase 9: radiation towers dose every bibite inside their radius.
    pub fn step_rad_towers(&mut self, dt: f32) {
        if !self
            .tools
            .tools()
            .iter()
            .any(|tool| matches!(tool, crate::tools::Tool::Rad(_)))
        {
            return;
        }
        self.rad_targets.clear();
        let mut max_radius = 0.0f32;
        for tool in self.tools.tools() {
            if let crate::tools::Tool::Rad(tower) = tool {
                max_radius = max_radius.max(tower.radius);
            }
        }
        if max_radius <= 0.0 {
            return;
        }
        for tower in self.tools.tools() {
            let crate::tools::Tool::Rad(tower) = tower else {
                continue;
            };
            let hits = self.hash.query_circle(
                tower.base.pos,
                tower.radius,
                ClassMask::BIBITE,
                &mut self.query_scratch,
            );
            for hit in hits.hits {
                let id = BibiteId::from_handle(hit.handle);
                if let Some(view) = self.bibites.view(id) {
                    // `RadioArea.OnTriggerEnter2D` keeps every `bibitePart` collider inside the circle, dead or not
                    // (`RadioArea.cs:60-72`), and `FixedUpdate` doses their genes: a corpse is dosed while corpses are on.
                    if !view.dead || self.settings.scenario.corpses_enabled {
                        self.rad_targets.push(BibiteTarget { id, pos: view.pos });
                    }
                }
            }
        }
        self.rad_targets
            .sort_unstable_by_key(|target| id_key(target.id));
        self.rad_targets.dedup_by_key(|target| id_key(target.id));
        let doses = self
            .tools
            .collect_rad_doses(dt, &self.zones, self.rad_targets.iter().copied());
        for dose in doses {
            self.bibites
                .add_mutation_increase(dose.id, dose.count, dose.intensity);
        }
    }

    /// Phase 10: Red Death bloom damage (escalating DoT outside `safeRadius`).
    pub fn step_red_death_phase(&mut self, dt: f32) {
        if !self.tools.step_red_death(dt) {
            return;
        }
        let bloom = self.tools.red_death;
        let safe_radius = bloom.safe_radius;
        // Bibites.
        self.ids_scratch.clear();
        self.ids_scratch.extend(self.bibites.ids());
        for index in 0..self.ids_scratch.len() {
            let id = self.ids_scratch[index];
            let pos = match self.bibites.motion(id) {
                Some(motion) => motion.pos,
                None => continue,
            };
            if pos.length() < safe_radius {
                remove_acc(&mut self.red_bibite_acc, id);
                continue;
            }
            let accumulator = acc_entry(&mut self.red_bibite_acc, id, bloom.base_damage);
            // A retired entry (NaN): the bibite died in the bloom, so it is out of the damage list until it leaves and
            // enters again.
            if accumulator.is_nan() {
                continue;
            }
            let damage = bloom.damage_tick(accumulator);
            // `Hurting` on a dead body below zero health bursts it into meat (`BibiteBody.cs:762-777`).
            let (report, was_dead) = match self.bibites.get_mut(id) {
                Some(record) => (record.body.hurt(damage), record.body.dead),
                None => continue,
            };
            if report.exploded {
                self.bibites
                    .explode_corpse(id, &mut self.pellets, &mut self.rng, &self.settings);
                remove_acc(&mut self.red_bibite_acc, id);
            } else {
                if report.died {
                    self.bibites.kill(id, DeathCause::Hazard);
                }
                // `if (bibiteBody.dead) bibiteDamages.Remove(bibiteBody)` (`RedDeathBloomManager.cs:173-176`): a corpse
                // takes one hit and is out of the list; only a new `OnTriggerEnter2D` adds it again, which here is
                // crossing the safe radius.
                if report.died || was_dead {
                    *acc_entry(&mut self.red_bibite_acc, id, bloom.base_damage) = f32::NAN;
                }
            }
        }
        // Pellets.
        self.pellet_ids_scratch.clear();
        self.pellet_ids_scratch.extend(self.pellets.ids());
        for index in 0..self.pellet_ids_scratch.len() {
            let id = self.pellet_ids_scratch[index];
            let Some(view) = self.pellets.get(id) else {
                continue;
            };
            if view.held {
                continue;
            }
            if view.pos.length() < safe_radius {
                remove_pellet_acc(&mut self.red_pellet_acc, id);
                continue;
            }
            let accumulator = pellet_acc_entry(&mut self.red_pellet_acc, id, bloom.base_damage);
            let damage = bloom.damage_tick(accumulator);
            self.pellets.change_amount(id, -damage);
        }
    }

    /// Phase 11: colour killers (`kill iff hue-distance >= tolerance`, captured
    /// semantics; see `tools.rs`).
    pub fn step_color_killers(&mut self, dt: f32) {
        if !self
            .tools
            .tools()
            .iter()
            .any(|tool| matches!(tool, crate::tools::Tool::Killer(_)))
        {
            return;
        }
        self.color_candidates.clear();
        for killer in self.tools.tools() {
            let crate::tools::Tool::Killer(killer) = killer else {
                continue;
            };
            let hits = self.hash.query_circle(
                killer.base.pos,
                // Colliders reach beyond their bibite's centre: look a body's length further, the touch test below decides.
                killer.radius + 40.0,
                ClassMask::BIBITE,
                &mut self.query_scratch,
            );
            for hit in hits.hits {
                let id = BibiteId::from_handle(hit.handle);
                let Some(view) = self.bibites.view(id) else {
                    continue;
                };
                // With corpses on, `Die` leaves the body and its collider in the world (`BibiteBody.cs:794-813`), and
                // `GetBodyColor` reads only the genes: a corpse is a candidate like any bibite. With them off the body bursts
                // into meat at once, so a dead record that is still here is on its way out.
                if view.dead && !self.settings.scenario.corpses_enabled {
                    continue;
                }
                // `OverlapCircleNonAlloc` finds colliders, not centres: the circle must touch the bibite's own colliders.
                if !self
                    .bibites
                    .get_with_motion(id)
                    .is_some_and(|(record, motion)| {
                        record.touches_circle(motion, killer.base.pos, killer.radius)
                    })
                {
                    continue;
                }
                // `component.GetBodyColor()` is `GenesToColor(genes[5..=7])`, not the raw pigment
                // genes `view.color` holds for the vision cones (`isRain` gives `Color.clear`).
                self.color_candidates.push(ColorCandidate {
                    id,
                    pos: view.pos,
                    color: crate::genome::genes_to_color(
                        view.color[0],
                        view.color[1],
                        view.color[2],
                    ),
                    alpha: if view.is_rain { 0.0 } else { 1.0 },
                    eye_offset: view.eye_offset,
                });
            }
        }
        self.color_candidates
            .sort_unstable_by_key(|candidate| id_key(candidate.id));
        self.color_candidates
            .dedup_by_key(|candidate| id_key(candidate.id));
        let kills = self.tools.collect_color_kills(
            dt,
            &self.zones,
            self.color_candidates.iter().copied(),
            &mut self.rng,
        );
        for &id in kills {
            // The laser fires and the killer counts it, but `Die` on a corpse returns at once (`BibiteBody.cs:767-770`).
            if self.bibites.view(id).is_some_and(|view| view.dead) {
                continue;
            }
            self.bibites.kill(id, DeathCause::Hazard);
        }
    }

    /// Phase 12: `isSource` bibites emit free plant pellets.
    ///
    /// `period = 0.5 / metabolicRate`, pellet energy = `0.1 · baseArea ·
    /// Plant.energyDensity`, emitted at `pos − up·8·d1Size` (`PelletProducer.cs`).
    pub fn step_pellet_producers(&mut self, dt: f32) {
        if !self.has_sources {
            return;
        }
        // Finding the sources is a look at every record (a cache miss on each, in a world of thousands), so the pool takes it
        // when the world is on it; the progress and the spawns that follow keep the dense order of the plain loop.
        let plant_density = self.settings.materials.plant.energy_density;
        let mut sources: Vec<(BibiteId, f32, f32, Vec2)> = Vec::new();
        self.bibites
            .filter_map_dense_into(self.executor(), &mut sources, |id, record, motion| {
                if !record.meta.is_source || record.body.dead {
                    return None;
                }
                let period = 0.5 / record.genome.metabolic_rate().max(f32::EPSILON);
                let pellet_size = record.body.geometry.base_body_area * 0.1;
                let energy = pellet_size * plant_density;
                let pos = motion.pos
                    - crate::math::unity::transform_up(motion.rot) * (8.0 * record.derived.d1_size);
                Some((id, period, energy, pos))
            });
        let any = !sources.is_empty();
        for (id, period, energy, pos) in sources {
            let progress = acc_entry_f32(&mut self.producer_progress, id);
            *progress += dt;
            // `PelletProducer.FixedUpdate` (cs:25-31) spawns at most one
            // pellet per fixed update.
            if *progress >= period {
                *progress -= period;
                let _ = self
                    .pellets
                    .spawn_with_energy(MaterialKind::Plant, energy, pos);
            }
        }
        if any {
            self.producer_progress
                .retain(|(id, _)| self.bibites.view(*id).is_some());
        }
    }

    /// Phase 14/15: drains body events into species/lifecycle stats.
    pub fn step_events_and_stats(&mut self, _dt: f32) {
        for index in 0..self.events.len() {
            let event = self.events[index];
            match event {
                BibiteEvent::Death { bibite, .. } => {
                    if let Some(record) = self.bibites.get(bibite) {
                        if let Some(species) = record.meta.species {
                            self.species.on_death(species);
                        }
                        // `BibiteTracker.BibiteDeath`: the age it died at (hours).
                        self.data_logger
                            .record_death_age(record.clock.time_alive / 3600.0);
                    }
                    self.stats.deaths_since_sample += 1;
                    self.stats.deaths_total += 1;
                    self.data_logger.deaths_since_log += 1;
                }
                BibiteEvent::EggLaid { egg, .. } => {
                    // Egg hash registration happens in the next hash sync.
                    let _ = egg;
                }
                BibiteEvent::Bitten { .. } | BibiteEvent::Swallowed { .. } => {}
            }
        }
        self.events.clear();
        // Deaths whose records were already removed (swallowed/unborn) cannot be
        // looked up by the event loop; reconcile per-species counts from the
        // authoritative live stream at the tick boundary.
        self.reconcile_species_counts();
        // `DataLogger` -> `GlobalLineageManager.LogSpeciesInfo` every 5 minutes: every species logs the
        // energy and the energy weighted position of its members.
        if self.species.advance_clock(_dt) {
            // `SpeciesPrunePointLimit` is read when the cleanup runs.
            self.species
                .set_prune_point_limit(self.settings.independents.species_prune_point_limit);
            let samples = self.species_samples();
            self.species.log_stats_with(&samples);
            // `ZoneManager.LogAllZonesData` follows `LogSpeciesInfo` in the same `DataLogger` tick.
            self.zones.log_all();
            self.apply_species_merges();
        }
    }

    /// Counts every species' members again from the live bibites and eggs.
    /// `Species.count = bibites.Count + eggs.Count` (Species.cs:81): a bibite leaves its species when it dies
    /// (`BibiteBody.Die`), and an egg is a member from `StartHatch` until it hatches or aborts. The game's count is
    /// always right; here the counts are kept at the tick boundary, so a world that was just loaded (or a panel that
    /// opens while the world is paused) asks for them first.
    pub fn reconcile_species_counts(&mut self) {
        if self.threads > 1 {
            self.ensure_sensing_pool();
        }
        let mut live: Vec<crate::ids::SpeciesId> = Vec::new();
        self.bibites.refresh_summaries();
        self.bibites.filter_map_dense_summaries_into(
            self.executor(),
            &mut live,
            |_, summary, _, _| {
                (summary.bits & SlotSummary::HAS_SPECIES != 0)
                    .then(|| crate::ids::SpeciesId::new(summary.species))
            },
        );
        #[cfg(test)]
        assert_eq!(
            live,
            self.bibites
                .iter()
                .filter(|(_, record)| !record.body.dead)
                .filter_map(|(_, record)| record.meta.species)
                .collect::<Vec<_>>(),
            "the parallel species recount differs from the plain one"
        );
        for id in self.eggs.ids() {
            if let Some(egg) = self.eggs.get(id)
                && !egg.hatch.aborting
                && let Some(species) = egg.meta.species
            {
                live.push(species);
            }
        }
        // Count the members of each species first: the registry finds a species by a linear search through every species ever
        // recorded, which is too much to ask of every bibite in every tick once there are hundreds of species.
        #[cfg(test)]
        let reference = {
            let mut reference = self.species.clone();
            reference.reconcile_counts(live.iter().copied());
            reference
        };
        let mut by_id: Vec<u32> = Vec::new();
        let mut wild: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
        let mut present: Vec<crate::ids::SpeciesId> = Vec::new();
        let limit = live.len().saturating_mul(4).saturating_add(4096);
        for species in &live {
            let at = species.value() as usize;
            if at < limit {
                if at >= by_id.len() {
                    by_id.resize(at + 1, 0);
                }
                by_id[at] += 1;
                if by_id[at] == 1 {
                    present.push(*species);
                }
            } else {
                let members = wild.entry(species.value()).or_default();
                *members += 1;
                if *members == 1 {
                    present.push(*species);
                }
            }
        }
        // Only the species that have (or just had) members are visited: a world that ran for hours holds thousands of extinct ones.
        self.species.reconcile_counts_sparse(&present, |species| {
            let at = species.value() as usize;
            if at < by_id.len() {
                by_id[at]
            } else {
                wild.get(&species.value()).copied().unwrap_or(0)
            }
        });
        #[cfg(test)]
        assert_eq!(
            self.species
                .records()
                .iter()
                .map(|record| record.stats.count)
                .collect::<Vec<_>>(),
            reference
                .records()
                .iter()
                .map(|record| record.stats.count)
                .collect::<Vec<_>>(),
            "the recount by species differs from the recount by member"
        );
    }

    /// `new SpeciesDataPoint(species)` of every species that has members, as they are now (what the lineage mesh's
    /// "now" rungs are made of).
    #[must_use]
    pub fn species_points_now(
        &self,
    ) -> Vec<(crate::ids::SpeciesId, crate::species_log::SpeciesDataPoint)> {
        self.species_samples_of(None)
    }

    /// `new SpeciesDataPoint(species)` of every species that has members: the bibites' `totalEnergy` and the
    /// eggs' energy, and where they are.
    pub(super) fn species_samples(
        &self,
    ) -> Vec<(crate::ids::SpeciesId, crate::species_log::SpeciesDataPoint)> {
        self.species_samples_of(None)
    }

    /// `new SpeciesDataPoint(species)`: the point of species `id` as it is now (the Position tab's "Now"); a
    /// species without members gives the empty point.
    #[must_use]
    pub fn species_point_now(
        &self,
        id: crate::ids::SpeciesId,
    ) -> crate::species_log::SpeciesDataPoint {
        self.species_samples_of(Some(id))
            .into_iter()
            .next()
            .map(|(_, point)| point)
            .unwrap_or_default()
    }

    /// The samples of every species, or of the one `only` names.
    pub(super) fn species_samples_of(
        &self,
        only: Option<crate::ids::SpeciesId>,
    ) -> Vec<(crate::ids::SpeciesId, crate::species_log::SpeciesDataPoint)> {
        use crate::species_log::{SpeciesDataPoint, SpeciesMember};
        type Members = (Vec<SpeciesMember>, Vec<SpeciesMember>);
        let fat_density = self.settings.materials.fat.energy_density;
        let mut members: std::collections::BTreeMap<crate::ids::SpeciesId, Members> =
            std::collections::BTreeMap::new();
        for (_, record, motion) in self.bibites.iter_with_motion() {
            if record.body.dead {
                continue;
            }
            let Some(species) = record.meta.species else {
                continue;
            };
            if only.is_some_and(|only| only != species) {
                continue;
            }
            let extra = record.fat.amount * fat_density
                + record.egg_layer.progress * record.egg_layer.egg_energy;
            members.entry(species).or_default().0.push(SpeciesMember {
                energy: record.body.total_energy(extra),
                pos: [motion.pos.x, motion.pos.y],
            });
        }
        for id in self.eggs.ids() {
            let Some(egg) = self.eggs.get(id) else {
                continue;
            };
            if egg.hatch.aborting {
                continue;
            }
            let Some(species) = egg.meta.species else {
                continue;
            };
            if only.is_some_and(|only| only != species) {
                continue;
            }
            members.entry(species).or_default().1.push(SpeciesMember {
                energy: egg.hatch.energy,
                pos: [egg.pos.x, egg.pos.y],
            });
        }
        members
            .into_iter()
            .map(|(id, (bibites, eggs))| (id, SpeciesDataPoint::from_members(&bibites, &eggs)))
            .collect()
    }

    /// `PruneSpeciesFromTree` hands the bibites and the eggs of a pruned species to the one it was merged into.
    pub(super) fn apply_species_merges(&mut self) {
        for (removed, survivor) in self.species.take_merges() {
            let bibites: Vec<_> = self.bibites.ids().collect();
            for id in bibites {
                if let Some(record) = self.bibites.get_mut(id)
                    && record.meta.species == Some(removed)
                {
                    record.meta.species = Some(survivor);
                }
            }
            let eggs: Vec<_> = self.eggs.ids().collect();
            for id in eggs {
                if let Some(egg) = self.eggs.get_mut(id)
                    && egg.meta.species == Some(removed)
                {
                    egg.meta.species = Some(survivor);
                }
            }
        }
    }

    /// `SpeciesInfoPanel.ActuallyPruneSpecies`: `PruneSpeciesFromTree` on a species, whose members go to the
    /// species it was merged into. Returns that species (the species itself when it has too many points to
    /// be pruned).
    pub fn prune_species(&mut self, id: crate::ids::SpeciesId) -> Option<crate::ids::SpeciesId> {
        let survivor = self.species.prune_from_tree(id, None);
        self.apply_species_merges();
        survivor
    }

    /// `GlobalLineageManager.LoadStateBin`: the species logs of the loaded `data.bin`, for the species the
    /// save lists (the block exists from game version 0.6.0a15 on; an older file keeps empty logs).
    pub(super) fn load_species_logs(&mut self) {
        if !crate::data_bin::has_species_block(&self.scenario_version) {
            return;
        }
        let Some(blocks) = crate::data_bin::split_blocks(&self.data_bin) else {
            return;
        };
        let Some(block) = blocks.get(crate::data_bin::SPECIES_BLOCK) else {
            return;
        };
        let size = self.bounds.sim_size();
        let mut loaded = Vec::new();
        for (id, payload) in crate::data_bin::species_entries(block) {
            let Ok(id) = u32::try_from(id) else {
                continue;
            };
            let species = crate::ids::SpeciesId::new(id);
            if self.species.get(species).is_none() {
                continue;
            }
            if let Ok(log) = crate::species_log::SpeciesLog::load_state_bin(payload, size, false) {
                loaded.push((species, log));
            }
        }
        for (species, log) in loaded {
            self.species.set_log(species, log);
        }
        self.species.raise_max_energy_from_history();
    }

    /// `DataLogger.LoadStateBin` and `BibiteTracker.LoadStateBin`: the Graphs history of the loaded `data.bin` (from game version
    /// 0.6.0a9 on; an older file keeps an empty history), with the births and deaths the tracker had counted since the last point.
    pub(super) fn load_logger_blocks(&mut self) {
        if !crate::data_bin::has_logger_history(&self.scenario_version) {
            return;
        }
        let Some(blocks) = crate::data_bin::split_blocks(&self.data_bin) else {
            return;
        };
        let blocks: Vec<Vec<u8>> = blocks.into_iter().map(<[u8]>::to_vec).collect();
        if let Some(block) = blocks.get(crate::data_bin::LOGGER_BLOCK) {
            self.data_logger.load_state_bin(block);
        }
        if let Some(block) = blocks.get(crate::data_bin::TRACKER_BLOCK)
            && let Some((births, deaths)) = self.data_logger.load_tracker_bin(block)
        {
            self.data_logger.hatches_since_log = u32::try_from(births).unwrap_or(0);
            self.data_logger.deaths_since_log = u32::try_from(deaths).unwrap_or(0);
        }
    }

    /// `ZoneManager.LoadStateBin`: the zone logs of the loaded `data.bin`, matched with the zones by their
    /// ids (the block exists from game version 0.6.0a10 on; an older file keeps empty logs).
    pub(super) fn load_zone_logs(&mut self) {
        if !crate::data_bin::has_zone_block(&self.scenario_version) {
            return;
        }
        let Some(blocks) = crate::data_bin::split_blocks(&self.data_bin) else {
            return;
        };
        let Some(block) = blocks.get(crate::data_bin::ZONE_BLOCK) else {
            return;
        };
        let mut loaded = Vec::new();
        for (id, payload) in crate::data_bin::zone_entries(block) {
            let Ok(id) = u32::try_from(id) else {
                continue;
            };
            let Some(index) = self
                .zones
                .zones
                .iter()
                .position(|zone| zone.config.runtime_zone_id() == id)
            else {
                continue;
            };
            if let Ok(log) = crate::zone_log::ZoneLog::load_state_bin(payload) {
                loaded.push((index, log));
            }
        }
        for (index, log) in loaded {
            self.zones.zones[index].log = log;
        }
    }

    /// The species block of the `data.bin` a save carries, written afresh from the logs.
    pub(super) fn species_block_for_save(&self, loaded: Option<&[&[u8]]>) -> Vec<u8> {
        let size = self.bounds.sim_size();
        // A log that has not changed since it was loaded is written back as the game wrote it (saving
        // rounds the positions, so a rewrite of an untouched log would drift by a unit).
        let originals: std::collections::HashMap<i64, &[u8]> = loaded
            .and_then(|blocks| blocks.get(crate::data_bin::SPECIES_BLOCK).copied())
            .map(|block| {
                crate::data_bin::species_entries(block)
                    .into_iter()
                    .collect()
            })
            .unwrap_or_default();
        let entries: Vec<(i64, Vec<u8>)> = self
            .species
            .records()
            .iter()
            .map(|record| {
                let id = i64::from(record.id.value());
                let untouched = originals.get(&id).filter(|bytes| {
                    crate::species_log::SpeciesLog::load_state_bin(bytes, size, false)
                        .is_ok_and(|loaded| loaded == record.stats.log)
                });
                let payload = untouched.map_or_else(
                    || record.stats.log.save_state_bin(size),
                    |bytes| bytes.to_vec(),
                );
                (id, payload)
            })
            .collect();
        crate::data_bin::species_block(&entries)
    }

    /// The zone block of the `data.bin` a save carries: every zone's log in zone order (the game writes the
    /// bytes it loaded back for a log that has not changed).
    pub(super) fn zone_block_for_save(&self, loaded: Option<&[&[u8]]>) -> Vec<u8> {
        let originals: std::collections::HashMap<i32, &[u8]> = loaded
            .and_then(|blocks| blocks.get(crate::data_bin::ZONE_BLOCK).copied())
            .map(|block| crate::data_bin::zone_entries(block).into_iter().collect())
            .unwrap_or_default();
        let entries: Vec<(i32, Vec<u8>)> = self
            .zones
            .zones
            .iter()
            .map(|zone| {
                let id = zone.config.runtime_zone_id() as i32;
                let untouched = originals.get(&id).filter(|bytes| {
                    crate::zone_log::ZoneLog::load_state_bin(bytes)
                        .is_ok_and(|loaded| loaded == zone.log)
                });
                let payload =
                    untouched.map_or_else(|| zone.log.save_state_bin(), |bytes| bytes.to_vec());
                (id, payload)
            })
            .collect();
        crate::data_bin::zone_block(&entries)
    }

    /// The `data.bin` a save carries: the game's whole stack (Graphs, tracker, species and zone blocks) written afresh from
    /// the logs, or (a world that was not loaded from a game save) a blank history around those blocks once a
    /// species or a zone has been logged.
    pub(super) fn data_bin_for_save(&self) -> Vec<u8> {
        let loaded = crate::data_bin::split_blocks(&self.data_bin);
        let species = self.species_block_for_save(loaded.as_deref());
        let zones = self.zone_block_for_save(loaded.as_deref());
        // The Graphs history and the tracker, written afresh from the logger.
        let mut logger = self.data_logger.clone();
        let births = i32::try_from(logger.hatches_since_log).unwrap_or(i32::MAX);
        let deaths = i32::try_from(logger.deaths_since_log).unwrap_or(i32::MAX);
        let logger_block = logger.save_state_bin();
        let tracker_block = logger.save_tracker_bin(births, deaths);
        if let Some(blocks) = loaded.as_ref().filter(|blocks| !blocks.is_empty()) {
            // The game writes its whole stack from the live state whatever version the save was loaded from; blocks past
            // the four the core writes (a stack the core does not know) are kept as loaded.
            let mut stack: Vec<&[u8]> = vec![&logger_block, &tracker_block, &species, &zones];
            stack.extend(blocks.iter().skip(stack.len()).copied());
            return crate::data_bin::join_blocks(&stack);
        }
        if !self.data_bin.is_empty() {
            // Not a stack the core can frame: written back untouched rather than lost.
            return self.data_bin.clone();
        }
        let logged = self.data_logger.has_history()
            || self
                .species
                .records()
                .iter()
                .any(|record| record.stats.log.total_index_of_apparition() >= 0)
            || self
                .zones
                .zones
                .iter()
                .any(|zone| zone.log.total_index_of_apparition() >= 0);
        if logged {
            crate::data_bin::assemble(&logger_block, &tracker_block, &species, &zones)
        } else {
            Vec::new()
        }
    }

    /// Reconciles every spatial-hash class with its store.
    pub fn sync_all_hashes(&mut self) {
        self.sync_bibite_hash();
        self.sync_pellet_hash();
        self.sync_egg_hash();
        self.sync_pheromone_hash();
    }

    /// Removes spatial-hash pellet entries whose pellets are no longer live and
    /// updates moved pellet poses/radii.
    ///
    /// Only the pellets the store marked since the last sync (spawned, moved, resized or gone) are visited, in the order
    /// the full pass would have reached them; the full pass does nothing to the others. In tests every sync is checked
    /// against the full pass on a copy of the hash (the whole structure, down to the order inside every cell).
    pub fn sync_pellet_hash(&mut self) {
        let mut dirty = std::mem::take(&mut self.pellet_dirty_scratch);
        self.pellets.take_hash_dirty(&mut dirty);
        #[cfg(test)]
        let expected = (self.pellets.len() <= 20_000).then(|| {
            let mut hash = self.hash.clone();
            full_pellet_hash_sync(&mut hash, &self.pellets);
            hash
        });
        // Fast-path: live pellets that stayed in the same spatial cell can be updated in place
        // (order-independent, zero sorting). Only removed, newly inserted, or cell-crossing pellets
        // need the deterministic two-sort path below.
        let mut remaining = 0usize;
        for i in 0..dirty.len() {
            let slot = dirty[i];
            if let Some((id, pos, radius)) = self.pellets.hash_entry(slot as usize)
                && self
                    .hash
                    .update_if_same_cell(id.handle(), SpatialClass::Pellet, pos, radius)
            {
                continue;
            }
            dirty[remaining] = slot;
            remaining += 1;
        }
        dirty.truncate(remaining);
        if !dirty.is_empty() {
            // What `retain` removes: the entries of pellets that are gone, in slot order.
            dirty.sort_unstable();
            for &slot in &dirty {
                if let Some(handle) = self
                    .hash
                    .handle_at_slot(SpatialClass::Pellet, slot as usize)
                    && self.pellets.get(PelletId::from_handle(handle)).is_none()
                {
                    self.hash.remove(handle, SpatialClass::Pellet);
                }
            }
            // What the full pass does to the others: the live ones, in dense order.
            dirty.retain(|&slot| self.pellets.dense_position(slot as usize).is_some());
            dirty.sort_unstable_by_key(|&slot| self.pellets.dense_position(slot as usize));
            for &slot in &dirty {
                if let Some((id, pos, radius)) = self.pellets.hash_entry(slot as usize) {
                    self.hash
                        .update(id.handle(), SpatialClass::Pellet, pos, radius);
                }
            }
        }
        dirty.clear();
        self.pellet_dirty_scratch = dirty;
        #[cfg(test)]
        if let Some(expected) = expected {
            assert!(
                self.hash.same_as(&expected),
                "the incremental pellet hash sync differs from the full pass"
            );
        }
    }

    /// [`Self::sync_pellet_hash`] over every pellet (after the hash was rebuilt or replaced).
    pub fn sync_pellet_hash_full(&mut self) {
        full_pellet_hash_sync(&mut self.hash, &self.pellets);
        self.pellets.clear_hash_dirty();
    }

    /// Removes spatial-hash egg entries whose eggs are gone and updates poses.
    pub fn sync_egg_hash(&mut self) {
        let eggs = &self.eggs;
        self.hash.retain(SpatialClass::Egg, |handle| {
            eggs.get(EggId::from_handle(handle)).is_some()
        });
        for id in eggs.ids() {
            if let Some(egg) = eggs.get(id) {
                self.hash
                    .update(id.handle(), SpatialClass::Egg, egg.pos, EGG_HASH_RADIUS);
            }
        }
    }

    /// Explicit census: shade-culls out-of-bounds pellets and recounts zone
    /// biomass (called on save/sim-size change and by `World::census_and_cull`).
    pub fn census_and_cull(&mut self) -> usize {
        let mut culled = 0;
        self.pellet_ids_scratch.clear();
        self.pellet_ids_scratch.extend(self.pellets.ids());
        for index in 0..self.pellet_ids_scratch.len() {
            let id = self.pellet_ids_scratch[index];
            let Some(view) = self.pellets.get(id) else {
                continue;
            };
            if view.held {
                continue;
            }
            if self.bounds.pellet_out_of_bounds(view.pos) {
                let energy = f64::from(self.pellets.energy(id).unwrap_or(0.0));
                match self.pellets.material(id) {
                    Some(crate::pellet::MaterialKind::Meat) => {
                        self.accounting.culled_meat_energy += energy;
                    }
                    _ => self.accounting.culled_plant_energy += energy,
                }
                self.pellets.remove(id);
                culled += 1;
            }
        }
        let executor = crate::sim::ParallelExecutor::new(self.sensing_pool.as_ref());
        self.zones
            .recount_all_with(&self.pellets, executor, self.active_gates.scans);
        self.sync_pellet_hash();
        culled
    }

    /// Phase 4: zone movement + production/recycling/recount (spec §1.4–§1.7).
    pub fn step_zones(&mut self, dt: f32) -> ZoneUpdateReport {
        self.zones.update_movement(dt);
        let safe_radius = self
            .tools
            .red_death
            .enabled
            .then_some(self.tools.red_death.safe_radius);
        let executor = crate::sim::ParallelExecutor::new(self.sensing_pool.as_ref());
        let report = self.zones.update_phase_with(
            dt,
            &mut self.pellets,
            &mut self.hash,
            safe_radius,
            executor,
            self.active_gates.scans,
        );
        self.accounting.produced_plant_energy += report.produced_plant_energy;
        self.accounting.produced_meat_energy += report.produced_meat_energy;
        self.accounting.recycled_plant_energy += report.recycled_plant_energy;
        self.accounting.recycled_meat_energy += report.recycled_meat_energy;
        report
    }

    /// Phase 3 + pheromone-tower part of phase 7: snaps attached towers to their
    /// zones and keeps each pheromone tower's persistent spot alive at the
    /// tower position (spec §6.3/§9.2).
    ///
    /// Rad dosing (phase 9), Red Death damage (phase 10) and colour killers
    /// (phase 11) need the body store; their data collection lives in
    /// [`Self::collect_rad_doses`] / [`Self::collect_color_kills`] and is wired
    /// into the tick in W4 once B2 lands.
    pub fn step_tools(&mut self, _dt: f32) {
        self.tools.snap_attached(&self.zones);
        let update = self
            .tools
            .step_phero_towers(&self.zones, &mut self.pheromones);
        // Remove old entries first: the store may reuse the same slot for the
        // replacement spot, and the hash keys entries by (slot, generation).
        for &spot in update.removed {
            self.hash.remove(spot.handle(), SpatialClass::Pheromone);
        }
        for &(spot, pos) in update.added {
            self.hash.insert(
                spot.handle(),
                SpatialClass::Pheromone,
                pos,
                pheromone_spot_radius(true),
            );
        }
    }

    /// Spawns one user-placed pellet from an explicit amount in u²
    /// (`SpawnPelletOfMatter(amount=...)` path). Energy is derived from the
    /// material table and booked as produced.
    pub fn spawn_pellet_with_amount(
        &mut self,
        material: MaterialKind,
        pos: Vec2,
        amount: f32,
    ) -> Option<PelletId> {
        if !amount.is_finite() || amount <= 0.0 {
            return None;
        }
        let id = self.spawn_pellet(PelletSpawn::new(material, amount, pos))?;
        let energy = self.pellets.energy(id).unwrap_or(0.0) as f64;
        match material {
            MaterialKind::Meat => self.accounting.produced_meat_energy += energy,
            _ => self.accounting.produced_plant_energy += energy,
        }
        Some(id)
    }

    /// Spawns one user-placed pellet (`PelletPlacer` single click). Routes the
    /// energy through the world's production ledger and registers the hash.
    pub fn spawn_pellet_with_energy(
        &mut self,
        material: MaterialKind,
        pos: Vec2,
        energy: f32,
    ) -> Option<PelletId> {
        let id = self.pellets.spawn_with_energy(material, energy, pos)?;
        self.register_pellet(id);
        let actual = self.pellets.energy(id).unwrap_or(0.0) as f64;
        match material {
            MaterialKind::Meat => self.accounting.produced_meat_energy += actual,
            _ => self.accounting.produced_plant_energy += actual,
        }
        Some(id)
    }

    /// User-placed pellet pile (`PelletPlacer` multi-pellet mode): `count`
    /// pellets with `energy ±25%` scattered uniformly inside `pile_radius`.
    ///
    /// `count` is bounded to 1..=1000 to keep a viewer action from allocating an
    /// unbounded pile; the game UI exposes 1..=10.
    pub fn spawn_pellet_pile(
        &mut self,
        material: MaterialKind,
        pos: Vec2,
        count: usize,
        energy_per_pellet: f32,
        pile_radius: f32,
    ) -> Vec<PelletId> {
        if !energy_per_pellet.is_finite()
            || energy_per_pellet <= 0.0
            || !pile_radius.is_finite()
            || pile_radius < 0.0
        {
            return Vec::new();
        }
        let count = count.min(1000);
        let mut ids = Vec::with_capacity(count);
        for _ in 0..count {
            let offset = random_inside_unit_circle(&mut self.rng) * pile_radius;
            let factor = self.rng.f32_range(0.75, 1.25);
            if let Some(id) =
                self.spawn_pellet_with_energy(material, pos + offset, energy_per_pellet * factor)
            {
                ids.push(id);
            }
        }
        ids
    }

    /// Pile radius of the pellet placer (`PelletPlacer.PlacementEvent`):
    /// `sqrt(2 * count * amountOfEnergy(E) / pi)` with
    /// `E = scenario.pelletEnergy * size_factor`.
    #[must_use]
    pub fn pellet_placer_pile_radius(
        &self,
        material: MaterialKind,
        count: usize,
        size_factor: f32,
    ) -> f32 {
        let energy = self.settings.scenario.pellet_energy * size_factor;
        let amount = self
            .pellets
            .materials()
            .get(material)
            .amount_of_energy(energy);
        (2.0 * count as f32 * amount / std::f32::consts::PI)
            .max(0.0)
            .sqrt()
    }

    /// `PelletPlacer.PlacementEvent` (cs:131-150): one pellet lands exactly on
    /// the click; several are scattered inside the pile radius. Each pellet's
    /// energy is `pelletEnergy * size_factor * U(0.75, 1.25)`.
    pub fn place_pellets_like_game(
        &mut self,
        material: MaterialKind,
        pos: Vec2,
        count: usize,
        size_factor: f32,
    ) -> Vec<PelletId> {
        let energy = self.settings.scenario.pellet_energy * size_factor;
        if !energy.is_finite() || energy <= 0.0 {
            return Vec::new();
        }
        let count = count.clamp(1, 10);
        let pile = self.pellet_placer_pile_radius(material, count, size_factor);
        let mut ids = Vec::with_capacity(count);
        for _ in 0..count {
            let at = if count <= 1 {
                pos
            } else {
                pos + random_inside_unit_circle(&mut self.rng) * pile
            };
            let jitter = self.rng.f32_range(0.75, 1.25);
            if let Some(id) = self.spawn_pellet_with_energy(material, at, energy * jitter) {
                ids.push(id);
            }
        }
        ids
    }

    /// Places a rad tower at `pos` (viewer tool action), optionally attached to
    /// a zone so it follows that zone. Returns the new tool's id.
    pub fn place_rad_tower_at(&mut self, pos: Vec2, attached_zone: Option<ZoneId>) -> ToolId {
        let save_id = self.tools.next_save_id();
        let mut tower = RadTower::new(save_id, pos, self.bounds.sim_size());
        tower.base.attached_zone = attached_zone;
        let id = self.tools.add_rad_tower(tower);
        self.tools.snap_attached(&self.zones);
        id
    }

    /// Places a pheromone tower at `pos` (viewer tool action); creates its
    /// persistent pheromone spot immediately.
    pub fn place_phero_tower_at(&mut self, pos: Vec2, attached_zone: Option<ZoneId>) -> ToolId {
        let save_id = self.tools.next_save_id();
        let mut tower = PheroTower::new(save_id, pos);
        tower.base.attached_zone = attached_zone;
        let id = self.tools.add_phero_tower(tower);
        self.step_tools(0.0);
        id
    }

    /// Places a colour killer at `pos` (viewer tool action).
    pub fn place_color_killer_at(&mut self, pos: Vec2, attached_zone: Option<ZoneId>) -> ToolId {
        let save_id = self.tools.next_save_id();
        let mut killer = ColorKiller::new(save_id, pos);
        killer.base.attached_zone = attached_zone;
        let id = self.tools.add_color_killer(killer);
        self.tools.snap_attached(&self.zones);
        id
    }

    /// Typed rad-tower property setter (`RadTowerPanel`: count, intensity,
    /// radius, taper). Radius is clamped to the game's `[10, simSize/2]`.
    pub fn set_rad_tower_params(
        &mut self,
        id: ToolId,
        count_rate: f32,
        intensity_rate: f32,
        radius: f32,
        taper: f32,
    ) -> bool {
        let sim_size = self.bounds.sim_size();
        let Some(crate::tools::Tool::Rad(tower)) = self.tools.get_mut(id) else {
            return false;
        };
        if !count_rate.is_finite() || !intensity_rate.is_finite() || !taper.is_finite() {
            return false;
        }
        tower.count_rate = count_rate.max(0.0);
        tower.intensity_rate = intensity_rate.max(0.0);
        tower.radius = radius;
        tower.taper = taper;
        tower.clamp_radius(sim_size);
        true
    }

    /// Typed pheromone-tower property setter (`PheroTowerPanel`: RGB strengths
    /// + heading in radians).
    pub fn set_phero_tower_params(
        &mut self,
        id: ToolId,
        strengths: [f32; 3],
        heading: f32,
    ) -> bool {
        let Some(crate::tools::Tool::Phero(tower)) = self.tools.get_mut(id) else {
            return false;
        };
        if strengths.iter().any(|value| !value.is_finite()) || !heading.is_finite() {
            return false;
        }
        tower.red = strengths[0].max(0.0);
        tower.green = strengths[1].max(0.0);
        tower.blue = strengths[2].max(0.0);
        tower.heading = heading;
        true
    }

    /// Typed colour-killer property setter (`ColorKillerPanel`: hue, tolerance,
    /// body/eye mode, any/most selection, radius, period).
    // One argument per ColorKillerPanel control; a parameter struct would only
    // mirror the UI form one-for-one, so keep the narrow allow.
    #[allow(clippy::too_many_arguments)]
    pub fn set_color_killer_params(
        &mut self,
        id: ToolId,
        hue: f32,
        tolerance: f32,
        body_or_eye: bool,
        any_or_most: bool,
        radius: f32,
        period: f32,
    ) -> bool {
        let Some(crate::tools::Tool::Killer(killer)) = self.tools.get_mut(id) else {
            return false;
        };
        if !hue.is_finite()
            || !tolerance.is_finite()
            || !radius.is_finite()
            || !period.is_finite()
            || radius < 0.0
            || period <= 0.0
        {
            return false;
        }
        killer.hue = hue.rem_euclid(1.0);
        killer.tolerance = tolerance.max(0.0);
        killer.body_or_eye = body_or_eye;
        killer.any_or_most = any_or_most;
        killer.radius = radius;
        killer.period = period;
        true
    }

    /// Deletes a placed tool (viewer destroy action), removing a pheromone
    /// tower's spot/hash entry as well. Later `ToolId`s shift down by one.
    pub fn remove_tool(&mut self, id: ToolId) -> bool {
        if let Some(crate::tools::Tool::Phero(tower)) = self.tools.get(id) {
            if let Some(spot) = tower.spot {
                self.hash.remove(spot.handle(), SpatialClass::Pheromone);
                self.pheromones.remove(spot);
            }
        }
        self.tools.remove_tool(id).is_some()
    }

    /// Moves a placed tool (`DraggableObject.OnMouseDrag` on a tower or colour killer, which have
    /// no rigid body: the transform jumps to the cursor). A tool that follows a zone cannot be
    /// moved, since `FixedUpdate` puts it back on the zone every tick. A pheromone tower's spot
    /// follows at once. Returns whether the tool moved.
    pub fn set_tool_position(&mut self, id: ToolId, pos: Vec2) -> bool {
        if !pos.x.is_finite() || !pos.y.is_finite() {
            return false;
        }
        let Some(tool) = self.tools.get_mut(id) else {
            return false;
        };
        let base = tool.base_mut();
        if base.attached_zone.is_some() {
            return false;
        }
        base.pos = pos;
        if matches!(self.tools.get(id), Some(crate::tools::Tool::Phero(_))) {
            self.step_tools(0.0);
        }
        true
    }

    /// Sets (or clears) a tower's attached zone and snaps it immediately.
    pub fn set_tool_attached_zone(&mut self, id: ToolId, zone: Option<ZoneId>) -> bool {
        let Some(tool) = self.tools.get_mut(id) else {
            return false;
        };
        tool.base_mut().attached_zone = zone;
        self.tools.snap_attached(&self.zones);
        // A pheromone tower's persistent spot follows its position; recreate it
        // immediately so the viewer sees the move before the next tick.
        if matches!(self.tools.get(id), Some(crate::tools::Tool::Phero(_))) {
            self.step_tools(0.0);
        }
        true
    }

    /// Adds a live zone (`ZonesEditorPanel.AddZone`): validates settings and adds a new zone with a fresh per-zone RNG stream; it goes after
    /// the other explicit zones and in front of the groups' zones (`ScenarioSettings.UpdateAllZonesList`). The new zone owns no pellets yet;
    /// target/attached references use scenario file ids as usual.
    pub fn add_zone(&mut self, settings: settings::ZoneSettings) -> Result<ZoneId> {
        settings.validate()?;
        let config = crate::zone::ZoneConfig::from_settings(&settings);
        let at = self.zones.explicit_count();
        if at == self.zones.zones.len() {
            // Nothing comes after it: the zones keep their ids.
            let id = self.zones.add_zone(config);
            self.refresh_zone_circles();
            return Ok(id);
        }
        self.splice_zones(at..at, vec![config], None);
        self.zones
            .zone_id_at(at)
            .ok_or_else(|| Error::invalid_data("zone not added"))
    }

    /// Replaces the zones at `range` by `configs` (which belong to group `group`, `None`: explicit) and brings everything that refers to
    /// zones along: the pellets the zones that stay own, the towers attached to them, the spawn rows limited to one and the targets of the
    /// groups' templates. The removed zones' pellets are destroyed. Returns how many pellets went and where each old zone is now.
    pub(super) fn splice_zones(
        &mut self,
        range: core::ops::Range<usize>,
        configs: Vec<crate::zone::ZoneConfig>,
        group: Option<u32>,
    ) -> (usize, Vec<Option<usize>>) {
        let old_ids: Vec<ZoneId> = (0..self.zones.zones.len())
            .filter_map(|index| self.zones.zone_id_at(index))
            .collect();
        let old_files: Vec<u32> = self
            .zones
            .zones
            .iter()
            .map(|zone| zone.config.runtime_zone_id())
            .collect();
        let (removed, mapping) = self.zones.splice_zones(range, configs, group);
        let mut destroyed = 0usize;
        for zone in removed {
            for pellet in zone.owned_pellets {
                if self.pellets.contains(pellet) {
                    self.despawn_pellet(pellet);
                    destroyed += 1;
                }
            }
        }
        // The zones that stayed have new handles: their pellets own them again.
        for new in mapping.iter().flatten().copied() {
            let Some(id) = self.zones.zone_id_at(new) else {
                continue;
            };
            for pellet in self.zones.zones[new].owned_pellets.clone() {
                self.pellets.set_owner_zone(pellet, Some(id));
            }
        }
        for tool in self.tools.tools_mut() {
            let base = tool.base_mut();
            base.attached_zone = base.attached_zone.and_then(|old| {
                let old_index = old_ids.iter().position(|candidate| *candidate == old)?;
                let new_index = mapping[old_index]?;
                self.zones.zone_id_at(new_index)
            });
        }
        let renumber = |file: u32| -> Option<u32> {
            let old_index = old_files.iter().position(|candidate| *candidate == file)?;
            mapping[old_index].map(|index| index as u32)
        };
        for row in &mut self.bibite_spawns {
            row.spawn_zone = row.spawn_zone.and_then(renumber);
        }
        for group in &mut self.zone_groups {
            group.template.target = group.template.target.and_then(renumber);
        }
        self.refresh_zone_circles();
        (destroyed, mapping)
    }

    /// `ZoneGroupSettings.GenerateZones`: the group's zones go and `count` new ones, copies of its template named `<group>_<i>`, appear
    /// at random places. Returns where each zone of the old list is now (the removed ones: `None`).
    pub fn generate_zone_group(&mut self, group: usize) -> Result<Vec<Option<usize>>> {
        let Some(settings) = self.zone_groups.get(group) else {
            return Err(Error::invalid_data("unknown zone group"));
        };
        let sim_size = self.bounds.sim_size();
        let count = settings.count(sim_size) as usize;
        let template = settings.template.clone();
        let name = settings.name.clone();
        let mut configs = Vec::with_capacity(count);
        for index in 0..count {
            let mut config = crate::zone::ZoneConfig::from_settings(&template);
            config.name = format!("{name}_{index}");
            config.randomize_position(&mut self.rng, sim_size);
            configs.push(config);
        }
        let (start, len) = self.zones.group_span(group as u32);
        let (_, mapping) = self.splice_zones(start..start + len, configs, Some(group as u32));
        Ok(mapping)
    }

    /// `ZonesEditorPanel.AddZoneGroup`: a new group (its zones generated at once) joins the others. Returns its index.
    pub fn add_zone_group(&mut self, mut group: settings::ZoneGroupSettings) -> Result<usize> {
        group.validate()?;
        group.zones.clear();
        // (The handle that shows the group makes its two ways of counting agree at once.)
        group.align_count_types(self.bounds.sim_size());
        self.zone_groups.push(group);
        let index = self.zone_groups.len() - 1;
        self.generate_zone_group(index)?;
        Ok(index)
    }

    /// `ZonesEditorPanel.GroupDeleted`: the group and its zones go (the zones' pellets with them). Returns where each zone of the old list
    /// is now.
    pub fn remove_zone_group(&mut self, group: usize) -> Result<Vec<Option<usize>>> {
        if group >= self.zone_groups.len() {
            return Err(Error::invalid_data("unknown zone group"));
        }
        let (start, len) = self.zones.group_span(group as u32);
        let (_, mapping) = self.splice_zones(start..start + len, Vec::new(), None);
        self.zone_groups.remove(group);
        for zone in &mut self.zones.zones {
            if let Some(owner) = zone.group
                && owner as usize > group
            {
                zone.group = Some(owner - 1);
            }
        }
        Ok(mapping)
    }

    /// Edits group `group`'s settings the way the game's handles react to them: a new name renames its zones
    /// (`ZoneGroupSettings.RenameZones`), the two ways of counting stay in step (`AlignCountTypes`) and the zones are generated again when
    /// their number is not the count any more (`ZoneGroupHandle.OnCountChange`), and a changed template goes to every zone of the group
    /// (`ApplyChangesToAllZones`). Returns where each zone of the old list is now when the zones were generated again.
    pub fn edit_zone_group(
        &mut self,
        group: usize,
        edit: impl FnOnce(&mut settings::ZoneGroupSettings),
    ) -> Result<Option<Vec<Option<usize>>>> {
        let Some(before) = self.zone_groups.get(group) else {
            return Err(Error::invalid_data("unknown zone group"));
        };
        let sim_size = self.bounds.sim_size();
        let mut after = before.clone();
        edit(&mut after);
        after.zones.clear();
        after.validate()?;
        after.align_count_types(sim_size);
        let renamed = after.name != before.name;
        let template_changed = after.template != before.template;
        self.zone_groups[group] = after;
        let (start, len) = self.zones.group_span(group as u32);
        let wanted = self.zone_groups[group].count(sim_size) as usize;
        if len != wanted {
            return self.generate_zone_group(group).map(Some);
        }
        if renamed {
            let name = self.zone_groups[group].name.clone();
            for (offset, zone) in self.zones.zones[start..start + len].iter_mut().enumerate() {
                zone.config.name = format!("{name}_{offset}");
            }
        }
        if template_changed {
            self.apply_zone_group_template(group)?;
        }
        Ok(None)
    }

    /// `ZoneGroupSettings.ApplyChangesToAllZones`: every zone of the group takes the template's settings (not its own name or place).
    pub fn apply_zone_group_template(&mut self, group: usize) -> Result<()> {
        let Some(settings) = self.zone_groups.get(group) else {
            return Err(Error::invalid_data("unknown zone group"));
        };
        let template = settings.template.clone();
        let (start, len) = self.zones.group_span(group as u32);
        for index in start..start + len {
            let Some(id) = self.zones.zone_id_at(index) else {
                continue;
            };
            let mut zone = self.zones.zones[index].config.0.clone();
            template.copy_template_into(&mut zone);
            self.apply_zone_settings(id, zone)?;
        }
        Ok(())
    }

    /// Removes a live zone (scenario editor). Its owned pellets are despawned
    /// (booked as removed energy), attached towers are detached or remapped to
    /// the renumbered zone, and spawner rows targeting its file id fall back to
    /// `None` (all zones). All previously returned `ZoneId`s become stale; the
    /// result is the number of destroyed pellets.
    pub fn remove_zone(&mut self, id: ZoneId) -> Result<usize> {
        let Some(index) = self.zones.index_of(id) else {
            return Err(Error::invalid_data("unknown zone id"));
        };
        // (The towers attached to it are detached, the spawn rows limited to it go back to "all zones", the others keep their zone.)
        let (destroyed, _) = self.splice_zones(index..index + 1, Vec::new(), None);
        Ok(destroyed)
    }

    /// Live zone editor apply (Settings/zone panel): replaces an existing
    /// zone's configuration in place, refreshes its derived area/biomass and
    /// snaps attached towers. Adding/removing zones is still deferred (per-zone
    /// RNG streams, owned pellets, tower/spawn-row remapping).
    pub fn apply_zone_settings(
        &mut self,
        id: ZoneId,
        settings: settings::ZoneSettings,
    ) -> Result<()> {
        settings.validate()?;
        let Some(index) = self.zones.zones.iter().position(|zone| zone.id == id) else {
            return Err(Error::invalid_data("unknown zone id"));
        };
        let mut config = crate::zone::ZoneConfig::from_settings(&settings);
        let bounds = self.bounds;
        let globals = self.zones.globals.clone();
        let sim_size = bounds.sim_size();
        config.cap_position(sim_size);
        let old = &self.zones.zones[index].config;
        let moved = old.pos_x != config.pos_x || old.pos_y != config.pos_y;
        self.zones.zones[index].config = config;
        self.zones.zones[index].refresh(&bounds, &globals);
        // A new movement type or target makes the zone follow (or stop following) another one.
        self.zones.resolve_all_targets();
        // New posX / posY put the zone there at once (`Zone.UpdatePosition`) with its followers.
        if moved {
            let config = &self.zones.zones[index].config;
            let pos = Vec2::new(sim_size * config.pos_x, sim_size * config.pos_y);
            self.zones.teleport(index, pos);
        }
        self.refresh_zone_circles();
        self.tools.snap_attached(&self.zones);
        Ok(())
    }

    /// Viewer kill action: marks a live bibite for death (death/meat resolution
    /// happens on the next body tick). Returns `false` for missing/dead/corpse
    /// targets; exploding an already-dead corpse is not yet a core API.
    pub fn kill_bibite(&mut self, id: BibiteId) -> bool {
        let Some(record) = self.bibites.get(id) else {
            return false;
        };
        if record.body.dead || record.body.dying {
            return false;
        }
        self.bibites.kill(id, DeathCause::Hazard);
        true
    }

    /// `UserActions.KillHalfBibites` (cs:29-49): every bibite and every egg
    /// independently has a 50 % chance of dying / being aborted. Returns
    /// `(bibites_killed, eggs_aborted)`.
    pub fn kill_random_half(&mut self) -> (usize, usize) {
        let bibites: Vec<BibiteId> = self.bibites.ids().collect();
        let mut killed = 0;
        for id in bibites {
            if self.rng.f32() < 0.5 && self.kill_bibite(id) {
                killed += 1;
            }
        }
        let eggs: Vec<EggId> = self.eggs.ids().collect();
        let mut aborted = 0;
        for id in eggs {
            if self.rng.f32() < 0.5 && self.abort_egg(id) {
                aborted += 1;
            }
        }
        (killed, aborted)
    }

    /// `UserActions.RemoveHalfPellets` (cs:52-62): every pellet is removed when `Random.value >=
    /// 0.5`, then `ZoneManager.RefreshPelletBiomassCounter` recounts the zones. Returns how many
    /// pellets went.
    pub fn remove_random_half_pellets(&mut self) -> usize {
        let ids: Vec<PelletId> = self.pellets.ids().collect();
        let mut removed = 0;
        for id in ids {
            if self.rng.f32() >= 0.5 {
                self.despawn_pellet(id);
                removed += 1;
            }
        }
        self.census_and_cull();
        removed
    }

    /// `BibiteStatsPanel.KillCurrentBibite` (cs:237-258): a living bibite is
    /// killed, an already dead one is exploded into meat. Returns `false` when
    /// the id is unknown or the bibite is already dying and not yet a corpse.
    pub fn kill_or_explode_bibite(&mut self, id: BibiteId) -> bool {
        let Some(record) = self.bibites.get(id) else {
            return false;
        };
        if !record.body.dead {
            return self.kill_bibite(id);
        }
        self.bibites
            .explode_corpse(id, &mut self.pellets, &mut self.rng, &self.settings)
    }

    /// Viewer egg abort action (`EggHatching.Abort`): sets the hatching abort
    /// flag; the next egg phase removes it and spawns the meat pile. An egg that is
    /// incubating stops first: the egg phase only collects idle eggs flagged
    /// `aborting`, so a hatching one would otherwise carry on and hatch.
    pub fn abort_egg(&mut self, id: EggId) -> bool {
        let Some(egg) = self.eggs.get_mut(id) else {
            return false;
        };
        if egg.hatch.aborting {
            return false;
        }
        egg.hatch.aborting = true;
        egg.hatch.is_hatching = false;
        true
    }

    /// Spawns a bibite from a loaded template path at `pos` (viewer spawn
    /// action). Uses the same species/tag assignment as the scenario spawner.
    pub fn spawn_bibite_by_template_path(
        &mut self,
        path: &str,
        growth: GrowthAtSpawn,
        tagging: Tagging,
        tag: &str,
        pos: Vec2,
    ) -> Result<BibiteId> {
        let template = self
            .template_for_path(path)
            .cloned()
            .ok_or_else(|| Error::invalid_data(format!("unknown template '{path}'")))?;
        self.spawn_bibite_from_template(&template, growth, tagging, tag, pos, RandomizeGenes::No)
    }

    /// Replaces the spawner rows (spawner editor action), validating each row. A row that was there keeps its progress and its species (the game's
    /// `SettingsAdded` / `SettingsRemoved` touch only the row that came or went); a new one starts as `BibiteSpawnInfo`'s constructor does: its species is the one
    /// its template names (founded when there is none yet), and a one-time row starts with its minimum already due.
    pub fn set_bibite_spawns(&mut self, rows: Vec<SpawnRow>) -> Result<()> {
        for row in &rows {
            row.validate()?;
        }
        let old_rows = std::mem::take(&mut self.bibite_spawns);
        let mut old_progress = std::mem::take(&mut self.spawn_progress);
        let mut old_species = std::mem::take(&mut self.spawn_row_species);
        old_progress.resize(old_rows.len(), 0.0);
        old_species.resize(old_rows.len(), None);
        let mut taken = vec![false; old_rows.len()];
        let mut progress = Vec::with_capacity(rows.len());
        let mut species = Vec::with_capacity(rows.len());
        for row in &rows {
            let same = old_rows
                .iter()
                .enumerate()
                .position(|(index, old)| !taken[index] && old == row);
            match same {
                Some(index) => {
                    taken[index] = true;
                    progress.push(old_progress[index]);
                    species.push(old_species[index]);
                }
                None => {
                    progress.push(if row.spawn_type == settings::SpawnType::OneTime {
                        row.minimum as f32 + 0.1
                    } else {
                        0.0
                    });
                    species.push(self.look_up_row_species(row));
                }
            }
        }
        self.bibite_spawns = rows;
        self.spawn_progress = progress;
        self.spawn_row_species = species;
        self.spawner_accumulator = 0.0;
        Ok(())
    }

    /// Appends one spawner row (spawner editor action).
    pub fn add_bibite_spawn(&mut self, row: SpawnRow) -> Result<()> {
        let mut rows = self.bibite_spawns.clone();
        rows.push(row);
        self.set_bibite_spawns(rows)
    }

    /// `BibiteSpawnInfo(settings)`: `FindSpeciesFromTemplate(template, onlyLookUp: true)`, the species the row's template names (founded when no species of that
    /// name is recorded). `None` for a row without a template the world knows.
    pub(super) fn look_up_row_species(&mut self, row: &SpawnRow) -> Option<crate::ids::SpeciesId> {
        let template = self.template_for_path(&row.path).cloned()?;
        Some(self.species.find_species_from_template(
            &template.game_species_name(),
            "",
            &template.genome,
            &template.brain,
            true,
        ))
    }

    /// `SaveSystem.LoadWorld` -> `SimulationManager.ResumeSpawners` -> `BibiteSpawner.StartSpawner`: a loaded world runs its spawner too (a save whose scenario has a default
    /// bibite below its minimum spawns more of it). The rows' templates must be set first ([`World::set_templates`]). Returns the number spawned by the first iteration,
    /// which the coroutine runs at once (`yield return null`).
    pub fn resume_spawner_after_load(&mut self) -> usize {
        if self.bibite_spawns.is_empty() {
            return 0;
        }
        let rows = self.bibite_spawns.clone();
        self.spawn_progress = rows
            .iter()
            .map(|row| {
                if row.spawn_type == settings::SpawnType::OneTime {
                    row.minimum as f32 + 0.1
                } else {
                    0.0
                }
            })
            .collect();
        self.spawn_row_species = rows
            .iter()
            .map(|row| self.look_up_row_species(row))
            .collect();
        self.spawner_accumulator = 0.0;
        self.spawner_iteration(1.0)
    }

    /// Runtime settings apply (global/scenario editor). A structural change that
    /// would invalidate the spatial hash (the simulation size) is rejected;
    /// material/zone-global/decay/spawn-limit fields are rebuilt in-place.
    /// Viewers should recreate the world for a rejected setting.
    ///
    /// The ticks per second take effect from the next tick on, as in the game, where
    /// `TimeController.UpdateFixedDeltaTime` and `NEATBrain.UpdateSimTPS` subscribe to `simTPS`: the clock's tick gets the new length
    /// ([`FixedClock::set_tps`]; the time made so far is kept) and the bibites, whose bodies, brains and physics read the rate from the
    /// settings every tick, follow with it ([`World::set_sim_tps`]).
    pub fn apply_settings(&mut self, mut settings: SimSettings) -> Result<()> {
        settings.sync_rates_from_independents();
        settings.validate()?;
        if settings.independents.simulation_size != self.settings.independents.simulation_size {
            return Err(Error::invalid_data(
                "simulationSize change requires a new world (bounds/hash are prebuilt)",
            ));
        }
        let bounds = self.bounds;
        let globals = ZoneGlobals::from_settings(&settings);
        let mut materials = MaterialTable::default();
        for kind in settings::MaterialKind::ALL {
            let runtime_kind = material_kind_from_settings(kind);
            let material = settings.materials.get(kind);
            *materials.get_mut(runtime_kind) = material_properties_from_settings(material);
        }
        self.zones.globals = globals.clone();
        for zone in &mut self.zones.zones {
            zone.refresh(&bounds, &globals);
        }
        // The pellets that exist follow the decay edits (`SettingsUpdater`: a switched Decay registers them all, a new freshness time moves their timers).
        self.pellets.replace_materials(materials);
        self.pellets.recompute_counts();
        // The tick's length (`sync_rates_from_independents` made the rate positive).
        self.clock.set_tps(settings.sim_tps);
        self.decay_tps = settings.decay_tps.max(1);
        self.decay = DecayThrottle::new(self.decay_tps);
        // `GlobalLineageManager.Awake` subscribes `UpdateEffectiveSpeciesSpan` to both span settings (`SpeciesGeneticSpan.OnChange`,
        // `SpeciesSpanScalingFactor.OnChange`): an edit of either recounts the active species, like a species' creation and the Lineage
        // panel's opening do (the count is otherwise held, see `SpeciesRegistry::refresh_span`).
        let span_edited = settings.independents.species_genetic_span
            != self.settings.independents.species_genetic_span
            || settings.independents.species_span_scaling_factor
                != self.settings.independents.species_span_scaling_factor;
        // `SettingsUpdater` subscribes `UpdatePelletCollision` and then `UpdatePelletRotation` (without an initial call): they act on the
        // pellets that exist when the setting changes.
        if settings.scenario.pellet_collision != self.settings.scenario.pellet_collision {
            self.pellets
                .apply_pellet_collision(settings.scenario.pellet_collision);
        }
        if settings.scenario.pellet_rotation != self.settings.scenario.pellet_rotation {
            self.pellets
                .apply_pellet_rotation(settings.scenario.pellet_rotation);
        }
        self.bibites.set_settings(settings.clone());
        self.settings = settings;
        if span_edited {
            self.species.refresh_span();
        }
        // Red Death is separate runtime bloom state driven by scenario flags.
        self.tools.red_death.base_damage = self.settings.scenario.red_death_base_damages;
        self.tools.red_death.damage_velocity = self.settings.scenario.red_death_damage_velocity;
        self.tools
            .red_death
            .set_enabled(self.settings.scenario.enable_red_death);
        self.tools
            .red_death
            .set_fill(self.settings.scenario.red_death_fill);
        Ok(())
    }

    /// Changes the simulation's ticks per second while it runs (the in-game settings panel's "Ticks Per Second", `simTPS`). The next tick is
    /// `1 / tps` seconds long; everything per tick (the bodies' energy, ageing and physics, the brains' period `brain_tps / sim_tps`, eggs,
    /// pheromones, decay, the spawner) is made from that length, and the simulated time goes on from where it was. Any rate is taken as the
    /// game takes it (its setter does not clamp to the slider's 5 to 100), but never less than 1.
    pub fn set_sim_tps(&mut self, tps: u32) -> Result<()> {
        let mut settings = self.settings.clone();
        settings.independents.sim_tps = i32::try_from(tps.max(1)).unwrap_or(i32::MAX);
        self.apply_settings(settings)
    }

    /// Simulation speed (`Time.timeScale`): 1 unless [`World::set_speed`] changed it.
    #[inline]
    #[must_use]
    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// What a tick does below 1x (SPEC-035): [`SlowMotionMode::Constant`] unless [`World::set_slow_motion`] changed it.
    #[inline]
    #[must_use]
    pub fn slow_motion(&self) -> SlowMotionMode {
        self.slow_motion
    }

    /// Changes what a tick does below 1x (SPEC-035). A new mode starts the slow-motion cycle afresh, as a new speed does.
    pub fn set_slow_motion(&mut self, mode: SlowMotionMode) {
        if mode != self.slow_motion {
            self.slow_motion = mode;
            self.slow_step_acc = 0.0;
        }
    }

    /// `FixedUpdate`s the last [`World::tick`] ran (1 at `speed >= 1` and in [`SlowMotionMode::Constant`]; 0 before the first tick).
    #[inline]
    #[must_use]
    pub fn steps_last_tick(&self) -> u32 {
        self.steps_last_tick
    }

    /// Changes the simulation speed (`TimeController.UpdateTimeScale`). At `speed >= 1`, and at any speed in [`SlowMotionMode::Constant`],
    /// a tick is one `FixedUpdate` of `1 / sim_tps` seconds; below 1 in [`SlowMotionMode::Vanilla`] each step is `speed / sim_tps`
    /// seconds long and a tick runs as many as add up to one tick of simulated time (`0.5` → 2, `0.1` → 10, `0.3` → `3, 3, 4`). A new
    /// speed starts its cycle afresh.
    ///
    /// # Errors
    ///
    /// Returns [`Error::invalid_data`] for a speed that is not finite or lies outside the game's [`MIN_SPEED`] to [`MAX_SPEED`]
    /// (the world keeps the speed it had).
    pub fn set_speed(&mut self, speed: f32) -> Result<()> {
        if !speed.is_finite() || !(MIN_SPEED..=MAX_SPEED).contains(&speed) {
            return Err(Error::invalid_data(format!(
                "speed {speed} is outside {MIN_SPEED}..={MAX_SPEED}"
            )));
        }
        if speed.to_bits() != self.speed.to_bits() {
            self.speed = speed;
            self.slow_step_acc = 0.0;
        }
        Ok(())
    }

    /// Evaluates one `SimulationMetric` against this world (challenge score /
    /// conditions): species count/biomass, tag count/biomass (live bibites +
    /// incubating eggs), material count/biomass, time and constant.
    #[must_use]
    pub fn metric_value(&self, metric: SimMetric, argument: &str) -> f32 {
        match metric {
            SimMetric::SpeciesCount | SimMetric::SpeciesBiomass => {
                let record = self
                    .species
                    .records()
                    .iter()
                    .find(|record| record.specific_name == argument);
                record.map_or(0.0, |record| {
                    if metric == SimMetric::SpeciesCount {
                        record.stats.count as f32
                    } else {
                        record.stats.energy
                    }
                })
            }
            SimMetric::TagCount | SimMetric::TagBiomass => {
                let summary = self
                    .tag_summaries()
                    .into_iter()
                    .find(|summary| summary.tag == argument);
                summary.map_or(0.0, |summary| {
                    if metric == SimMetric::TagCount {
                        (summary.bibites + summary.eggs) as f32
                    } else {
                        summary.energy
                    }
                })
            }
            SimMetric::MaterialCount | SimMetric::MaterialBiomass => {
                let counts = self.pellets.counts();
                let (count, energy) =
                    if MaterialKind::from_name(argument) == Some(MaterialKind::Meat) {
                        (counts.meat_count, counts.meat_biomass)
                    } else if MaterialKind::from_name(argument) == Some(MaterialKind::Plant) {
                        (counts.plant_count, counts.plant_biomass)
                    } else {
                        (0, 0.0)
                    };
                if metric == SimMetric::MaterialCount {
                    count as f32
                } else {
                    energy as f32
                }
            }
            SimMetric::Time => self.simulated_time as f32,
            SimMetric::Constant => argument.parse().unwrap_or(0.0),
        }
    }

    /// Evaluates a `SimulationMetric` struct (metric + argument).
    #[must_use]
    pub fn challenge_metric(&self, metric: &SimulationMetric) -> f32 {
        self.metric_value(metric.metric, &metric.argument)
    }

    /// Stars attained for challenge parameters (3/2/1/0), evaluated live.
    #[must_use]
    pub fn challenge_stars(&self, parameters: &ChallengeParameters) -> u8 {
        let evaluate = |group: &crate::settings::ConditionGroup| {
            group.evaluate(&|metric, arg| self.metric_value(metric, arg))
        };
        if evaluate(&parameters.three_star_condition) {
            3
        } else if evaluate(&parameters.two_star_condition) {
            2
        } else if evaluate(&parameters.one_star_condition) {
            1
        } else {
            0
        }
    }

    /// Creates a fresh scenario world from settings + scenario data + decoded
    /// templates: seeds initial zone pellets and starts the virgin spawner.
    /// This is the core half of the game's "New Game" action; io supplies the
    /// scenario bundle and `load_scenario_world_contents(path, Some(settings))`
    /// for dropdown overrides.
    pub fn new_fresh_scenario(
        settings: SimSettings,
        scenario: ScenarioData,
        seed: u64,
        templates: Vec<TemplateSource>,
    ) -> Result<Self> {
        let mut world = Self::new(settings, scenario, seed)?;
        world.set_templates(templates);
        let _ = world.seed_scenario_world();
        let _ = world.start_fresh_scenario_spawner();
        Ok(world)
    }

    /// Snapshot of scenario-editable settings/zones/spawns/changers for io or
    /// the viewer's scenario editor. Persist by copying these into a parsed
    /// `bibites_io::ScenarioSettingsFile` (which preserves unknown keys and
    /// groups) and calling `bibites_io::storage::update_scenario_settings`.
    #[must_use]
    pub fn scenario_settings_snapshot(&self) -> WorldScenarioSettings {
        WorldScenarioSettings {
            settings: self.settings.clone(),
            zones: self
                .zones
                .zones
                .iter()
                .map(|zone| zone.config.0.clone())
                .collect(),
            spawn_rows: self.bibite_spawns.clone(),
            settings_changers: self.settings_changers.clone(),
        }
    }

    /// Applies one scenario-independent setting by its game JSON key.
    pub fn set_independent_setting(&mut self, key: &str, value: SettingValue) -> Result<()> {
        let mut settings = self.settings.clone();
        if settings.independents.set_raw(key, value).is_none() {
            return Err(Error::invalid_data(format!(
                "unknown independent setting '{key}'"
            )));
        }
        self.apply_settings(settings)
    }

    /// Applies one scenario setting by its game JSON key.
    pub fn set_scenario_setting(&mut self, key: &str, value: SettingValue) -> Result<()> {
        let mut settings = self.settings.clone();
        if settings.scenario.set_raw(key, value).is_none() {
            return Err(Error::invalid_data(format!(
                "unknown scenario setting '{key}'"
            )));
        }
        self.apply_settings(settings)
    }

    /// Adds a radiation tower and returns its id.
    pub fn add_rad_tower(&mut self, tower: RadTower) -> ToolId {
        self.tools.add_rad_tower(tower)
    }

    /// Adds a pheromone tower and returns its id.
    pub fn add_phero_tower(&mut self, tower: PheroTower) -> ToolId {
        self.tools.add_phero_tower(tower)
    }

    /// Adds a colour killer and returns its id.
    pub fn add_color_killer(&mut self, killer: ColorKiller) -> ToolId {
        self.tools.add_color_killer(killer)
    }

    /// The Red Death bloom state.
    #[inline]
    pub fn red_death(&self) -> &RedDeathBloom {
        &self.tools.red_death
    }

    /// Mutable Red Death bloom state (settings changes / event control).
    #[inline]
    pub fn red_death_mut(&mut self) -> &mut RedDeathBloom {
        &mut self.tools.red_death
    }

    /// Phase 9 data collection: rad doses for the supplied bibite positions.
    /// The caller applies them through the genome mutation-factor hook.
    pub fn collect_rad_doses(
        &mut self,
        dt: f32,
        targets: impl IntoIterator<Item = BibiteTarget>,
    ) -> &[RadDose] {
        self.tools.collect_rad_doses(dt, &self.zones, targets)
    }

    /// Phase 11 data collection: one kill per due colour killer. The caller
    /// performs the kills through the body store.
    pub fn collect_color_kills(
        &mut self,
        dt: f32,
        candidates: impl IntoIterator<Item = ColorCandidate>,
    ) -> &[BibiteId] {
        let rng = &mut self.rng;
        let zones = &self.zones;
        self.tools.collect_color_kills(dt, zones, candidates, rng)
    }

    /// Phase 10 timer: `true` when a Red Death damage tick is due.
    pub fn step_red_death_timer(&mut self, dt: f32) -> bool {
        self.tools.step_red_death(dt)
    }

    /// Seeds a fresh scenario world when `scenario.initialSeeding > 0`, honouring
    /// the Red Death safe radius when the event is enabled.
    ///
    /// Returns `None` when seeding is disabled or there are no zones. Call this
    /// explicitly for a **new** scenario; a loaded save must not re-seed.
    pub fn seed_scenario_world(&mut self) -> Option<SeedingReport> {
        if self.settings.scenario.initial_seeding <= 0.0 || self.zones.zones.is_empty() {
            return None;
        }
        let safe_radius = self
            .tools
            .red_death
            .enabled
            .then_some(self.tools.red_death.safe_radius);
        Some(self.initial_seeding_with_red_death(safe_radius))
    }

    /// Registers a bibite in the spatial hash from its current body view.
    ///
    /// Returns `false` if the id is not live. Loaders call this after
    /// `BibiteStore::spawn_loaded`; the spawner calls it after spawning.
    pub fn register_bibite(&mut self, id: BibiteId) -> bool {
        let Some(view) = self.bibites.view(id) else {
            return false;
        };
        self.hash.insert(
            id.handle(),
            SpatialClass::Bibite,
            view.pos,
            view.side_radius(),
        );
        if self.bibites.get(id).is_some_and(|r| r.meta.is_source) {
            self.has_sources = true;
        }
        true
    }

    /// Body-save load path: spawns a bibite from its serialized state and
    /// registers it in the spatial hash.
    ///
    /// This is the call `bibites-io` must use per saved bibite after
    /// [`World::new`] (spec §8 load sequence).
    pub fn spawn_loaded_bibite(&mut self, save: crate::body::BibiteSave) -> Result<BibiteId> {
        let id = self.bibites.spawn_loaded(save)?;
        self.register_bibite(id);
        Ok(id)
    }

    /// Moves every bibite's spatial-hash entry to where the bibite is now (its pose changes every physics step).
    pub fn refresh_bibite_hash(&mut self) {
        // Read `(id, pos, 4.5 * d1_size)` from the motion column directly
        // into the spatial hash (no `BibiteRecord` cache misses, no scratch buffer copy).
        let hash = &mut self.hash;
        self.bibites.for_each_hash_place(|id, pos, radius| {
            hash.update(id.handle(), SpatialClass::Bibite, pos, radius);
        });
    }

    /// Removes spatial-hash bibite entries whose bibites are no longer live.
    ///
    /// The store logs the bibites it removes, and a bibite's entry can only be stale because the bibite was removed, so the
    /// entries to drop are found from the log (in the order of their handle slots, the order a pass over every entry reaches
    /// them in) instead of asking every entry whether its record is still there, which costs a cache miss on each 2 KB
    /// record. When the log is incomplete (a restored checkpoint) the pass over every entry runs. In tests every sync is
    /// checked against that pass on a copy of the hash (the whole structure, down to the order inside every cell).
    pub fn sync_bibite_hash(&mut self) {
        let mut removed = std::mem::take(&mut self.bibite_removed_scratch);
        let unknown = self.bibites.drain_removed(&mut removed);
        #[cfg(test)]
        let expected = (self.hash.len() <= 30_000).then(|| {
            let mut hash = self.hash.clone();
            let bibites = &self.bibites;
            hash.retain(SpatialClass::Bibite, |handle| {
                bibites.view(BibiteId::from_handle(handle)).is_some()
            });
            hash
        });
        if unknown {
            let bibites = &self.bibites;
            self.hash.retain(SpatialClass::Bibite, |handle| {
                bibites.is_live(BibiteId::from_handle(handle))
            });
        } else {
            removed.sort_unstable_by_key(|id| id.handle().slot());
            removed.dedup_by_key(|id| id.handle().slot());
            for id in &removed {
                if let Some(handle) = self
                    .hash
                    .handle_at_slot(SpatialClass::Bibite, id.handle().slot() as usize)
                    && !self.bibites.is_live(BibiteId::from_handle(handle))
                {
                    self.hash.remove(handle, SpatialClass::Bibite);
                }
            }
        }
        removed.clear();
        self.bibite_removed_scratch = removed;
        #[cfg(test)]
        if let Some(expected) = expected {
            assert!(
                self.hash.same_as(&expected),
                "the bibite hash sync from the removal log differs from the pass over every entry"
            );
        }
    }

    /// Phase 8: pellet decay, throttled by `decayTPS` (spec §2.4).
    ///
    /// `dt` is the fixed tick length; the decay processor receives
    /// `dt · decay_tps`. Returns the number of pellets destroyed.
    pub fn step_decay(&mut self, dt: f32) -> crate::pellet::DecayReport {
        if !self.decay.tick() {
            return crate::pellet::DecayReport::default();
        }
        let period = self.decay.period() as f32;
        let executor = crate::sim::ParallelExecutor::new(self.sensing_pool.as_ref());
        let report =
            self.pellets
                .process_decay_with(dt * period, executor, self.active_gates.scans);
        self.accounting.decayed_plant_energy +=
            report.plant_amount * f64::from(self.settings.materials.plant.energy_density);
        self.accounting.decayed_meat_energy +=
            report.meat_amount * f64::from(self.settings.materials.meat.energy_density);
        self.sync_pellet_hash();
        report
    }

    /// Phase 7: pheromone dissipation (spec §5.3) and hash reconciliation.
    pub fn step_pheromones(&mut self, dt: f32) {
        self.pheromones.dissipate(dt);
        let hash = &mut self.hash;
        self.pheromones.drain_removed(|id| {
            hash.remove(id.handle(), SpatialClass::Pheromone);
        });
    }

    /// Removes spatial-hash pheromone entries whose spots are no longer live and
    /// registers spots emitted by bodies/tools since the last reconciliation.
    pub fn sync_pheromone_hash(&mut self) {
        let pheromones = &self.pheromones;
        self.hash.retain(SpatialClass::Pheromone, |handle| {
            pheromones.contains(crate::ids::PheromoneId::from_handle(handle))
        });
        // Body emission writes to the PheromoneStore only; the world owns the
        // hash, so newly emitted spots are inserted here (spots never move; tower
        // replacement is handled incrementally by `step_tools`).
        for id in pheromones.ids() {
            if self.hash.contains(id.handle(), SpatialClass::Pheromone) {
                continue;
            }
            if let Some(view) = pheromones.get(id) {
                let radius = pheromone_spot_radius(pheromones.owner_tool(id).flatten().is_some());
                self.hash
                    .insert(id.handle(), SpatialClass::Pheromone, view.pos, radius);
            }
        }
    }

    /// Spawns a pellet through the store and registers it in the hash.
    ///
    /// Does **not** adjust a zone's lagging `pellet_biomass` (matching the
    /// game's load path; the next recount reconciles it), but it does append to
    /// the owning zone's pellet list so recycling can find it.
    pub fn spawn_pellet(&mut self, spec: PelletSpawn) -> Option<PelletId> {
        let owner = spec.owner_zone;
        let id = self.pellets.try_spawn(spec)?;
        if let (Some(pos), Some(radius)) = (self.pellets.pos(id), self.pellets.radius(id)) {
            self.hash
                .insert(id.handle(), SpatialClass::Pellet, pos, radius);
        }
        if let Some(zone) = owner.and_then(|zone| self.zones.get_mut(zone)) {
            zone.owned_pellets.push(id);
        }
        Some(id)
    }

    /// Removes a pellet from the store, hash and owning zone's list.
    pub fn despawn_pellet(&mut self, id: PelletId) {
        let owner = self.pellets.owner_zone(id).flatten();
        let energy = f64::from(self.pellets.energy(id).unwrap_or(0.0));
        match self.pellets.material(id) {
            Some(crate::pellet::MaterialKind::Meat) => {
                self.accounting.removed_meat_energy += energy;
            }
            _ => self.accounting.removed_plant_energy += energy,
        }
        self.hash.remove(id.handle(), SpatialClass::Pellet);
        self.pellets.remove(id);
        if let Some(zone) = owner {
            self.zones.forget_pellet(zone, id);
        }
    }

    /// Changes a pellet's amount (the body-feeding choke point) and keeps the
    /// hash radius in sync, removing the entry when the pellet is consumed.
    pub fn change_pellet_amount(&mut self, id: PelletId, delta: f32) -> f32 {
        let changed = self.pellets.change_amount(id, delta);
        if self.pellets.contains(id) {
            if let (Some(pos), Some(radius)) = (self.pellets.pos(id), self.pellets.radius(id)) {
                self.hash
                    .update(id.handle(), SpatialClass::Pellet, pos, radius);
            }
        } else {
            self.hash.remove(id.handle(), SpatialClass::Pellet);
        }
        changed
    }

    /// Movement of a pellet (physics); keeps the hash position in sync.
    pub fn move_pellet(&mut self, id: PelletId, pos: Vec2) -> bool {
        if !self.pellets.set_pos(id, pos) {
            return false;
        }
        if let Some(radius) = self.pellets.radius(id) {
            self.hash
                .update(id.handle(), SpatialClass::Pellet, pos, radius);
        }
        true
    }

    /// First zone containing `pos` (void avoidance / effect lookup hook).
    #[inline]
    pub fn zone_at(&self, pos: Vec2) -> Option<ZoneId> {
        self.zones.zone_at(pos)
    }

    /// Sum of zone free biomass (`ZoneManager.freeBiomass`).
    #[inline]
    pub fn free_biomass(&self) -> f32 {
        self.zones.free_biomass()
    }

    /// Sum of zone max biomass.
    #[inline]
    pub fn total_max_biomass(&self) -> f32 {
        self.zones.total_max_biomass()
    }
}

/// Deterministic `Random.insideUnitCircle`: a point uniformly distributed in
/// the unit disc (radius `sqrt(u)`, uniform angle).
#[inline]
pub fn random_inside_unit_circle(rng: &mut crate::rng::Rng) -> Vec2 {
    let radius = rng.f32().sqrt();
    let angle = rng.f32() * TAU;
    Vec2::from_angle(angle) * radius
}

/// The full pass of the pellet hash sync: drops the entries of pellets that are gone and updates every live one in
/// dense order.
pub(super) fn full_pellet_hash_sync(hash: &mut SpatialHash, pellets: &PelletStore) {
    hash.retain(SpatialClass::Pellet, |handle| {
        pellets.get(PelletId::from_handle(handle)).is_some()
    });
    for id in pellets.ids() {
        if let Some(view) = pellets.get(id) {
            hash.update(id.handle(), SpatialClass::Pellet, view.pos, view.radius);
        }
    }
}
