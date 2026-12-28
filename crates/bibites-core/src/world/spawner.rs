use super::*;

impl World {
    /// Spawns one bibite from a template at `pos` (virgin-spawn path, spec
    /// §8.3): applies growth-at-spawn, tagging and initial orientation.
    ///
    /// # Errors
    ///
    /// Returns an error if the body store rejects the spawn state.
    pub fn spawn_bibite_from_template(
        &mut self,
        template: &TemplateSource,
        growth_at_spawn: GrowthAtSpawn,
        tagging: Tagging,
        tag: &str,
        pos: Vec2,
        randomize: RandomizeGenes,
    ) -> Result<BibiteId> {
        // The tag is set below, once the species is known (`StartGenesFromTemplate`: species name / random / custom / none).
        let mut meta = template.meta.clone();
        meta.species_tag = None;
        // `WorldObjectsSpawner.SpawnBibiteFromTemplate` (cs:148-176): AllGenes
        // randomises every gene (keeping the template generation),
        // NormalMutations runs one `Mutate()` pass, Color re-rolls the colour.
        // The brain is copied unmutated.
        let mut genome = template.genome.clone();
        // `BibiteGenes.StartGenesFromTemplate`: `CapGenes()` (a template may carry genes past their editor range: an average brain mutation of 16 is 10).
        genome.cap();
        match randomize {
            RandomizeGenes::No => {}
            RandomizeGenes::AllGenes => genome.randomize_in_place(&mut self.rng),
            RandomizeGenes::Color => genome.randomize_color(&mut self.rng),
            RandomizeGenes::NormalMutations => {
                // `Mutate(null)` (`WorldObjectsSpawner.cs:117`): the easter-egg roll and the Poisson count, no flag
                // inheritance and no new generation (`StartGenesFromTemplate` copied them).
                if !self.settings.scenario.prevent_mutations {
                    genome.mutate_with_roll(
                        &mut meta,
                        None,
                        &mut self.rng,
                        &self.settings,
                        &MutationFactor::default(),
                    );
                }
            }
        }
        // `WorldObjectsSpawner`: `CopyBrain(template.nodes, template.synapses, mutate: false)`: a template's saved node values are not kept.
        let mut template_brain = template.brain.clone();
        template_brain.reset_runtime_state(self.settings.brain_period());
        let mut spawn = BibiteSpawn::new(genome, meta, template_brain);
        spawn.vitals = SpawnVitals::from_growth_at_spawn(growth_at_spawn);
        spawn.pos = pos;
        spawn.rot = self.rng.f32() * TAU;
        // The size a growth mode asks for comes from the TEMPLATE's genes (cs:182-188), however the spawned genes were randomised.
        let id = self
            .bibites
            .spawn_with_growth_basis(spawn, &template.genome)?;
        if let Some(record) = self.bibites.get_mut(id) {
            let genome = record.genome.clone();
            let brain = record.brain.clone();
            let mut meta = record.meta.clone();
            // `BibiteGenes.StartGenesFromTemplate`: `FindSpeciesFromTemplate` - the species the template names (every template names one), founded by the first bibite.
            let species = self.species.find_species_from_template(
                &template.game_species_name(),
                "",
                &genome,
                &brain,
                false,
            );
            meta.species = Some(species);
            // The same call sets the tag (`speciesTag = tagStyle switch ...`). The game's AllGenes branch of a live spawn never calls it (cs:163-167: it only copies
            // the generation), so there the original leaves the bibite untagged; the player asked for Random Tag with Random (All) Genes to tag, so this port tags it.
            let species_name = self.species.get(species).map(|found| found.name());
            meta.species_tag = template_tag(tagging, tag, species_name, &mut self.rng);
            record.meta = meta;
            let parent = record.meta.species.unwrap_or(species);
            self.species
                .on_birth(species, parent, self.bibite_spawns.first().map_or(0, |_| 0));
        }
        self.randomize_sense_phase(id);
        self.register_bibite(id);
        self.stats.births_since_sample += 1;
        self.stats.births_total += 1;
        Ok(id)
    }

    /// Spawns a template at a cursor position, with an explicit rotation.
    ///
    /// `angle_radians = None` uses a random orientation like the game. With
    /// [`GrowthAtSpawn::Egg`] this creates an incubating egg using
    /// `LayBodyEnergy` as the initial energy; other modes create a live bibite.
    /// The egg takes the ordinary child mutation of the game's egg spawn (`Mutate((int)genes[9])`); for the other randomise-gene modes use
    /// [`Self::spawn_template_at_randomized`].
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid saved body size or egg spawn.
    pub fn spawn_template_at(
        &mut self,
        template: &TemplateSource,
        pos: Vec2,
        angle_radians: Option<f32>,
        growth_at_spawn: GrowthAtSpawn,
        tagging: Tagging,
        tag: &str,
    ) -> Result<TemplateSpawn> {
        self.spawn_template_at_randomized(
            template,
            pos,
            angle_radians,
            growth_at_spawn,
            tagging,
            tag,
            RandomizeGenes::NormalMutations,
        )
    }

    /// [`Self::spawn_template_at`] with the spawn row's `randomizeGenes` choice for an EGG (`WorldObjectsSpawner.SpawnEggFromTemplate`,
    /// cs:207-219): AllGenes replaces every gene (`RandomGenes()`), Color re-rolls the colour after the usual `Mutate((int)genes[9])`, and
    /// the brain is mutated whatever the choice. The live (non-egg) modes ignore `randomize`: [`Self::spawn_bibite_from_template`] spawns those.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid saved body size or egg spawn.
    #[allow(clippy::too_many_arguments)] // the game's `SpawnBibiteFromTemplate` takes the same seven
    pub fn spawn_template_at_randomized(
        &mut self,
        template: &TemplateSource,
        pos: Vec2,
        angle_radians: Option<f32>,
        growth_at_spawn: GrowthAtSpawn,
        tagging: Tagging,
        tag: &str,
        randomize: RandomizeGenes,
    ) -> Result<TemplateSpawn> {
        if growth_at_spawn != GrowthAtSpawn::Egg {
            let mut meta = template.meta.clone();
            // The tag is set below, with the species (`StartGenesFromTemplate`).
            meta.species_tag = None;
            let mut capped = template.genome.clone();
            capped.cap();
            let mut template_brain = template.brain.clone();
            template_brain.reset_runtime_state(self.settings.brain_period());
            let mut spawn = BibiteSpawn::new(capped, meta, template_brain);
            spawn.vitals = SpawnVitals::from_growth_at_spawn(growth_at_spawn);
            spawn.pos = pos;
            spawn.rot = angle_radians.unwrap_or_else(|| self.rng.f32() * TAU);
            let id = self
                .bibites
                .spawn_with_growth_basis(spawn, &template.genome)?;
            if let Some(record) = self.bibites.get_mut(id) {
                let genome = record.genome.clone();
                let brain = record.brain.clone();
                let mut meta = record.meta.clone();
                // `StartGenesFromTemplate`: the species the template names (the placer's bibites join it, the first founds it, named for the template).
                let species = self.species.find_species_from_template(
                    &template.game_species_name(),
                    "",
                    &genome,
                    &brain,
                    false,
                );
                meta.species = Some(species);
                let species_name = self.species.get(species).map(|found| found.name());
                meta.species_tag = template_tag(tagging, tag, species_name, &mut self.rng);
                record.meta = meta;
                let parent = record.meta.species.unwrap_or(species);
                self.species
                    .on_birth(species, parent, record.meta.generation);
            }
            self.register_bibite(id);
            self.stats.births_since_sample += 1;
            self.stats.births_total += 1;
            return Ok(TemplateSpawn::Bibite(id));
        }
        let mut meta = template.meta.clone();
        // The tag is set below, with the species (`StartGenesFromTemplate` comes first in `SpawnEggFromTemplate`, so even an AllGenes egg is tagged).
        meta.species_tag = None;
        // `SpawnEggFromTemplate`: `Mutate((int)genes[9])` (a fixed count, the average mutation number) and `CopyBrain(..., mutate: true)`;
        // AllGenes calls `RandomGenes()` instead of the mutation, Color re-rolls the colour after it.
        let mut genome = template.genome.clone();
        genome.cap();
        let mut brain = template.brain.clone();
        if randomize == RandomizeGenes::AllGenes {
            genome.randomize_in_place(&mut self.rng);
        } else if !self.settings.scenario.prevent_mutations {
            let count = genome.gene(crate::genome::Gene::AverageMutationNumber) as usize;
            genome.mutate_with_roll(
                &mut meta,
                Some(count),
                &mut self.rng,
                &self.settings,
                &MutationFactor::default(),
            );
        }
        if randomize == RandomizeGenes::Color {
            genome.randomize_color(&mut self.rng);
        }
        if !self.settings.scenario.prevent_mutations {
            brain.mutate(
                &mut self.rng,
                &self.settings,
                &genome,
                &MutationFactor::default(),
            );
        }
        brain.reset_runtime_state(self.settings.brain_period());
        let upkeep_counts = brain.upkeep();
        let upkeep = upkeep_counts.synapses as f32 * self.settings.scenario.synapse_upkeep_cost
            + upkeep_counts.hidden as f32 * self.settings.scenario.neuron_upkeep_cost;
        let required = crate::organs::egg_required_energy(
            genome.body_energy_at_birth(&self.settings),
            upkeep,
            genome.gene(crate::genome::Gene::SizeRatio),
        );
        let energy = genome.lay_body_energy(&self.settings);
        let hatch_time = genome.gene(crate::genome::Gene::HatchTime);
        let size_ratio = genome.gene(crate::genome::Gene::SizeRatio);
        let _ = size_ratio;
        // The egg's genes come from `StartGenesFromTemplate` too: it is of the template's species.
        let species = self.species.find_species_from_template(
            &template.game_species_name(),
            "",
            &genome,
            &brain,
            false,
        );
        meta.species = Some(species);
        let species_name = self.species.get(species).map(|found| found.name());
        meta.species_tag = template_tag(tagging, tag, species_name, &mut self.rng);
        let id = self.eggs.spawn(crate::body::EggSpawn {
            pos,
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome,
            meta,
            brain,
            energy,
            hatch_time,
            total_required_energy: required,
            birth_orientation: -Vec2::Y,
        });
        self.register_egg(id);
        Ok(TemplateSpawn::Egg(id))
    }

    /// Live bibite ids in dense order (UI selection).
    #[must_use]
    pub fn live_bibite_ids(&self) -> Vec<BibiteId> {
        self.bibites.live_ids().collect()
    }

    /// Cycles to the next live bibite for follow/selection.
    #[must_use]
    pub fn next_live_bibite(&self, current: Option<BibiteId>) -> Option<BibiteId> {
        self.bibites.next_live_bibite(current)
    }

    /// Cycles to the previous live bibite.
    #[must_use]
    pub fn previous_live_bibite(&self, current: Option<BibiteId>) -> Option<BibiteId> {
        self.bibites.previous_live_bibite(current)
    }

    /// Oldest live bibite.
    #[must_use]
    pub fn oldest_live_bibite(&self) -> Option<BibiteId> {
        self.bibites.oldest_live_bibite()
    }

    /// Highest-generation live bibite.
    #[must_use]
    pub fn highest_generation_live_bibite(&self) -> Option<BibiteId> {
        self.bibites.highest_generation_live_bibite()
    }

    /// Nearest live bibite to a world position.
    #[must_use]
    pub fn nearest_live_bibite(&self, position: Vec2) -> Option<BibiteId> {
        self.bibites.nearest_live_bibite(position)
    }

    /// Revives a dead corpse (`BibiteBody.Revive`); restores max health/energy
    /// immediately (the game animates the same restoration over ~0.1 s steps).
    pub fn revive_bibite(&mut self, id: BibiteId) -> bool {
        let Some(record) = self.bibites.get_mut(id) else {
            return false;
        };
        if !record.revive() {
            return false;
        }
        self.register_bibite(id)
    }

    /// Lays every completed egg in a bibite's womb now (`LayEgg` UI action).
    /// Newly spawned eggs are registered in the spatial hash; returns the count.
    pub fn force_lay_eggs(&mut self, id: BibiteId) -> u32 {
        let before: Vec<EggId> = self.eggs.ids().collect();
        let laid = {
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
            self.bibites.force_lay_eggs(id, &mut ctx)
        };
        let new_eggs: Vec<EggId> = self
            .eggs
            .ids()
            .filter(|egg| !before.contains(egg))
            .collect();
        for egg in new_eggs {
            self.register_egg(egg);
        }
        laid
    }

    /// Lays one egg for `id` ignoring egg progress (the LAY button / Insert key).
    pub fn lay_egg_once(&mut self, id: BibiteId) -> u32 {
        let before: Vec<EggId> = self.eggs.ids().collect();
        let laid = {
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
            self.bibites.lay_single_egg(id, &mut ctx)
        };
        let new_eggs: Vec<EggId> = self
            .eggs
            .ids()
            .filter(|egg| !before.contains(egg))
            .collect();
        for egg in new_eggs {
            self.register_egg(egg);
        }
        laid
    }

    /// Sets or clears a live bibite's species tag (`TagsManager` edit).
    /// Empty/whitespace tags clear the field.
    pub fn set_bibite_species_tag(&mut self, id: BibiteId, tag: Option<&str>) -> bool {
        let Some(record) = self.bibites.get_mut(id) else {
            return false;
        };
        record.meta.species_tag = normalize_tag(tag);
        true
    }

    /// Sets or clears an incubating egg's species tag.
    pub fn set_egg_species_tag(&mut self, id: EggId, tag: Option<&str>) -> bool {
        let Some(record) = self.eggs.get_mut(id) else {
            return false;
        };
        record.meta.species_tag = normalize_tag(tag);
        true
    }

    /// Live bibites carrying `tag` (simple scan; no separate index yet).
    #[must_use]
    pub fn bibites_with_tag(&self, tag: &str) -> Vec<BibiteId> {
        self.bibites
            .iter()
            .filter(|(_, record)| {
                !record.body.dead && record.meta.species_tag.as_deref() == Some(tag)
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// Incubating eggs carrying `tag`.
    #[must_use]
    pub fn eggs_with_tag(&self, tag: &str) -> Vec<EggId> {
        self.eggs
            .ids()
            .filter(|id| {
                self.eggs
                    .get(*id)
                    .is_some_and(|egg| egg.meta.species_tag.as_deref() == Some(tag))
            })
            .collect()
    }

    /// Sorted distinct tags across live bibites and incubating eggs.
    #[must_use]
    pub fn species_tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = Vec::new();
        for (_, record) in self.bibites.iter() {
            if !record.body.dead {
                if let Some(tag) = &record.meta.species_tag {
                    tags.push(tag.clone());
                }
            }
        }
        for id in self.eggs.ids() {
            if let Some(tag) = self
                .eggs
                .get(id)
                .and_then(|egg| egg.meta.species_tag.as_ref())
            {
                tags.push(tag.clone());
            }
        }
        tags.sort_unstable();
        tags.dedup();
        tags
    }

    /// Tag groups with counts and summed energy (`TagsManager` tooltip values).
    #[must_use]
    pub fn tag_summaries(&self) -> Vec<TagSummary> {
        let mut summaries: Vec<TagSummary> = Vec::new();
        let fat_density = self.settings.materials.fat.energy_density;
        for (_, record) in self.bibites.iter() {
            if record.body.dead {
                continue;
            }
            let Some(tag) = &record.meta.species_tag else {
                continue;
            };
            let entry = summary_entry(&mut summaries, tag);
            entry.bibites += 1;
            let extra = record.fat.amount * fat_density
                + record.egg_layer.progress * record.egg_layer.egg_energy;
            entry.energy += record.body.total_energy(extra);
        }
        for id in self.eggs.ids() {
            let Some(egg) = self.eggs.get(id) else {
                continue;
            };
            let Some(tag) = &egg.meta.species_tag else {
                continue;
            };
            let entry = summary_entry(&mut summaries, tag);
            if !egg.hatch.aborting {
                entry.eggs += 1;
                entry.energy += egg.hatch.energy;
            }
        }
        summaries.sort_unstable_by(|a, b| a.tag.cmp(&b.tag));
        summaries
    }

    /// Summary of one tag (champion tracking helper), or `None` when no live
    /// bibite/egg carries it.
    #[must_use]
    pub fn tag_summary(&self, tag: &str) -> Option<TagSummary> {
        self.tag_summaries()
            .into_iter()
            .find(|summary| summary.tag == tag)
    }

    /// One-call save snapshot for the Stats SAVE button. File writing is
    /// intentionally left to `bibites-io`/fmt-dev; this returns the exact
    /// serialized bibite (genome, meta, brain, stomach, body, position).
    #[must_use]
    pub fn bibite_save(&self, id: BibiteId) -> Option<BibiteSave> {
        self.bibites.to_save(id)
    }

    /// Egg equivalent of [`Self::bibite_save`].
    #[must_use]
    pub fn egg_save(&self, id: EggId) -> Option<EggSave> {
        self.eggs.to_save(id)
    }

    /// Template-source view of a live bibite for the Stats EDIT button.
    #[must_use]
    pub fn bibite_template_source(&self, id: BibiteId) -> Option<TemplateSource> {
        let record = self.bibites.get(id)?;
        let name = record
            .meta
            .species_tag
            .clone()
            .filter(|tag| !tag.is_empty())
            .unwrap_or_else(|| format!("Bibite {}", id.handle().slot()));
        Some(TemplateSource::new(
            name,
            record.genome.clone(),
            record.meta.clone(),
            record.brain.clone(),
        ))
    }

    /// Template-source view of an incubating egg for the Stats EDIT button.
    #[must_use]
    pub fn egg_template_source(&self, id: EggId) -> Option<TemplateSource> {
        let egg = self.eggs.get(id)?;
        let name = egg
            .meta
            .species_tag
            .clone()
            .filter(|tag| !tag.is_empty())
            .unwrap_or_else(|| format!("Egg {}", id.handle().slot()));
        Some(TemplateSource::new(
            name,
            egg.genome.clone(),
            egg.meta.clone(),
            egg.brain.clone(),
        ))
    }

    /// Stats-panel snapshot for a live bibite.
    #[must_use]
    pub fn bibite_stats(&self, id: BibiteId) -> Option<crate::body::BibiteStatsView> {
        self.bibites
            .get_with_motion(id)
            .map(|(record, motion)| record.stats_view(motion))
    }

    /// Stats-panel snapshot for an incubating egg.
    #[must_use]
    pub fn egg_stats(&self, id: EggId) -> Option<crate::body::EggStatsView> {
        self.eggs.get(id).map(|egg| egg.stats_view(&self.settings))
    }

    /// Game `ZoneManager.GetRandomPositionInZone` / `row.zone.GetSpawnLocation`:
    /// picks a zone and samples its **shape-aware** spawn distribution
    /// (`ZoneData::spawn_location`, spec §1.5) instead of a generic disc around
    /// the zone centre. The generic disc was wrong for rectangular/ring zones
    /// (Ring's food strip is a 97,500×2,500 rect whose shape radius is ~48,750),
    /// placing fresh-scenario bibites far outside the pellet field.
    pub(super) fn spawn_position_for_row(&mut self, spawn_zone: Option<u32>) -> Vec2 {
        if self.zones.zones.is_empty() {
            return Vec2::ZERO;
        }
        let index = spawn_zone
            .and_then(|file_id| {
                self.zones
                    .zones
                    .iter()
                    .position(|zone| zone.config.runtime_zone_id() == file_id)
            })
            .unwrap_or_else(|| (self.rng.next_u64() as usize) % self.zones.zones.len());
        self.zones.zones[index].spawn_location()
    }

    /// Spawns the spawn table's `minimum` population once at world start.
    ///
    /// Returns the number spawned. Rows without a matching template are skipped
    /// (io is expected to call [`Self::set_templates`] first).
    pub fn spawn_initial_population(&mut self) -> usize {
        let mut spawned = 0;
        for row_index in 0..self.bibite_spawns.len() {
            let row = self.bibite_spawns[row_index].clone();
            let already = row.total_spawned.max(0) as usize;
            let target = row.minimum.max(0) as usize;
            if row.path.is_empty() || already >= target {
                continue;
            }
            let Some(template) = self.template_for_path(&row.path).cloned() else {
                continue;
            };
            for _ in already..target {
                let pos = self.spawn_position_for_row(row.spawn_zone);
                if self
                    .spawn_bibite_from_template(
                        &template,
                        row.growth_at_spawn,
                        row.tagging,
                        &row.tag,
                        pos,
                        row.randomize_genes,
                    )
                    .is_ok()
                {
                    spawned += 1;
                    self.bibite_spawns[row_index].total_spawned += 1;
                }
            }
        }
        spawned
    }

    /// Starts the game's fresh-scenario spawner coroutine.
    ///
    /// The game's `BibiteSpawner.SpawnEntity(1f)` waits one frame and then runs
    /// its first iteration immediately (`BibiteSpawner.cs:124-185`), so a fresh
    /// scenario has 1 bibite at t=0 and gains one per simulated second
    /// (`virginSpawnRate` default 1 Hz) until the spawn row's minimum is met.
    /// Loaded saves do **not** call this (the game's save path only resumes zone
    /// spawners), which preserves the existing save/parity behaviour.
    ///
    /// Returns the number of bibites spawned by the immediate iteration.
    pub fn start_fresh_scenario_spawner(&mut self) -> usize {
        if self.bibite_spawns.is_empty() {
            return 0;
        }
        self.spawn_progress = vec![0.0; self.bibite_spawns.len()];
        self.spawn_row_species = vec![None; self.bibite_spawns.len()];
        self.spawner_accumulator = 0.0;
        self.spawner_iteration(1.0)
    }

    /// `true` once [`World::start_fresh_scenario_spawner`] has run.
    #[inline]
    pub fn fresh_scenario_spawner_started(&self) -> bool {
        !self.spawn_progress.is_empty()
    }

    /// One iteration of `BibiteSpawner.SpawnEntity` (`delay` is the 1 s wait /
    /// the initial immediate iteration's 1 s step).
    pub(super) fn spawner_iteration(&mut self, delay: f32) -> usize {
        if self.bibite_spawns.is_empty()
            || self.spawn_progress.len() != self.bibite_spawns.len()
            || self.spawn_row_species.len() != self.bibite_spawns.len()
        {
            return 0;
        }
        let rate = self.settings.independents.virgin_spawn_rate.max(0.0);
        let share_total: f32 = self
            .bibite_spawns
            .iter()
            .filter(|row| row.spawn_type == settings::SpawnType::Continuous)
            .map(|row| row.spawn_priority.max(0.0))
            .sum();
        let limit = if self.settings.independents.limit_bibite_birth {
            self.settings.independents.bibite_limit.max(0) as usize
        } else {
            usize::MAX
        };
        let mut n_to_limit = limit.saturating_sub(self.bibites.len() + self.eggs.len());
        if n_to_limit == 0 {
            return 0;
        }

        // `descendantCount` per row: the row's species subtree count (live
        // bibites+eggs), or `totalSpawned` for one-time rows.
        let mut descendants = Vec::with_capacity(self.bibite_spawns.len());
        let mut any_missing = false;
        for index in 0..self.bibite_spawns.len() {
            let row = &self.bibite_spawns[index];
            let current = if row.spawn_type == settings::SpawnType::OneTime {
                row.total_spawned.max(0) as usize
            } else {
                self.spawn_row_species[index]
                    .map_or(0, |species| self.species_subtree_count(species))
            };
            descendants.push(current);
            let minimum = row.minimum.max(0) as usize;
            if !row.path.is_empty() && current < minimum {
                any_missing = true;
            }
        }
        if !any_missing {
            return 0;
        }

        let mut spawned_total = 0;
        // Clone the rows so the loop can mutate `spawn_progress` /
        // `bibite_spawns[index]` while iterating.
        let rows = self.bibite_spawns.clone();
        for (index, row) in rows.iter().enumerate() {
            let row = row.clone();
            if row.path.is_empty() || n_to_limit == 0 {
                continue;
            }
            let one_time = row.spawn_type == settings::SpawnType::OneTime;
            let minimum = row.minimum.max(0) as usize;
            let current = descendants[index];
            if current >= minimum {
                continue;
            }
            let missing = minimum - current;
            if one_time {
                self.spawn_progress[index] = (missing as f32 + 0.1) * row.spawn_priority;
            } else if share_total > 0.0 {
                self.spawn_progress[index] +=
                    rate * (row.spawn_priority.max(0.0) / share_total) * delay;
            }
            let Some(template) = self.template_for_path(&row.path).cloned() else {
                continue;
            };
            let cap = missing.min(n_to_limit);
            let mut row_spawned = 0;
            while self.spawn_progress[index] >= 1.0 && row_spawned < cap {
                self.spawn_progress[index] -= 1.0;
                let pos = self.spawn_position_for_row(row.spawn_zone);
                match self.spawn_bibite_from_template(
                    &template,
                    row.growth_at_spawn,
                    row.tagging,
                    &row.tag,
                    pos,
                    row.randomize_genes,
                ) {
                    Ok(id) => {
                        row_spawned += 1;
                        n_to_limit -= 1;
                        self.bibite_spawns[index].total_spawned += 1;
                        if self.spawn_row_species[index].is_none() {
                            self.spawn_row_species[index] =
                                self.bibites.get(id).and_then(|record| record.meta.species);
                        }
                    }
                    Err(_) => break,
                }
            }
            spawned_total += row_spawned;
        }
        spawned_total
    }

    /// Live members (bibites+eggs) in a species subtree, matching
    /// `Species.GetDescendantCount` (`Species.cs:81-88`).
    pub(super) fn species_subtree_count(&self, root: crate::ids::SpeciesId) -> usize {
        let mut total = 0;
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(record) = self.species.get(id) else {
                continue;
            };
            total += record.stats.count as usize;
            stack.extend(record.children.iter().copied());
        }
        total
    }

    /// Continuous spawner tick (1 s scaled cadence in the game): runs the
    /// fresh-scenario spawner coroutine if it was started.
    pub fn step_spawner(&mut self, dt: f32) -> usize {
        if self.spawn_progress.is_empty() {
            return 0;
        }
        self.spawner_accumulator += dt;
        let mut spawned = 0;
        // At normal fixed dt this runs at most once; loop only for large dt.
        while self.spawner_accumulator >= 1.0 {
            self.spawner_accumulator -= 1.0;
            spawned += self.spawner_iteration(1.0);
        }
        spawned
    }

    /// Initial plant seeding for every zone (spec §8.2).
    pub fn initial_seeding(&mut self) -> SeedingReport {
        self.zones
            .initial_seeding(&mut self.pellets, &mut self.hash, None)
    }

    /// Initial seeding with an optional red-death safe radius (spec §1.4/§7.2).
    pub fn initial_seeding_with_red_death(&mut self, safe_radius: Option<f32>) -> SeedingReport {
        let report = self
            .zones
            .initial_seeding(&mut self.pellets, &mut self.hash, safe_radius);
        self.accounting.seeded_plant_energy += report.seeded_plant_energy;
        self.accounting.seeded_meat_energy += report.seeded_meat_energy;
        report
    }

    /// **Canonical tick** (`docs/INTERFACES.md` §6, `Here/`).
    ///
    /// Order: clock → tools positioning/phero towers → zones → world sensing
    /// (FOV on the look-up/sense throttles, pheromone sensing every tick) →
    /// body tick → egg incubation/hatch → pheromone dissipation → pellet decay →
    /// rad towers → Red Death → colour killers → pellet producers → physics →
    /// events/species/stats → spatial-hash reconciliation.
    ///
    /// Deliberately deferred (documented in the W4 report): settings animators
    /// (phase 2) and the game-native metric engine; everything else in §9.2 is
    /// executed in this order, deterministic whatever the thread count.
    ///
    /// With more than one thread a tick runs one of two ways, and the world **measures which is faster** on the machine it is on
    /// ([`crate::pool_tuner::PoolTuner`]: it times its own ticks both ways, keeps the faster and looks at the other now and then; a
    /// size written into the code is right on one machine at best).
    ///
    /// *On the pool*: the whole tick runs on one of the pool's workers, and the stages of it that use the pool (some twenty a tick)
    /// are then calls from a worker, which pushes their chunks to its own queue and runs the ones nobody takes, and not hand-offs
    /// from the calling thread (which blocks until a worker has run the stage and is woken again, some 20 us each). The calling
    /// thread waits once a tick. *Inline*: the tick runs on the calling thread with no handle to the pool at all, so every stage runs
    /// inline (handing the tick to a worker would cost a third of a small one, and a stage that went to the pool from the calling
    /// thread would cost more than it saves). A world too small for any pool to pay is not timed at all. Gates that are not
    /// `adaptive` ([`crate::sim::ParallelGates::FIXED`], `ALWAYS`, `EAGER`) choose by the size of the world alone
    /// ([`crate::sim::ParallelGates::pool_has_work_for`]). Which way a tick runs never changes what it computes.
    pub fn tick(&mut self) {
        let choice = self.choose_tick_arm();
        self.tick_in(choice);
    }

    /// How the next tick runs: inline in a world of one thread, by the world's size with gates that are not `adaptive`, and as the
    /// tuner says otherwise.
    pub(super) fn choose_tick_arm(&mut self) -> Choice {
        let bibites = self.bibites.len();
        let bodies = bibites + self.pellets.len() + self.eggs.len();
        if self.threads <= 1 {
            Choice {
                arm: Arm::Inline,
                timed: false,
            }
        } else if self.parallel_gates.adaptive {
            self.pool_tuner.choose(WorldSize { bibites, bodies })
        } else {
            let pooled = self.parallel_gates.pool_has_work_for(bibites, bodies);
            Choice {
                arm: if pooled { Arm::Pooled(0) } else { Arm::Inline },
                timed: false,
            }
        }
    }

    /// One tick, run the way `choice` says (the tuner's `choice`, or whatever way a test wants: a world may change from one way to
    /// the other tick by tick, and the results do not change). The tick is timed for the tuner when `choice.timed`.
    pub(crate) fn tick_in(&mut self, choice: Choice) {
        self.pool_wanted = choice.arm.is_pooled() && self.threads > 1;
        if let Arm::Pooled(level) = choice.arm {
            // The level of the pool says how eagerly the stages use it (what a measuring world has the sizes of the stages for; the others keep theirs).
            let gates = if self.parallel_gates.adaptive {
                self.parallel_gates.pooled_level(level)
            } else {
                self.parallel_gates
            };
            if gates != self.active_gates {
                self.active_gates = gates;
                self.bibites.set_parallel_gates(gates);
            }
        }
        let started = choice.timed.then(Instant::now);
        if self.pool_wanted {
            self.ensure_sensing_pool();
            self.tick_stages();
        } else {
            self.sensing_pool = None;
            self.tick_stages();
        }
        if let Some(started) = started {
            let nanos = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
            self.pool_tuner.record(nanos);
        }
    }

    /// The stages of [`World::tick`], on whichever thread runs them: one logical tick of `1 / sim_tps` simulated seconds, made of
    /// one `FixedUpdate` at `speed >= 1` or in [`SlowMotionMode::Constant`], and of several shorter ones below 1x in
    /// [`SlowMotionMode::Vanilla`] (SPEC-001 D2/D5, SPEC-035 D2/D3).
    pub(super) fn tick_stages(&mut self) {
        // The tick's length is the settings' rate: a tool that wrote `settings.sim_tps` itself (instead of [`World::set_sim_tps`] or
        // [`World::apply_settings`]) is followed here, so the clock and the bodies (which read the rate from the settings) never disagree.
        if self.settings.sim_tps > 0 && self.clock.tps() != self.settings.sim_tps {
            self.clock.set_tps(self.settings.sim_tps);
        }
        let base = self.clock.dt();
        let start = Instant::now();
        self.clock.step();
        self.mark_phase(Phase::Clock, start);
        if self.speed >= 1.0 || self.slow_motion == SlowMotionMode::Constant {
            self.steps_last_tick = 1;
            self.fixed_update(base);
        } else {
            // `Time.fixedDeltaTime = base * timeScale`: each step is that long, and the tick runs the steps that fit in it.
            let dt_step = base * self.speed;
            // The bodies read the step's length from the settings (`step_dt`): `(1 / sim_tps) * speed`, the same `dt_step` bit for bit.
            self.settings.step_scale = self.speed;
            let speed = accumulator_speed(self.speed);
            let mut steps = 0;
            self.slow_step_acc += 1.0;
            while self.slow_step_acc + SLOW_STEP_EPSILON >= speed {
                self.fixed_update(dt_step);
                self.slow_step_acc = (self.slow_step_acc - speed).max(0.0);
                steps += 1;
            }
            self.steps_last_tick = steps;
            self.settings.step_scale = 1.0;
        }
        self.phase_timings.tick_complete();
    }

    /// One `FixedUpdate` of `dt` simulated seconds: every stage of the tick, in the game's order.
    fn fixed_update(&mut self, dt: f32) {
        // `TimeKeeper.FixedUpdate`: `simulatedTime += fixedDeltaTime`.
        self.simulated_time += f64::from(dt);
        // Phase 2: settings animators (0.1 s manager cadence).
        let start = Instant::now();
        self.step_settings_animators(dt);
        self.mark_phase(Phase::Animators, start);
        let start = Instant::now();
        self.step_tools(dt); // phase 3
        self.mark_phase(Phase::Tools, start);
        let start = Instant::now();
        self.step_zones(dt); // phase 4
        self.refresh_zone_circles();
        self.mark_phase(Phase::Zones, start);
        let start = Instant::now();
        self.step_sensing(); // phase 5a (world senses before the body tick)
        self.mark_phase(Phase::Sensing, start);
        let start = Instant::now();
        self.step_body(dt); // phase 5b
        // The chunks the bites ripped off zone pellets become children of those zones' pellet holders.
        for (chunk, zone) in self.pellets.take_ripped_chunks() {
            if let Some(zone) = self.zones.get_mut(zone) {
                zone.adopt_chunk(chunk);
            }
        }
        self.mark_phase(Phase::Body, start);
        let start = Instant::now();
        self.step_eggs(dt); // phase 6
        self.mark_phase(Phase::Eggs, start);
        let start = Instant::now();
        self.step_pheromones(dt); // phase 7
        self.mark_phase(Phase::Pheromones, start);
        let start = Instant::now();
        self.step_decay(dt); // phase 8
        self.mark_phase(Phase::Decay, start);
        let start = Instant::now();
        self.step_rad_zones(); // phase 9 (isRad bibites' RadioZone triggers)
        self.step_rad_towers(dt); // phase 9
        self.mark_phase(Phase::Rad, start);
        let start = Instant::now();
        self.step_red_death_phase(dt); // phase 10
        self.mark_phase(Phase::RedDeath, start);
        let start = Instant::now();
        self.step_color_killers(dt); // phase 11
        self.mark_phase(Phase::ColourKillers, start);
        let start = Instant::now();
        self.step_pellet_producers(dt); // phase 12
        self.mark_phase(Phase::Producers, start);
        let start = Instant::now();
        self.step_death_resolution(); // world-inflicted kills become corpses/events
        self.mark_phase(Phase::Deaths, start);
        let start = Instant::now();
        self.step_physics(); // phase 13 (+ collision callbacks in the bridge)
        self.mark_phase(Phase::Physics, start);
        let start = Instant::now();
        self.step_events_and_stats(dt); // phase 14/15
        let _ = self.step_spawner(dt); // game spawner coroutine (1 s scaled)
        self.step_data_logger(dt);
        self.mark_phase(Phase::Events, start);
        let start = Instant::now();
        self.sync_all_hashes();
        self.mark_phase(Phase::HashSync, start);
    }

    /// `DataLogger.FixedUpdate`: once per simulated minute, logs every stream
    /// (`s.Log()`).
    pub(super) fn step_data_logger(&mut self, dt: f32) {
        if !self.data_logger.advance(dt) {
            return;
        }
        let points = self.data_points();
        // `GetBirthDeathCount(peek: false)` starts the next minute's count afresh.
        self.data_logger.hatches_since_log = 0;
        self.data_logger.deaths_since_log = 0;
        self.data_logger.log(&points);
        // `nMinutes++`: a full hour logs the distribution of the genes.
        if self.data_logger.count_minute() {
            let buckets = self.current_genes_buckets();
            self.data_logger.genes.push(buckets);
        }
    }

    /// One gene of [`Self::current_genes_buckets`] (what the Gene Analysis page shows, and asks for again each frame while it is
    /// open).
    #[must_use]
    pub fn current_gene_point(&self, gene: usize) -> crate::genes_log::GenesBucketPoint {
        let mut values = Vec::with_capacity(self.bibites.len() + self.eggs.len());
        for (_, record) in self.bibites.iter() {
            if !record.body.dead {
                values.push(record.genome.genes[gene]);
            }
        }
        for id in self.eggs.ids() {
            if let Some(egg) = self.eggs.get(id) {
                values.push(egg.genome.genes[gene]);
            }
        }
        crate::genes_log::GenesBucketPoint::from_values(&values, gene)
    }

    /// `BibiteTracker.GetCurrentGenesBuckets`: the distribution of every gene over the living bibites and the eggs (what the Gene
    /// Analysis page shows as "Now", and what the genes stream logs once an hour).
    #[must_use]
    pub fn current_genes_buckets(&self) -> crate::genes_log::GenesBuckets {
        let mut genes = Vec::with_capacity(self.bibites.len() + self.eggs.len());
        for (_, record) in self.bibites.iter() {
            if !record.body.dead {
                genes.push(record.genome.genes);
            }
        }
        for id in self.eggs.ids() {
            if let Some(egg) = self.eggs.get(id) {
                genes.push(egg.genome.genes);
            }
        }
        crate::genes_log::GenesBuckets::from_genes(&genes)
    }

    /// `BibiteTracker.Get*Data(peek: true)`: the current point of every stream, in the order of
    /// [`crate::datalog::DataLogger::groups`]. The Graphs panel plots it as the newest value
    /// (`IDataPointStream.PeekCurrentDataPoint`).
    #[must_use]
    pub fn data_points(&self) -> Vec<Vec<f32>> {
        let fat_density = self.settings.materials.fat.energy_density;
        let mut bibite_biomass = 0.0_f32;
        let mut ages: Vec<f32> = Vec::new();
        let mut eggs_laid: Vec<u32> = Vec::new();
        let (mut node_min, mut node_max, mut node_sum) = (u32::MAX, 0_u32, 0_u64);
        let (mut syn_min, mut syn_max, mut syn_sum) = (u32::MAX, 0_u32, 0_u64);
        let mut note_brain = |nodes: u32, synapses: u32| {
            node_min = node_min.min(nodes);
            node_max = node_max.max(nodes);
            node_sum += u64::from(nodes);
            syn_min = syn_min.min(synapses);
            syn_max = syn_max.max(synapses);
            syn_sum += u64::from(synapses);
        };
        let mut n_live = 0_usize;
        for (_, record) in self.bibites.iter() {
            // `BibiteTracker.bibites` only holds living bibites (`BibiteDeath`
            // removes them), so corpses are excluded from every stream.
            if !record.body.dead {
                n_live += 1;
                let extra = record.egg_layer.progress * record.egg_layer.egg_energy
                    + record.fat.amount * fat_density;
                bibite_biomass += record.body.total_energy(extra);
                // `BibiteTracker.GetAgeData`: ages (hours) of tracked bibites.
                ages.push(record.clock.time_alive / 3600.0);
                eggs_laid.push(record.egg_layer.n_laid);
                note_brain(
                    record.brain.used_input_mask().count_ones()
                        + record.brain.used_output_mask().count_ones()
                        + record.brain.hidden_count() as u32,
                    record.brain.synapse_count() as u32,
                );
            }
        }
        let mut egg_energy = 0.0_f32;
        for id in self.eggs.ids() {
            if let Some(egg) = self.eggs.get(id) {
                egg_energy += egg.hatch.energy;
                note_brain(
                    egg.brain.used_input_mask().count_ones()
                        + egg.brain.used_output_mask().count_ones()
                        + egg.brain.hidden_count() as u32,
                    egg.brain.synapse_count() as u32,
                );
            }
        }
        let pellets = self.pellets.counts();
        let n_entities = n_live + self.eggs.len();
        ages.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        eggs_laid.sort_unstable();
        let n = ages.len();
        let age_point = if n < 1 {
            vec![0.0; 4]
        } else {
            vec![ages[n / 4], ages[n / 2], ages[3 * n / 4], ages[n - 1]]
        };
        let n_eggs_laid = eggs_laid.len();
        let eggs_point = if n_eggs_laid < 1 {
            vec![0.0; 6]
        } else {
            let sum: u32 = eggs_laid.iter().sum();
            vec![
                eggs_laid[n_eggs_laid / 2] as f32,
                eggs_laid[7 * n_eggs_laid / 10] as f32,
                eggs_laid[8 * n_eggs_laid / 10] as f32,
                eggs_laid[9 * n_eggs_laid / 10] as f32,
                eggs_laid[n_eggs_laid - 1] as f32,
                sum as f32 / n_eggs_laid as f32,
            ]
        };
        let brain_point = if n_entities < 1 || node_min == u32::MAX {
            vec![0.0; 6]
        } else {
            vec![
                node_min as f32,
                node_sum as f32 / n_entities as f32,
                node_max as f32,
                syn_min as f32,
                syn_sum as f32 / n_entities as f32,
                syn_max as f32,
            ]
        };
        // `BibiteTracker.nBirth` counts hatches only (`StartBody`), `nDeath` every
        // tracked death.
        let births = self.data_logger.hatches_since_log;
        let deaths = self.data_logger.deaths_since_log;
        vec![
            vec![
                bibite_biomass + egg_energy,
                pellets.plant_biomass as f32,
                pellets.meat_biomass as f32,
                self.zones.free_biomass(),
            ],
            vec![
                n_entities as f32,
                pellets.plant_count as f32,
                pellets.meat_count as f32,
            ],
            age_point,
            brain_point,
            self.data_logger.death_age_point(),
            eggs_point,
            vec![births as f32, deaths as f32],
        ]
    }

    /// `BibiteBody.StartBody` / `StartBodyAtGrowthAndNormalize` (cs:436-438,
    /// 454-456): a newborn's brain, vision-sensing and vision-lookup counters
    /// start at `Random.Range(0, period)` so births are not phase-locked.
    pub(super) fn randomize_sense_phase(&mut self, id: BibiteId) {
        let brain = self.settings.brain_tps.max(1) as usize;
        let lookup = self.settings.vision_lookup_updates.max(1) as usize;
        let sense = self.settings.vision_sense_updates.max(1) as usize;
        let brain_counter = self.rng.usize_below(brain) as u32;
        let sense_counter = self.rng.usize_below(sense) as u32;
        let lookup_counter = self.rng.usize_below(lookup) as u32;
        if let Some(throttle) = self.bibites.sense_throttle_mut(id) {
            throttle.brain_counter = brain_counter;
            throttle.sense_counter = sense_counter;
            throttle.lookup_counter = lookup_counter;
        }
    }

    /// Records a phase duration in nanoseconds (the body and physics phases also hand over their stages' times).
    #[inline]
    pub(super) fn mark_phase(&mut self, phase: Phase, start: Instant) {
        self.phase_timings
            .add(phase, start.elapsed().as_nanos() as u64);
        if matches!(phase, Phase::Body | Phase::Physics) {
            self.bibite_scratch
                .drain_clocks(&mut self.phase_timings, &mut self.load_stats);
        }
    }

    /// Per-phase wall-time breakdown accumulated since construction/last reset.
    #[inline]
    pub fn phase_timings(&self) -> &PhaseTimings {
        &self.phase_timings
    }

    /// How much work the ticks held since the last reset of the phase timings.
    #[must_use]
    pub fn load_stats(&self) -> crate::sim::LoadStats {
        self.load_stats
    }

    /// How much the physics phase copied bodies and used the pool since the last reset of the phase timings (SPEC-077 T7).
    #[must_use]
    pub fn physics_work(&self) -> crate::sim::PhysicsWork {
        self.bibite_scratch.physics_work()
    }

    /// Resets the phase timing accumulators and the load counters (bench harnesses).
    pub fn reset_phase_timings(&mut self) {
        self.bibite_scratch.reset_physics_work();
        self.load_stats = crate::sim::LoadStats::default();
        self.phase_timings.reset();
    }

    /// What the resting-pellet layer of the physics bridge did (all zero while the world has too few pellets for it).
    #[must_use]
    pub fn pellet_sleep_stats(&self) -> crate::pellet_sleep::SleepStats {
        self.bibite_scratch.pellet_sleep_stats()
    }

    /// What the resting-corpse layer of the physics bridge did (SPEC-041 etapa 5) and what the bridge walked (SPEC-059).
    #[must_use]
    pub fn corpse_bridge_stats(&self) -> crate::body::CorpseSleepStats {
        self.bibite_scratch.corpse_walk_stats()
    }

    /// Tests: what the resting-corpse layer of the physics bridge did (SPEC-041 etapa 5).
    #[cfg(test)]
    pub(crate) fn corpse_sleep_stats(&self) -> crate::body::CorpseSleepStats {
        self.bibite_scratch.corpse_sleep_stats()
    }

    /// Tests: lets the resting-corpse layer put corpses to sleep or not (SPEC-041 etapa 5).
    #[cfg(test)]
    pub(crate) fn set_corpse_sleep(&mut self, on: bool) {
        self.bibite_scratch.set_corpse_sleep(on);
    }

    /// Tests: makes the body of everything in the physics step, touched or not (SPEC-077, D6).
    #[cfg(test)]
    pub(crate) fn set_make_all_bodies(&mut self, on: bool) {
        self.bibite_scratch.set_make_all_bodies(on);
    }

    /// Tests: lets the resting-pellet layer coast pellets or not (SPEC-041 etapa 4).
    #[cfg(test)]
    pub(crate) fn set_pellet_coasting(&mut self, on: bool) {
        self.bibite_scratch.set_pellet_coasting(on);
    }

    /// How the bibites' pass-B turns were shared out between the worker pool and the calling thread on the ticks that ran in
    /// parallel (all zero for a serial world); observational, for the bench tables and the tests.
    #[must_use]
    pub fn pass_b_lanes(&self) -> crate::body::PassBLanes {
        self.bibite_scratch.pass_b_lanes()
    }

    /// Sets the number of worker threads of the tick.
    ///
    /// `0` means "automatic" (`std::thread::available_parallelism`), `1` forces
    /// the serial path (what a new world has), `n >= 2` enables the persistent
    /// worker pool, created on the first tick. Every stage that can use the pool
    /// then uses as many workers as it has chunks of work for ([`crate::sim::ParallelGates::SCALED`], the
    /// gates a world starts with; [`World::set_parallel_gates`] changes them): a world of a few hundred
    /// bibites ticks on the calling thread, a bigger one puts more of the pool to work, the biggest all of it. Serial
    /// and parallel runs are bit-identical; only which thread computes each item changes.
    pub fn set_threads(&mut self, threads: usize) {
        let requested = if threads == 0 {
            // Automatic: the workers the machine's calibration found the best ([`crate::calibration`]), or every thread the machine has.
            crate::sim::machine_profile()
                .map(|profile| profile.workers)
                .unwrap_or_else(|| {
                    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
                })
        } else {
            threads
        }
        .max(1);
        if requested == self.threads {
            return;
        }
        self.threads = requested;
        // The pool is built on the first tick that can use it (`ensure_sensing_pool`), and what was timed was for another pool.
        self.sensing_pool = None;
        self.pool_tuner.reset();
        // Keep the body store's parallel brain path in sync with --threads:
        // 1 forces serial, n uses the body-owned threshold/gating. Physics
        // parallel stages use the same configured worker count.
        self.bibites.set_brain_threads(requested);
        self.sensing_worker_scratch
            .resize_with(requested, QueryScratch::new);
        self.sensing_chunks.resize_with(requested, Vec::new);
    }

    /// How much work each stage of the tick needs per chunk to use the worker pool (see [`crate::sim::ParallelGates`]).
    #[must_use]
    pub fn parallel_gates(&self) -> crate::sim::ParallelGates {
        self.parallel_gates
    }

    /// Sets how much work each stage needs per chunk to run on the worker pool (the results never depend on it; the tests
    /// lower it to run every parallel path on a small world).
    pub fn set_parallel_gates(&mut self, gates: crate::sim::ParallelGates) {
        self.parallel_gates = gates;
        self.active_gates = gates;
        self.bibites.set_parallel_gates(gates);
        self.pool_tuner = PoolTuner::new(gates.pool_prior());
    }

    /// Takes the calibration of the machine ([`crate::sim::machine_profile`]) now, or the reference machine's numbers when there is none (the
    /// player switched it off): its workers (a world that was set to a number of threads by hand keeps that: pass `automatic` false) and
    /// its first guess of where the pool pays, which the world's pool tuner then starts from. The world keeps ticking the same: nothing a
    /// tick computes depends on any of it.
    pub fn apply_machine_profile(&mut self, automatic: bool) {
        if automatic {
            self.set_threads(0);
        }
        // (`calibrated` is the profile's gates, the reference machine's when there is no profile, or the ones `RUSTIBITES_GATES` names.) A
        // world whose gates were set by hand (a benchmark, a test: not measuring) keeps them.
        let gates = crate::sim::ParallelGates::calibrated();
        if self.parallel_gates.adaptive && self.parallel_gates != gates {
            self.set_parallel_gates(gates);
        }
    }

    /// What the world's pool tuner has done so far: ticks each way, probes, switches and the mean tick time of each way (all zero for
    /// a world that does not measure: one thread, or gates that are not `adaptive`).
    #[must_use]
    pub fn pool_tuner_stats(&self) -> PoolTunerStats {
        self.pool_tuner.stats()
    }

    /// Whether the next tick may not start a probe of the pool tuner (SPEC-044): the caller says it when that tick lands on a frame that is
    /// already long. Which way a tick runs never changes what it computes, so this only moves the probe to a tick that can take it.
    pub fn hold_pool_probes(&mut self, hold: bool) {
        self.pool_tuner.hold_probes(hold);
    }

    /// The way the world's ticks run between probes of the others: inline, or on the pool at a level (inline for a world that does not measure).
    #[must_use]
    pub fn pool_arm(&self) -> Arm {
        self.pool_tuner.incumbent()
    }

    /// The changes of that way since the last call (the last 32 at most), for the logs.
    pub fn take_pool_switches(&mut self) -> Vec<PoolSwitch> {
        self.pool_tuner.take_switches()
    }

    /// Creates the persistent pool on first use by a gated parallel phase.
    pub(super) fn ensure_sensing_pool(&mut self) {
        if self.threads > 1 && self.pool_wanted && self.sensing_pool.is_none() {
            self.sensing_pool = Some(ThreadPool::new(self.threads));
        }
    }

    /// Workers the stages of the tick that runs may use: the pool's, or 1 when the world has no pool (one thread, or too small
    /// for it).
    pub(super) fn pool_threads(&self) -> usize {
        self.sensing_pool.as_ref().map_or(1, ThreadPool::threads)
    }

    /// Number of sensing worker threads currently configured (1 = serial).
    #[inline]
    pub fn threads(&self) -> usize {
        self.threads
    }

    /// Serial/parallel execution handle for body/physics work.
    ///
    /// Borrows the persistent world pool (`Serial` when `threads == 1`, and during the ticks of a world too small for the pool). The
    /// returned handle only accepts **owned** chunk payloads, so workers cannot
    /// alias mutable world state; callers pass immutable snapshots inside the
    /// payload/context and merge results in chunk order.
    #[inline]
    pub fn executor(&self) -> crate::sim::ParallelExecutor<'_> {
        crate::sim::ParallelExecutor::new(self.sensing_pool.as_ref())
    }

    /// Advances `ticks` ticks.
    pub fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.tick();
        }
    }

    /// Global statistics collector (latest sample + running counters).
    #[inline]
    pub fn stats(&self) -> &SimStats {
        &self.stats
    }

    /// Cached bibite counts and population means for the HUD.
    ///
    /// Refreshes only slots that changed since the last world phase, then
    /// returns the maintained totals in constant time with respect to the
    /// population.
    pub fn hud_population_stats(&mut self) -> (u32, u32, f32, f32) {
        self.bibites.refresh_summaries();
        self.bibites.hud_population_stats()
    }

    /// Collects a statistics sample (parity `ticks.jsonl` record groups).
    ///
    /// Safe to call after any tick; the sample also resets the since-sample
    /// lifecycle/behaviour accumulators.
    /// Snapshots per-bibite body `FeedingCounters` and turns them into the
    /// interval deltas used by §6.1 feeding rates + conservation accounting.
    pub(super) fn update_feeding_interval(&mut self) {
        let mut interval = FeedingInterval::default();
        let mut updates: Vec<(usize, u32, crate::body::FeedingCounters)> = Vec::new();
        for (id, record) in self.bibites.iter() {
            let slot = id.handle().slot() as usize;
            let current_generation = id.handle().generation();
            let current = record.feeding;
            let previous = self
                .feeding_prev
                .get(slot)
                .copied()
                .flatten()
                .filter(|(generation, _)| *generation == current_generation)
                .map(|(_, counters)| counters);
            let old = previous.unwrap_or_default();
            let plant_bites = current
                .plant_bite_events
                .saturating_sub(old.plant_bite_events);
            let meat_bites = current
                .meat_bite_events
                .saturating_sub(old.meat_bite_events);
            let bibite_bites = current
                .bibite_bite_events
                .saturating_sub(old.bibite_bite_events);
            interval.plant_bite_events += plant_bites;
            interval.meat_bite_events += meat_bites;
            interval.bibite_bite_events += bibite_bites;
            interval.bibite_damage_dealt +=
                (current.bibite_damage_dealt - old.bibite_damage_dealt).max(0.0);
            interval.plant_consumed_u2 +=
                (current.plant_consumed_u2 - old.plant_consumed_u2).max(0.0);
            interval.meat_consumed_u2 += (current.meat_consumed_u2 - old.meat_consumed_u2).max(0.0);
            interval.stomach_energy_gain_e +=
                (current.stomach_energy_gain_e - old.stomach_energy_gain_e).max(0.0);
            interval.energy_gained_e += (current.energy_gained_e - old.energy_gained_e).max(0.0);
            interval.energy_spent_e += (current.energy_spent_e - old.energy_spent_e).max(0.0);
            interval.live_seconds += (current.live_seconds - old.live_seconds).max(0.0);
            updates.push((slot, current_generation, current));
        }
        let needed = updates
            .iter()
            .map(|(slot, _, _)| slot + 1)
            .max()
            .unwrap_or(0);
        if self.feeding_prev.len() < needed {
            self.feeding_prev.resize(needed, None);
        }
        for (slot, generation, counters) in updates {
            self.feeding_prev[slot] = Some((generation, counters));
        }
        self.accounting.consumed_plant_u2 += interval.plant_consumed_u2;
        self.accounting.consumed_meat_u2 += interval.meat_consumed_u2;
        self.accounting.consumed_plant_energy +=
            interval.plant_consumed_u2 * f64::from(self.settings.materials.plant.energy_density);
        self.accounting.consumed_meat_energy +=
            interval.meat_consumed_u2 * f64::from(self.settings.materials.meat.energy_density);
        self.feeding_interval = interval;
    }

    /// Body-owned corpse/rip/meat creation is not routed through the zone
    /// ledger; account the positive meat-stock delta created during a body
    /// phase so `produced_meat_energy` covers corpse/rip/attack overflow.
    pub(super) fn account_body_meat_creation(&mut self, before_energy: f64) {
        let after = self.pellets.counts().meat_biomass;
        let created = (after - before_energy).max(0.0);
        self.accounting.produced_meat_energy += created;
    }

    /// Cumulative runtime-only pellet conservation counters.
    #[inline]
    pub fn conservation_totals(&self) -> ConservationTotals {
        self.accounting
    }

    /// Feeding-counter deltas since the previous stats sample.
    #[inline]
    pub fn feeding_interval(&self) -> FeedingInterval {
        self.feeding_interval
    }

    /// Snapshots conservation counters + live pellet stock for identity checks.
    pub fn conservation_snapshot(&mut self) -> ConservationSnapshot {
        self.update_feeding_interval();
        let counts = self.pellets.counts();
        ConservationSnapshot {
            totals: self.accounting,
            stock_plant_energy: counts.plant_biomass,
            stock_meat_energy: counts.meat_biomass,
            terms_missing: false,
        }
    }

    /// Forgets the contact impulses the physics carries between ticks (warm starting). A restored checkpoint and a loaded save start without
    /// them, so a run that is to match its own restore calls this where the checkpoint is taken.
    pub fn forget_contact_impulses(&mut self) {
        self.bibite_scratch.forget_contact_impulses();
    }

    /// Captures the deterministic checkpoint state for a bit-identical resume.
    ///
    /// Base fields (clock/time/RNG/throttles/red death) follow
    /// [`SimSnapshot`]; entity-arena and world runtime state travel in
    /// extension sections (see `docs/design/CHECKPOINT_STATE.md`).
    pub fn capture_checkpoint_state(
        &self,
    ) -> std::result::Result<SimSnapshot, crate::sim::SnapshotError> {
        // Preflight for 100k-scale worlds: the data would exceed the encoded
        // snapshot payload budget, so fail cleanly before allocating the arena.
        let estimated = checkpoint_payload_estimate(self.bibites.len(), self.pellets.len());
        if estimated > crate::sim::payload_limit() {
            return Err(crate::sim::SnapshotError::LimitExceeded(
                "checkpoint payload (world too large; >100k unsupported)",
            ));
        }
        let mut snapshot = SimSnapshot::new(
            self.clock.tick(),
            self.clock.tps(),
            self.simulated_time,
            self.rng.state(),
        );
        snapshot.zone_rngs = self
            .zones
            .zones
            .iter()
            .enumerate()
            .map(|(index, zone)| (index as u32, zone.capture_runtime().rng))
            .collect();
        snapshot.spawner_accumulator = self.spawner_accumulator;
        snapshot.decay_period = self.decay.period();
        snapshot.decay_progress = self.decay.progress();
        snapshot.animator_progress = self.animator_progress;
        snapshot.animator_started.clone_from(&self.animator_started);
        snapshot.animator_ended.clone_from(&self.animator_ended);
        snapshot.red_death_progress = self.tools.red_death.progress;
        snapshot.red_death_safe_radius = self.tools.red_death.safe_radius;
        let species = self.species.capture_checkpoint();
        snapshot.species_name_rng = Some(species.name_rng);
        snapshot.push_section(CHECKPOINT_SPECIES_TAG, species.encode())?;
        snapshot.push_section(
            CHECKPOINT_BIBITE_TAG,
            self.bibites.capture_checkpoint().encode(),
        )?;
        snapshot.push_section(CHECKPOINT_EGG_TAG, self.eggs.capture_checkpoint().encode())?;
        snapshot.push_section(CHECKPOINT_ZONE_TAG, self.zones.encode_runtime())?;
        snapshot.push_section(CHECKPOINT_ZONE_LOG_TAG, self.zones.encode_logs())?;
        snapshot.push_section(CHECKPOINT_PELLET_TAG, self.pellets.capture_checkpoint())?;
        snapshot.push_section(
            CHECKPOINT_PHEROMONE_TAG,
            self.pheromones.capture_checkpoint(),
        )?;
        snapshot.push_section(CHECKPOINT_TOOLS_TAG, capture_tools_checkpoint(&self.tools))?;
        snapshot.push_section(CHECKPOINT_HASH_TAG, self.hash.capture_checkpoint_bytes())?;
        snapshot.push_section(CHECKPOINT_BRAIN_TAG, capture_brain_checkpoint(self))?;
        snapshot.push_section(CHECKPOINT_STATS_TAG, self.stats.encode_checkpoint())?;
        let started = !self.spawn_progress.is_empty();
        let mut spawner = Vec::with_capacity(5 + self.bibite_spawns.len() * 9);
        spawner.extend_from_slice(&(self.bibite_spawns.len() as u32).to_le_bytes());
        spawner.push(u8::from(started));
        for row in 0..self.bibite_spawns.len() {
            let progress = if started {
                self.spawn_progress.get(row).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            spawner.extend_from_slice(&progress.to_bits().to_le_bytes());
            match if started {
                self.spawn_row_species.get(row).copied().flatten()
            } else {
                None
            } {
                Some(species) => {
                    spawner.push(1);
                    spawner.extend_from_slice(&species.value().to_le_bytes());
                }
                None => spawner.push(0),
            }
        }
        snapshot.push_section(CHECKPOINT_SPAWNER_TAG, spawner)?;
        // Only the game's slow motion has a cycle to carry: the section's presence is what marks the mode (SPEC-035 D5), so a constant
        // world keeps the bytes it had, at any speed.
        if self.slow_motion == SlowMotionMode::Vanilla
            && (self.speed.to_bits() != 1.0_f32.to_bits() || self.slow_step_acc.to_bits() != 0)
        {
            let mut slow = Vec::with_capacity(12);
            cp_push_f32(&mut slow, self.speed);
            cp_push_u64(&mut slow, self.slow_step_acc.to_bits());
            snapshot.push_section(CHECKPOINT_SLOW_MOTION_TAG, slow)?;
        }
        snapshot.push_section(
            CHECKPOINT_FINGERPRINT_TAG,
            crate::sim::state_fingerprint(self).to_le_bytes().to_vec(),
        )?;
        Ok(snapshot)
    }

    /// Restores a checkpoint snapshot produced by
    /// [`World::capture_checkpoint_state`] into a world loaded from the matching
    /// game save, then verifies the recorded state fingerprint.
    pub fn restore_checkpoint_state(&mut self, snapshot: &SimSnapshot) -> crate::error::Result<()> {
        if snapshot.sim_tps != self.clock.tps() {
            return Err(crate::error::Error::invalid_data(format!(
                "checkpoint sim_tps {} does not match world {}",
                snapshot.sim_tps,
                self.clock.tps()
            )));
        }
        let clock = snapshot.restore_clock().map_err(|error| {
            crate::error::Error::invalid_data(format!("invalid checkpoint clock: {error:?}"))
        })?;
        self.clock = clock;
        self.simulated_time = snapshot.simulated_time;
        self.data_logger = crate::datalog::DataLogger::new();
        self.bibite_scratch.reset_collision_tracking();
        if !self.rng.set_state(snapshot.rng) {
            return Err(crate::error::Error::invalid_data(
                "invalid checkpoint world RNG state",
            ));
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_BIBITE_TAG) {
            let bytes = bytes.as_slice();
            let arena = crate::body::BibiteCheckpointArena::decode(bytes)?;
            self.bibites.restore_checkpoint(arena)?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_EGG_TAG) {
            let bytes = bytes.as_slice();
            let arena = crate::body::EggCheckpointArena::decode(bytes)?;
            self.eggs.restore_checkpoint(arena)?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_BRAIN_TAG) {
            let bytes = bytes.as_slice();
            restore_brain_checkpoint(self, bytes)?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_SPECIES_TAG) {
            let bytes = bytes.as_slice();
            let species = crate::species::SpeciesCheckpoint::decode(bytes)?;
            self.species.restore_checkpoint(species)?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_ZONE_TAG) {
            let bytes = bytes.as_slice();
            let zones = crate::zone::ZoneStore::decode_runtime(bytes)?;
            self.zones.restore_runtime(&zones)?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_ZONE_LOG_TAG) {
            self.zones.restore_logs(bytes.as_slice())?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_PELLET_TAG) {
            let bytes = bytes.as_slice();
            self.pellets.restore_checkpoint(bytes)?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_PHEROMONE_TAG) {
            let bytes = bytes.as_slice();
            self.pheromones.restore_checkpoint(bytes)?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_TOOLS_TAG) {
            let bytes = bytes.as_slice();
            restore_tools_checkpoint(&mut self.tools, bytes)?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_STATS_TAG) {
            let bytes = bytes.as_slice();
            self.stats = crate::sim::SimStats::decode_checkpoint(bytes).map_err(|error| {
                crate::error::Error::invalid_data(format!("invalid stats section: {error:?}"))
            })?;
        }
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_SPAWNER_TAG) {
            let bytes = bytes.as_slice();
            let mut reader = CheckpointReader::new(bytes);
            let rows = reader.u32()? as usize;
            let started = reader.u8()? == 1;

            if rows != self.bibite_spawns.len() {
                return Err(crate::error::Error::invalid_data(format!(
                    "checkpoint spawner has {rows} rows, world has {}",
                    self.bibite_spawns.len()
                )));
            }
            if started {
                self.spawn_progress.resize(rows, 0.0);
                self.spawn_row_species.resize(rows, None);
                for row in 0..rows {
                    self.spawn_progress[row] = reader.f32()?;
                    self.spawn_row_species[row] = if reader.u8()? == 1 {
                        Some(crate::ids::SpeciesId::new(reader.u32()?))
                    } else {
                        None
                    };
                }
            } else {
                self.spawn_progress.clear();
                self.spawn_row_species.clear();
                for _ in 0..rows {
                    let _ = reader.f32()?;
                    if reader.u8()? == 1 {
                        let _ = reader.u32()?;
                    }
                }
            }
        }
        self.spawner_accumulator = snapshot.spawner_accumulator;
        // A checkpoint without the section was taken at 1x or in constant slow motion (the same state: the mode is left as this world has
        // it); one with it, in the game's slow motion (SPEC-035 D5).
        let (speed, slow_step_acc) = match snapshot.extension_payload(CHECKPOINT_SLOW_MOTION_TAG) {
            Some(bytes) => {
                let mut reader = CheckpointReader::new(bytes.as_slice());
                let payload = (reader.f32()?, f64::from_bits(reader.u64()?));
                self.set_slow_motion(SlowMotionMode::Vanilla);
                payload
            }
            None => (1.0, 0.0),
        };
        if !slow_step_acc.is_finite() || slow_step_acc < 0.0 {
            return Err(crate::error::Error::invalid_data(
                "invalid checkpoint slow-motion accumulator",
            ));
        }
        self.set_speed(speed)?;
        self.slow_step_acc = slow_step_acc;
        if snapshot.decay_period != self.decay.period() {
            return Err(crate::error::Error::invalid_data(
                "checkpoint decay period does not match world",
            ));
        }
        self.decay.set_progress(snapshot.decay_progress);
        self.animator_progress = snapshot.animator_progress;
        if snapshot.animator_started.len() == self.settings_changers.len() {
            self.animator_started.clone_from(&snapshot.animator_started);
            self.animator_ended.clone_from(&snapshot.animator_ended);
        }
        self.tools.red_death.progress = snapshot.red_death_progress;
        self.tools.red_death.safe_radius = snapshot.red_death_safe_radius;
        self.refresh_zone_circles();
        if let Some(bytes) = snapshot.extension_payload(CHECKPOINT_HASH_TAG) {
            let bytes = bytes.as_slice();
            self.hash.restore_checkpoint_bytes(bytes)?;
        } else {
            self.rebuild_hashes();
        }
        let recorded = snapshot
            .extension(CHECKPOINT_FINGERPRINT_TAG)
            .ok_or_else(|| {
                crate::error::Error::invalid_data(
                    "checkpoint is missing the world fingerprint section",
                )
            })?;
        if recorded.len() != 8 {
            return Err(crate::error::Error::invalid_data(
                "invalid checkpoint fingerprint section length",
            ));
        }
        let mut raw = [0u8; 8];
        raw.copy_from_slice(recorded);
        let expected = u64::from_le_bytes(raw);
        let actual = crate::sim::state_fingerprint(self);
        if actual != expected {
            return Err(crate::error::Error::invalid_data(format!(
                "checkpoint fingerprint mismatch: expected {expected:#x}, got {actual:#x}"
            )));
        }
        Ok(())
    }

    /// Collects a statistics sample (parity `ticks.jsonl` record groups) and
    /// updates the interval feeding/conservation counters first.
    pub fn sample_stats(&mut self) -> StatsSample {
        self.update_feeding_interval();
        let tick = self.clock.tick();
        let t = self.simulated_time as f32;
        let sample = crate::sim::collect_stats(self, tick, t);
        self.stats.record(sample.clone());
        sample
    }

    /// Adds a settings animator (settings-changer editor action). Returns its
    /// index in [`Self::settings_changers`]; the animator starts on its own
    /// `start` time and runs from the next animator phase.
    pub fn add_settings_changer(&mut self, changer: SettingsChanger) -> Result<usize> {
        changer.validate()?;
        self.settings_changers.push(changer);
        self.animator_started.push(false);
        self.animator_ended.push(false);
        Ok(self.settings_changers.len() - 1)
    }

    /// Removes a settings animator by index (UI delete action).
    pub fn remove_settings_changer(&mut self, index: usize) -> Option<SettingsChanger> {
        if index >= self.settings_changers.len() {
            return None;
        }
        if index < self.animator_started.len() {
            self.animator_started.remove(index);
        }
        if index < self.animator_ended.len() {
            self.animator_ended.remove(index);
        }
        Some(self.settings_changers.remove(index))
    }

    /// Whether a settings animator already animates the setting with this key (`ScenarioSettings.animatedSettings`): such a setting cannot be
    /// animated by a second animator, and while it is animated it cannot be edited by hand.
    #[must_use]
    pub fn is_animated(&self, key: &str) -> bool {
        self.settings_changers
            .iter()
            .any(|changer| changer.settings_bases.iter().any(|base| base.key == key))
    }

    /// Edits animator `index` (the animator editor's handle): the changed animator must still be valid (at least one point, the points in
    /// non-decreasing order of time - two may share a time, which is a jump - and a start that is not negative), otherwise nothing changes.
    pub fn edit_settings_changer(
        &mut self,
        index: usize,
        edit: impl FnOnce(&mut SettingsChanger),
    ) -> Result<()> {
        let Some(current) = self.settings_changers.get(index) else {
            return Err(Error::invalid_data("unknown settings animator"));
        };
        let mut changer = current.clone();
        edit(&mut changer);
        changer.validate()?;
        self.settings_changers[index] = changer;
        Ok(())
    }

    /// `SettingsChanger.AddBase`: animator `index` takes over the setting `key`, which it then multiplies by the curve from the value it has now
    /// (`value`). Refused (`false`) when another animator or this one already has it.
    pub fn add_changer_base(&mut self, index: usize, key: &str, value: f32) -> bool {
        if index >= self.settings_changers.len() || self.is_animated(key) {
            return false;
        }
        self.settings_changers[index]
            .settings_bases
            .push(settings::SettingBase {
                key: key.to_owned(),
                base: value,
            });
        true
    }

    /// Removes every settings animator (UI clear action).
    pub fn clear_settings_changers(&mut self) {
        self.settings_changers.clear();
        self.animator_started.clear();
        self.animator_ended.clear();
    }
}
