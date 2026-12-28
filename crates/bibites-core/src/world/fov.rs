use super::*;

/// Borrowed immutable view of the stores the sensing pass reads (zero store moves, zero `Arc`).
pub(crate) struct SensingData<'a> {
    pub(crate) bibites: &'a BibiteStore,
    pub(crate) pellets: &'a PelletStore,
    pub(crate) pheromones: &'a PheromoneStore,
    pub(crate) hash: &'a SpatialHash,
    pub(crate) settings: &'a SimSettings,
    pub(crate) red_death: RedDeathBloom,
}

/// One compute_senses result: optional senses/steering and optional cache refresh.
pub(crate) type SensingResult = Option<(
    Option<(SenseOutputs, Option<SteeringInputs>)>,
    Option<FovSeenCache>,
)>;

/// Computes one bibite's world senses (serial and parallel paths use exactly
/// this function, so both produce bit-identical results).
pub(crate) fn compute_senses(
    data: &SensingData<'_>,
    id: BibiteId,
    scratch: &mut QueryScratch,
) -> SensingResult {
    let bibites = &data.bibites;
    let (record, motion) = bibites.get_with_motion(id)?;
    if record.body.dead || !record.is_ready {
        return None;
    }
    let brain_tps = data.settings.brain_tps.max(1);
    let throttle = bibites.sense_throttle(id)?;
    let brain_tick = throttle.brain_counter + 1 >= brain_tps;
    let cadence = FovCadence::from_counters(
        brain_tick,
        throttle.lookup_counter,
        throttle.sense_counter,
        data.settings.vision_lookup_updates,
        data.settings.vision_sense_updates,
    );
    let phero_needed = record.brain.needs_pheromone_sensing();
    if !cadence.lookup_due && !cadence.sense_due && !phero_needed {
        return None;
    }

    // Lookup tick: refresh the cached seen-entity list (game `FindSeenEntities`).
    // Sense ticks read this cache; a freshly loaded save has an empty cache.
    let cache_update = if cadence.lookup_due {
        Some(fov_lookup_cache(data, record, motion, scratch))
    } else {
        None
    };

    let mut result = None;
    if cadence.sense_due || phero_needed {
        let mut senses = record.senses;
        let mut steering = None;
        if cadence.sense_due {
            let cache = cache_update.as_ref().unwrap_or(&record.fov_seen);
            let (fov_senses, fov_steering) = fov_senses_from_cache(data, record, motion, cache);
            senses = fov_senses;
            steering = fov_steering;
        }
        if phero_needed {
            // `delayed_phero` applies `pending_phero` on `brain_tick` and overwrites `pending_phero` every tick.
            // When `brain_tps > 1`, any tick where `brain_counter + 2 != brain_tps` will have its `pending_phero`
            // overwritten before the next `brain_tick` ever reads it, so skip the spatial query on those ticks.
            let phero_query_due = brain_tps == 1 || throttle.brain_counter + 2 == brain_tps;
            if !phero_query_due {
                if brain_tick {
                    senses.apply_pending_phero();
                }
            } else if data.pheromones.is_empty() && !data.red_death.enabled {
                delayed_phero(&mut senses, &senses::PheroSenses::default(), brain_tick);
            } else {
                let up = crate::math::unity::transform_up(motion.rot);
                let phero_radius = record.genome.gene(Gene::PheroSense).max(0.0);
                let mut accumulator = senses::PheroAccumulator::new(motion.pos);
                if !data.pheromones.is_empty() {
                    let spot_hits = data.hash.query_circle_unsorted(
                        motion.pos,
                        phero_radius,
                        ClassMask::PHEROMONE,
                        scratch,
                    );
                    for hit in spot_hits.hits {
                        let spot_id = crate::ids::PheromoneId::from_handle(hit.handle);
                        let Some(view) = data.pheromones.get(spot_id) else {
                            continue;
                        };
                        accumulator.add_spot(view.pos, view.heading, view.strength);
                    }
                }
                if data.red_death.enabled {
                    accumulator.add_red_death(data.red_death.safe_radius, phero_radius);
                }
                let phero = accumulator.finish(up);
                delayed_phero(&mut senses, &phero, brain_tick);
            }
        }
        result = Some((senses, steering));
    }
    Some((result, cache_update))
}

/// The game's order for the pheromone sense: a brain tick reads the values the fixed update before wrote (`Pherosense.pheroSum1..` and the angles are set at the end of every
/// fixed update, from the pose and the pheromones of that moment), and this tick's own values wait for the next one. A bibite that has not sensed yet (just loaded) reads zeros,
/// as a freshly loaded game does.
pub(super) fn delayed_phero(
    senses: &mut SenseOutputs,
    phero: &senses::PheroSenses,
    brain_tick: bool,
) {
    if brain_tick {
        senses.apply_pending_phero();
    }
    senses.set_pending_phero(phero);
}

/// `FieldOfView.FindSeenEntities`: overlap-query candidates only (the FOV cone
/// filter and per-object weights are applied later by `ComputeSenses`).
pub(super) fn fov_lookup_cache(
    data: &SensingData<'_>,
    record: &crate::body::BibiteRecord,
    motion: &crate::body::BodyMotion,
    scratch: &mut QueryScratch,
) -> FovSeenCache {
    let params = FovParams {
        view_radius: record.genome.gene(Gene::ViewRadius) * record.derived.d1_size,
        view_angle: record.genome.gene(Gene::ViewAngle),
        herd_separation_distance: record.genome.gene(Gene::HerdSeparationDistance)
            * record.derived.d1_size,
        separation_weight: record.genome.gene(Gene::HerdSeparationWeight),
        cohesion_weight: record.genome.gene(Gene::HerdCohesionWeight),
        alignment_weight: record.genome.gene(Gene::HerdAlignmentWeight),
    };
    let mask = FovMask::from_brain(&record.brain);
    let mut cache = FovSeenCache::default();
    if !params.is_enabled() || !mask.any() {
        return cache;
    }
    let want_pellets = (mask.plant || mask.meat) && !data.pellets.is_empty();
    let want_bibites = mask.bibite && data.bibites.len() > 1;
    if !want_pellets && !want_bibites {
        return cache;
    }
    let mut class_mask = ClassMask::NONE;
    if want_pellets {
        class_mask = class_mask.union(ClassMask::PELLET);
    }
    if want_bibites {
        class_mask = class_mask.union(ClassMask::BIBITE);
    }
    // `FieldOfView.cs:233-251`: one overlap query fills a single 128-slot
    // buffer shared by pellets and bibites. Views narrower than 225 degrees
    // use an oriented box ahead of the bibite; wider views use a circle of
    // `R + min(0.25R, 25)`.
    let radius = params.view_radius;
    let margin = (0.25 * radius).min(25.0);
    let half = params.view_angle / 2.0 * (std::f32::consts::PI / 180.0);
    let hits = if half < std::f32::consts::PI * 5.0 / 8.0 {
        let behind = (radius * half.cos()).min(0.0);
        let width = 2.0
            * radius
            * if params.view_angle > 180.0 {
                1.0
            } else {
                half.sin()
            };
        let size = Vec2::new(width + 2.0 * margin, radius - behind + 2.0 * margin);
        let up = crate::math::unity::transform_up(motion.rot);
        let center = motion.pos + up * ((radius + behind) / 2.0);
        data.hash
            .query_rotated_box(center, size * 0.5, motion.rot, class_mask, scratch)
    } else {
        data.hash
            .query_circle_unsorted(motion.pos, radius + margin, class_mask, scratch)
    };
    for hit in hits.hits {
        match hit.class {
            SpatialClass::Pellet => cache.pellets.push(PelletId::from_handle(hit.handle)),
            SpatialClass::Bibite => {
                let other = BibiteId::from_handle(hit.handle);
                if other != record.id {
                    cache.bibites.push(other);
                }
            }
            _ => {}
        }
    }
    cache
}

/// `FieldOfView.ComputeSenses` from the cached lookup list; live stores are
/// resolved here (game object refs), so positions/radii/health are current.
pub(super) fn fov_senses_from_cache(
    data: &SensingData<'_>,
    record: &crate::body::BibiteRecord,
    motion: &crate::body::BodyMotion,
    cache: &FovSeenCache,
) -> (SenseOutputs, Option<SteeringInputs>) {
    let mut senses = record.senses;
    let up = crate::math::unity::transform_up(motion.rot);
    let mut steering = None;
    let params = FovParams {
        view_radius: record.genome.gene(Gene::ViewRadius) * record.derived.d1_size,
        view_angle: record.genome.gene(Gene::ViewAngle),
        herd_separation_distance: record.genome.gene(Gene::HerdSeparationDistance)
            * record.derived.d1_size,
        separation_weight: record.genome.gene(Gene::HerdSeparationWeight),
        cohesion_weight: record.genome.gene(Gene::HerdCohesionWeight),
        alignment_weight: record.genome.gene(Gene::HerdAlignmentWeight),
    };
    let mask = FovMask::from_brain(&record.brain);
    if params.is_enabled() && mask.any() {
        let mut sensor = senses::FovSensor::new(motion.pos, up, params, mask);
        if mask.plant || mask.meat {
            for pellet in &cache.pellets {
                let Some((material, pos, radius, amount)) =
                    data.pellets.fov_candidate(*pellet, mask.plant, mask.meat)
                else {
                    continue;
                };
                // `FieldOfView.PelletIsHeld` compares the pellet with `held[i] = mouth.links[i].attachedRigidbody.transform`: a joint's `attachedRigidbody` is the body the
                // joint is ON (the holder), not the one it is connected to, so no pellet ever matches and a held pellet stays in the holder's view (measured 2026-11-18: a
                // shrek holding a plant pellet in front of its mouth reads PlantCloseness 1.0 in the game and 0.0 with the pellet left out).
                match material {
                    MaterialKind::Plant => sensor.add_plant(pos, radius, amount),
                    MaterialKind::Meat => sensor.add_meat(pos, radius, amount),
                    _ => {}
                }
            }
        }
        if mask.bibite {
            for other in &cache.bibites {
                if *other == record.id {
                    continue;
                }
                let Some((other_motion, d1_size)) = data.bibites.motion_and_size(*other) else {
                    continue;
                };
                // Only the row of motion is read before the cone test; the record is opened on visible hits.
                let side_radius = 4.5 * d1_size;
                sensor.add_bibite_lazy(other_motion.pos, side_radius, || {
                    let other_rec = data
                        .bibites
                        .get(*other)
                        .expect("a bibite with a motion has a record");
                    (
                        other_rec.body.dead,
                        other_rec.body.geometry.base_body_area,
                        other_rec.body.health_ratio(),
                        crate::math::unity::transform_up(other_motion.rot),
                        other_rec.body.geometry.max_health,
                        other_rec.color,
                        other_rec.is_ready,
                    )
                });
            }
        }
        let fov = sensor.finish();
        senses.apply_fov(&fov);
        steering = Some(SteeringInputs::from_fov(&fov.herd));
    }
    (senses, steering)
}

impl World {
    /// What the field of view of bibite `id` sees now, object by object with its weight: the lists the game's `FieldOfView` keeps for
    /// `FieldOfViewDisplay`'s labels ("Show Targets"). The candidates are the bibite's cached lookup and the test and weight functions are the ones
    /// `fov_senses_from_cache` runs on them (an empty pellet, and a bibite that is the subject itself, are left out the same way; a held pellet stays in);
    /// nothing of the simulation changes. Empty while the bibite is dead or its brain uses no field of view input.
    #[must_use]
    pub fn fov_targets(&self, id: BibiteId) -> Option<senses::FovTargets> {
        use senses::SeenTarget;
        let (record, motion) = self.bibites.get_with_motion(id)?;
        let mut targets = senses::FovTargets::default();
        let params = FovParams {
            view_radius: record.genome.gene(Gene::ViewRadius) * record.derived.d1_size,
            view_angle: record.genome.gene(Gene::ViewAngle),
            herd_separation_distance: record.genome.gene(Gene::HerdSeparationDistance)
                * record.derived.d1_size,
            separation_weight: record.genome.gene(Gene::HerdSeparationWeight),
            cohesion_weight: record.genome.gene(Gene::HerdCohesionWeight),
            alignment_weight: record.genome.gene(Gene::HerdAlignmentWeight),
        };
        let mask = FovMask::from_brain(&record.brain);
        if record.body.dead || record.is_corpse || !params.is_enabled() || !mask.any() {
            return Some(targets);
        }
        let up = crate::math::unity::transform_up(motion.rot);
        let weight_of = |pos: Vec2, radius: f32, what: senses::WeightOf| -> Option<f32> {
            let view = senses::target_in_view(motion.pos, up, &params, pos, radius)?;
            Some(senses::fov_weight_of(
                view.distance,
                view.angle_deg,
                &params,
                what,
            ))
        };
        if mask.plant || mask.meat {
            for pellet in &record.fov_seen.pellets {
                let Some(view) = self.pellets.get(*pellet) else {
                    continue;
                };
                if view.amount < 0.01 {
                    continue;
                }
                let list = match view.material {
                    MaterialKind::Plant if mask.plant => &mut targets.plants,
                    MaterialKind::Meat if mask.meat => &mut targets.meat,
                    _ => continue,
                };
                let size_term = senses::pellet_size_term(view.amount);
                if let Some(weight) =
                    weight_of(view.pos, view.radius, senses::WeightOf::Pellet(size_term))
                {
                    list.push(SeenTarget {
                        key: crate::body::pellet_tag(*pellet),
                        pos: view.pos,
                        scale: size_term.sqrt(),
                        weight,
                    });
                }
            }
        }
        if mask.bibite {
            for other in &record.fov_seen.bibites {
                if *other == id {
                    continue;
                }
                let Some(view) = self.bibites.view(*other) else {
                    continue;
                };
                let key = crate::body::bibite_tag(*other);
                if view.dead {
                    let corpse = senses::WeightOf::Corpse {
                        base_body_area: view.base_body_area,
                        health_ratio: view.health_ratio,
                    };
                    if let Some(weight) = weight_of(view.pos, view.side_radius(), corpse) {
                        targets.meat.push(SeenTarget {
                            key,
                            pos: view.pos,
                            scale: view.d1_size,
                            weight,
                        });
                    }
                }
                let size = senses::WeightOf::Bibite {
                    max_health: view.max_health,
                };
                if let Some(weight) = weight_of(view.pos, view.side_radius(), size) {
                    targets.bibites.push(SeenTarget {
                        key,
                        pos: view.pos,
                        scale: view.d1_size,
                        weight,
                    });
                }
            }
        }
        Some(targets)
    }
}

/// Checkpoint extension tag: zone runtime state (task-103).
pub const CHECKPOINT_ZONE_TAG: u16 = 0x0103;
/// Checkpoint extension tag: bibite-store arena/runtime bytes.
pub const CHECKPOINT_BIBITE_TAG: u16 = 0x0101;
/// Checkpoint extension tag: egg-store arena/runtime bytes.
pub const CHECKPOINT_EGG_TAG: u16 = 0x0102;
/// Checkpoint extension tag: species-registry runtime state.
pub const CHECKPOINT_SPECIES_TAG: u16 = 0x0104;
/// Checkpoint extension tag: `SimStats` counters.
pub const CHECKPOINT_STATS_TAG: u16 = 0x0105;
/// Checkpoint extension tag: spawner coroutine rows/accumulator.
pub const CHECKPOINT_SPAWNER_TAG: u16 = 0x0106;
/// Checkpoint extension tag: recorded `state_fingerprint` guard.
pub const CHECKPOINT_FINGERPRINT_TAG: u16 = 0x0107;
/// Checkpoint extension tag: pellet-store arena/runtime bytes.
pub const CHECKPOINT_PELLET_TAG: u16 = 0x0108;
/// Checkpoint extension tag: pheromone-store arena/runtime bytes.
pub const CHECKPOINT_PHEROMONE_TAG: u16 = 0x0109;
/// Checkpoint extension tag: tool runtime bytes.
pub const CHECKPOINT_TOOLS_TAG: u16 = 0x010A;
/// Checkpoint extension tag: exact spatial-hash layout.
pub const CHECKPOINT_HASH_TAG: u16 = 0x010B;
/// Checkpoint extension tag: the zones' logs (the species Position tab's history).
pub const CHECKPOINT_ZONE_LOG_TAG: u16 = 0x010D;
/// Checkpoint extension tag: simulation speed and slow-motion accumulator (SPEC-001; only written when not at the default 1x, so
/// checkpoints at 1x keep their bytes).
pub const CHECKPOINT_SLOW_MOTION_TAG: u16 = 0x010E;

pub(super) fn cp_push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}
pub(super) fn cp_push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}
pub(super) fn cp_push_f32(out: &mut Vec<u8>, value: f32) {
    cp_push_u32(out, value.to_bits());
}
pub(super) fn cp_push_vec2(out: &mut Vec<u8>, value: Vec2) {
    cp_push_f32(out, value.x);
    cp_push_f32(out, value.y);
}
pub(super) fn cp_push_zone(out: &mut Vec<u8>, zone: Option<ZoneId>) {
    match zone {
        Some(zone) => {
            out.push(1);
            cp_push_u32(out, zone.handle().slot());
            cp_push_u32(out, zone.handle().generation());
        }
        None => out.push(0),
    }
}

pub(super) fn capture_tools_checkpoint(tools: &crate::tools::ToolStore) -> Vec<u8> {
    use crate::tools::Tool;
    let mut out = Vec::new();
    cp_push_u32(&mut out, tools.len() as u32);
    for tool in tools.tools() {
        match tool {
            Tool::Rad(tower) => {
                out.push(0);
                cp_push_u64(&mut out, tower.base.save_id);
                cp_push_vec2(&mut out, tower.base.pos);
                cp_push_zone(&mut out, tower.base.attached_zone);
                cp_push_f32(&mut out, tower.progress);
            }
            Tool::Phero(tower) => {
                out.push(1);
                cp_push_u64(&mut out, tower.base.save_id);
                cp_push_vec2(&mut out, tower.base.pos);
                cp_push_zone(&mut out, tower.base.attached_zone);
                cp_push_f32(&mut out, tower.heading);
                cp_push_f32(&mut out, tower.red);
                cp_push_f32(&mut out, tower.green);
                cp_push_f32(&mut out, tower.blue);
                match tower.spot {
                    Some(spot) => {
                        out.push(1);
                        cp_push_u32(&mut out, spot.handle().slot());
                        cp_push_u32(&mut out, spot.handle().generation());
                    }
                    None => out.push(0),
                }
            }
            Tool::Killer(killer) => {
                out.push(2);
                cp_push_u64(&mut out, killer.base.save_id);
                cp_push_vec2(&mut out, killer.base.pos);
                cp_push_zone(&mut out, killer.base.attached_zone);
                cp_push_f32(&mut out, killer.progress);
                cp_push_u32(&mut out, killer.killed);
            }
        }
    }
    out
}

pub(super) fn restore_tools_checkpoint(
    tools: &mut crate::tools::ToolStore,
    bytes: &[u8],
) -> crate::error::Result<()> {
    use crate::tools::Tool;
    let mut reader = CheckpointReader::new(bytes);
    let count = reader.u32()? as usize;
    if count != tools.len() {
        return Err(crate::error::Error::invalid_data(format!(
            "checkpoint has {count} tools, world has {}",
            tools.len()
        )));
    }
    for _ in 0..count {
        let tag = reader.u8()?;
        let save_id = reader.u64()?;
        let tool = tools
            .tools_mut()
            .iter_mut()
            .find(|tool| tool.save_id() == save_id)
            .ok_or_else(|| {
                crate::error::Error::invalid_data(format!(
                    "checkpoint tool {save_id} not present in world"
                ))
            })?;
        match (tag, tool) {
            (0, Tool::Rad(tower)) => {
                tower.base.pos = reader.vec2()?;
                tower.base.attached_zone = reader.zone()?;
                tower.progress = reader.f32()?;
            }
            (1, Tool::Phero(tower)) => {
                tower.base.pos = reader.vec2()?;
                tower.base.attached_zone = reader.zone()?;
                tower.heading = reader.f32()?;
                tower.red = reader.f32()?;
                tower.green = reader.f32()?;
                tower.blue = reader.f32()?;
                tower.spot = if reader.u8()? == 1 {
                    Some(crate::ids::PheromoneId::from_handle(
                        crate::arena::Handle::new(reader.u32()?, reader.u32()?),
                    ))
                } else {
                    None
                };
            }
            (2, Tool::Killer(killer)) => {
                killer.base.pos = reader.vec2()?;
                killer.base.attached_zone = reader.zone()?;
                killer.progress = reader.f32()?;
                killer.killed = reader.u32()?;
            }
            _ => {
                return Err(crate::error::Error::invalid_data(
                    "checkpoint tool variant/id mismatch",
                ));
            }
        }
    }
    Ok(())
}

/// Conservative encoded-payload estimate used to reject 100k-scale worlds
/// before allocating their arena checkpoints (~4 KiB/bibite measured at 5k/10k).
pub(super) fn checkpoint_payload_estimate(bibites: usize, pellets: usize) -> usize {
    bibites
        .saturating_mul(4096)
        .saturating_add(pellets.saturating_mul(64))
        .saturating_add(1 << 20)
}
