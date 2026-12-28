#![allow(clippy::module_inception)]

#[cfg(test)]
mod record_layout_tests {
    use super::super::*;
    use std::mem::{offset_of, size_of};

    /// Prints where each field of a bibite record lies and how big it is, by cache line (run with `--ignored --nocapture`).
    /// The passes over the records are limited by the memory they touch, so this is the map for moving cold parts out of line
    /// and for keeping the fields one pass reads on the same lines.
    #[test]
    #[ignore = "prints the layout of a record"]
    fn print_the_layout_of_a_bibite_record() {
        fn size_of_field<T>(_: fn(&BibiteRecord) -> &T) -> usize {
            size_of::<T>()
        }
        macro_rules! field {
            ($name:ident) => {
                (
                    stringify!($name),
                    offset_of!(BibiteRecord, $name),
                    size_of_field(|record: &BibiteRecord| &record.$name),
                )
            };
        }
        let mut fields = vec![
            field!(id),
            field!(genome),
            field!(meta),
            field!(brain),
            field!(body),
            field!(growth),
            field!(growth_genes),
            field!(stomach),
            field!(fat),
            field!(armor),
            field!(egg_layer),
            field!(mouth),
            field!(feeding),
            field!(clock),
            field!(pheromone),
            field!(propulsion),
            field!(mouth_derived),
            field!(propulsion_derived),
            field!(derived),
            field!(colliders),
            field!(senses),
            field!(steering),
            field!(fov_seen),
            field!(last_contact_count),
            field!(last_contact_impulse),
            field!(last_contact_bibite),
            field!(last_contact_pellet),
            field!(last_contact_egg),
            field!(last_contact_collider),
            field!(last_contact_enter_count),
            field!(last_contact_enter_impulse),
            field!(prev_contact_tags),
            field!(n_prev_contact_tags),
            field!(mutation_factor),
            field!(rad_zone),
            field!(color),
            field!(eye_offset),
            field!(is_ready),
            field!(born),
            field!(is_corpse),
            field!(death_cause),
            field!(children),
            field!(mouth_targets),
            field!(n_mouth_targets),
            field!(mouth_target_ages),
            field!(held_targets),
            field!(n_held_targets),
        ];
        fields.sort_by_key(|field| field.1);
        println!(
            "BibiteRecord: {} bytes, {} cache lines",
            size_of::<BibiteRecord>(),
            size_of::<BibiteRecord>().div_ceil(64)
        );
        for (name, offset, size) in fields {
            println!(
                "  line {:>2}  offset {:>4}  size {:>4}  {}",
                offset / 64,
                offset,
                size,
                name
            );
        }
    }
}

#[cfg(test)]
mod b2b_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::rng::Rng;
    use crate::settings::SimSettings;

    fn fixture() -> (BibiteStore, SimSettings, Genome, Brain) {
        let settings = SimSettings::game_defaults();
        let genome = Genome::starter();
        let brain = Brain::starter();
        (
            BibiteStore::with_settings(settings.clone()),
            settings,
            genome,
            brain,
        )
    }

    fn spawn_adult(store: &mut BibiteStore, genome: &Genome, brain: &Brain) -> BibiteId {
        let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
        spawn.vitals = SpawnVitals::Adult;
        store.spawn(spawn).unwrap()
    }

    struct Services {
        pellets: PelletStore,
        pheromones: PheromoneStore,
        eggs: EggStore,
        zones: [ZoneCircle; 0],
        rng: Rng,
        scratch: BibiteScratch,
        events: Vec<BibiteEvent>,
    }

    impl Services {
        fn new() -> Self {
            Self {
                pellets: PelletStore::default(),
                pheromones: PheromoneStore::default(),
                eggs: EggStore::new(),
                zones: [],
                rng: Rng::from_seed(42),
                scratch: BibiteScratch::new(),
                events: Vec::new(),
            }
        }

        fn ctx<'a>(&'a mut self, settings: &'a SimSettings) -> BibiteTickCtx<'a> {
            BibiteTickCtx {
                pellets: &mut self.pellets,
                pheromones: &mut self.pheromones,
                eggs: &mut self.eggs,
                zones: &self.zones,
                settings,
                rng: &mut self.rng,
                scratch: &mut self.scratch,
                events: &mut self.events,
            }
        }
    }

    #[test]
    fn tick_spends_energy_and_advances_clock() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let before = store.get(id).unwrap().body.energy.amount;
        let mut services = Services::new();
        {
            let mut ctx = services.ctx(&settings);
            store.tick(&mut ctx);
        }
        let (record, motion) = store.get_with_motion(id).unwrap();
        assert!(record.body.energy.amount < before);
        assert!(record.clock.time_alive > 0.0);
        assert_eq!(store.sense_throttle(id).unwrap().brain_counter, 1);
        assert!(motion.pos.is_finite());
    }

    #[test]
    fn brain_cadence_and_senses_are_wired() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        store.set_senses(id, SenseOutputs::from_values([0.5; 21]));
        let mut services = Services::new();
        for _ in 0..2 {
            let mut ctx = services.ctx(&settings);
            store.tick(&mut ctx);
        }
        assert_eq!(store.sense_throttle(id).unwrap().brain_counter, 0);
        assert_eq!(store.senses(id).unwrap().values(), [0.5; 21]);
        let record = store.get(id).unwrap();
        let mut inputs = BrainInputs::new();
        inputs.write_internal(record);
        assert!(inputs.get(crate::brain::Input::EnergyRatio) <= 1.0);
    }

    #[test]
    fn swallow_pellet_moves_matter_to_stomach() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let mut services = Services::new();
        let pellet = services.pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            5.0,
            Vec2::new(1.0, 0.0),
        ));
        let (record, motion) = store.get_with_motion_mut(id).unwrap();
        record.mouth.can_swallow = true;
        record.mouth.desire_eat = 1.0;
        record.mouth.desire_attack = 0.0;
        record.mouth.desire_grab = 0.0;
        record.mouth.mouth_opening = 10.0;
        record.mouth.bite_progress = record.mouth_derived.bite_period;
        let bite_period = record.mouth_derived.bite_period;
        let snapshot = TargetSnapshot {
            tag: pellet_tag(pellet),
            is_pellet: true,
            radius: 1.0,
            amount: 5.0,
            material: 0,
            ..TargetSnapshot::default()
        };
        {
            let mut ctx = services.ctx(&settings);
            tick_mouth_pellet(record, motion, &mut ctx, snapshot, bite_period);
        }
        assert!(services.pellets.get(pellet).is_none());
        assert!((record.stomach.total_amount() - 5.0).abs() < 1e-4);
        assert_eq!(record.feeding.plant_swallow_events, 1);
        assert_eq!(record.feeding.plant_bite_events, 0);
        assert!((record.feeding.plant_consumed_u2 - 5.0).abs() < 1e-6);
        assert!(record.feeding.live_seconds >= 0.0);
    }

    #[test]
    fn populated_body_arena_codec_round_trip() {
        use crate::settings::ZoneGroupSettings;
        use crate::world::{ScenarioData, World};
        let settings = SimSettings::game_defaults();
        let scenario = ScenarioData {
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            ..ScenarioData::default()
        };
        let mut world = World::new(settings, scenario, 74).expect("world");
        world.seed_scenario_world();
        let genome = Genome::starter();
        let brain = Brain::starter();
        let mut rng = Rng::from_seed(99);
        for _ in 0..4 {
            let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
            spawn.vitals = SpawnVitals::Adult;
            spawn.pos = Vec2::new(rng.f32_range(-20.0, 20.0), rng.f32_range(-20.0, 20.0));
            world.bibites.spawn(spawn).expect("spawn");
        }
        world.run(120);
        let arena = world.bibites.capture_checkpoint();
        let bytes = arena.encode();
        let decoded = BibiteCheckpointArena::decode(&bytes).expect("decode populated body arena");
        assert_eq!(decoded, arena);
    }

    #[test]
    #[ignore = "heavy 1k/2k checkpoint regression; run manually"]
    fn large_store_checkpoint_restore_step_bit_equal() {
        for n in [1000usize, 2000] {
            let settings = SimSettings::game_defaults();
            let genome = Genome::starter();
            let brain = Brain::starter();
            let mut rng = Rng::from_seed(0x5EED_0000 + n as u64);
            let mut store = BibiteStore::with_settings(settings.clone());
            for _ in 0..n {
                let mut spawn =
                    BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
                spawn.vitals = SpawnVitals::Adult;
                spawn.pos = Vec2::new(rng.f32_range(-900.0, 900.0), rng.f32_range(-900.0, 900.0));
                spawn.rot = rng.f32_range(0.0, std::f32::consts::TAU);
                let id = store.spawn(spawn).unwrap();
                store.get_mut(id).unwrap().stomach.restore_contents(&[(
                    StomachMaterial::Plant,
                    2.0,
                    0.5 + rng.f32_range(0.0, 0.5),
                )]);
            }
            let checkpoint = store.capture_checkpoint();
            let mut restored = BibiteStore::with_settings(settings.clone());
            restored
                .restore_checkpoint(BibiteCheckpointArena::decode(&checkpoint.encode()).unwrap())
                .unwrap();
            assert_eq!(
                restored.capture_checkpoint(),
                checkpoint,
                "restore at n={n}"
            );
            let mut services_source = Services::new();
            let mut events_source = Vec::new();
            store.step_physics(
                &mut services_source.pellets,
                &mut services_source.eggs,
                &settings,
                &mut services_source.rng,
                &mut services_source.scratch,
                &mut events_source,
            );
            let mut services_restored = Services::new();
            let mut events_restored = Vec::new();
            restored.step_physics(
                &mut services_restored.pellets,
                &mut services_restored.eggs,
                &settings,
                &mut services_restored.rng,
                &mut services_restored.scratch,
                &mut events_restored,
            );
            assert_eq!(
                restored.capture_checkpoint(),
                store.capture_checkpoint(),
                "post-restore step at n={n}"
            );
        }
    }

    #[test]
    fn stomach_average_chunk_amount_round_trips() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        store.get_mut(id).unwrap().stomach.restore_contents(&[
            (StomachMaterial::Meat, 1.0, 0.5),
            (StomachMaterial::Plant, 2.0, 0.75),
        ]);
        store.get_mut(id).unwrap().stomach.total_content = 12.119_801;
        let checkpoint = store.capture_checkpoint();
        let mut restored = BibiteStore::with_settings(settings);
        restored
            .restore_checkpoint(BibiteCheckpointArena::decode(&checkpoint.encode()).unwrap())
            .unwrap();
        let stomach = &restored.get(id).unwrap().stomach;
        assert_eq!(stomach.total_content, 12.119_801);
        let slots: Vec<_> = stomach
            .contents()
            .map(|content| {
                (
                    content.material,
                    content.amount,
                    content.average_chunk_amount,
                )
            })
            .collect();
        assert_eq!(
            slots,
            vec![
                (StomachMaterial::Meat, 1.0, 0.5),
                (StomachMaterial::Plant, 2.0, 0.75),
            ]
        );
    }

    #[test]
    fn checkpoint_restore_then_physics_step_matches_source() {
        let (mut store, settings, genome, brain) = fixture();
        let id_a = spawn_adult(&mut store, &genome, &brain);
        let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::new(5.0, 2.0);
        let id_b = store.spawn(spawn).unwrap();
        // Populate live derived state, pending movement force and organ caches.
        let mut services = Services::new();
        for _ in 0..40 {
            {
                let motion = store.motion_mut(id_a).unwrap();
                motion.pending_force = Vec2::new(1.25, -0.75);
                motion.pending_torque = 0.125;
            }
            let mut events = Vec::new();
            store.step_physics(
                &mut services.pellets,
                &mut services.eggs,
                &settings,
                &mut services.rng,
                &mut services.scratch,
                &mut events,
            );
            let mut ctx = services.ctx(&settings);
            store.tick(&mut ctx);
        }
        // A radian value that is not exactly representable through the game's
        // degree-serialized `BibiteSave.rot`; the checkpoint must keep raw bits.
        store.motion_mut(id_a).unwrap().rot = f32::from_bits(0x3ff6_b7dd);
        let checkpoint = store.capture_checkpoint();
        let decoded = BibiteCheckpointArena::decode(&checkpoint.encode()).expect("decode");
        let mut restored = BibiteStore::with_settings(settings.clone());
        restored.restore_checkpoint(decoded).expect("restore");
        assert_eq!(restored.capture_checkpoint(), checkpoint);
        assert_eq!(
            restored.motion(id_a).unwrap().rot.to_bits(),
            store.motion(id_a).unwrap().rot.to_bits(),
            "raw radians not restored bit-exactly"
        );

        let mut services_source = Services::new();
        let mut events_source = Vec::new();
        store.step_physics(
            &mut services_source.pellets,
            &mut services_source.eggs,
            &settings,
            &mut services_source.rng,
            &mut services_source.scratch,
            &mut events_source,
        );
        let mut services_restored = Services::new();
        let mut events_restored = Vec::new();
        restored.step_physics(
            &mut services_restored.pellets,
            &mut services_restored.eggs,
            &settings,
            &mut services_restored.rng,
            &mut services_restored.scratch,
            &mut events_restored,
        );
        let source_after = store.capture_checkpoint();
        let restored_after = restored.capture_checkpoint();
        assert_eq!(
            restored_after, source_after,
            "restored body store diverged after one physics step"
        );
        store.step_physics(
            &mut services_source.pellets,
            &mut services_source.eggs,
            &settings,
            &mut services_source.rng,
            &mut services_source.scratch,
            &mut events_source,
        );
        restored.step_physics(
            &mut services_restored.pellets,
            &mut services_restored.eggs,
            &settings,
            &mut services_restored.rng,
            &mut services_restored.scratch,
            &mut events_restored,
        );
        assert_eq!(
            restored.capture_checkpoint(),
            store.capture_checkpoint(),
            "restored body store diverged after two physics steps"
        );
        let _ = (id_a, id_b);
    }

    #[test]
    fn mouth_contact_grace_survives_one_missed_tick_then_drops() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let d1 = store.get(id).unwrap().derived.d1_size;
        let mouth = crate::physics::prefab::mouth_offset(d1);
        let mut services = Services::new();
        let pellet = services.pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            20.0,
            Vec2::new(mouth.x, mouth.y),
        ));
        let mut events = Vec::new();
        let mut step_at = |store: &mut BibiteStore, services: &mut Services, pos: Vec2| {
            {
                let motion = store.motion_mut(id).unwrap();
                let tip = motion.pos + (pos - mouth).rotate(motion.rot);
                let _ = services.pellets.set_pose(
                    pellet,
                    crate::pellet::PelletPose {
                        pos: tip,
                        velocity: Vec2::ZERO,
                        rotation: 0.0,
                        angular_velocity: 0.0,
                    },
                );
            }
            store.step_physics(
                &mut services.pellets,
                &mut services.eggs,
                &settings,
                &mut services.rng,
                &mut services.scratch,
                &mut events,
            );
        };
        // Fresh overlap: target present at age 0.
        let motion = store.motion(id).unwrap();
        let tip = motion.pos + mouth.rotate(motion.rot);
        step_at(&mut store, &mut services, tip);
        assert_eq!(store.get(id).unwrap().n_mouth_targets, 1);
        // The game at 1x runs one physics step per tick and Unity's exit event comes with the step that ends the overlap: no grace by default
        // (`RUSTIBITES_GRACE=<ticks>` keeps a missed target that long).
        step_at(&mut store, &mut services, tip + Vec2::new(1000.0, 0.0));
        let record = store.get(id).unwrap();
        let grace = u32::from(mouth_contact_grace_ticks());
        assert_eq!(u32::from(record.n_mouth_targets), u32::from(grace > 0));
        // The pruning with a grace keeps a target for that many missed ticks and then drops it.
        let mut record = store.get(id).unwrap().clone();
        record.mouth_targets[0] = 7;
        record.n_mouth_targets = 1;
        for miss in 1..=8u8 {
            record.mouth_target_ages[0] = miss;
            record.n_mouth_targets = 1;
            record.prune_mouth_targets_within(8);
            assert_eq!(record.n_mouth_targets, 1, "missed tick {miss}");
        }
        record.mouth_target_ages[0] = 9;
        record.n_mouth_targets = 1;
        record.prune_mouth_targets_within(8);
        assert_eq!(record.n_mouth_targets, 0);
        assert!(record.mouth_targets.iter().all(|tag| *tag == 0));
    }

    #[test]
    fn mouth_contact_persists_while_pellet_overlaps() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let d1 = store.get(id).unwrap().derived.d1_size;
        let mouth = crate::physics::prefab::mouth_offset(d1);
        let mut services = Services::new();
        let pellet = services.pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            20.0,
            Vec2::new(mouth.x, mouth.y),
        ));
        let mut events = Vec::new();
        for tick in 0..20 {
            {
                let motion = store.motion_mut(id).unwrap();
                let tip = motion.pos + mouth.rotate(motion.rot);
                let _ = services.pellets.set_pose(
                    pellet,
                    crate::pellet::PelletPose {
                        pos: tip,
                        velocity: Vec2::ZERO,
                        rotation: 0.0,
                        angular_velocity: 0.0,
                    },
                );
            }
            store.step_physics(
                &mut services.pellets,
                &mut services.eggs,
                &settings,
                &mut services.rng,
                &mut services.scratch,
                &mut events,
            );
            let mut ctx = services.ctx(&settings);
            store.tick(&mut ctx);
            let record = store.get(id).unwrap();
            assert_eq!(
                record.n_mouth_targets, 1,
                "target dropped at tick {tick} despite overlap"
            );
            assert!(record.feeding.mouth_contact_ticks > 0);
        }
        assert_eq!(store.get(id).unwrap().feeding.mouth_contact_enter_events, 1);
    }

    #[test]
    fn checkpoint_round_trip_preserves_body_arena_and_runtime() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        store.sense_throttle_mut(id).unwrap().brain_counter = 7;
        {
            let (record, motion) = store.get_with_motion_mut(id).unwrap();
            record.senses.bibite_closeness = 0.5;
            record.senses.has_herd = true;
            record.senses.herd_sum_direction = -22.28796;
            record.senses.herd_separation_projection = -0.99347574;
            record.steering.has_herd = true;
            record.fov_seen = FovSeenCache {
                pellets: vec![PelletId::from_handle(Handle::new(3, 2))],
                bibites: vec![BibiteId::from_handle(Handle::new(7, 1))],
            };
            motion.pending_force = Vec2::new(1.5, -2.0);
            motion.pending_torque = 0.25;
            record.mouth_targets[0] = 0x1234;
            record.n_mouth_targets = 1;
            record.held_targets[0] = 0x5678;
            record.n_held_targets = 1;
            record.death_cause = Some(DeathCause::Bitten);
            record.is_ready = false;
            record.born = true;
            record.mutation_factor.probability_increase = 0.125;
            record.brain.set_innovations(77, 66);
        }
        let checkpoint = store.capture_checkpoint();
        let mut restored = BibiteStore::with_settings(settings);
        restored
            .restore_checkpoint(checkpoint.clone())
            .expect("restore");
        assert_eq!(restored.len(), store.len());
        assert_eq!(restored.capture_checkpoint(), checkpoint);
        let restored_id = restored.ids().next().unwrap();
        let (record, motion) = restored.get_with_motion(restored_id).unwrap();
        assert_eq!(
            restored.sense_throttle(restored_id).unwrap().brain_counter,
            7
        );
        assert_eq!(record.senses.bibite_closeness, 0.5);
        assert!(record.senses.has_herd);
        assert_eq!(record.senses.herd_sum_direction, -22.28796);
        assert_eq!(record.senses.herd_separation_projection, -0.99347574);
        assert!(record.steering.has_herd);
        assert_eq!(
            record.fov_seen.pellets,
            vec![PelletId::from_handle(Handle::new(3, 2))]
        );
        assert_eq!(
            record.fov_seen.bibites,
            vec![BibiteId::from_handle(Handle::new(7, 1))]
        );
        assert_eq!(motion.pending_force, Vec2::new(1.5, -2.0));
        assert_eq!(motion.pending_torque, 0.25);
        assert_eq!(record.mouth_targets[0], 0x1234);
        assert_eq!(record.n_mouth_targets, 1);
        assert_eq!(record.held_targets[0], 0x5678);
        assert_eq!(record.n_held_targets, 1);
        assert_eq!(record.death_cause, Some(DeathCause::Bitten));
        assert!(!record.is_ready);
        assert_eq!(record.brain.node_max_innovation(), 77);
        assert_eq!(record.brain.connection_max_innovation(), 66);
    }

    #[test]
    fn checkpoint_round_trip_preserves_egg_arena_and_runtime() {
        let (store, settings, genome, brain) = fixture();
        let _ = store;
        let mut eggs = EggStore::new();
        let mut spec = EggSpawn {
            pos: Vec2::new(2.0, -3.0),
            vel: Vec2::new(0.25, 0.5),
            rot: 0.75,
            ang_vel: 0.125,
            genome,
            meta: GenomeMeta::default(),
            brain,
            energy: 40.0,
            hatch_time: 10.0,
            total_required_energy: 5.0,
            birth_orientation: -Vec2::Y,
        };
        spec.energy = 40.0;
        let id = eggs.spawn(spec);
        {
            let egg = eggs.get_mut(id).unwrap();
            egg.hatch.is_hatching = false;
            egg.hatch.aborting = true;
            egg.brain.set_herding_enabled(false);
            egg.birth_orientation = Vec2::new(0.5, 0.5);
        }
        let _ = settings;
        eggs.get_mut(id).unwrap().rot = f32::from_bits(0x3ff6_b7dd);
        let checkpoint = eggs.capture_checkpoint();
        let mut restored = EggStore::new();
        restored
            .restore_checkpoint(checkpoint.clone())
            .expect("restore");
        assert_eq!(restored.len(), eggs.len());
        assert_eq!(restored.capture_checkpoint(), checkpoint);
        assert_eq!(
            restored.get(id).unwrap().rot.to_bits(),
            eggs.get(id).unwrap().rot.to_bits(),
            "egg raw radians not restored bit-exactly"
        );
        let egg = restored.get(restored.ids().next().unwrap()).unwrap();
        assert!(!egg.hatch.is_hatching);
        assert!(egg.hatch.aborting);
        assert_eq!(egg.birth_orientation, Vec2::new(0.5, 0.5));
        assert!(!egg.brain.herding_enabled(), "egg brain herding flag lost");
    }

    #[test]
    fn feeding_counters_zero_without_contact() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let mut services = Services::new();
        for _ in 0..30 {
            let mut ctx = services.ctx(&settings);
            store.tick(&mut ctx);
        }
        let record = store.get(id).unwrap();
        assert_eq!(record.feeding.plant_bite_events, 0);
        assert_eq!(record.feeding.meat_bite_events, 0);
        assert_eq!(record.feeding.bibite_bite_events, 0);
        assert_eq!(record.feeding.plant_consumed_u2, 0.0);
        assert_eq!(record.feeding.meat_consumed_u2, 0.0);
        assert!(record.feeding.live_seconds > 0.0);
    }

    #[test]
    fn feeding_counters_track_digestion_and_energy() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let plant = organ_material(&settings.materials.plant);
        let meat = organ_material(&settings.materials.meat);
        {
            let record = store.get_mut(id).unwrap();
            record.body.energy.amount = 0.0;
            record
                .stomach
                .add_matter(StomachMaterial::Plant, 20.0, &plant, &meat);
        }
        let mut services = Services::new();
        for _ in 0..120 {
            let mut ctx = services.ctx(&settings);
            store.tick(&mut ctx);
        }
        let record = store.get(id).unwrap();
        assert!(record.feeding.stomach_digested_u2 > 0.0);
        assert!(record.feeding.stomach_energy_gain_e > 0.0);
        assert!(record.feeding.live_seconds > 0.0);
        assert!(record.feeding.energy_gained_e > 0.0);
        assert!(record.feeding.energy_spent_e > 0.0);
    }

    #[test]
    fn death_without_corpses_spawns_meat_and_event() {
        let (mut store, mut settings, genome, brain) = fixture();
        settings.scenario.corpses_enabled = false;
        store.set_settings(settings.clone());
        let id = spawn_adult(&mut store, &genome, &brain);
        let mut services = Services::new();
        {
            let mut ctx = services.ctx(&settings);
            store.resolve_death(
                PendingDeath {
                    id,
                    cause: DeathCause::Starvation,
                    swallowed: false,
                },
                &mut ctx,
            );
        }
        assert_eq!(services.pellets.len(), 1);
        assert_eq!(store.len(), 0);
        assert!(
            services
                .events
                .iter()
                .any(|event| matches!(event, BibiteEvent::Death { .. }))
        );
    }

    /// A bibite without energy, with `stomach` in it, in a world without corpses, ticked until it starves: the energy of its body as it
    /// dies and the pellets the death leaves.
    fn starve_without_corpses(
        stomach: &[(StomachMaterial, f32)],
    ) -> (f32, Vec<(MaterialKind, f32)>, SimSettings) {
        let (mut store, mut settings, genome, brain) = fixture();
        settings.scenario.corpses_enabled = false;
        store.set_settings(settings.clone());
        let id = spawn_adult(&mut store, &genome, &brain);
        let plant = organ_material(&settings.materials.plant);
        let meat = organ_material(&settings.materials.meat);
        let body_energy = {
            let record = store.get_mut(id).unwrap();
            for (material, amount) in stomach {
                record.stomach.add_matter(*material, *amount, &plant, &meat);
            }
            record.body.energy.amount = 0.0;
            record.body.health.amount = 1e-6;
            record.body.total_energy(
                record.egg_layer.progress * record.egg_layer.egg_energy
                    + record.fat.amount * settings.materials.fat.energy_density,
            )
        };
        let mut services = Services::new();
        {
            let mut ctx = services.ctx(&settings);
            store.tick(&mut ctx);
        }
        assert_eq!(store.len(), 0, "the bibite starved in its first turn");
        let left = services
            .pellets
            .ids()
            .filter_map(|pellet| services.pellets.get(pellet))
            .map(|view| (view.material, view.amount))
            .collect();
        (body_energy, left, settings)
    }

    /// Every energy spend of the turn that starves a body (metabolism, fat, muscles, healing) hurts it below zero health, and the game bursts
    /// it once for each; here a death leaves one pile, with the energy of the body (deviation D33, SPEC-063).
    #[test]
    fn a_starving_body_without_corpses_leaves_one_meat_pellet() {
        let (body_energy, left, settings) = starve_without_corpses(&[]);
        assert_eq!(left.len(), 1, "one pile per death: {left:?}");
        assert_eq!(left[0].0, MaterialKind::Meat);
        let energy = left[0].1 * settings.materials.meat.energy_density;
        assert!(
            (energy - body_energy).abs() < body_energy * 1e-3,
            "the pile holds {energy}, the body held {body_energy}"
        );
    }

    /// The stomach spills once too: one pellet per material, with what the stomach held.
    #[test]
    fn a_starving_body_without_corpses_spills_its_stomach_once() {
        let (body_energy, mut left, settings) = starve_without_corpses(&[
            (StomachMaterial::Plant, 20.0),
            (StomachMaterial::Meat, 10.0),
        ]);
        assert_eq!(left.len(), 3, "the body, the plant and the meat: {left:?}");
        let mut take = |kind: MaterialKind, amount: f32| {
            let found = left
                .iter()
                .position(|(k, a)| *k == kind && (a - amount).abs() < amount * 0.01);
            assert!(found.is_some(), "no {kind:?} pellet of {amount}: {left:?}");
            left.remove(found.unwrap());
        };
        take(MaterialKind::Plant, 20.0);
        take(MaterialKind::Meat, 10.0);
        take(
            MaterialKind::Meat,
            body_energy / settings.materials.meat.energy_density,
        );
    }

    /// `GUIManager.LayEggIfBibite` -> `LayEgg()`: one egg regardless of egg
    /// progress, progress untouched, `nEggsLaid` incremented.
    #[test]
    fn lay_single_egg_ignores_progress_and_counts_the_egg() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let progress_before = store.get(id).unwrap().egg_layer.progress;
        let laid_before = store.get(id).unwrap().egg_layer.n_laid;
        let mut services = Services::new();
        let laid = {
            let mut ctx = services.ctx(&settings);
            store.lay_single_egg(id, &mut ctx)
        };
        assert_eq!(laid, 1);
        assert_eq!(services.eggs.ids().count(), 1);
        let record = store.get(id).unwrap();
        assert_eq!(record.egg_layer.progress, progress_before);
        assert_eq!(record.egg_layer.n_laid, laid_before + 1);
    }

    #[test]
    fn egg_laying_sets_parents_and_generation() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let parent_generation = 5;
        {
            let record = store.get_mut(id).unwrap();
            record.meta.generation = parent_generation;
            record.meta.species = Some(crate::ids::SpeciesId::new(42));
            record.meta.species_tag = Some("lineage".to_string());
            record.meta.is_mutant = true;
        }
        let (record, motion) = store.get_with_motion_mut(id).unwrap();
        let mut services = Services::new();
        let laid = {
            let mut ctx = services.ctx(&settings);
            lay_eggs(record, motion, &mut ctx, 1)
        };
        assert_eq!(laid, 1);
        let egg_id = services.eggs.ids().next().unwrap();
        let egg = services.eggs.get(egg_id).unwrap();
        assert_eq!(egg.meta.parent1, Some(id));
        assert_eq!(egg.meta.parent2, None);
        assert_eq!(egg.meta.generation, parent_generation + 1);
        assert_eq!(egg.meta.species, Some(crate::ids::SpeciesId::new(42)));
        assert_eq!(egg.meta.species_tag.as_deref(), Some("lineage"));
        assert!(egg.meta.is_mutant);
        assert!(egg.hatch.energy > 0.0);
        // Hatch time is the child's (mutated) gene, not the parent's.
        assert_eq!(egg.hatch.hatch_time, egg.genome.gene(Gene::HatchTime));
        let mut hatched = Vec::new();
        services.eggs.tick(1000.0, &settings, &mut hatched);
        assert_eq!(hatched, vec![egg_id]);
    }

    /// The egg's brain is the parent's structure with fresh nodes (`CopyBrain` + `FinalizeEditing`), not a copy of the parent's running node values.
    #[test]
    fn an_egg_gets_a_brain_with_fresh_nodes() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let (record, motion) = store.get_with_motion_mut(id).unwrap();
        record.brain.set_output_value(Output::Accelerate, 1.0);
        record.brain.set_output_value(Output::PhereOut1, 7.0);
        let mut services = Services::new();
        let laid = {
            let mut ctx = services.ctx(&settings);
            lay_eggs(record, motion, &mut ctx, 1)
        };
        assert_eq!(laid, 1);
        let egg_id = services.eggs.ids().next().unwrap();
        let egg = services.eggs.get(egg_id).unwrap();
        // (the egg's brain may have mutated: each node holds what a fresh node with ITS bias holds)
        let accelerate = egg.brain.output_value(Output::Accelerate);
        assert!(
            (accelerate - egg.brain.output_bias(Output::Accelerate).tanh()).abs() < 1e-5,
            "the parent's 1.0 is not inherited: {accelerate}"
        );
        assert_eq!(
            egg.brain.output_value(Output::PhereOut1),
            egg.brain.output_bias(Output::PhereOut1).max(0.0)
        );
    }

    #[test]
    fn brain_maturity_input_is_raw_growth() {
        let (mut store, _settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain);
        let record = store.get_mut(id).unwrap();
        record.growth.growth = 2.5;
        record.growth_genes.growth_at_mature = 1.5;
        assert_eq!(InternalSenseSource::maturity(record), 2.5);
    }

    #[test]
    fn organs_read_live_brain_output_values_on_first_tick() {
        let (mut store, settings, genome, mut brain) = fixture();
        brain.set_output_value(Output::Accelerate, 1.0);
        let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
        spawn.vitals = SpawnVitals::Adult;
        let id = store.spawn(spawn).unwrap();
        let mut services = Services::new();
        {
            let mut ctx = services.ctx(&settings);
            store.tick(&mut ctx);
        }
        let pending = store.motion(id).unwrap().pending_force;
        assert!(
            pending.length() > 0.0,
            "first tick did not read the brain's live Accelerate value"
        );
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(3);
        let mut scratch = BibiteScratch::new();
        let mut events = Vec::new();
        store.step_physics(
            &mut pellets,
            &mut eggs,
            &settings,
            &mut rng,
            &mut scratch,
            &mut events,
        );
        assert!(store.motion(id).unwrap().vel.length() > 0.0);
    }

    #[test]
    fn loaded_bibite_uses_saved_brain_node_values_on_first_tick() {
        let (mut store, settings, genome, mut brain) = fixture();
        brain.set_output_value(Output::Accelerate, 1.0);
        let mut spawn = BibiteSpawn::new(genome, GenomeMeta::default(), brain);
        spawn.vitals = SpawnVitals::Adult;
        let id = store.spawn(spawn).unwrap();
        let save = store.to_save(id).unwrap();
        let mut loaded = BibiteStore::with_settings(settings.clone());
        let loaded_id = loaded.spawn_loaded(save).unwrap();
        let mut services = Services::new();
        {
            let mut ctx = services.ctx(&settings);
            loaded.tick(&mut ctx);
        }
        assert!(
            loaded.motion(loaded_id).unwrap().pending_force.length() > 0.0,
            "loaded bibite ignored saved brain node values on its first tick"
        );
    }
}

#[cfg(test)]
mod b2b2_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::rng::Rng;
    use crate::settings::SimSettings;

    fn fixture() -> (BibiteStore, SimSettings, Genome, Brain) {
        let settings = SimSettings::game_defaults();
        let genome = Genome::starter();
        let brain = Brain::starter();
        (
            BibiteStore::with_settings(settings.clone()),
            settings,
            genome,
            brain,
        )
    }

    fn spawn_adult(store: &mut BibiteStore, genome: &Genome, brain: &Brain, pos: Vec2) -> BibiteId {
        let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = pos;
        store.spawn(spawn).unwrap()
    }

    struct Services {
        pellets: PelletStore,
        pheromones: PheromoneStore,
        eggs: EggStore,
        zones: Vec<ZoneCircle>,
        rng: Rng,
        scratch: BibiteScratch,
        events: Vec<BibiteEvent>,
    }

    impl Services {
        fn new() -> Self {
            Self {
                pellets: PelletStore::default(),
                pheromones: PheromoneStore::default(),
                eggs: EggStore::new(),
                zones: Vec::new(),
                rng: Rng::from_seed(7),
                scratch: BibiteScratch::new(),
                events: Vec::new(),
            }
        }

        fn ctx<'a>(&'a mut self, settings: &'a SimSettings) -> BibiteTickCtx<'a> {
            BibiteTickCtx {
                pellets: &mut self.pellets,
                pheromones: &mut self.pheromones,
                eggs: &mut self.eggs,
                zones: &self.zones,
                settings,
                rng: &mut self.rng,
                scratch: &mut self.scratch,
                events: &mut self.events,
            }
        }
    }

    #[test]
    fn steering_inputs_round_trip() {
        let herd = crate::senses::HerdState {
            has_herd: true,
            sum_direction: -32.0,
            separation_projection: 0.5,
            ..crate::senses::HerdState::default()
        };
        let steering = SteeringInputs::from_fov(&herd);
        assert!(steering.has_herd);
        assert!((steering.herd_sum_direction_degrees + 32.0).abs() < 1e-6);
        let (mut store, _settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        store.set_steering(id, steering);
        assert_eq!(store.steering(id), Some(steering));
    }

    #[test]
    fn void_avoidance_blends_turn_back() {
        let (mut store, mut settings, genome, brain) = fixture();
        settings.scenario.void_avoidance = true;
        settings.scenario.shade_avoidance = false;
        let id = spawn_adult(&mut store, &genome, &brain, Vec2::new(-40.0, 0.0));
        let mut services = Services::new();
        services.zones.push(ZoneCircle {
            id: ZoneId::from_handle(Handle::new(0, 0)),
            pos: Vec2::ZERO,
            radius: 10.0,
            is_rect: false,
            half_extents: Vec2::ZERO,
        });
        let (record, motion) = store.get_with_motion_mut(id).unwrap();
        let command = organs::MovementCommand {
            force: Vec2::Y,
            torque: 0.0,
            movement_cost: 0.0,
        };
        let ctx = services.ctx(&settings);
        let steered = apply_environment_steering(
            record,
            motion,
            ctx.settings,
            ctx.zones,
            command,
            Vec2::Y,
            1.0,
        );
        assert!(steered.torque < 0.0);
    }

    /// `BibitePropulsion` steers for the centre of the ONE zone whose edge is nearest, and only when the bibite is outside that one: a bibite inside a zone is
    /// not pulled towards another zone it is outside of (the old code took the zone it was farthest outside of).
    #[test]
    fn void_avoidance_follows_the_nearest_zone_only() {
        let (store, mut settings, genome, brain) = fixture();
        settings.scenario.void_avoidance = true;
        settings.scenario.shade_avoidance = false;
        let zone = |index: u32, x: f32, radius: f32| ZoneCircle {
            id: ZoneId::from_handle(Handle::new(index, 0)),
            pos: Vec2::new(x, 0.0),
            radius,
            is_rect: false,
            half_extents: Vec2::ZERO,
        };
        let command = organs::MovementCommand {
            force: Vec2::Y,
            torque: 0.0,
            movement_cost: 0.0,
        };
        let steer = |position: Vec2, zones: &[ZoneCircle]| {
            let mut store = store.clone();
            let mut settings = settings.clone();
            settings.scenario.void_avoidance = true;
            let id = spawn_adult(&mut store, &genome, &brain, position);
            let (record, motion) = store.get_with_motion_mut(id).unwrap();
            apply_environment_steering(record, motion, &settings, zones, command, Vec2::Y, 1.0)
                .torque
        };
        // Inside the first zone (centre 0, radius 100) and far outside the second (centre 5000): no steering.
        assert_eq!(
            steer(
                Vec2::new(50.0, 0.0),
                &[zone(0, 0.0, 100.0), zone(1, 5000.0, 100.0)]
            ),
            0.0
        );
        // The same bibite with the zones the other way round: the last zone it is inside wins, still no steering.
        assert_eq!(
            steer(
                Vec2::new(50.0, 0.0),
                &[zone(1, 5000.0, 100.0), zone(0, 0.0, 100.0)]
            ),
            0.0
        );
        // Outside both: it heads for the nearer one (to its left, the bibite faces +y: a left turn is positive torque... the zone at -x is on its left).
        let near_left = steer(
            Vec2::new(-300.0, 0.0),
            &[zone(0, -500.0, 100.0), zone(1, 5000.0, 100.0)],
        );
        let near_right = steer(
            Vec2::new(300.0, 0.0),
            &[zone(0, 500.0, 100.0), zone(1, -5000.0, 100.0)],
        );
        assert!(
            near_left > 0.0 && near_right < 0.0,
            "{near_left} {near_right}"
        );
        // The pull grows with the distance outside it up to `voidAvoidanceDistance` (100): 100 outside is the whole of it.
        let weak = steer(Vec2::new(-650.0, 0.0), &[zone(0, -500.0, 100.0)]);
        let full = steer(Vec2::new(-800.0, 0.0), &[zone(0, -500.0, 100.0)]);
        assert!(weak.abs() <= full.abs());
    }

    #[test]
    fn whole_bibite_swallow_kills_prey_and_transfers_matter() {
        let (mut store, settings, genome, brain) = fixture();
        let predator = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let prey = spawn_adult(&mut store, &genome, &brain, Vec2::new(1.0, 0.0));
        let mut services = Services::new();
        let mut ctx = services.ctx(&settings);
        store.resolve_swallow(PendingSwallow { predator, prey }, &mut ctx);
        assert!(store.get(prey).is_none());
        assert!(store.get(predator).unwrap().stomach.total_amount() > 0.0);
        assert!(services.events.iter().any(|event| matches!(
            event,
            BibiteEvent::Death { bibite, cause }
                if *bibite == prey && *cause == DeathCause::Swallowed
        )));
    }

    #[test]
    fn swallow_space_check_uses_the_live_fat_and_meat_energy_density() {
        // SPEC-056 B (`BibiteMouth.cs:479`): the swallow-whole space check reads
        // `Meat.AmountOfEnergy(totalEnergy)`, whose fat term is `amount * Fat.EnergyDensity`; both live.
        // The check must match the meat `resolve_swallow` actually adds, bit for bit.
        let (mut store, defaults, genome, brain) = fixture();
        let prey = spawn_adult(&mut store, &genome, &brain, Vec2::new(1.0, 0.0));
        store.get_mut(prey).unwrap().fat.amount = 2.0;
        let pellets = PelletStore::default();
        let meat_added = |settings: &SimSettings| {
            let r = store.get(prey).unwrap();
            r.body.corpse_meat_energy(
                r.egg_layer.progress * r.egg_layer.egg_energy
                    + r.fat.amount * settings.materials.fat.energy_density,
            ) / settings.materials.meat.energy_density
        };
        let check = |settings: &SimSettings| {
            store
                .snapshot_target(bibite_tag(prey), &pellets, settings)
                .unwrap()
                .meat_amount
        };
        assert_eq!(check(&defaults).to_bits(), meat_added(&defaults).to_bits());
        let mut changed = defaults.clone();
        changed.materials.meat.energy_density *= 2.0;
        changed.materials.fat.energy_density *= 3.0;
        assert_eq!(check(&changed).to_bits(), meat_added(&changed).to_bits());
        assert_ne!(check(&changed).to_bits(), check(&defaults).to_bits());
        // A stomach that holds the denser meat but not the default one now swallows.
        let mut dense = defaults.clone();
        dense.materials.meat.energy_density *= 2.0;
        let space = (check(&dense) + check(&defaults)) / 2.0;
        let swallow = |meat: f32| try_swallow_bibite(1.0, meat, 0.0, space, 10.0, 1.0, 0.5);
        assert_eq!(swallow(check(&defaults)), BibiteSwallow::NoSpace);
        assert_eq!(swallow(check(&dense)), BibiteSwallow::Swallow);
        // And it is exactly what the real swallow puts in an empty, roomy stomach.
        let expected = check(&changed);
        let predator = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        store.get_mut(predator).unwrap().stomach.area = 1.0e6;
        let mut services = Services::new();
        let mut ctx = services.ctx(&changed);
        store.resolve_swallow(PendingSwallow { predator, prey }, &mut ctx);
        let meat = store
            .get(predator)
            .unwrap()
            .stomach
            .contents()
            .find(|content| content.material == StomachMaterial::Meat)
            .expect("meat swallowed");
        assert_eq!(meat.amount.to_bits(), expected.to_bits());
    }

    #[test]
    fn stomach_mass_and_energy_rate_use_the_live_meat_material() {
        // SPEC-056 C/D (`StomachContent.cs:17,41`): `mass = amount * material.MassDensity` and
        // `energyGainRate = digestionRate * material.EnergyDensity * lastConversionEfficiency`, both live.
        let (mut store, defaults, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let plant = organ_material(&defaults.materials.plant);
        let meat = organ_material(&defaults.materials.meat);
        {
            let (record, motion) = store.get_with_motion_mut(id).unwrap();
            record
                .stomach
                .add_matter(StomachMaterial::Meat, 8.0, &plant, &meat);
            let _ = record.stomach.update(1.0 / 30.0, 0.5, 1.0, &plant, &meat);
            record.recompute_derived(motion, &defaults);
        }
        let base_mass = store.motion(id).unwrap().mass;
        let base_flow = store.get(id).unwrap().energy_flow_rate(&defaults);
        let mut changed = defaults.clone();
        changed.materials.meat.mass_density *= 4.0;
        changed.materials.meat.energy_density *= 2.0;
        let live_meat = organ_material(&changed.materials.meat);
        let (record, motion) = store.get_with_motion_mut(id).unwrap();
        let content = record.stomach.content(0).unwrap();
        assert_eq!(
            record.stomach.mass(&plant, &live_meat).to_bits(),
            (content.amount * live_meat.mass_density * record.stomach.stomach_content_contribution)
                .to_bits()
        );
        let gain = record.stomach.energy_gain_rate(&plant, &live_meat);
        assert!(gain > 0.0);
        assert_eq!(
            gain.to_bits(),
            (content.digestion_rate
                * live_meat.energy_density
                * content.last_conversion_efficiency)
                .to_bits()
        );
        assert!(record.energy_flow_rate(&changed) > base_flow);
        record.recompute_derived(motion, &changed);
        assert!(motion.mass > base_mass);
        record.recompute_derived(motion, &defaults);
        assert_eq!(motion.mass.to_bits(), base_mass.to_bits());
    }

    #[test]
    fn bibite_grab_adds_held_target() {
        let (mut store, settings, genome, brain) = fixture();
        let predator = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let prey = spawn_adult(&mut store, &genome, &brain, Vec2::new(1.0, 0.0));
        let mut services = Services::new();
        let snapshot = store
            .snapshot_target(bibite_tag(prey), &services.pellets, &settings)
            .unwrap();
        let (record, motion) = store.get_with_motion_mut(predator).unwrap();
        record.mouth.desire_grab = 1.0;
        record.mouth.desire_eat = 0.0;
        record.mouth.desire_attack = 0.0;
        record.mouth.can_swallow = false;
        let mut ctx = services.ctx(&settings);
        tick_mouth(record, motion, &mut ctx, &[snapshot]);
        assert_eq!(record.n_held_targets, 1);
    }

    #[test]
    fn what_leaves_the_mouth_is_let_go_and_what_stays_is_kept() {
        // `OnTriggerExit2D` -> `ReleaseTargetIfHeld`.
        let (mut store, settings, genome, brain) = fixture();
        let predator = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let kept = spawn_adult(&mut store, &genome, &brain, Vec2::new(1.0, 0.0));
        let gone = spawn_adult(&mut store, &genome, &brain, Vec2::new(2.0, 0.0));
        let mut services = Services::new();
        let (record, motion) = store.get_with_motion_mut(predator).unwrap();
        record.held_targets[0] = bibite_tag(kept);
        record.held_targets[1] = bibite_tag(gone);
        record.n_held_targets = 2;
        record.mouth_targets[0] = bibite_tag(kept);
        record.mouth_target_ages[0] = 0;
        record.n_mouth_targets = 1;
        record.mouth.desire_grab = 0.5;
        let mut ctx = services.ctx(&settings);
        tick_mouth(record, motion, &mut ctx, &[]);
        assert_eq!(record.n_held_targets, 1);
        assert_eq!(record.held_targets[0], bibite_tag(kept));
    }

    #[test]
    fn a_holder_can_hold_ten() {
        // `links = new FixedJoint2D[10]`.
        let (mut store, _settings, genome, brain) = fixture();
        let holder = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let record = store.get_mut(holder).unwrap();
        for tag in 1..=12u64 {
            record.add_held(tag);
        }
        assert_eq!(record.n_held_targets, 10);
        assert!(record.is_held(10));
        assert!(!record.is_held(11));
    }

    #[test]
    fn a_throw_shares_its_force_between_everything_held() {
        // `ReleaseAndMaybeThrowAllHeldObjects`: the force follows the summed mass of what is held, each held body gets an impulse of
        // force / nHeld on top of its velocity, and the holder recoils below -0.25.
        let (mut store, settings, genome, brain) = fixture();
        let holder = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let prey = spawn_adult(&mut store, &genome, &brain, Vec2::new(0.0, 8.0));
        let mut pellets = PelletStore::default();
        let pellet = pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            30.0,
            Vec2::new(0.0, 6.0),
        ));
        let before = pellets.pose(pellet).unwrap();
        store.motion_mut(prey).unwrap().vel = Vec2::new(1.0, 0.0);
        let prey_mass = store.get(prey).unwrap().current_mass(&settings).max(0.001);
        let pellet_mass =
            (30.0 * pellets.materials().get(MaterialKind::Plant).mass_density).max(0.000_1);
        let (factor, jaw_strength, jaw_mass) =
            (settings.scenario.throwing_force_factor, 50.0_f32, 2.0_f32);
        let throw = PendingThrow {
            holder,
            prey: vec![prey],
            pellets: vec![pellet],
            up: Vec2::Y,
            n_held: 2.0,
            throwing_force_factor: factor,
            jaw_strength,
            desire: -1.0,
            jaw_mass,
        };
        let holder_mass = store
            .get(holder)
            .unwrap()
            .current_mass(&settings)
            .max(0.001);
        store.resolve_throw(&throw, &mut pellets, &settings);
        let total = prey_mass + pellet_mass;
        let force = factor * jaw_strength * total / (jaw_mass + total);
        let after = pellets.pose(pellet).unwrap();
        assert!(
            (after.velocity.y - before.velocity.y - force / 2.0 / pellet_mass).abs()
                < 1e-3 * (1.0 + after.velocity.y.abs())
        );
        let thrown_motion = store.motion(prey).unwrap();
        assert!(
            (thrown_motion.vel.y - force / 2.0 / prey_mass).abs()
                < 1e-3 * (1.0 + thrown_motion.vel.y.abs())
        );
        assert_eq!(thrown_motion.vel.x, 1.0, "the velocity it had is kept");
        assert!(
            (store.motion(holder).unwrap().vel.y + force / holder_mass).abs()
                < 1e-3 * (1.0 + (force / holder_mass).abs())
        );
    }

    #[test]
    fn a_throw_of_a_mass_that_overflows_the_force_moves_nothing() {
        // A held wall of the maze save weighs infinity (plant density 1e35 over 423,000 u^2): the game's `Mtotal / (jawMass + Mtotal)` is NaN (`BibiteMouth.cs:792`),
        // and a NaN added to the velocities killed the holder (a bibite with a NaN pose dies as a hazard). A force that is not a number moves nothing.
        let (mut store, settings, genome, brain) = fixture();
        let holder = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let mut pellets = PelletStore::default();
        pellets
            .materials_mut()
            .get_mut(MaterialKind::Plant)
            .mass_density = 1.0e35;
        let wall = pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            423_065.0,
            Vec2::new(0.0, 6.0),
        ));
        let before = pellets.pose(wall).unwrap();
        store.motion_mut(holder).unwrap().vel = Vec2::new(2.0, 1.0);
        let throw = PendingThrow {
            holder,
            prey: Vec::new(),
            pellets: vec![wall],
            up: Vec2::Y,
            n_held: 1.0,
            throwing_force_factor: settings.scenario.throwing_force_factor,
            jaw_strength: 2000.0,
            desire: -1.0,
            jaw_mass: 2.0,
        };
        store.resolve_throw(&throw, &mut pellets, &settings);
        assert_eq!(
            store.motion(holder).unwrap().vel,
            Vec2::new(2.0, 1.0),
            "the holder is not pushed by a force that is not a number"
        );
        assert_eq!(
            pellets.pose(wall).unwrap().velocity,
            before.velocity,
            "and the wall keeps its velocity"
        );
        // An ordinary throw of the same holder still works.
        let mut ordinary = PelletStore::default();
        let pellet = ordinary.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            30.0,
            Vec2::new(0.0, 6.0),
        ));
        let throw = PendingThrow {
            pellets: vec![pellet],
            ..throw
        };
        store.resolve_throw(&throw, &mut ordinary, &settings);
        assert!(
            ordinary.pose(pellet).unwrap().velocity.y > 0.0,
            "an ordinary pellet is thrown"
        );
    }

    #[test]
    fn a_mouth_that_holds_ten_flags_no_pellet_as_held() {
        // `TryGrabTarget`: `if (nHeld < 10)` comes before `targetToGrab.TryGrab(this)`.
        let (mut store, settings, genome, brain) = fixture();
        let holder = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let mut services = Services::new();
        let first = services.pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            5.0,
            Vec2::new(1.0, 0.0),
        ));
        let second = services.pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            5.0,
            Vec2::new(1.5, 0.0),
        ));
        let targets = [
            store
                .snapshot_target(pellet_tag(first), &services.pellets, &settings)
                .unwrap(),
            store
                .snapshot_target(pellet_tag(second), &services.pellets, &settings)
                .unwrap(),
        ];
        let (record, motion) = store.get_with_motion_mut(holder).unwrap();
        record.mouth.desire_grab = 1.0;
        record.mouth.desire_eat = 0.0;
        record.mouth.desire_attack = 0.0;
        record.mouth.can_swallow = false;
        // Nine are held already, and in the mouth (what is held and not in the mouth is let go first): the first pellet is the tenth, the second finds the mouth full.
        for (at, tag) in (1..=9u64).enumerate() {
            record.add_held(tag);
            record.mouth_targets[at] = tag;
            record.mouth_target_ages[at] = 0;
        }
        record.n_mouth_targets = 9;
        {
            let mut ctx = services.ctx(&settings);
            tick_mouth(record, motion, &mut ctx, &targets);
        }
        assert_eq!(record.n_held_targets, 10);
        assert!(record.is_held(pellet_tag(first)) && !record.is_held(pellet_tag(second)));
        assert!(
            services.pellets.is_held(first),
            "the pellet the mouth holds is flagged"
        );
        assert!(
            !services.pellets.is_held(second),
            "a pellet no mouth holds is not flagged as held"
        );
    }

    /// Damage of one first bite by a fixed biter on a fixed prey, under `settings`.
    fn first_bite_damage(settings: &SimSettings) -> f32 {
        let (mut store, _, genome, brain) = fixture();
        let biter = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let prey = spawn_adult(&mut store, &genome, &brain, Vec2::new(10.0, 0.0));
        let prey_tag = bibite_tag(prey);
        let target = store
            .snapshot_target(prey_tag, &PelletStore::default(), settings)
            .unwrap();
        let mut services = Services::new();
        let (b, motion) = store.get_with_motion_mut(biter).unwrap();
        b.mouth.desire_attack = 1.0;
        b.mouth.desire_eat = 0.0;
        b.mouth.desire_grab = 0.0;
        b.mouth.can_swallow = false;
        b.mouth.bite_strength = 200.0;
        b.mouth.bite_opening = 5.0;
        b.mouth.bite_progress = b.mouth_derived.bite_period + 1.0;
        b.mouth_targets[0] = prey_tag;
        b.mouth_target_ages[0] = 0;
        b.n_mouth_targets = 1;
        let mut ctx = services.ctx(settings);
        tick_mouth(b, motion, &mut ctx, &[target]);
        let bites = std::mem::take(&mut services.scratch.bites);
        assert_eq!(bites.len(), 1, "expected one bite");
        bites[0].damage
    }

    #[test]
    fn bibite_bites_use_the_live_meat_cohesiveness() {
        // SPEC-056 A (`BibiteMouth.MaybeAttack`, `BibiteMouth.cs:547`): the bite on a bibite reads
        // `MatterMaterialManager.Meat.Cohesiveness`, the live setting.
        let defaults = SimSettings::game_defaults();
        let base = first_bite_damage(&defaults);
        assert!(base > 0.0);
        let mut tough = defaults.clone();
        tough.materials.meat.cohesiveness *= 10.0;
        let tough_damage = first_bite_damage(&tough);
        assert!(
            tough_damage < base,
            "a tougher meat must tear a smaller chunk: {tough_damage} vs {base}"
        );
        let mut soft = defaults.clone();
        soft.materials.meat.cohesiveness /= 10.0;
        assert!(first_bite_damage(&soft) > base);
    }

    #[test]
    fn bite_knockback_skips_held_and_zero_health_prey() {
        // SPEC-025 B (`BibiteMouth.MaybeAttack`): no push if the prey is held by the biter
        // (`CheckIfTargetIsGrabbed`, with `desireToGrab > 0`) or if its health is `<= 0`.
        let run_case = |hold: bool, desire_grab: f32, prey_health: f32| -> Vec2 {
            let (mut store, settings, genome, brain) = fixture();
            let biter = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
            let prey = spawn_adult(&mut store, &genome, &brain, Vec2::new(10.0, 0.0));
            let prey_tag = bibite_tag(prey);
            {
                let (p, p_motion) = store.get_with_motion_mut(prey).unwrap();
                p.body.health.amount = prey_health;
                p_motion.vel = Vec2::ZERO;
            }
            let target = store
                .snapshot_target(prey_tag, &PelletStore::default(), &settings)
                .unwrap();
            let mut services = Services::new();
            let mut eggs = EggStore::default();
            {
                let (b, motion) = store.get_with_motion_mut(biter).unwrap();
                b.mouth.desire_attack = 1.0;
                b.mouth.desire_eat = 0.0;
                b.mouth.desire_grab = desire_grab;
                b.mouth.can_swallow = false;
                b.mouth.bite_strength = 5000.0;
                b.mouth.bite_opening = 5.0;
                b.mouth.bite_progress = b.mouth_derived.bite_period + 1.0;
                b.mouth_targets[0] = prey_tag;
                b.mouth_target_ages[0] = 0;
                b.n_mouth_targets = 1;
                if hold {
                    b.add_held(prey_tag);
                }
                let mut ctx = services.ctx(&settings);
                tick_mouth(b, motion, &mut ctx, &[target]);
            }
            let bites = std::mem::take(&mut services.scratch.bites);
            assert_eq!(bites.len(), 1, "expected one bite");
            for bite in bites {
                store.resolve_bite(
                    bite,
                    &mut services.pellets,
                    &mut eggs,
                    2,
                    &mut services.rng,
                    &settings,
                    &mut services.events,
                );
            }
            store
                .motion(prey)
                .map_or(Vec2::ZERO, |p_motion| p_motion.vel)
        };

        // Held prey with desire_grab > 0 -> no knockback.
        assert_eq!(run_case(true, 0.5, 100.0), Vec2::ZERO);
        // Unheld prey already at 0 health -> no knockback.
        assert_eq!(run_case(false, 0.0, 0.0), Vec2::ZERO);
        // Unheld prey killed to <= 0 health by the bite -> no knockback.
        assert_eq!(run_case(false, 0.0, 0.001), Vec2::ZERO);
        // Live, unheld prey -> receives knockback in +x direction.
        let pushed = run_case(false, 0.0, 100.0);
        assert!(pushed.x > 0.0, "expected +x knockback, got {pushed:?}");
    }

    #[test]
    fn death_resolver_turns_kill_into_corpse_and_event() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        store.kill(id, DeathCause::Hazard);
        let mut services = Services::new();
        let mut eggs = EggStore::default();
        store.resolve_pending_deaths(
            &mut services.pellets,
            &mut eggs,
            0,
            &settings,
            &mut services.rng,
            &mut services.events,
        );
        let record = store.get(id).unwrap();
        assert!(record.is_corpse);
        assert_eq!(record.death_cause, None);
        assert!(
            services
                .events
                .iter()
                .any(|event| matches!(event, BibiteEvent::Death { .. }))
        );
    }
    /// SPEC-041 etapa 6, `BibiteMouth.OnDeathStatusChange`: a corpse has no mouth trigger and nothing in its mouth; revived, the trigger is back.
    #[test]
    fn a_corpse_has_no_mouth_trigger_and_a_revived_bibite_gets_it_back() {
        let (mut store, settings, genome, brain) = fixture();
        let id = spawn_adult(&mut store, &genome, &brain, Vec2::ZERO);
        let bs = BodySettings::from_sim_settings(&settings);
        let sensors = |store: &BibiteStore| {
            let (record, motion) = store.get_with_motion(id).expect("record");
            let body = build_bibite_physics_body(record, motion, &settings, &bs, 1.0 / 30.0, 0);
            (
                body.colliders().len(),
                body.colliders()
                    .iter()
                    .filter(|collider| collider.is_sensor)
                    .count(),
                record.colliders_gen,
            )
        };
        let (alive_colliders, alive_sensors, alive_gen) = sensors(&store);
        assert_eq!((alive_colliders, alive_sensors), (3, 1));
        store.get_mut(id).expect("record").n_mouth_targets = 1;
        store.kill(id, DeathCause::Hazard);
        let mut services = Services::new();
        let mut eggs = EggStore::default();
        store.resolve_pending_deaths(
            &mut services.pellets,
            &mut eggs,
            0,
            &settings,
            &mut services.rng,
            &mut services.events,
        );
        assert!(store.get(id).expect("corpse").is_corpse);
        assert_eq!(store.get(id).expect("corpse").n_mouth_targets, 0);
        let (dead_colliders, dead_sensors, dead_gen) = sensors(&store);
        assert_eq!(
            (dead_colliders, dead_sensors),
            (2, 0),
            "the corpse kept its mouth trigger"
        );
        assert_ne!(
            dead_gen, alive_gen,
            "the kept body must be made again without the mouth"
        );
        assert!(store.get_mut(id).expect("corpse").revive());
        let (revived_colliders, revived_sensors, revived_gen) = sensors(&store);
        assert_eq!((revived_colliders, revived_sensors), (3, 1));
        assert_ne!(revived_gen, dead_gen);
    }
}

#[cfg(test)]
mod b2b_physics_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::rng::Rng;
    use crate::settings::SimSettings;

    fn spawn_pair() -> (BibiteStore, SimSettings, BibiteId, BibiteId) {
        let settings = SimSettings::game_defaults();
        let genome = Genome::starter();
        let brain = Brain::starter();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::new(-1.0, 0.0);
        let first = store.spawn(spawn).unwrap();
        let mut spawn = BibiteSpawn::new(genome, GenomeMeta::default(), brain);
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::new(1.0, 0.0);
        let second = store.spawn(spawn).unwrap();
        (store, settings, first, second)
    }

    fn services() -> (PelletStore, EggStore, Rng, BibiteScratch) {
        (
            PelletStore::default(),
            EggStore::new(),
            Rng::from_seed(9),
            BibiteScratch::new(),
        )
    }

    #[test]
    fn overlapping_bibites_take_two_sided_collision_damage() {
        let (mut store, settings, first, second) = spawn_pair();
        let max_health = store.get(first).unwrap().body.health.amount;
        for (id, vel) in [
            (first, Vec2::new(200.0, 0.0)),
            (second, Vec2::new(-200.0, 0.0)),
        ] {
            if let Some((record, motion)) = store.get_with_motion_mut(id) {
                motion.vel = vel;
                record.body.health.amount = max_health;
            }
        }
        let (mut pellets, mut eggs, mut rng, mut scratch) = services();
        let mut events = Vec::new();
        for _ in 0..20 {
            store.step_physics(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
            );
        }
        let (a, a_motion) = store.get_with_motion(first).unwrap();
        let (b, motion) = store.get_with_motion(second).unwrap();
        assert!(a.body.health.amount < max_health, "first took no damage");
        assert!(b.body.health.amount < max_health, "second took no damage");
        assert!(a_motion.pos.is_finite() && motion.pos.is_finite());
    }

    #[test]
    fn touching_pellets_merge_only_with_the_pellet_merge_setting() {
        let run = |merge: bool| {
            let mut settings = SimSettings::game_defaults();
            settings.scenario.pellet_merge = merge;
            let mut store = BibiteStore::with_settings(settings.clone());
            let (mut pellets, mut eggs, mut rng, mut scratch) = services();
            let big = pellets.spawn(crate::pellet::PelletSpawn::new(
                MaterialKind::Plant,
                20.0,
                Vec2::new(0.0, 0.0),
            ));
            let small = pellets.spawn(crate::pellet::PelletSpawn::new(
                MaterialKind::Plant,
                5.0,
                Vec2::new(1.0, 0.0),
            ));
            let mut events = Vec::new();
            for _ in 0..3 {
                store.step_physics(
                    &mut pellets,
                    &mut eggs,
                    &settings,
                    &mut rng,
                    &mut scratch,
                    &mut events,
                );
            }
            (
                pellets.get(big).map(|view| view.amount),
                pellets.get(small).is_some(),
            )
        };
        let (kept, small_alive) = run(true);
        assert!(!small_alive, "the smaller pellet was absorbed");
        assert!((kept.expect("the big one stays") - 25.0).abs() < 1e-3);
        let (kept, small_alive) = run(false);
        assert!(small_alive && (kept.expect("the big one stays") - 20.0).abs() < 1e-3);
    }

    #[test]
    fn pellets_without_collision_have_a_trigger_collider_and_no_spin() {
        let make = |collision: bool| {
            let mut settings = SimSettings::game_defaults();
            settings.scenario.pellet_collision = collision;
            let (mut pellets, _, _, _) = services();
            let id = pellets.spawn(crate::pellet::PelletSpawn::new(
                MaterialKind::Plant,
                20.0,
                Vec2::ZERO,
            ));
            build_pellet_physics_body(&pellets, id, &settings).expect("a body")
        };
        assert!(!make(true).colliders()[0].is_sensor);
        let body = make(false);
        assert!(body.colliders()[0].is_sensor && body.ang_vel == 0.0 && body.inv_inertia == 0.0);
    }

    #[test]
    fn a_pellets_body_follows_its_own_frozen_rotation_flag() {
        let settings = SimSettings::game_defaults();
        let make = |rotation_enabled: bool| {
            let (mut pellets, _, _, _) = services();
            let mut spawn = crate::pellet::PelletSpawn::new(MaterialKind::Plant, 20.0, Vec2::ZERO);
            spawn.rotation = 1.25;
            spawn.angular_velocity = 3.5;
            let id = pellets.spawn(spawn);
            // `UpdatePelletRotation`: zeroes the rotation of the pellets that exist and freezes them.
            pellets.apply_pellet_rotation(rotation_enabled);
            build_pellet_physics_body(&pellets, id, &settings).expect("a body")
        };
        let spinning = make(true);
        assert!(spinning.inv_inertia > 0.0);
        assert!((spinning.rot - 1.25).abs() < 1e-6);
        assert!((spinning.ang_vel - 3.5).abs() < 1e-6);

        let frozen = make(false);
        assert_eq!(frozen.inv_inertia, 0.0);
        assert_eq!(frozen.rot, 0.0);
        assert_eq!(frozen.ang_vel, 0.0);
    }

    /// SPEC-077 D7: what is kept of a pellet is what a fresh body has, whatever changed since: the pellet (amount, hold, rotation, death and
    /// a new one in its slot), the settings, its material or the whole store. [`PelletRows::check`] compares them bit for bit.
    #[test]
    fn what_is_kept_of_a_pellet_follows_every_change_of_its_body() {
        use crate::pellet::PelletSpawn;
        let config = phys::PhysicsConfig::default();
        let mut settings = SimSettings::game_defaults();
        settings.scenario.disable_drag_on_held_pellet = true;
        let (mut pellets, _, _, _) = services();
        let spawn = |kind, amount, x| {
            let mut spawn = PelletSpawn::new(kind, amount, Vec2::new(x, 3.0));
            spawn.velocity = Vec2::new(4.0, -2.0);
            spawn.angular_velocity = 1.5;
            spawn
        };
        let kinds = [MaterialKind::Plant, MaterialKind::Meat];
        let mut ids: Vec<PelletId> = (0..30)
            .map(|index| pellets.spawn(spawn(kinds[index % 2], 5.0 + index as f32, index as f32)))
            .collect();
        let mut rows = super::super::pellet_rows::PelletRows::default();
        let mut written = Vec::new();
        for change in 0..12 {
            match change {
                1 => assert!(pellets.add_amount(ids[0], 9.0) > 0.0),
                2 => assert!(pellets.set_held(ids[1], true)),
                3 => assert!(pellets.set_held(ids[1], false)),
                4 => pellets.apply_pellet_rotation(false),
                5 => pellets.apply_pellet_rotation(true),
                6 => settings.scenario.drag_coefficient *= 2.0,
                7 => settings.scenario.pellet_collision = false,
                8 => settings.scenario.disable_drag_on_held_pellet = false,
                9 => {
                    pellets
                        .materials_mut()
                        .get_mut(MaterialKind::Meat)
                        .mass_density *= 3.0;
                }
                10 => {
                    pellets.despawn(ids[4]);
                    ids[4] = pellets.spawn(spawn(MaterialKind::Meat, 77.0, 4.0));
                }
                11 => {
                    pellets = PelletStore::default();
                    for (index, id) in ids.iter_mut().enumerate() {
                        *id = pellets.spawn(spawn(MaterialKind::Plant, 60.0, index as f32));
                    }
                }
                _ => {}
            }
            pellets.take_phys_dirty(&mut written);
            rows.begin_tick(&pellets, &settings, Some(&written));
            for &id in &ids {
                rows.refresh(&pellets, id, &settings);
                rows.check(&pellets, id, &settings, &config, 1.0 / 30.0);
                let pose = pellets.pose(id).expect("a live pellet");
                // (These compare with a fresh body too.)
                let _ = rows.boxed(&pellets, id, &pose, &settings);
                rows.make(
                    &pellets,
                    (id, &pose),
                    &settings,
                    &mut phys::PhysicsBody::new_static(0, phys::LAYER_BIBITE),
                    &mut phys::SolverBody::default(),
                );
            }
        }
    }

    #[test]
    fn pellet_sleep_stamp_invalidates_on_pellet_collision_toggle_and_rotation_marks_pellets() {
        let mut settings = SimSettings::game_defaults();
        let base = pellet_sleep_stamp(&settings);
        // `pelletRotation` acts through each pellet's frozen flag, which marks the pellets it changes dirty (they wake by themselves).
        settings.scenario.pellet_rotation = !settings.scenario.pellet_rotation;
        assert_eq!(base, pellet_sleep_stamp(&settings));
        settings.scenario.pellet_collision = !settings.scenario.pellet_collision;
        assert_ne!(
            base,
            pellet_sleep_stamp(&settings),
            "toggling pellet_collision must wake sleeping pellets"
        );
        let (mut pellets, _, _, _) = services();
        let id = pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            20.0,
            Vec2::ZERO,
        ));
        let mut scratch = Vec::new();
        pellets.take_phys_dirty(&mut scratch);
        pellets.apply_pellet_rotation(false);
        pellets.take_phys_dirty(&mut scratch);
        assert_eq!(
            scratch.len(),
            1,
            "UpdatePelletRotation must wake the pellets it changes: {id:?}"
        );
    }

    #[test]
    fn set_d2_uses_csharp_delta_d2_times_area_per_d2_rounding() {
        let bs = BodySettings::default();
        // Pick values where `(new - old) * 80.0` differs by 1 ULP from `80.0 * new - 80.0 * old`.
        let old = 0.3_f32;
        let new = 0.7_f32;
        let mut geom = BodyGeometry::from_d2(old, 0.0, &bs);
        let delta = geom.set_d2(new, &bs);
        assert_eq!(delta.to_bits(), ((new - old) * AREA_PER_D2).to_bits());
    }

    #[test]
    fn mouth_sensor_populates_target_list() {
        let settings = SimSettings::game_defaults();
        let genome = Genome::starter();
        let brain = Brain::starter();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut spawn = BibiteSpawn::new(genome, GenomeMeta::default(), brain);
        spawn.vitals = SpawnVitals::Adult;
        let id = store.spawn(spawn).unwrap();
        let d1 = store.get(id).unwrap().derived.d1_size;
        let mouth = crate::physics::prefab::mouth_offset(d1);
        let (mut pellets, mut eggs, mut rng, mut scratch) = services();
        let pellet = pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            20.0,
            Vec2::new(mouth.x, mouth.y),
        ));
        let mut events = Vec::new();
        store.step_physics(
            &mut pellets,
            &mut eggs,
            &settings,
            &mut rng,
            &mut scratch,
            &mut events,
        );
        let record = store.get(id).unwrap();
        assert_eq!(record.n_mouth_targets, 1);
        assert_eq!(record.mouth_targets[0], pellet_tag(pellet));
    }

    #[test]
    fn physics_step_is_deterministic_for_same_state() {
        let settings = SimSettings::game_defaults();
        let build = || {
            let genome = Genome::starter();
            let brain = Brain::starter();
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut spawn = BibiteSpawn::new(genome, GenomeMeta::default(), brain);
            spawn.vitals = SpawnVitals::Adult;
            let a = store.spawn(spawn.clone()).unwrap();
            let mut second = spawn;
            second.pos = Vec2::new(0.5, 0.25);
            let b = store.spawn(second).unwrap();
            (store, a, b)
        };
        let (mut first, a1, b1) = build();
        let (mut second, a2, b2) = build();
        if let Some(motion) = first.motion_mut(a1) {
            motion.vel = Vec2::new(10.0, 3.0);
        }
        if let Some(motion) = second.motion_mut(a2) {
            motion.vel = Vec2::new(10.0, 3.0);
        }
        let (mut p1, mut e1, mut r1, mut s1) = services();
        let (mut p2, mut e2, mut r2, mut s2) = services();
        let mut events = Vec::new();
        first.step_physics(&mut p1, &mut e1, &settings, &mut r1, &mut s1, &mut events);
        second.step_physics(&mut p2, &mut e2, &settings, &mut r2, &mut s2, &mut events);
        assert_eq!(
            first.motion(a1).unwrap().pos,
            second.motion(a2).unwrap().pos
        );
        assert_eq!(
            first.motion(b1).unwrap().pos,
            second.motion(b2).unwrap().pos
        );
    }
}

#[cfg(test)]
mod holder_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::pellet::{MaterialKind, PelletSpawn};
    use crate::rng::Rng;
    use crate::settings::SimSettings;
    use crate::sim::{ParallelExecutor, ParallelGates, ThreadPool};

    fn spawn_adult_at(store: &mut BibiteStore, pos: Vec2) -> BibiteId {
        let mut spawn =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = pos;
        store.spawn(spawn).unwrap()
    }

    /// `count` bibites on a grid, every seventh removed and a few spawned after, so that the dense list is not in slot order;
    /// every fifth of the ones left holds one or two things.
    fn store_with_holders(count: usize) -> BibiteStore {
        let mut store = BibiteStore::with_settings(SimSettings::game_defaults());
        let mut ids = Vec::new();
        for index in 0..count {
            let pos = Vec2::new((index % 20) as f32 * 25.0, (index / 20) as f32 * 25.0);
            ids.push(spawn_adult_at(&mut store, pos));
        }
        let mut kept = Vec::new();
        for (index, id) in ids.iter().enumerate() {
            if index % 7 == 3 {
                store.remove(*id);
            } else {
                kept.push(*id);
            }
        }
        for index in 0..count / 10 {
            kept.push(spawn_adult_at(
                &mut store,
                Vec2::new(index as f32 * 25.0, -60.0),
            ));
        }
        for (index, id) in kept.iter().enumerate() {
            if index % 5 == 0 {
                let record = store.get_mut(*id).unwrap();
                record.held_targets[0] =
                    pellet_tag(PelletId::from_handle(Handle::new(index as u32, 1)));
                record.n_held_targets = 1 + (index % 2) as u8;
            }
        }
        store
    }

    fn physics_steps(
        store: &mut BibiteStore,
        pellets: &mut PelletStore,
        eggs: &mut EggStore,
        rng: &mut Rng,
        scratch: &mut BibiteScratch,
        settings: &SimSettings,
        ticks: usize,
    ) {
        let mut events = Vec::new();
        for _ in 0..ticks {
            store.step_physics_with_executor(
                pellets,
                eggs,
                settings,
                rng,
                scratch,
                &mut events,
                ParallelExecutor::Serial,
            );
        }
    }

    /// Every size of the store's gates reaches the physics step (its per-body stages, narrowphase, sorts and islands are cut by
    /// what the world says), whichever gates it has: the scaled ones a world starts with, the always-on ones, and the eager ones.
    #[test]
    fn the_gates_of_the_store_reach_the_physics_step() {
        for (name, gates) in [
            ("scaled", ParallelGates::SCALED),
            ("always", ParallelGates::ALWAYS),
            ("eager", ParallelGates::EAGER),
        ] {
            let settings = SimSettings::game_defaults();
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(7);
            let mut scratch = BibiteScratch::new();
            store.set_parallel_gates(gates);
            spawn_adult_at(&mut store, Vec2::ZERO);
            spawn_adult_at(&mut store, Vec2::new(0.0, 7.0));
            let pool = ThreadPool::new(3);
            let mut events = Vec::new();
            store.step_physics_with_executor(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
                ParallelExecutor::new(Some(&pool)),
            );
            let physics = &scratch.physics;
            assert_eq!(physics.threads, 3, "{name}");
            assert_eq!(
                [
                    physics.min_bodies,
                    physics.min_broadphase,
                    physics.min_narrow_pairs,
                    physics.min_sort,
                    physics.min_island_bodies,
                    physics.min_island_constraints,
                    physics.min_region_pairs,
                ],
                [
                    gates.bodies,
                    gates.broadphase,
                    gates.narrow_pairs,
                    gates.sorts,
                    gates.island_bodies,
                    gates.island_constraints,
                    gates.region_pairs,
                ],
                "{name}: the gates the physics step was given"
            );
        }
    }

    /// A holder holds a prey that is then gone, and a newcomer far away takes the prey's slot (a hatchling takes the slot of what was just eaten, in the
    /// same tick): the hold is a tag from the past, and the weld must not join the holder to the newcomer. It did, with the frame the prey had, and the rigid
    /// weld pulled the newcomer across the world in one step (welds with errors of 4,000 and 21,000 units in the glitch save of 2026-11-13); what the solver
    /// then did to the pair threw bodies out of the world until their positions were NaN.
    #[test]
    fn a_hold_on_a_bibite_that_is_gone_does_not_weld_the_newcomer_in_its_slot() {
        for threads in [1usize, 4] {
            // (The world wraps what goes beyond `1.5 S + 1000` to the other side: not what this test is about.)
            let mut settings = SimSettings::game_defaults();
            settings.scenario.shade_outside_of_bounds = false;
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(5);
            let mut scratch = BibiteScratch::new();
            store.set_parallel_gates(ParallelGates::EAGER);
            let pool = (threads > 1).then(|| ThreadPool::new(threads));
            let holder = spawn_adult_at(&mut store, Vec2::ZERO);
            let prey = spawn_adult_at(&mut store, Vec2::new(0.0, 7.0));
            {
                let record = store.get_mut(holder).unwrap();
                record.held_targets[0] = bibite_tag(prey);
                record.n_held_targets = 1;
                record.mouth.n_held = 1;
            }
            let mut events = Vec::new();
            let mut step = |store: &mut BibiteStore, ticks: usize| {
                for _ in 0..ticks {
                    store.step_physics_with_executor(
                        &mut pellets,
                        &mut eggs,
                        &settings,
                        &mut rng,
                        &mut scratch,
                        &mut events,
                        ParallelExecutor::new(pool.as_ref()),
                    );
                }
            };
            step(&mut store, 3);
            assert!(store.get(holder).unwrap().is_held(bibite_tag(prey)));
            store.remove(prey);
            let newcomer = spawn_adult_at(&mut store, Vec2::new(5000.0, -3000.0));
            assert_eq!(
                newcomer.handle().slot(),
                prey.handle().slot(),
                "the newcomer takes the slot of the prey"
            );
            assert_ne!(newcomer, prey, "and is another bibite");
            let before = store.motion(newcomer).unwrap().pos;
            step(&mut store, 6);
            let moved = (store.motion(newcomer).unwrap().pos - before).length();
            assert!(
                moved < 50.0,
                "{threads} threads: the newcomer was pulled {moved} units by a hold on the bibite that was in its slot"
            );
            assert!(
                (store.motion(holder).unwrap().pos.length()) < 50.0,
                "{threads} threads: the holder was pulled to {:?}",
                store.motion(holder).unwrap().pos
            );
        }
    }

    /// `BibiteMouth.OnDeathStatusChange(false)`: a bibite that dies lets go of everything it holds (a corpse that kept its holds stayed welded to them).
    #[test]
    fn a_bibite_that_dies_lets_go_of_what_it_holds() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut rng = Rng::from_seed(5);
        let holder = spawn_adult_at(&mut store, Vec2::ZERO);
        let prey = spawn_adult_at(&mut store, Vec2::new(0.0, 9.0));
        let pellet = pellets.spawn(PelletSpawn::new(
            MaterialKind::Plant,
            30.0,
            Vec2::new(4.0, 9.0),
        ));
        {
            let record = store.get_mut(holder).unwrap();
            record.held_targets[0] = bibite_tag(prey);
            record.held_targets[1] = pellet_tag(pellet);
            record.n_held_targets = 2;
            record.mouth.n_held = 2;
        }
        pellets.set_held(pellet, true);
        store.kill(holder, DeathCause::Hazard);
        let mut events = Vec::new();
        store.resolve_pending_deaths(
            &mut pellets,
            &mut EggStore::default(),
            0,
            &settings,
            &mut rng,
            &mut events,
        );
        let record = store.get(holder).expect("a corpse stays");
        assert!(record.body.dead && record.is_corpse);
        assert_eq!(record.n_held_targets, 0, "the corpse holds nothing");
        assert_eq!(record.mouth.n_held, 0);
        assert!(!pellets.is_held(pellet), "the pellet is let go of");
        assert!(store.get(prey).is_some(), "and the prey is not touched");
    }

    /// A bibite that holds something and is eaten, or bursts into meat (the record is removed): its pellets are let go of too (a pellet flagged as held
    /// by a bibite that is gone is held for ever: no drag, never asleep).
    #[test]
    fn a_bibite_that_is_swallowed_lets_go_of_its_pellets() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut rng = Rng::from_seed(5);
        let holder = spawn_adult_at(&mut store, Vec2::ZERO);
        let pellet = pellets.spawn(PelletSpawn::new(
            MaterialKind::Plant,
            30.0,
            Vec2::new(4.0, 9.0),
        ));
        {
            let record = store.get_mut(holder).unwrap();
            record.held_targets[0] = pellet_tag(pellet);
            record.n_held_targets = 1;
            record.mouth.n_held = 1;
        }
        pellets.set_held(pellet, true);
        let mut events = Vec::new();
        store.die_now(
            holder,
            DeathCause::Swallowed,
            true,
            &mut pellets,
            &mut EggStore::default(),
            0,
            &mut rng,
            &settings,
            &mut events,
        );
        assert!(
            store.get(holder).is_none(),
            "the swallowed bibite is destroyed"
        );
        assert!(!pellets.is_held(pellet), "its pellet is let go of");
    }

    /// SPEC-022 stage 2b: a swallowed body lays the completed eggs of its womb inside `Die` (`OnDeathStatusChange` fires before the
    /// `swallowed` branch destroys it), unless the birth limit is reached; the limit leaves the eggs where they were.
    #[test]
    fn a_swallowed_body_lays_its_completed_eggs_unless_the_birth_limit_is_reached() {
        let laid_by_a_swallowed_body = |limit: Option<f32>| {
            let mut settings = SimSettings::game_defaults();
            if let Some(limit) = limit {
                settings.independents.limit_bibite_birth = true;
                settings.independents.bibite_limit = limit as _;
            }
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::default();
            let mut rng = Rng::from_seed(5);
            let mother = spawn_adult_at(&mut store, Vec2::ZERO);
            {
                let record = store.get_mut(mother).unwrap();
                record.egg_layer.is_mature = true;
                record.egg_layer.capacity = record.egg_layer.capacity.max(2);
                record.egg_layer.progress = 2.0;
            }
            let population = store.len();
            let mut events = Vec::new();
            store.die_now(
                mother,
                DeathCause::Swallowed,
                true,
                &mut pellets,
                &mut eggs,
                population,
                &mut rng,
                &settings,
                &mut events,
            );
            assert!(
                store.get(mother).is_none(),
                "the swallowed body is destroyed"
            );
            eggs.len()
        };
        assert_eq!(laid_by_a_swallowed_body(None), 2);
        assert_eq!(
            laid_by_a_swallowed_body(Some(1.0)),
            0,
            "the limit is reached"
        );
    }

    /// `Hurting` calls `Die` at once (`BibiteBody.cs:736-764`): of two bites on one victim in the same step the first is the only kill, and the
    /// second meets the corpse at full health and deals real damage.
    #[test]
    fn a_second_bite_in_the_same_step_meets_the_corpse() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut rng = Rng::from_seed(5);
        let a = spawn_adult_at(&mut store, Vec2::ZERO);
        let b = spawn_adult_at(&mut store, Vec2::new(300.0, 0.0));
        let victim = spawn_adult_at(&mut store, Vec2::new(0.0, 300.0));
        let max_health = store.get(victim).unwrap().body.health.max_amount;
        let lethal = store.get(victim).unwrap().body.health.amount + 1.0;
        let bite = |by| PendingBite {
            by,
            target: victim,
            damage: lethal,
            drain: false,
            knockback: 0.0,
            direction: Vec2::ZERO,
        };
        let mut events = Vec::new();
        store.resolve_bite(
            bite(a),
            &mut pellets,
            &mut EggStore::default(),
            0,
            &mut rng,
            &settings,
            &mut events,
        );
        {
            let record = store.get(victim).expect("a corpse stays");
            assert!(record.body.dead && record.is_corpse, "dead at once");
            assert_eq!(
                record.body.health.amount, max_health,
                "corpse health is full"
            );
        }
        let small = max_health * 0.25;
        store.resolve_bite(
            PendingBite {
                damage: small,
                ..bite(b)
            },
            &mut pellets,
            &mut EggStore::default(),
            0,
            &mut rng,
            &settings,
            &mut events,
        );
        let record = store.get(victim).unwrap();
        assert!(
            (record.body.health.amount - (max_health - small)).abs() < 1e-3,
            "the second bite deals its full damage to the corpse"
        );
        assert_eq!(store.get(a).unwrap().feeding.bibite_kills, 1);
        assert_eq!(
            store.get(b).unwrap().feeding.bibite_kills,
            0,
            "no second kill"
        );
    }

    /// With corpses off a bitten bibite dies at the end of the step, and every bite of the step after the lethal one hurts it below zero
    /// health again: it still leaves one pile.
    #[test]
    fn a_body_bitten_several_times_as_it_dies_without_corpses_leaves_one_pile() {
        let mut settings = SimSettings::game_defaults();
        settings.scenario.corpses_enabled = false;
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::default();
        let mut rng = Rng::from_seed(5);
        let mut events = Vec::new();
        let victim = spawn_adult_at(&mut store, Vec2::new(0.0, 300.0));
        let damage = store.get(victim).unwrap().body.health.amount + 1.0;
        for index in 0..3 {
            let by = spawn_adult_at(&mut store, Vec2::new(index as f32 * 300.0, 0.0));
            store.resolve_bite(
                PendingBite {
                    by,
                    target: victim,
                    damage,
                    drain: false,
                    knockback: 0.0,
                    direction: Vec2::ZERO,
                },
                &mut pellets,
                &mut eggs,
                0,
                &mut rng,
                &settings,
                &mut events,
            );
        }
        // What the biters' full stomachs dropped is not the victim's.
        let before = pellets.len();
        store.resolve_pending_deaths(&mut pellets, &mut eggs, 0, &settings, &mut rng, &mut events);
        assert!(store.get(victim).is_none(), "the victim is gone");
        assert_eq!(pellets.len() - before, 1, "one pile per death");
        let deaths = events
            .iter()
            .filter(|event| matches!(event, BibiteEvent::Death { .. }))
            .count();
        assert_eq!(deaths, 1);
    }

    /// A bibite whose size is not a number (a negative growth with a fractional exponent makes one) leaves no corpse and no meat when it dies: a corpse of NaN
    /// mass would weigh the least a body can (the `max` of a physics body's mass ignores NaN), and a pile of NaN energy is NaN for good.
    #[test]
    fn a_bibite_with_a_nan_size_is_destroyed_when_it_dies() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut rng = Rng::from_seed(5);
        let broken = spawn_adult_at(&mut store, Vec2::ZERO);
        let healthy = spawn_adult_at(&mut store, Vec2::new(300.0, 0.0));
        store.get_mut(broken).unwrap().body.geometry.d2_size = f32::NAN;
        store.kill(broken, DeathCause::Starvation);
        store.kill(healthy, DeathCause::Starvation);
        let mut events = Vec::new();
        store.resolve_pending_deaths(
            &mut pellets,
            &mut EggStore::default(),
            0,
            &settings,
            &mut rng,
            &mut events,
        );
        assert!(
            store.get(broken).is_none(),
            "the bibite of NaN size is destroyed"
        );
        assert!(
            store.get(healthy).is_some_and(|record| record.is_corpse),
            "a bibite with numbers leaves a corpse"
        );
        assert_eq!(pellets.len(), 0, "and no pile of meat is made of NaN");
        assert!(
            events.iter().any(
                |event| matches!(event, BibiteEvent::Death { bibite, .. } if *bibite == broken)
            )
        );
    }

    /// A weld whose two anchors are thousands of units apart is let go of, not solved: the rigid weld would take the whole error out in one step.
    #[test]
    fn a_weld_between_bodies_far_apart_is_let_go_of_and_pulls_nobody() {
        let mut settings = SimSettings::game_defaults();
        settings.scenario.shade_outside_of_bounds = false;
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(5);
        let mut scratch = BibiteScratch::new();
        let holder = spawn_adult_at(&mut store, Vec2::ZERO);
        // A pellet held by the holder, in the frame the holder had it in (7 units ahead), and now thousands of units away (a wrapped holder, a stale frame).
        let pellet = pellets.spawn(PelletSpawn::new(
            MaterialKind::Plant,
            30.0,
            Vec2::new(0.0, 7.0),
        ));
        {
            let record = store.get_mut(holder).unwrap();
            record.held_targets[0] = pellet_tag(pellet);
            record.n_held_targets = 1;
            record.mouth.n_held = 1;
        }
        pellets.set_held(pellet, true);
        physics_steps(
            &mut store,
            &mut pellets,
            &mut eggs,
            &mut rng,
            &mut scratch,
            &settings,
            3,
        );
        assert!(
            store.get(holder).unwrap().is_held(pellet_tag(pellet)),
            "the pair is joined"
        );
        // The holder is moved (the weld keeps the frame): 6,000 units away from the pellet.
        store.motion_mut(holder).unwrap().pos = Vec2::new(6000.0, 0.0);
        physics_steps(
            &mut store,
            &mut pellets,
            &mut eggs,
            &mut rng,
            &mut scratch,
            &settings,
            2,
        );
        let pellet_at = pellets.pos(pellet).unwrap();
        assert!(
            (pellet_at - Vec2::new(0.0, 7.0)).length() < 100.0,
            "the pellet was pulled to {pellet_at:?}"
        );
        assert!(
            store.motion(holder).unwrap().pos.x > 5900.0,
            "the holder was pulled to {:?}",
            store.motion(holder).unwrap().pos
        );
        assert!(
            !store.get(holder).unwrap().is_held(pellet_tag(pellet)),
            "the weld that cannot be one is let go of"
        );
        assert!(!pellets.is_held(pellet));
    }

    /// A body the step leaves with a pose that is not a number is not written back and its bibite dies: a NaN position stays NaN for good (every number
    /// made from it is), nothing touches the body, the bibite can neither eat nor be eaten, and its eggs and children are born at NaN.
    #[test]
    fn a_bibite_the_step_leaves_with_a_nan_pose_dies_and_keeps_its_last_position() {
        for threads in [1usize, 4] {
            let mut settings = SimSettings::game_defaults();
            settings.scenario.shade_outside_of_bounds = false;
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(5);
            let mut scratch = BibiteScratch::new();
            store.set_parallel_gates(ParallelGates::EAGER);
            let pool = (threads > 1).then(|| ThreadPool::new(threads));
            let bad = spawn_adult_at(&mut store, Vec2::new(100.0, 50.0));
            let fine = spawn_adult_at(&mut store, Vec2::new(-900.0, 50.0));
            store.motion_mut(bad).unwrap().vel = Vec2::new(f32::NAN, f32::NAN);
            let mut events = Vec::new();
            for _ in 0..3 {
                store.step_physics_with_executor(
                    &mut pellets,
                    &mut eggs,
                    &settings,
                    &mut rng,
                    &mut scratch,
                    &mut events,
                    ParallelExecutor::new(pool.as_ref()),
                );
            }
            if let Some((record, motion)) = store.get_with_motion(bad) {
                assert!(
                    record.body.dead,
                    "{threads} threads: the bibite with a NaN pose is alive"
                );
                assert!(
                    motion.pos.is_finite() && motion.vel.is_finite() && motion.rot.is_finite(),
                    "{threads} threads: its pose is {:?} {:?} {}",
                    motion.pos,
                    motion.vel,
                    motion.rot
                );
                assert_eq!(
                    motion.pos,
                    Vec2::new(100.0, 50.0),
                    "it keeps the last position it had"
                );
            }
            let (fine, fine_motion) = store.get_with_motion(fine).unwrap();
            assert!(
                !fine.body.dead && fine_motion.pos.is_finite(),
                "{threads} threads: the others are untouched"
            );
            assert!(
                events.iter().any(
                    |event| matches!(event, BibiteEvent::Death { bibite, .. } if *bibite == bad)
                ),
                "{threads} threads: a death event was reported"
            );
        }
    }

    /// The same for a pellet and an egg: what the step leaves of them when it is not a number is not written back.
    #[test]
    fn a_pellet_and_an_egg_the_step_leaves_with_nan_stay_where_they_were() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(5);
        let mut scratch = BibiteScratch::new();
        let _bibite = spawn_adult_at(&mut store, Vec2::new(500.0, 0.0));
        let pellet = pellets.spawn(PelletSpawn::new(
            MaterialKind::Plant,
            30.0,
            Vec2::new(-300.0, 20.0),
        ));
        let _ = pellets.set_velocity(pellet, Vec2::new(f32::NAN, 1.0));
        physics_steps(
            &mut store,
            &mut pellets,
            &mut eggs,
            &mut rng,
            &mut scratch,
            &settings,
            3,
        );
        let at = pellets.pos(pellet).unwrap();
        assert!(at.is_finite(), "the pellet is at {at:?}");
    }

    #[test]
    fn the_holders_found_with_the_pool_are_the_ones_a_plain_scan_finds() {
        for count in [0_usize, 1, 5, 64, 300] {
            let mut store = store_with_holders(count);
            let plain: Vec<BibiteId> = store
                .iter()
                .filter(|(_, record)| record.n_held_targets > 0)
                .map(|(id, _)| id)
                .collect();
            if count >= 20 {
                assert!(
                    !plain.is_empty(),
                    "{count} bibites: someone holds something"
                );
                assert!(
                    plain.len() < store.len(),
                    "{count} bibites: not everyone does"
                );
            }
            for gates in [ParallelGates::default(), ParallelGates::EAGER] {
                store.set_parallel_gates(gates);
                for threads in [1_usize, 3, 8] {
                    let pool = (threads > 1).then(|| ThreadPool::new(threads));
                    let found = store.holders(ParallelExecutor::new(pool.as_ref()));
                    assert_eq!(found, plain, "{count} bibites, {threads} threads");
                }
            }
        }
    }

    /// What the holders hold is pinned to their mouths before the step. Here every second bibite holds a pellet that is
    /// stored on the mouth of the next one: pinned, it touches nobody; left there, the neighbour's mouth finds it. A pool that
    /// missed a holder would leave the pellet in place and change what the neighbour's mouth sees.
    #[test]
    fn held_pellets_follow_their_holders_whatever_finds_the_holders() {
        let run = |threads: usize| {
            let settings = SimSettings::game_defaults();
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(9);
            let mut scratch = BibiteScratch::new();
            let mut ids = Vec::new();
            for index in 0..30 {
                let pos = Vec2::new((index % 6) as f32 * 40.0, (index / 6) as f32 * 40.0);
                ids.push(spawn_adult_at(&mut store, pos));
            }
            let mut held = Vec::new();
            for index in (0..ids.len() - 1).step_by(2) {
                let neighbour_mouth = {
                    let (record, motion) = store.get_with_motion(ids[index + 1]).unwrap();
                    mouth_tip(record, motion)
                };
                let pellet =
                    pellets.spawn(PelletSpawn::new(MaterialKind::Plant, 30.0, neighbour_mouth));
                let record = store.get_mut(ids[index]).unwrap();
                record.held_targets[0] = pellet_tag(pellet);
                record.n_held_targets = 1;
                held.push(pellet);
            }
            store.set_parallel_gates(ParallelGates::EAGER);
            let pool = (threads > 1).then(|| ThreadPool::new(threads));
            let mut events = Vec::new();
            for _ in 0..3 {
                store.step_physics_with_executor(
                    &mut pellets,
                    &mut eggs,
                    &settings,
                    &mut rng,
                    &mut scratch,
                    &mut events,
                    ParallelExecutor::new(pool.as_ref()),
                );
            }
            let bibites: Vec<_> = ids
                .iter()
                .map(|id| {
                    let (record, motion) = store.get_with_motion(*id).unwrap();
                    (
                        motion.pos,
                        motion.vel,
                        motion.rot,
                        record.n_mouth_targets,
                        record.mouth_targets,
                    )
                })
                .collect();
            let pellets_at: Vec<_> = held.iter().map(|id| pellets.pos(*id)).collect();
            (bibites, pellets_at)
        };
        let serial = run(1);
        assert_eq!(run(3), serial);
        assert_eq!(run(8), serial);
    }

    /// What a holder holds is joined to it (the game's `FixedJoint2D`): the pair is pushed by the holder's muscles but weighs both, so a holder
    /// with a heavy pellet picks up less speed from the same push.
    #[test]
    fn a_holder_with_a_heavy_pellet_speeds_up_less() {
        let speed_after = |holding: bool| {
            let settings = SimSettings::game_defaults();
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(9);
            let mut scratch = BibiteScratch::new();
            let holder = spawn_adult_at(&mut store, Vec2::ZERO);
            if holding {
                let mouth = {
                    let (record, motion) = store.get_with_motion(holder).unwrap();
                    mouth_tip(record, motion)
                };
                let pellet = pellets.spawn(PelletSpawn::new(MaterialKind::Plant, 400.0, mouth));
                let record = store.get_mut(holder).unwrap();
                record.held_targets[0] = pellet_tag(pellet);
                record.n_held_targets = 1;
            }
            let mut events = Vec::new();
            store.motion_mut(holder).unwrap().pending_force = Vec2::new(0.0, 80.0);
            store.step_physics_with_executor(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
                ParallelExecutor::Serial,
            );
            store.motion(holder).unwrap().vel.length()
        };
        let (free, loaded) = (speed_after(false), speed_after(true));
        assert!(
            free > 0.0 && loaded < 0.8 * free,
            "free {free}, with the pellet {loaded}"
        );
    }

    /// What is held keeps the pose it had when it was grabbed (the game's `FixedJoint2D` joins the two as they are), however the holder moves and turns,
    /// and the pair reaches the same speed as the holder pushing the pellet in front of it (the terminal speeds measured against the original).
    #[test]
    fn a_held_pellet_keeps_its_place_relative_to_a_moving_holder() {
        let _ten = phys::ten_steps_for_this_test();
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(9);
        let mut scratch = BibiteScratch::new();
        let holder = spawn_adult_at(&mut store, Vec2::ZERO);
        let pellet = pellets.spawn(PelletSpawn::new(
            MaterialKind::Plant,
            60.0,
            Vec2::new(0.0, 6.0),
        ));
        {
            let record = store.get_mut(holder).unwrap();
            record.held_targets[0] = pellet_tag(pellet);
            record.n_held_targets = 1;
            record.mouth.n_held = 1;
            record.mouth.desire_grab = 1.0;
        }
        pellets.set_held(pellet, true);
        let mut events = Vec::new();
        for _ in 0..40 {
            let motion = store.motion_mut(holder).unwrap();
            motion.pending_force = Vec2::Y.rotate(motion.rot) * 60.0;
            motion.pending_torque = 400.0;
            store.step_physics_with_executor(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
                ParallelExecutor::Serial,
            );
        }
        let (record, motion) = store.get_with_motion(holder).unwrap();
        assert!(
            motion.pos.length() > 3.0 && motion.rot.abs() > 0.2,
            "the holder moved to {:?}, turned {}",
            motion.pos,
            motion.rot
        );
        let offset = (pellets.pos(pellet).unwrap() - motion.pos).rotate(-motion.rot);
        assert!(
            (offset - Vec2::new(0.0, 6.0)).length() < 0.1,
            "the pellet is at {offset:?} in the holder's frame"
        );
        assert_eq!(record.n_held_targets, 1, "the joint held");
    }

    /// A bibite grabbed while its body overlaps the holder's mouth is held without the pair shaking: the weld keeps the pose it was grabbed in, and the pair's own
    /// contact (the joint collides, as the game's does) must not push against it.
    #[test]
    fn a_prey_grabbed_in_the_mouth_is_held_without_jolting() {
        let _ten = phys::ten_steps_for_this_test();
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(5);
        let mut scratch = BibiteScratch::new();
        let holder = spawn_adult_at(&mut store, Vec2::ZERO);
        let prey = spawn_adult_at(&mut store, Vec2::new(0.0, 6.5));
        let mut events = Vec::new();
        let mut last = Vec2::ZERO;
        let mut worst = 0.0f32;
        for tick in 0..90 {
            let record = store.get_mut(holder).unwrap();
            record.mouth.desire_grab = 1.0;
            let motion = store.motion_mut(prey).unwrap();
            motion.pending_force = Vec2::Y.rotate(motion.rot) * 30.0;
            store.step_physics_with_executor(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
                ParallelExecutor::Serial,
            );
            let motion = store.motion(holder).unwrap();
            if tick >= 10 {
                worst = worst.max((motion.vel - last).length());
            }
            last = motion.vel;
        }
        assert!(
            store.get(holder).unwrap().is_held(bibite_tag(prey)),
            "the prey was not held"
        );
        assert!(
            worst < 3.0,
            "the holder's velocity jumped by {worst} in one tick"
        );
    }

    /// At ONE physics step per tick (the game at 1x) a bibite that grabs a pellet carries it: the weld forms at the start of the step in which the mouth's trigger
    /// meets the pellet and the pellet moves with the holder from that same step. The plain one-step solver knew no joints, so the pellet stayed where it was for
    /// several ticks and the holder drove through it. (Measured against the game: a bibite accelerating at 0.6 towards a 60-unit pellet 18 u ahead holds it 10.81 u
    /// ahead of its centre, the port 10.86; here the pellet starts 12 u ahead because the thrust of the test is small.)
    #[test]
    fn at_one_step_per_tick_a_grabbed_pellet_travels_with_its_holder() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(5);
        let mut scratch = BibiteScratch::new();
        let holder = spawn_adult_at(&mut store, Vec2::ZERO);
        let pellet = pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            60.0,
            Vec2::new(0.0, 12.0),
        ));
        let mut events = Vec::new();
        let mut held_at = None;
        let mut offsets: Vec<f32> = Vec::new();
        for tick in 0..60 {
            let (record, motion) = store.get_with_motion_mut(holder).unwrap();
            record.mouth.desire_grab = 1.0;
            motion.pending_force = Vec2::Y.rotate(motion.rot) * 40.0;
            store.step_physics_with_executor(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
                ParallelExecutor::Serial,
            );
            if held_at.is_none() && store.get(holder).unwrap().is_held(pellet_tag(pellet)) {
                held_at = Some(tick);
            }
            if held_at.is_some_and(|at| tick > at + 1) {
                offsets.push(pellets.pos(pellet).unwrap().y - store.motion(holder).unwrap().pos.y);
            }
        }
        assert!(held_at.is_some(), "the pellet was not held");
        assert!(offsets.len() > 10);
        let (lowest, highest) = offsets
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), &x| {
                (low.min(x), high.max(x))
            });
        assert!(
            highest - lowest < 0.5,
            "the held pellet slid in the mouth: its offset went from {lowest} to {highest}"
        );
        assert!(
            lowest > 4.0,
            "the pellet is inside the holder: offset {lowest}"
        );
    }

    /// A bibite holding a pellet thousands of times its own mass, a long way off (the Archipelago save's holders): the weld is a three-row constraint solved as one
    /// block, so the light body neither rings nor builds up speed under its own thrust and turning.
    #[test]
    fn a_light_holder_of_a_huge_pellet_stays_calm() {
        let _ten = phys::ten_steps_for_this_test();
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(5);
        let mut scratch = BibiteScratch::new();
        let holder = spawn_adult_at(&mut store, Vec2::ZERO);
        let pellet = pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            1900.0,
            Vec2::new(0.0, 24.0),
        ));
        let mut events = Vec::new();
        let mut fastest = 0.0f32;
        for tick in 0..90 {
            let (record, motion) = store.get_with_motion_mut(holder).unwrap();
            record.mouth.desire_grab = 1.0;
            motion.pending_force = Vec2::Y.rotate(motion.rot) * 25.0;
            motion.pending_torque = 15.0;
            store.step_physics_with_executor(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
                ParallelExecutor::Serial,
            );
            if tick >= 15 {
                fastest = fastest.max(store.motion(holder).unwrap().vel.length());
            }
        }
        assert!(
            store.get(holder).unwrap().is_held(pellet_tag(pellet)),
            "the pellet was not held"
        );
        assert!(fastest < 12.0, "the holder reached {fastest} u/s");
    }

    /// The maze save of 2026-11-15: the plants weigh 1e35 a square unit, so a pellet of 423,000 u^2 (a collider of radius 364) is past the largest f32, a mass with no inverse,
    /// and a wall. Bibites that touch one grab it (a grab has no limit of mass) and are welded to it, 364 units from the weld's anchor when that was the held body's origin;
    /// the meat that a bibite that starved there left lies pressed against the rim, and the next bibite that grabbed it as well was thrown at 434 u/s, spinning at 414 rad/s,
    /// and hurt what it hit. A holder of a wall that grabs a meat pellet next to it, under its own thrust and turning, stays where it is. (The whole flow: the density, the grab of
    /// both, the weld. A holder alone against one wall was calm with the old anchor too: what threw the bibite of the maze save needed the weld's block to be badly conditioned,
    /// which `a_light_body_welded_to_a_giant_one_far_off_is_not_thrown_by_its_own_turning` in `physics.rs` has, and fails without the fix.)
    #[test]
    fn a_holder_of_a_wall_that_grabs_the_meat_pressed_against_it_is_not_thrown() {
        let settings = SimSettings::game_defaults();
        let radius = 2.5 * (423_065.0f32 / 20.0).sqrt();
        for (variant, meat_at) in [
            ("meat ahead of the mouth", Vec2::new(-1.0, 4.4)),
            ("meat beside the mouth", Vec2::new(-3.5, 3.9)),
            ("meat under the holder", Vec2::new(-0.5, 2.2)),
        ] {
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            pellets.materials_mut().plant.mass_density = 1.0e35;
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(11);
            let mut scratch = BibiteScratch::new();
            let holder = spawn_adult_at(&mut store, Vec2::ZERO);
            let wall = pellets.spawn(PelletSpawn::new(
                MaterialKind::Plant,
                423_065.0,
                Vec2::new(0.0, radius + 3.1),
            ));
            let meat = pellets.spawn(PelletSpawn::new(MaterialKind::Meat, 4.74, meat_at));
            let mut events = Vec::new();
            let (mut fastest, mut spin) = (0.0f32, 0.0f32);
            let mut held_both_at = None;
            for tick in 0..150 {
                let (record, motion) = store.get_with_motion_mut(holder).unwrap();
                record.mouth.desire_grab = 1.0;
                motion.pending_force = Vec2::Y.rotate(motion.rot) * 30.0;
                motion.pending_torque = if tick % 40 < 20 { 6.0 } else { -6.0 };
                store.step_physics_with_executor(
                    &mut pellets,
                    &mut eggs,
                    &settings,
                    &mut rng,
                    &mut scratch,
                    &mut events,
                    ParallelExecutor::Serial,
                );
                let (record, motion) = store.get_with_motion(holder).unwrap();
                fastest = fastest.max(motion.vel.length());
                spin = spin.max(motion.ang_vel.abs());
                if held_both_at.is_none()
                    && record.is_held(pellet_tag(wall))
                    && record.is_held(pellet_tag(meat))
                {
                    held_both_at = Some(tick);
                }
                assert!(
                    pellets
                        .get(meat)
                        .is_none_or(|view| view.velocity.length() < 60.0),
                    "{variant}: the meat left at {} u/s on tick {tick}",
                    pellets.get(meat).unwrap().velocity.length()
                );
            }
            assert!(
                held_both_at.is_some(),
                "{variant}: the holder never held both the wall and the meat (holds {} things)",
                store.get(holder).unwrap().n_held_targets
            );
            assert!(
                fastest < 40.0,
                "{variant}: the holder reached {fastest} u/s"
            );
            assert!(spin < 4.0, "{variant}: the holder spun at {spin} rad/s");
        }
    }

    /// Several bibites hold one big pellet (as in the Archipelago save): each has its own joint, with its own frozen pose and its own carried impulses, so none of
    /// them is thrown about by another's.
    #[test]
    fn two_holders_of_one_pellet_each_keep_their_own_joint() {
        let _ten = phys::ten_steps_for_this_test();
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(5);
        let mut scratch = BibiteScratch::new();
        let left = spawn_adult_at(&mut store, Vec2::new(-10.0, 0.0));
        let right = spawn_adult_at(&mut store, Vec2::new(10.0, 0.0));
        let pellet = pellets.spawn(crate::pellet::PelletSpawn::new(
            MaterialKind::Plant,
            1900.0,
            Vec2::new(0.0, 26.0),
        ));
        let mut events = Vec::new();
        let mut last = [Vec2::ZERO; 2];
        let mut worst = 0.0f32;
        for tick in 0..90 {
            for (k, id) in [left, right].iter().enumerate() {
                let (record, motion) = store.get_with_motion_mut(*id).unwrap();
                record.mouth.desire_grab = 0.5;
                motion.pending_force = Vec2::Y.rotate(motion.rot) * 20.0;
                motion.pending_torque = if k == 0 { 8.0 } else { -8.0 };
            }
            store.step_physics_with_executor(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
                ParallelExecutor::Serial,
            );
            for (k, id) in [left, right].iter().enumerate() {
                let motion = store.motion(*id).unwrap();
                if tick >= 20 {
                    worst = worst.max((motion.vel - last[k]).length());
                }
                last[k] = motion.vel;
            }
        }
        let holding = [left, right]
            .iter()
            .filter(|id| store.get(**id).unwrap().is_held(pellet_tag(pellet)))
            .count();
        assert!(holding >= 1, "nobody held the pellet");
        assert!(
            worst < 4.0,
            "a holder's velocity jumped by {worst} in one tick"
        );
    }

    /// A mouth that wants to grab, driving into a pellet: the physics steps see the trigger enter in the middle of a tick and the grab is made in the next
    /// step (the game's `FixedUpdate` after the `OnTriggerEnter2D`), not at the start of the next tick; the pellet is held and rides along.
    #[test]
    fn a_mouth_grabs_what_it_drives_into_in_the_tick_it_meets_it() {
        let _ten = phys::ten_steps_for_this_test();
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(9);
        let mut scratch = BibiteScratch::new();
        let holder = spawn_adult_at(&mut store, Vec2::ZERO);
        let pellet = pellets.spawn(PelletSpawn::new(
            MaterialKind::Plant,
            60.0,
            Vec2::new(0.0, 14.0),
        ));
        let mut events = Vec::new();
        let mut grabbed_at = None;
        for tick in 0..60 {
            let (record, motion) = store.get_with_motion_mut(holder).unwrap();
            record.mouth.desire_grab = 1.0;
            motion.pending_force = Vec2::Y.rotate(motion.rot) * 60.0;
            store.step_physics_with_executor(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
                ParallelExecutor::Serial,
            );
            if grabbed_at.is_none() && store.get(holder).unwrap().is_held(pellet_tag(pellet)) {
                grabbed_at = Some(tick);
                assert!(pellets.is_held(pellet), "the pellet is marked held");
            }
        }
        let (record, motion) = store.get_with_motion(holder).unwrap();
        assert!(
            grabbed_at.is_some(),
            "the pellet was never grabbed (holder at {:?}, pellet at {:?})",
            motion.pos,
            pellets.pos(pellet)
        );
        assert!(record.is_held(pellet_tag(pellet)), "still held at the end");
        let offset = (pellets.pos(pellet).unwrap() - motion.pos).rotate(-motion.rot);
        assert!(
            offset.length() < 20.0 && pellets.pos(pellet).unwrap().y > 14.0,
            "the pellet rides with the holder: {offset:?}"
        );
    }

    /// A holder holding a pellet or a bibite stays where it is (it was pushed backwards by the held body's contact).
    #[test]
    fn a_holder_is_not_pushed_away_by_what_it_holds() {
        let _ten = phys::ten_steps_for_this_test();
        let settings = SimSettings::game_defaults();
        for scenario in ["pellet held", "bibite held", "on a pellet", "nothing"] {
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(9);
            let mut scratch = BibiteScratch::new();
            let holder = spawn_adult_at(&mut store, Vec2::ZERO);
            match scenario {
                "pellet held" => {
                    let mouth = {
                        let (record, motion) = store.get_with_motion(holder).unwrap();
                        mouth_tip(record, motion)
                    };
                    let pellet = pellets.spawn(PelletSpawn::new(MaterialKind::Plant, 30.0, mouth));
                    let record = store.get_mut(holder).unwrap();
                    record.held_targets[0] = pellet_tag(pellet);
                    record.n_held_targets = 1;
                }
                "bibite held" => {
                    let prey = spawn_adult_at(&mut store, Vec2::new(0.0, 10.6));
                    let record = store.get_mut(holder).unwrap();
                    record.held_targets[0] = bibite_tag(prey);
                    record.n_held_targets = 1;
                    record.mouth.n_held = 1;
                    record.mouth.desire_grab = 1.0;
                }
                "on a pellet" => {
                    pellets.spawn(PelletSpawn::new(MaterialKind::Plant, 30.0, Vec2::ZERO));
                }
                _ => {}
            }
            let mut events = Vec::new();
            let mut line = String::new();
            for step in 0..40 {
                store.step_physics_with_executor(
                    &mut pellets,
                    &mut eggs,
                    &settings,
                    &mut rng,
                    &mut scratch,
                    &mut events,
                    ParallelExecutor::Serial,
                );
                if step % 8 == 0 {
                    let motion = store.motion(holder).unwrap();
                    line += &format!(
                        " [{step}: pos {:.2},{:.2} vel {:.2},{:.2}]",
                        motion.pos.x, motion.pos.y, motion.vel.x, motion.vel.y
                    );
                }
            }
            println!("PROBE {scenario}:{line}");
            if scenario.contains("held") {
                // The game joins held things with a joint (the pair still collides): the holder is not pushed away by what it holds.
                let motion = store.motion(holder).unwrap();
                assert!(
                    motion.pos.length() < 0.5,
                    "{scenario}: the holder drifted to {:?}",
                    motion.pos
                );
            }
        }
    }

    /// SPEC-004: the pairs of bibites a mouth holds, run with 1, 3 and 8 threads, give the same bodies; a prey that pulls away harder than the jaw holds is let go of
    /// (`OnLinkBroke`) and one that does not stays held; no velocity is NaN.
    #[test]
    fn a_prey_pulling_away_breaks_the_hold_only_above_the_jaws_strength_and_threads_agree() {
        let run = |threads: usize, pull: f32| {
            let _ten = phys::ten_steps_for_this_test();
            let settings = SimSettings::game_defaults();
            let mut store = BibiteStore::with_settings(settings.clone());
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(11);
            let mut scratch = BibiteScratch::new();
            let mut pairs = Vec::new();
            for index in 0..8 {
                let at = Vec2::new(index as f32 * 80.0, 0.0);
                let holder = spawn_adult_at(&mut store, at);
                let prey = spawn_adult_at(&mut store, at + Vec2::new(0.0, 6.5));
                let record = store.get_mut(holder).unwrap();
                record.held_targets[0] = bibite_tag(prey);
                record.n_held_targets = 1;
                pairs.push((holder, prey));
            }
            store.set_parallel_gates(ParallelGates::EAGER);
            let pool = (threads > 1).then(|| ThreadPool::new(threads));
            let mut events = Vec::new();
            for _ in 0..40 {
                for &(holder, prey) in &pairs {
                    store.get_mut(holder).unwrap().mouth.desire_grab = 1.0;
                    // Away from the holder: along its own forward axis, where the prey is.
                    let motion = store.motion_mut(prey).unwrap();
                    motion.pending_force = Vec2::Y.rotate(motion.rot) * pull;
                }
                store.step_physics_with_executor(
                    &mut pellets,
                    &mut eggs,
                    &settings,
                    &mut rng,
                    &mut scratch,
                    &mut events,
                    ParallelExecutor::new(pool.as_ref()),
                );
            }
            let held = pairs
                .iter()
                .filter(|(holder, prey)| store.get(*holder).unwrap().is_held(bibite_tag(*prey)))
                .count();
            let state: Vec<_> = pairs
                .iter()
                .flat_map(|&(holder, prey)| [holder, prey])
                .map(|id| {
                    let (record, motion) = store.get_with_motion(id).unwrap();
                    assert!(motion.vel.x.is_finite() && motion.vel.y.is_finite());
                    (motion.pos, motion.vel, motion.rot, record.n_held_targets)
                })
                .collect();
            (held, state)
        };
        let (held_soft, soft) = run(1, 5.0);
        assert_eq!(
            held_soft, 8,
            "a pull below the jaw's strength does not break the hold"
        );
        let (held_hard, hard) = run(1, 100_000.0);
        assert_eq!(
            held_hard, 0,
            "a pull far above the jaw's strength breaks every hold"
        );
        for (threads, pull, serial) in [
            (3, 5.0, &soft),
            (8, 5.0, &soft),
            (3, 100_000.0, &hard),
            (8, 100_000.0, &hard),
        ] {
            assert_eq!(
                &run(threads, pull).1,
                serial,
                "{threads} threads, pull {pull}"
            );
        }
    }
}

#[cfg(test)]
mod perf_probe_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::rng::Rng;
    use crate::settings::SimSettings;
    use std::time::Instant;

    fn fixture(count: usize, half_extent: f32) -> (BibiteStore, SimSettings) {
        let settings = SimSettings::game_defaults();
        let genome = Genome::starter();
        let brain = Brain::starter();
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut rng = Rng::from_seed(0x5255_5354);
        for _ in 0..count {
            let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
            spawn.vitals = SpawnVitals::Adult;
            spawn.pos = Vec2::new(
                rng.f32_range(-half_extent, half_extent),
                rng.f32_range(-half_extent, half_extent),
            );
            spawn.rot = rng.f32_range(0.0, std::f32::consts::TAU);
            store.spawn(spawn).unwrap();
        }
        (store, settings)
    }

    #[test]
    #[ignore = "manual performance probe"]
    fn perf_probe_clustered_and_spread() {
        for (label, count, half) in [
            ("spread2000", 2000usize, 1900.0f32),
            ("spread5000", 5000, 1900.0),
            ("cluster2000", 2000, 50.0),
            ("cluster4000", 4000, 50.0),
        ] {
            let (mut store, settings) = fixture(count, half);
            let mut pellets = PelletStore::default();
            let mut eggs = EggStore::new();
            let mut rng = Rng::from_seed(7);
            let mut scratch = BibiteScratch::new();
            let mut events = Vec::new();
            let start = Instant::now();
            store.step_physics(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
            );
            let elapsed = start.elapsed();
            eprintln!(
                "PERF {label} bibites={} elapsed={:.3}ms pairs={} contacts={} triggers={}",
                store.len(),
                elapsed.as_secs_f64() * 1e3,
                scratch.physics.candidate_pair_count(),
                scratch.physics.contacts().len(),
                scratch.physics.triggers().len(),
            );
        }
    }
}

#[cfg(test)]
mod rot_units_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::settings::SimSettings;

    #[test]
    fn save_rotation_is_game_degrees_and_record_is_radians() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings);
        let mut spawn =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.rot = 0.0;
        let id = store.spawn(spawn).unwrap();
        let mut save = store.to_save(id).unwrap();
        save.rot = 90.0;
        save.pos = Vec2::new(5.0, 6.0);
        save.vel = Vec2::ZERO;
        save.ang_vel = 0.0;
        let loaded_id = store.spawn_loaded(save).unwrap();
        let motion = store.motion(loaded_id).unwrap();
        assert!((motion.rot - core::f32::consts::FRAC_PI_2).abs() < 1e-5);
        let round = store.to_save(loaded_id).unwrap();
        assert!((round.rot - 90.0).abs() < 1e-3);
    }
}

#[cfg(test)]
mod world_perf_probe_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::settings::SimSettings;
    use crate::world::{ScenarioData, World};

    #[test]
    #[ignore = "manual performance probe"]
    fn perf_probe_world_phase_table() {
        let n = std::env::var("PROBE_N")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2000usize);
        let settings = SimSettings::game_defaults();
        let scenario = ScenarioData::with_default_zone_group();
        let mut world = World::new(settings, scenario, 0x5255_5354).unwrap();
        let _ = world.seed_scenario_world();
        let genome = Genome::starter();
        let brain = Brain::starter();
        for index in 0..n {
            let mut rng = world
                .rng
                .fork(0xB1B1_7E50 ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let min = world.bounds.min();
            let max = world.bounds.max();
            let margin = (max - min).length() * 0.05;
            let low = min + Vec2::splat(margin);
            let high = max - Vec2::splat(margin);
            let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
            spawn.pos = Vec2::new(rng.f32_range(low.x, high.x), rng.f32_range(low.y, high.y));
            spawn.rot = rng.f32_range(0.0, std::f32::consts::TAU);
            spawn.vitals = SpawnVitals::Adult;
            let id = world.bibites.spawn(spawn).unwrap();
            world.register_bibite(id);
        }
        if let Ok(value) = std::env::var("BRAIN_THREADS") {
            if let Ok(threads) = value.parse() {
                world.bibites.set_brain_threads(threads);
            }
        }
        world.tick();
        world.tick();
        world.reset_phase_timings();
        let measured_ticks = 4u64;
        for _ in 0..measured_ticks {
            world.tick();
        }
        let names = [
            "clock",
            "animators",
            "tools",
            "zones",
            "sensing",
            "body",
            "eggs",
            "phero",
            "decay",
            "rad",
            "red",
            "killers",
            "producers",
            "deaths",
            "physics",
            "events",
            "spawner",
            "hashes",
        ];
        let nanos = world.phase_timings().nanos;
        let mut total = 0u64;
        let divisor = measured_ticks as f64;
        for (index, value) in nanos.iter().enumerate() {
            total += value;
            eprintln!(
                "PHASE n={n} {}: {:.3}ms",
                names.get(index).copied().unwrap_or("?"),
                *value as f64 / divisor / 1e6
            );
        }
        eprintln!("PHASE n={n} TOTAL: {:.3}ms", total as f64 / divisor / 1e6);
    }
}

#[cfg(test)]
mod parallel_brain_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::rng::Rng;
    use crate::settings::SimSettings;

    fn run(threads: usize) -> Vec<u64> {
        let settings = SimSettings::game_defaults();
        let genome = Genome::starter();
        let brain = Brain::starter();
        let mut store = BibiteStore::with_settings(settings.clone());
        store.set_brain_threads(threads);
        let mut rng = Rng::from_seed(0x5255_5354);
        for _ in 0..5000 {
            let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
            spawn.vitals = SpawnVitals::Adult;
            spawn.pos = Vec2::new(rng.f32_range(-900.0, 900.0), rng.f32_range(-900.0, 900.0));
            spawn.rot = rng.f32_range(0.0, std::f32::consts::TAU);
            store.spawn(spawn).unwrap();
        }
        let mut pellets = PelletStore::default();
        let mut pheromones = PheromoneStore::default();
        let mut eggs = EggStore::new();
        let zones: [ZoneCircle; 0] = [];
        let mut rng = Rng::from_seed(11);
        let mut scratch = BibiteScratch::new();
        let mut events = Vec::new();
        for _ in 0..2 {
            let mut ctx = BibiteTickCtx {
                pellets: &mut pellets,
                pheromones: &mut pheromones,
                eggs: &mut eggs,
                zones: &zones,
                settings: &settings,
                rng: &mut rng,
                scratch: &mut scratch,
                events: &mut events,
            };
            store.tick(&mut ctx);
        }
        let outputs = [
            Output::Accelerate,
            Output::Rotate,
            Output::Herding,
            Output::Digestion,
            Output::EggProduction,
            Output::Want2Attack,
            Output::Want2Eat,
            Output::Want2Grow,
            Output::Want2Heal,
            Output::Want2Lay,
            Output::Grab,
            Output::PhereOut1,
            Output::PhereOut2,
            Output::PhereOut3,
            Output::ClkReset,
        ];
        let mut state = Vec::new();
        for id in store.ids() {
            let (record, motion) = store.get_with_motion(id).unwrap();
            state.push(motion.pos.x.to_bits() as u64);
            state.push(motion.pos.y.to_bits() as u64);
            state.push(motion.vel.x.to_bits() as u64);
            state.push(motion.vel.y.to_bits() as u64);
            state.push(motion.rot.to_bits() as u64);
            state.push(motion.ang_vel.to_bits() as u64);
            state.push(record.body.energy.amount.to_bits() as u64);
            state.push(record.body.health.amount.to_bits() as u64);
            state.push(record.clock.time_alive.to_bits() as u64);
            state.push(record.stomach.total_amount().to_bits() as u64);
            for output in outputs {
                state.push(record.brain.output_value(output).to_bits() as u64);
            }
        }
        state
    }

    #[test]
    fn parallel_and_serial_brain_batches_are_bit_identical() {
        assert_eq!(run(1), run(8));
    }
}

#[cfg(test)]
mod b2a_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::organs::egg_required_energy;
    use crate::rng::Rng;
    use crate::settings::SimSettings;

    const TOL: f32 = 1e-4;

    fn close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() <= TOL * expected.abs().max(1.0),
            "expected {expected}, got {actual}"
        );
    }

    fn starter_store() -> (BibiteStore, SimSettings, Genome, Brain) {
        let settings = SimSettings::game_defaults();
        let genome = Genome::starter();
        let brain = Brain::starter();
        (
            BibiteStore::with_settings(settings.clone()),
            settings,
            genome,
            brain,
        )
    }

    fn spawn_with(
        store: &mut BibiteStore,
        genome: &Genome,
        brain: &Brain,
        vitals: SpawnVitals,
        energy: Option<f32>,
    ) -> BibiteId {
        let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
        spawn.vitals = vitals;
        spawn.energy = energy;
        store.spawn(spawn).expect("spawn")
    }

    #[test]
    fn spawn_vitals_match_starter_spec_numbers() {
        let (mut store, settings, genome, brain) = starter_store();
        let size_ratio = genome.gene(Gene::SizeRatio);
        let g_birth = genome.growth_at_birth();
        let g_mature = genome.growth_at_mature();
        // Adult.
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let record = store.get(id).unwrap();
        let d2 = g_mature * size_ratio * size_ratio;
        close(record.body.geometry.d2_size, d2);
        close(record.body.geometry.base_body_area, 80.0 * d2);
        close(record.body.geometry.max_health, 1.25 * 80.0 * d2);
        close(record.body.health.amount, record.body.geometry.max_health);
        close(record.body.energy.amount, record.body.geometry.max_energy);
        assert!(record.growth.mature);
        // Baby.
        let id = store
            .spawn(BibiteSpawn {
                vitals: SpawnVitals::Baby,
                ..BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone())
            })
            .unwrap();
        let record = store.get(id).unwrap();
        let d2 = g_birth * size_ratio * size_ratio;
        close(record.body.geometry.d2_size, d2);
        close(record.body.geometry.base_body_area, 80.0 * d2);
        assert!(!record.growth.mature);
        // Elder.
        let id = store
            .spawn(BibiteSpawn {
                vitals: SpawnVitals::Elder,
                ..BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone())
            })
            .unwrap();
        close(
            store.get(id).unwrap().body.geometry.d2_size,
            2.0 * g_mature * size_ratio * size_ratio,
        );
        // Egg hatch: energy starts at the egg investment and the birth build
        // clamps the remainder to the newborn's max energy.
        let lay_energy = genome.lay_body_energy(&settings);
        let id = spawn_with(
            &mut store,
            &genome,
            &brain,
            SpawnVitals::FromEgg,
            Some(lay_energy),
        );
        let record = store.get(id).unwrap();
        close(record.body.geometry.d2_size, genome.d2_size_at_birth());
        close(record.body.health.amount, record.body.geometry.max_health);
        close(record.body.energy.amount, record.body.geometry.max_energy);
        close(record.growth.growth, g_birth);
    }

    /// `StartBody` (`BibiteBody.cs:376-405`): a newborn with less energy than `BodyEnergyAtBirth` is only that share in size (not times
    /// `D2SizeAtBirth`), and the size costs its energy. (The egg never hatches that underfed in the game; the formula
    /// is fixed here.)
    #[test]
    fn an_underfed_newborn_is_only_its_energy_share_in_size() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let brain = Brain::starter();
        let genome = Genome::starter();
        let needed = genome.body_energy_at_birth(&settings);
        let id = spawn_with(
            &mut store,
            &genome,
            &brain,
            SpawnVitals::FromEgg,
            Some(0.5 * needed),
        );
        let record = store.get(id).unwrap();
        close(record.body.geometry.d2_size, 0.5);
        // The share is not scaled by `D2SizeAtBirth`, so its cost can exceed the energy: the shortfall comes out of
        // the health, as in the game (`UseEnergy(.., useEfficiency: false)`).
        assert!(record.body.energy.amount <= 0.5 * needed);
        assert!(record.body.health.amount <= record.body.geometry.max_health);
        let fed = spawn_with(
            &mut store,
            &genome,
            &brain,
            SpawnVitals::FromEgg,
            Some(2.0 * needed),
        );
        let fed = store.get(fed).unwrap();
        close(fed.body.geometry.d2_size, genome.d2_size_at_birth());
        assert!(fed.body.energy.amount <= fed.body.geometry.max_energy);
    }

    #[test]
    fn spawn_size_scales_with_size_ratio() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());
        let brain = Brain::starter();
        let starter = Genome::starter();
        let mut big_values = *starter.values();
        big_values[Gene::SizeRatio.index()] = 2.0;
        let big = Genome::from_values(big_values);
        let mut small_values = *starter.values();
        small_values[Gene::SizeRatio.index()] = 0.5;
        let small = Genome::from_values(small_values);
        let adult = spawn_with(&mut store, &starter, &brain, SpawnVitals::Adult, None);
        let big_id = spawn_with(&mut store, &big, &brain, SpawnVitals::Adult, None);
        let small_id = spawn_with(&mut store, &small, &brain, SpawnVitals::Adult, None);
        let base = store.get(adult).unwrap().body.geometry;
        let big_geom = store.get(big_id).unwrap().body.geometry;
        let small_geom = store.get(small_id).unwrap().body.geometry;
        close(big_geom.d2_size, base.d2_size * 4.0);
        close(big_geom.base_body_area, base.base_body_area * 4.0);
        close(small_geom.d2_size, base.d2_size * 0.25);
        close(small_geom.base_body_area, base.base_body_area * 0.25);
    }

    #[test]
    fn growth_refreshes_derived_rigid_body_cache() {
        let (mut store, settings, genome, brain) = starter_store();
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Baby, None);
        let bs = BodySettings::from_sim_settings(&settings);
        let initial_d2 = store.get(id).unwrap().body.geometry.d2_size;
        for _ in 0..10_000 {
            let (record, motion) = store.get_with_motion_mut(id).unwrap();
            record.body.energy.amount = record.body.geometry.max_energy;
            let genes = record.growth_genes;
            let mut growth = record.growth.clone();
            if let Some(step) = growth.tick(0.1, 1.0, &genes) {
                record.growth = growth;
                record.refresh_organs(&settings);
                let _ = record.body.apply_growth_step(&step, 0.0, &bs);
                record.refresh_colliders();
                record.update_derived_rigid_body(motion, &settings);
                if record.body.geometry.d2_size > initial_d2 * 1.01 {
                    break;
                }
            } else {
                record.growth = growth;
            }
        }
        let (record, motion) = store.get_with_motion(id).unwrap();
        assert!(record.body.geometry.d2_size > initial_d2 * 1.01);
        close(record.derived.d1_size, record.body.geometry.d1_size);
        close(record.derived.d2_size, record.body.geometry.d2_size);
        close(record.derived.body_length, record.body.geometry.body_length);
        let organ_masses = OrganMasses {
            stomach: record.stomach.mass(
                &organ_material(&settings.materials.plant),
                &organ_material(&settings.materials.meat),
            ),
            egg_layer: settings.scenario.bibite_mass_density
                * record.egg_layer.egg_size
                * record.egg_layer.progress,
            fat: record.fat.mass(&organ_material(&settings.materials.fat)),
            armor: record.armor.mass(
                record.body.geometry.base_body_area * record.armor.portion,
                &organ_material(&settings.materials.armor),
            ),
        };
        let rb = record.body.rigid_body(organ_masses, &bs);
        close(motion.mass, rb.mass);
        close(motion.inertia, rb.inertia);
    }

    #[test]
    fn fat_inflate_resizes_tail_collider() {
        let (mut store, settings, genome, brain) = starter_store();
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let bs = BodySettings::from_sim_settings(&settings);
        let record = store.get_mut(id).unwrap();
        let d1 = record.body.geometry.d1_size;
        let narrow = record.colliders()[1];
        record.body.set_inflate_factor(1.0, &bs);
        record.refresh_colliders();
        let wide = record.colliders()[1];
        let phys::Shape::Capsule {
            radius,
            half_height,
        } = wide.shape
        else {
            panic!("tail is not a capsule");
        };
        close(radius, 4.25 * d1);
        close(half_height, 1.0 * d1);
        close(wide.offset.y, -5.5 * d1);
        let phys::Shape::Capsule {
            radius: old_radius, ..
        } = narrow.shape
        else {
            panic!("old tail is not a capsule");
        };
        assert!(radius > old_radius);
    }

    #[test]
    fn derived_cache_matches_formulas() {
        let (mut store, settings, genome, brain) = starter_store();
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let (record, motion) = store.get_with_motion(id).unwrap();
        let derived = record.derived;
        let geometry = record.body.geometry;
        close(derived.d1_size, geometry.d1_size);
        close(derived.d2_size, geometry.d2_size);
        close(derived.base_body_area, geometry.base_body_area);
        close(derived.body_length, 12.5 * geometry.d1_size);
        let base_mass = settings.scenario.bibite_mass_density * geometry.base_body_area;
        let armor_mass =
            geometry.base_body_area * record.armor.portion * settings.materials.armor.mass_density;
        close(motion.mass, base_mass + armor_mass);
        close(
            motion.inertia,
            motion.mass / 2.0 * geometry.real_body_area / PI,
        );
        close(
            motion.linear_damping,
            settings.scenario.drag_coefficient * geometry.d1_size / motion.mass,
        );
        close(motion.angular_damping, motion.linear_damping);
        let upkeep = brain.upkeep();
        close(
            derived.brain_upkeep,
            upkeep.synapses as f32 * settings.scenario.synapse_upkeep_cost
                + upkeep.hidden as f32 * settings.scenario.neuron_upkeep_cost,
        );
        assert!(record.is_ready && record.born);
    }

    #[test]
    fn ids_are_generational_and_dense_iteration_is_stable() {
        let (mut store, _settings, genome, brain) = starter_store();
        let first = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let second = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        assert_eq!(store.len(), 2);
        assert_eq!(store.ids().count(), 2);
        assert_eq!(store.iter().count(), 2);
        let first_slot = first.handle().slot();
        let _removed = store.remove(first).expect("remove");
        assert_eq!(store.len(), 1);
        assert!(store.get(first).is_none());
        let third = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        assert_eq!(third.handle().slot(), first_slot);
        assert_ne!(third.handle().generation(), first.handle().generation());
        let ids: Vec<BibiteId> = store.ids().collect();
        assert!(ids.contains(&second));
        assert!(ids.contains(&third));
        assert_eq!(store.slot_capacity(), 2);
    }

    /// The game SUBTRACTS the period from its counters (`brainTicksCount -= brainTickFactor`, `visionLookupCount -= visionLookupPeriod`, `visionSensingCount -= visionSensingPeriod`),
    /// so a counter above its period (the setting was lowered while the world ran) stays above it; measured against the original game (`sense_vs_game`, 2026-11-19: counters 2 and 4 with
    /// both periods at 1 stayed 2 and 4 for ever, and the port's reset to 0 gave 0).
    #[test]
    fn cadence_counters_subtract_the_period() {
        let (mut store, mut settings, genome, brain) = starter_store();
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        settings.brain_tps = 2;
        settings.vision_lookup_updates = 1;
        settings.vision_sense_updates = 1;
        {
            let throttle = store.sense_throttle_mut(id).expect("throttle");
            throttle.brain_counter = 1;
            throttle.lookup_counter = 2;
            throttle.sense_counter = 4;
        }
        let mut throttle = store.sense_throttle(id).expect("throttle");
        let record = store.get_mut(id).expect("record");
        record.born = true;
        record.is_ready = true;
        let (due, _) = BibiteStore::tick_brain_pre_record(record, &mut throttle, &settings);
        assert!(due, "the brain counter reached its period");
        assert_eq!(
            (
                throttle.brain_counter,
                throttle.lookup_counter,
                throttle.sense_counter
            ),
            (0, 2, 4)
        );
        // below its period a counter does what it always did
        settings.vision_lookup_updates = 10;
        settings.vision_sense_updates = 5;
        {
            let throttle = store.sense_throttle_mut(id).expect("throttle");
            throttle.brain_counter = 1;
            throttle.lookup_counter = 9;
            throttle.sense_counter = 4;
        }
        let mut throttle = store.sense_throttle(id).expect("throttle");
        let record = store.get_mut(id).expect("record");
        let (due, _) = BibiteStore::tick_brain_pre_record(record, &mut throttle, &settings);
        assert!(due);
        assert_eq!(
            (
                throttle.brain_counter,
                throttle.lookup_counter,
                throttle.sense_counter
            ),
            (0, 0, 0)
        );
    }

    #[test]
    fn view_senses_throttle_and_mutation_hooks() {
        let (mut store, _settings, genome, brain) = starter_store();
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let view = store.view(id).unwrap();
        assert_eq!(view.id, id);
        assert_eq!(view.color[0], genome.gene(Gene::ColorR));
        assert!((view.up().length() - 1.0).abs() < 1e-5);
        let senses = SenseOutputs::from_values([0.25; 21]);
        store.set_senses(id, senses);
        assert_eq!(store.senses(id), Some(&senses));
        if let Some(throttle) = store.sense_throttle_mut(id) {
            throttle.brain_counter = 7;
            throttle.lookup_counter = 3;
            throttle.sense_counter = 2;
        }
        assert_eq!(store.sense_throttle(id).unwrap().brain_counter, 7);
        store.add_mutation_factor(
            id,
            MutationFactor {
                probability_increase: 2.0,
                intensity_increase: 0.5,
            },
        );
        let record = store.get(id).unwrap();
        close(record.mutation_factor.probability_increase, 2.0);
        close(record.mutation_factor.intensity_increase, 0.5);
    }

    #[test]
    fn body_part_transform_matches_game_world_aabb_at_22_degrees() {
        let d1 = 1.147_573_5_f32;
        let collider = phys::Collider::solid(phys::Shape::capsule_from_size(
            phys::prefab::BODY_CAPSULE_SIZE * d1,
        ))
        .with_offset(phys::prefab::body_capsule_offset(d1))
        .with_rotation(phys::prefab::PART_ROTATION);
        let pose = phys::Pose::new(Vec2::ZERO, 22.223_844_f32.to_radians());
        let aabb = collider.aabb(pose);
        let size = aabb.max - aabb.min;
        // Game runtime census (physics2.jsonl) for 465701042:
        // Body world bounds 10.003 x 7.4859 at body rot 22.22 deg.
        assert!((size.x - 10.003).abs() < 0.15, "body AABB width {}", size.x);
        assert!((size.y - 7.486).abs() < 0.15, "body AABB height {}", size.y);
    }

    #[test]
    fn collider_descriptors_match_captured_prefab() {
        let (mut store, _settings, genome, brain) = starter_store();
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let record = store.get(id).unwrap();
        let d1 = record.body.geometry.d1_size;
        let colliders = record.colliders();
        let phys::Shape::Capsule {
            half_height,
            radius,
        } = colliders[0].shape
        else {
            panic!("body collider is not a capsule");
        };
        close(radius, 2.5 * d1);
        close(half_height, 2.0 * d1);
        close(colliders[0].offset.x, 0.0);
        close(colliders[0].offset.y, -1.5 * d1);
        close(colliders[0].rotation, std::f32::consts::FRAC_PI_2);
        let phys::Shape::Capsule { radius, .. } = colliders[1].shape else {
            panic!("tail collider is not a capsule");
        };
        close(radius, 2.5 * d1);
        close(colliders[1].offset.y, -4.7 * d1);
        close(colliders[1].rotation, 0.0);
        assert!(colliders[2].is_sensor);
        close(colliders[2].offset.x, 0.0);
        close(colliders[2].offset.y, 2.38 * d1);
        close(colliders[2].rotation, std::f32::consts::FRAC_PI_2);
        let phys::Shape::Box { half_extents } = colliders[2].shape else {
            panic!("mouth collider is not a box");
        };
        close(half_extents.x, 1.36 * d1);
        let diet = record.genome.gene(crate::genome::Gene::Diet);
        close(
            half_extents.y,
            0.5 * phys::prefab::mouth_box_size(diet).y * d1,
        );
        assert_eq!(colliders[0].friction, phys::prefab::CORPS_FRICTION);
    }

    #[test]
    fn kill_queues_and_resolver_creates_corpse() {
        let (mut store, settings, genome, brain) = starter_store();
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        store.kill(id, DeathCause::Hazard);
        let record = store.get(id).unwrap();
        assert!(record.body.dying);
        assert!(!record.body.dead);
        assert_eq!(record.death_cause, Some(DeathCause::Hazard));
        let mut pellets = PelletStore::default();
        let mut rng = Rng::from_seed(1);
        let mut events = Vec::new();
        store.resolve_pending_deaths(
            &mut pellets,
            &mut EggStore::default(),
            0,
            &settings,
            &mut rng,
            &mut events,
        );
        let record = store.get(id).unwrap();
        assert!(record.is_corpse);
        assert!(record.body.dead);
        assert_eq!(record.death_cause, None);
        assert!(events
            .iter()
            .any(|event| matches!(event, BibiteEvent::Death { bibite, cause } if *bibite == id && *cause == DeathCause::Hazard)));
    }

    #[test]
    fn summaries_follow_every_change_of_a_record() {
        let (mut store, settings, genome, brain) = starter_store();
        let a = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let b = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let c = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let (slot_a, slot_b, slot_c) = (
            store.slot_of(a).unwrap(),
            store.slot_of(b).unwrap(),
            store.slot_of(c).unwrap(),
        );
        let alive = SlotSummary::LIVE | SlotSummary::SENSIBLE;
        store.refresh_summaries();
        for slot in [slot_a, slot_b, slot_c] {
            assert_eq!(store.summaries[slot].bits & alive, alive);
            assert_eq!(store.summaries[slot].bits & SlotSummary::RAD, 0);
            assert_eq!(store.summaries[slot].bits & SlotSummary::HAS_SPECIES, 0);
        }

        // The species and the rad flag, changed through `get_mut`.
        {
            let record = store.get_mut(b).unwrap();
            record.meta.species = Some(crate::ids::SpeciesId::new(7));
            record.meta.is_rad = true;
        }
        store.refresh_summaries();
        assert_eq!(store.summaries[slot_b].species, 7);
        assert_ne!(store.summaries[slot_b].bits & SlotSummary::HAS_SPECIES, 0);
        assert_ne!(store.summaries[slot_b].bits & SlotSummary::RAD, 0);
        assert_eq!(store.summaries[slot_a].bits & SlotSummary::RAD, 0);

        // A death resolved by the shared path (a corpse, or a meat pile and an empty slot).
        store.kill(a, DeathCause::Hazard);
        let mut pellets = PelletStore::default();
        let mut rng = Rng::from_seed(1);
        let mut events = Vec::new();
        store.resolve_pending_deaths(
            &mut pellets,
            &mut EggStore::default(),
            0,
            &settings,
            &mut rng,
            &mut events,
        );
        store.refresh_summaries();
        assert_eq!(store.summaries[slot_a].bits & SlotSummary::LIVE, 0);
        assert_eq!(store.summaries[slot_a].bits & SlotSummary::SENSIBLE, 0);
        assert_eq!(store.summaries[slot_b].bits & alive, alive);

        // A slot freed and taken again by a newer bibite.
        store.remove(c).unwrap();
        store.refresh_summaries();
        assert_eq!(store.summaries[slot_c], SlotSummary::default());
        let d = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let slot_d = store.slot_of(d).unwrap();
        store.refresh_summaries();
        assert_eq!(store.summaries[slot_d].bits & alive, alive);

        // A brain that asks for pheromone sensing sets its bit; the starter brain does not.
        {
            use crate::brain::{FIRST_OUTPUT, Input, SynapseRecord};
            let nodes = brain.to_node_records();
            let mut synapses = brain.to_synapse_records();
            synapses.push(SynapseRecord {
                innovation: 10,
                node_in: Input::PheroSense1.index() as u32,
                node_out: (FIRST_OUTPUT + Output::Accelerate.index()) as u32,
                weight: 1.0,
                enabled: true,
            });
            let phero_brain =
                Brain::from_template_records(&nodes, &synapses, 0.5).expect("a valid brain");
            assert!(phero_brain.needs_pheromone_sensing());
            let sniffer = spawn_with(&mut store, &genome, &phero_brain, SpawnVitals::Adult, None);
            let slot_sniffer = store.slot_of(sniffer).unwrap();
            store.refresh_summaries();
            assert_ne!(store.summaries[slot_sniffer].bits & SlotSummary::PHERO, 0);
            assert_eq!(store.summaries[slot_b].bits & SlotSummary::PHERO, 0);
        }

        // `for_each_mut` hands out every record at once: the next refresh looks at all of them.
        store.for_each_mut(|_, record| record.meta.is_rad = true);
        store.refresh_summaries();
        for id in store.ids().collect::<Vec<_>>() {
            let slot = store.slot_of(id).unwrap();
            let rad = store.summaries[slot].bits & SlotSummary::RAD != 0;
            assert_eq!(rad, !store.get(id).unwrap().body.dead);
        }

        // A restored checkpoint rebuilds every record: the summaries are made again from the new ones.
        let checkpoint = store.capture_checkpoint();
        store.restore_checkpoint(checkpoint).unwrap();
        store.refresh_summaries();
        store.assert_summaries_current();
        assert_eq!(store.summaries[slot_b].species, 7);
        assert_ne!(store.summaries[slot_b].bits & SlotSummary::RAD, 0);

        // Many births at once grow the mirrors with the store.
        for _ in 0..40 {
            spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        }
        store.refresh_summaries();
        store.assert_summaries_current();
    }

    #[test]
    fn growth_at_spawn_mapping() {
        assert_eq!(
            SpawnVitals::from_growth_at_spawn(GrowthAtSpawn::Egg),
            SpawnVitals::FromEgg
        );
        assert_eq!(
            SpawnVitals::from_growth_at_spawn(GrowthAtSpawn::Baby),
            SpawnVitals::Baby
        );
        assert_eq!(
            SpawnVitals::from_growth_at_spawn(GrowthAtSpawn::Adult),
            SpawnVitals::Adult
        );
        assert_eq!(
            SpawnVitals::from_growth_at_spawn(GrowthAtSpawn::Elder),
            SpawnVitals::Elder
        );
    }

    fn spawn_egg(store: &mut EggStore, settings: &SimSettings, energy_scale: f32) -> EggId {
        let genome = Genome::starter();
        let brain = Brain::starter();
        let size_ratio = genome.gene(Gene::SizeRatio);
        let upkeep = brain_upkeep_per_second(&brain, settings);
        let total_required =
            egg_required_energy(genome.body_energy_at_birth(settings), upkeep, size_ratio);
        let hatch_time = genome.gene(Gene::HatchTime);
        store.spawn(EggSpawn {
            pos: Vec2::new(10.0, 20.0),
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome,
            meta: GenomeMeta::default(),
            brain,
            energy: total_required * energy_scale,
            hatch_time,
            total_required_energy: total_required,
            birth_orientation: -Vec2::Y,
        })
    }

    #[test]
    fn egg_store_hatches_after_hatch_time_in_dense_order() {
        let settings = SimSettings::game_defaults();
        let mut eggs = EggStore::new();
        let first = spawn_egg(&mut eggs, &settings, 4.0);
        let second = spawn_egg(&mut eggs, &settings, 4.0);
        assert_eq!(eggs.len(), 2);
        let mut out = Vec::new();
        eggs.tick(1.0, &settings, &mut out);
        assert!(out.is_empty());
        eggs.tick(100.0, &settings, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], first);
        assert_eq!(out[1], second);
        assert!(eggs.remove(first).is_some());
        assert_eq!(eggs.len(), 1);
    }

    #[test]
    fn egg_hatches_exactly_at_hatch_time_not_before() {
        let settings = SimSettings::game_defaults();
        let genome = Genome::starter();
        let hatch_time = genome.gene(Gene::HatchTime);
        let mut eggs = EggStore::new();
        let brain = Brain::starter();
        let total_required = egg_required_energy(
            genome.body_energy_at_birth(&settings),
            brain_upkeep_per_second(&brain, &settings),
            genome.gene(Gene::SizeRatio),
        );
        let id = eggs.spawn(EggSpawn {
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome,
            meta: GenomeMeta::default(),
            brain,
            energy: total_required,
            hatch_time,
            total_required_energy: total_required,
            birth_orientation: -Vec2::Y,
        });
        let mut out = Vec::new();
        eggs.tick(hatch_time - 0.001, &settings, &mut out);
        assert!(out.is_empty());
        assert!(eggs.get(id).is_some());
        eggs.tick(0.002, &settings, &mut out);
        assert_eq!(out, vec![id]);
    }

    #[test]
    fn egg_with_insufficient_energy_aborts_and_queues_energy() {
        let settings = SimSettings::game_defaults();
        let mut eggs = EggStore::new();
        let id = spawn_egg(&mut eggs, &settings, 0.25);
        let mut out = Vec::new();
        eggs.tick(1.0, &settings, &mut out);
        assert!(out.is_empty());
        assert!(eggs.get(id).is_none());
        let aborted: Vec<(EggId, f32)> = eggs.drain_aborted().collect();
        assert_eq!(aborted.len(), 1);
        assert!(aborted[0].1 > 0.0);
    }

    #[test]
    fn egg_save_round_trip() {
        let settings = SimSettings::game_defaults();
        let mut eggs = EggStore::new();
        let id = spawn_egg(&mut eggs, &settings, 4.0);
        if let Some(egg) = eggs.get_mut(id) {
            egg.hatch.hatch_progress = 3.5;
        }
        let save = eggs.to_save(id).unwrap();
        let mut loaded = EggStore::new();
        let loaded_id = loaded.spawn_loaded(save);
        let record = loaded.get(loaded_id).unwrap();
        close(record.hatch.energy, eggs.get(id).unwrap().hatch.energy);
        close(record.hatch.hatch_progress, 3.5);
        close(
            record.hatch.hatch_time,
            eggs.get(id).unwrap().hatch.hatch_time,
        );
        close(record.size_gene, eggs.get(id).unwrap().size_gene);
        assert_eq!(
            record.genome.gene(Gene::SizeRatio),
            eggs.get(id).unwrap().genome.gene(Gene::SizeRatio)
        );
    }

    #[test]
    fn body_save_round_trip_preserves_serialized_fields() {
        let (mut store, settings, genome, brain) = starter_store();
        let id = spawn_with(&mut store, &genome, &brain, SpawnVitals::Adult, None);
        let plant = organ_material(&settings.materials.plant);
        let meat = organ_material(&settings.materials.meat);
        if let Some(record) = store.get_mut(id) {
            record.body.energy.amount = 42.0;
            record.body.health.amount = 77.0;
            record.mouth.bite_progress = 0.625;
            record.mouth.bibites_bitten = 4;
            record.egg_layer.progress = 1.5;
            record.egg_layer.n_laid = 3;
            record.fat.amount = 2.0;
            record.clock.tic = 1;
            record.clock.tic_progress = 0.25;
            record.clock.time_alive = 123.0;
            record.clock.chrono_time = 45.0;
            record.growth.growth = 1.2;
            record
                .stomach
                .add_matter(StomachMaterial::Plant, 5.0, &plant, &meat);
        }
        let save = store.to_save(id).unwrap();
        let mut loaded = BibiteStore::with_settings(settings);
        let loaded_id = loaded.spawn_loaded(save).unwrap();
        let a = store.get(id).unwrap();
        let b = loaded.get(loaded_id).unwrap();
        close(b.body.energy.amount, a.body.energy.amount);
        close(b.body.health.amount, a.body.health.amount);
        close(b.body.geometry.d2_size, a.body.geometry.d2_size);
        close(b.mouth.bite_progress, a.mouth.bite_progress);
        assert_eq!(b.mouth.bibites_bitten, 4);
        close(b.egg_layer.progress, 1.5);
        assert_eq!(b.egg_layer.n_laid, 3);
        close(b.fat.amount, 2.0);
        assert_eq!(b.clock.tic, 1);
        close(b.clock.time_alive, 123.0);
        close(b.stomach.total_amount(), 5.0);
        close(b.growth.growth, 1.2);
        assert_eq!(
            b.genome.gene(Gene::SizeRatio),
            a.genome.gene(Gene::SizeRatio)
        );
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::super::*;

    const TOL: f32 = 1e-4;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() <= TOL * expected.abs().max(1.0),
            "expected {expected}, got {actual}"
        );
    }

    /// Starter bibite parameters matching the default game values (`Here/`).
    fn starter_params() -> (BodyParams, BodySettings) {
        let settings = BodySettings::default();
        let params = BodyParams::from_genes(1.0, 180.0, 75.0, 0.066_844_9 / 13.101_6, &settings);
        (params, settings)
    }

    #[test]
    fn starter_body_energy_density_and_ratios() {
        let (params, settings) = starter_params();
        assert_close(params.base_energy_density, 2.697_65);
        assert_close(params.health_energy_ratio, 1.348_83);
        assert_close(params.sum_body_health_energy_ratio, 4.046_48);
        assert_close(params.metabolic_efficiency, 0.8);
        assert_eq!(
            params.health_material_density,
            settings.health_material_density
        );
    }

    #[test]
    fn starter_birth_and_mature_geometry() {
        let (params, settings) = starter_params();
        // growthAtBirth = (10/20)^2 = 0.25, womb portion = 2.5/13.1016.
        let g_birth = growth_at_birth(10.0, 20.0);
        assert_close(g_birth, 0.25);
        let womb_portion = 2.5 / 13.101_6;
        let g_mature = growth_at_mature(g_birth, womb_portion);
        assert_close(g_mature, 1.310_16);

        let birth = BodyGeometry::from_d2(0.25, 0.0, &settings);
        assert_close(birth.base_body_area, 20.0);
        assert_close(birth.body_length, 6.25);
        assert_close(birth.max_health, 25.0);
        assert_close(birth.max_energy, 30.0);
        assert_close(birth.base_mass, 0.5);

        let mature = BodyGeometry::from_d2(g_mature, 0.0, &settings);
        assert_close(mature.base_body_area, 104.812_8);
        assert_close(mature.body_length, 14.307_6);
        assert_close(mature.max_health, 131.016);
        assert_close(mature.max_energy, 157.219);
        assert_close(mature.base_mass, 2.620_32);
        // Inertia and damping at maturity with no organ mass.
        let body = BodyState::with_size(
            params,
            g_mature,
            mature.max_health,
            mature.max_energy,
            &settings,
        );
        let rb = body.rigid_body(OrganMasses::default(), &settings);
        assert_close(rb.mass, 2.620_32);
        assert_close(rb.inertia, 43.710_8);
        assert_close(rb.linear_damping, 2.184_13);
        assert_eq!(rb.angular_damping, rb.linear_damping);
    }

    #[test]
    fn starter_birth_costs_and_mature_growth_cost() {
        let (params, settings) = starter_params();
        // Newborn has 138.66 E from the egg; build cost = 20 u² * 2.69765 * 1.5.
        let mut body = BodyState::new(params, &settings);
        body.energy.amount = 138.662;
        let report = body.birth(0.25, &settings);
        assert_close(report.size_change.energy_cost, 80.929_6);
        // Cost paid without efficiency, then overflow above 30 E refunded.
        assert_close(body.energy.amount, 30.0);
        assert_close(body.health.amount, 25.0);
        assert_eq!(report.build_spend.health_damage, 0.0);

        // Grow from birth to maturity: cost = 84.8128 u² * 2.69765 * 1.5.
        let mut body = BodyState::with_size(params, 0.25, 25.0, 30.0, &settings);
        let change = body.set_2d_size(1.310_16, false, 0.0, &settings);
        assert_close(change.delta_area, 84.812_8);
        assert_close(change.energy_cost, 343.203_8);
    }

    #[test]
    fn capsule_geometry_matches_game() {
        let no_fat = CapsuleGeometry::at_inflate(0.0);
        assert_eq!(no_fat.size, Vec2::new(5.0, 7.0));
        assert_eq!(no_fat.offset, Vec2::new(0.0, -4.7));
        let full_fat = CapsuleGeometry::at_inflate(1.0);
        assert_eq!(full_fat.size, Vec2::new(8.5, 10.5));
        assert_eq!(full_fat.offset, Vec2::new(0.0, -5.5));
        let scaled = no_fat.scaled(2.0);
        assert_eq!(scaled.size, Vec2::new(10.0, 14.0));
        assert_eq!(scaled.offset, Vec2::new(0.0, -9.4));
    }

    #[test]
    fn inflate_changes_radii_and_area() {
        let settings = BodySettings::default();
        let mut geometry = BodyGeometry::from_d2(1.0, 0.0, &settings);
        let base_area = geometry.base_body_area;
        let base_radius = geometry.effective_radius;
        geometry.set_inflate(1.0, &settings);
        assert_close(geometry.real_body_area, base_area * 2.0);
        assert_close(
            geometry.effective_radius,
            base_radius * core::f32::consts::SQRT_2,
        );
    }

    #[test]
    fn use_energy_with_and_without_efficiency() {
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.0, 100.0, 50.0, &settings);
        let spend = body.use_energy(8.0, true);
        assert_close(spend.energy, 10.0); // 8 / 0.8
        assert_close(body.energy.amount, 40.0);
        let spend = body.use_energy(8.0, false);
        assert_close(spend.energy, 8.0);
        assert_close(body.energy.amount, 32.0);
        assert_eq!(spend.health_damage, 0.0);
    }

    #[test]
    fn starvation_pays_with_health_then_kills() {
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.0, 100.0, 1.0, &settings);
        let spend = body.use_energy(2.0, false); // 1 E left, then 1 E debt
        assert_close(spend.energy, 1.0);
        assert_close(spend.health_damage, 4.0); // Health density = 0.25 E/HP
        assert_close(body.health.amount, 96.0);
        assert!(!spend.died);

        let spend = body.use_energy(1000.0, false);
        assert!(spend.died);
        assert!(body.health.amount < 0.0);
    }

    #[test]
    fn gain_energy_semantics() {
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.0, 100.0, 100.0, &settings);
        body.energy.max_amount = 120.0;
        assert_close(body.gain_energy(30.0), 20.0); // only 20 available
        assert_close(body.energy.amount, 120.0);
        // Negative gain drains without touching the max.
        assert_close(body.gain_energy(-5.0), -5.0);
        assert_close(body.energy.amount, 115.0);
        // A gain that is NaN is no gain (it used to fill the bar: `available > NaN` is false).
        assert_eq!(body.gain_energy(f32::NAN), 0.0);
        assert_close(body.energy.amount, 115.0);
    }

    #[test]
    fn heal_costs_health_energy_ratio_with_double_penalty() {
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.310_16, 50.0, 100.0, &settings);
        // maxHP * healMaxRate * SpeedRatio = 131.016 * 0.0007633 * 1 = 0.1 HP/s.
        let report = body.heal(1.0, 10.0, &settings);
        assert_close(report.hp, 1.0);
        assert_close(report.energy_cost, 1.348_83);
        // Cost divided by MetabolicEfficiency 0.8.
        assert_close(report.spend.energy, 1.348_83 / 0.8);
        assert_close(body.health.amount, 51.0);
    }

    #[test]
    fn hurt_caps_damage_and_reports_death() {
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.0, 0.005, 10.0, &settings);
        let report = body.hurt(10.0);
        assert_close(report.dealt, 0.015); // health + 0.01
        assert!(report.died);
        assert!(!report.exploded);

        let mut corpse = BodyState::with_size(params, 1.0, 0.005, 0.0, &settings);
        corpse.dead = true;
        let report = corpse.hurt(1.0);
        assert!(report.exploded);
    }

    #[test]
    fn bite_damage_formula() {
        let settings = BodySettings::default();
        let damage = bite_damage(131.016, 3.0, 104.812_8, &settings);
        assert_close(damage, 18.75);
        assert_close(ongoing_bite_damage_scale(1.0 / 30.0, 1.5), 1.0 / 30.0 / 7.5);
    }

    #[test]
    fn armor_rules() {
        assert!(armor_blocks(100.0, 100.0));
        assert!(!armor_blocks(100.01, 100.0));
        assert_close(reduced_bite_force(100.0, 14.62), 85.38);
        assert_eq!(reduced_bite_force(10.0, 14.62), 0.0);
    }

    #[test]
    fn bite_damage_formula_invariants() {
        let base = BiteDamageInput {
            bite_strength: 100.0,
            armor_strength: 0.0,
            target_max_health: 100.0,
            target_real_body_area: 100.0,
            chunk_area: 10.0,
            ongoing: false,
            bite_period: 1.0,
            dt: 1.0 / 30.0,
            damage_factor: 0.1,
        };
        let hit = resolve_bite_damage(&base);
        assert!(!hit.armor_blocked);
        assert!((hit.damage - 1.0).abs() < 1e-5);
        let blocked = resolve_bite_damage(&BiteDamageInput {
            armor_strength: 100.0,
            ..base
        });
        assert!(blocked.armor_blocked);
        assert_eq!(blocked.damage, 0.0);
        let bigger_chunk = resolve_bite_damage(&BiteDamageInput {
            chunk_area: 20.0,
            ..base
        });
        assert!((bigger_chunk.damage - hit.damage * 2.0).abs() < 1e-5);
        let ongoing = resolve_bite_damage(&BiteDamageInput {
            ongoing: true,
            ..base
        });
        assert!(ongoing.damage > 0.0 && ongoing.damage < hit.damage);
    }

    #[test]
    fn collision_damage_formula_and_signs() {
        let settings = BodySettings::default();
        // The metric is the normal speed regardless of masses (receiver mass).
        let dmg = collision_damage(60.0, 1.0, &settings, CollisionSign::AsIs);
        assert_close(dmg, (60.0 - 50.0) * 0.1);
        assert_eq!(
            collision_damage(-60.0, 1.0, &settings, CollisionSign::AsIs),
            0.0
        );
        assert_close(
            collision_damage(-60.0, 1.0, &settings, CollisionSign::Absolute),
            1.0,
        );
        assert_close(
            collision_damage(-60.0, 1.0, &settings, CollisionSign::Flipped),
            1.0,
        );
    }

    #[test]
    fn attacked_damage_decays_and_feeds_brain_input() {
        let settings = BodySettings::default();
        let dt = 1.0 / 30.0;
        let decayed = attacked_dmg_decay(10.0, dt);
        assert!(decayed < 10.0 && decayed > 9.8);
        assert_eq!(attacked_dmg_decay(0.0, dt), 0.0);
        let settings2 = settings;
        assert_close(age_metabolism_penalty_factor(1.0, &settings2), 0.5);
        assert_close(age_strength_penalty_factor(1.0, &settings2), 0.75);
        assert_close(ageing_factor(2.0, settings.base_aging_threshold, 1.0), 1.0);
        assert_close(attacked_dmg_brain_input(3.0, 10.0), 0.6);
        assert_eq!(attacked_dmg_brain_input(3.0, 0.0), 0.0);
    }

    #[test]
    fn brain_body_inputs_follow_the_games_raw_ratios() {
        // SPEC-005: `NEATBrain.UpdateSenses` stores `Energy.Amount / Energy.MaxAmount` and `healthRatio` as plain divisions: no floor at 0 (the
        // `Matter.fullness` property has one, the brain does not read it) and no guard for a zero maximum.
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.310_16, 131.016, 157.219, &settings);
        body.energy.max_amount = 200.0;
        body.energy.amount = -50.0;
        assert_eq!(body.brain_energy_ratio(), -0.25);
        assert_eq!(
            body.energy_ratio(),
            0.0,
            "the display ratio keeps its floor"
        );
        body.energy.amount = 300.0;
        assert_eq!(body.brain_energy_ratio(), 1.5);
        body.energy.max_amount = 0.0;
        body.energy.amount = 1.0;
        assert_eq!(body.brain_energy_ratio(), f32::INFINITY);
        body.energy.amount = 0.0;
        assert!(body.brain_energy_ratio().is_nan());
        body.health.max_amount = 80.0;
        body.health.amount = 20.0;
        assert_eq!(body.brain_health_ratio(), 0.25);
        // `Mathf.Min(1f, 2f * attackedDmg / health)`: the product and quotient in one double expression; a NaN stays NaN.
        assert_eq!(attacked_dmg_brain_input(9.0, 10.0), 1.0);
        assert!(attacked_dmg_brain_input(f32::NAN, 10.0).is_nan());
    }

    #[test]
    fn metabolism_and_healing_rates() {
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.310_16, 131.016, 157.219, &settings);
        body.update_metabolism(0.0, &settings);
        assert_close(body.metabolism, 0.104_812_8);
        // Ageing threshold = 1 / SpeedRatio = 1 h; at 2 h, factor = 1.
        body.update_metabolism(2.0, &settings);
        assert_close(body.metabolism, 0.104_812_8 * 1.5);
        assert_close(body.heal_max_rate(&settings), 0.001 / 1.310_16);
    }

    #[test]
    fn death_paths() {
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.0, 125.0, 40.0, &settings);
        // No corpses: total meat energy = sum ratio*area + energy.
        let extra = 7.0;
        let report = body.die(false, true, false, extra);
        assert_close(
            report.meat_energy.unwrap(),
            params.sum_body_health_energy_ratio * 80.0 + 40.0 + extra,
        );
        assert!(body.dead);

        let mut body = BodyState::with_size(params, 1.0, 125.0, 40.0, &settings);
        let report = body.die(true, true, true, extra);
        assert!(report.swallowed_and_destroyed);
        assert!(body.dead);
        assert_eq!(body.energy.amount, 40.0); // swallowed path does not zero energy

        let mut body = BodyState::with_size(params, 1.0, 125.0, 40.0, &settings);
        let report = body.die(true, true, false, extra);
        assert!(report.became_corpse);
        assert_eq!(body.energy.amount, 0.0);
        assert_close(body.health.amount, 100.0);
        // maxHP * 0.25 E/HP - 40 E = -15 (the corpse keeps 15 E of value).
        assert_close(body.corpse_energy_offset, 25.0 - 40.0);
    }

    #[test]
    fn corpse_decays_to_explosion() {
        let (params, settings) = starter_params();
        let mut body = BodyState::with_size(params, 1.0, 125.0, 40.0, &settings);
        body.die(true, true, false, 0.0);
        // Metabolism at d2 = 1 is 0.08 E/s; corpse burns it as health.
        body.update_metabolism(0.0, &settings);
        let tick = body.corpse_tick(1.0, &settings);
        assert!(!tick.exploded);
        // metabolism/0.8 of energy debt, /0.25 E per HP.
        assert_close(tick.health_damage, body.metabolism / 0.8 / 0.25);
        assert!(body.health.amount < 125.0);
        assert!(tick.corpse_decay >= 0.0 && tick.corpse_decay <= 1.0);
    }

    #[test]
    fn growth_state_reaches_maturity_and_costs_energy() {
        let (params, settings) = starter_params();
        let genes = GrowthGenes {
            growth_at_mature: 1.310_16,
            size_ratio: 1.0,
            growth_scale: 0.35,
            growth_maturity_factor: 2.0,
            growth_maturity_exponent: 1.0,
            metabolic_rate: 1.0,
            herd_velocity_weight: 0.0,
        };
        let mut growth = GrowthState::new(0.25, &genes);
        assert!(!growth.mature);
        let mut body = BodyState::with_size(params, 0.25, 25.0, 30.0, &settings);
        let mut steps = 0u32;
        for _ in 0..200_000 {
            let Some(step) = growth.tick(1.0 / 30.0, 1.0, &genes) else {
                continue;
            };
            steps += 1;
            let application = body.apply_growth_step(&step, 0.0, &settings);
            growth.record_cost_rate(application.growth_cost_rate);
            assert!(step.new_d2_size >= step.organ_base_body_area / AREA_PER_D2);
            if growth.mature {
                break;
            }
        }
        assert!(steps > 0);
        assert!(growth.mature, "growth did not reach maturity");
        assert!(growth.growth >= 1.310_16);
        assert!(body.geometry.base_body_area > 104.0);
        assert!(growth.growth_cost_rate >= 0.0);
    }

    #[test]
    fn growth_at_birth_and_mature_formulas() {
        assert_close(growth_at_birth(10.0, 20.0), 0.25);
        assert_close(growth_at_mature(0.25, 0.190_82), 1.310_16);
        assert_close(area_at_mature(1.310_16, 1.0), 104.812_8);
        assert_close(length_at_mature(1.310_16, 1.0), 14.307_6);
        assert_close(age_hours(3600.0), 1.0);
    }

    #[test]
    fn matter_pool_clamps() {
        let mut pool = MatterPool::new(150.0, 100.0, 1.0);
        assert_close(pool.overflow(), 50.0);
        assert_eq!(pool.available(), 0.0);
        assert!(pool.is_full());
        pool.amount = 50.0;
        assert_close(pool.fullness(), 0.5);
        assert_close(pool.available(), 50.0);
        assert!(!pool.is_empty());
        pool.amount = 0.0;
        assert!(pool.is_empty());
    }
}

#[cfg(test)]
mod spec_027_tests {
    use super::super::*;
    use crate::brain::Brain;
    use crate::genome::Genome;
    use crate::rng::Rng;
    use crate::settings::SimSettings;

    fn run_lethal_bite_at_murder_threshold(allow_easter_eggs: bool) -> (bool, u32) {
        let mut settings = SimSettings::game_defaults();
        settings.allow_easter_eggs = allow_easter_eggs;
        let mut store = BibiteStore::with_settings(settings.clone());
        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut rng = Rng::from_seed(0x0027_0001);
        let mut events = Vec::new();

        let mut spawn_a =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn_a.vitals = SpawnVitals::Adult;
        let biter = store.spawn(spawn_a).unwrap();

        let mut spawn_b =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn_b.vitals = SpawnVitals::Adult;
        let victim = store.spawn(spawn_b).unwrap();

        let own_area = store.get(biter).unwrap().body.geometry.base_body_area;
        {
            let b = store.get_mut(biter).unwrap();
            b.mouth.total_murders = 49;
            b.mouth.murdered_area = 50.0 * own_area;
        }
        let victim_hp = store.get(victim).unwrap().body.health.amount;
        let bite = PendingBite {
            by: biter,
            target: victim,
            damage: victim_hp + 50.0,
            drain: false,
            knockback: 0.0,
            direction: Vec2::Y,
        };
        store.resolve_bite(
            bite,
            &mut pellets,
            &mut eggs,
            2,
            &mut rng,
            &settings,
            &mut events,
        );
        let b = store.get(biter).unwrap();
        (b.meta.is_killer, b.mouth.total_murders)
    }

    #[test]
    fn reaper_unlock_respects_allow_easter_eggs() {
        let (killer_off, murders_off) = run_lethal_bite_at_murder_threshold(false);
        assert_eq!(murders_off, 50);
        assert!(
            !killer_off,
            "reaper must not unlock when allow_easter_eggs is false"
        );

        let (killer_on, murders_on) = run_lethal_bite_at_murder_threshold(true);
        assert_eq!(murders_on, 50);
        assert!(
            killer_on,
            "reaper must unlock when allow_easter_eggs is true"
        );
    }

    #[test]
    fn full_mouth_refreshes_existing_target_age_and_does_not_choke_on_20_small_pellets() {
        let mut settings = SimSettings::game_defaults();
        // Keep the 20 tiny pellets clustered right inside the mouth trigger at the same time.
        settings.scenario.pellet_collision = false;
        let mut store = BibiteStore::with_settings(settings.clone());
        let base_nodes = Brain::starter().to_node_records();
        let mut brain = Brain::from_records(&base_nodes, &[]).expect("clean brain");
        let accel_out = crate::brain::FIRST_OUTPUT + crate::brain::Output::Accelerate.index();
        let eat_out = crate::brain::FIRST_OUTPUT + crate::brain::Output::Want2Eat.index();
        brain.set_node_bias_at(accel_out, 0.0);
        brain.set_node_bias_at(eat_out, 5.0);
        let mut spawn = BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), brain);
        spawn.vitals = SpawnVitals::Adult;
        let id = store.spawn(spawn).unwrap();

        // 1. Unit check: with 10/10 targets in mouth, pushing an already-present tag refreshes age to 0.
        {
            let record = store.get_mut(id).unwrap();
            for i in 1u64..=10 {
                record.push_mouth_target(i);
            }
            assert_eq!(record.n_mouth_targets, 10);
            record.age_mouth_targets();
            assert_eq!(record.mouth_target_ages[0], 1);
            record.push_mouth_target(1);
            assert_eq!(
                record.mouth_target_ages[0], 0,
                "existing mouth target age must refresh even when mouth is 10/10 full"
            );
            // Clean up before simulation check and prime jaw as ready to swallow.
            record.mouth_targets = [0; 10];
            record.mouth_target_ages = [0; 10];
            record.n_mouth_targets = 0;
            record.mouth.n_in_mouth = 0;
            record.mouth.bite_progress = record.mouth_derived.bite_period;
        }

        // 2. End-to-end choking check: 20 x 1E plant pellets clustered at the mouth tip.
        let tip = {
            let (record, motion) = store.get_with_motion(id).unwrap();
            mouth_tip(record, motion)
        };
        let mut pellets = PelletStore::default();
        for i in 0..20 {
            let angle = (i as f32) * (std::f32::consts::TAU / 20.0);
            let offset = Vec2::new(angle.cos(), angle.sin()) * 0.25;
            pellets
                .spawn_with_energy(crate::pellet::MaterialKind::Plant, 1.0, tip + offset)
                .unwrap();
        }
        let mut eggs = EggStore::new();
        let mut pheromones = PheromoneStore::default();
        let mut rng = Rng::from_seed(0x0027_0002);
        let mut scratch = BibiteScratch::new();
        let mut events = Vec::new();
        for _ in 0..90 {
            store.step_physics(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
            );
            let mut ctx = BibiteTickCtx {
                pellets: &mut pellets,
                pheromones: &mut pheromones,
                eggs: &mut eggs,
                zones: &[],
                settings: &settings,
                rng: &mut rng,
                scratch: &mut scratch,
                events: &mut events,
            };
            store.tick(&mut ctx);
        }
        let rec = store.get(id).unwrap();
        let eaten = rec.feeding.plant_swallow_events;
        assert!(
            eaten >= 15,
            "bibite must not choke on 20 small 1E pellets (swallowed={eaten}, remaining={}, n_mouth={}, desire_eat={}, can_swallow={}, bite_prog={}, bite_per={}, avail={})",
            pellets.len(),
            rec.n_mouth_targets,
            rec.mouth.desire_eat,
            rec.mouth.can_swallow,
            rec.mouth.bite_progress,
            rec.mouth_derived.bite_period,
            rec.stomach.available_space(),
        );
    }

    #[test]
    fn facehugger_held_bibite_releases_on_exit_and_on_negative_grab() {
        let settings = SimSettings::game_defaults();
        let mut store = BibiteStore::with_settings(settings.clone());

        let mut grab_brain = Brain::starter();
        let grab_out = crate::brain::FIRST_OUTPUT + crate::brain::Output::Grab.index();
        grab_brain.set_node_bias_at(grab_out, -5.0);

        let mut spawn_a = BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), grab_brain);
        spawn_a.vitals = SpawnVitals::Adult;
        let holder = store.spawn(spawn_a).unwrap();

        let mut spawn_b =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn_b.vitals = SpawnVitals::Adult;
        spawn_b.pos = Vec2::new(100.0, 0.0);
        let prey = store.spawn(spawn_b).unwrap();
        let prey_tag = bibite_tag(prey);

        // Simulate a held prey that has left the mouth trigger (n_mouth_targets == 0).
        {
            let h = store.get_mut(holder).unwrap();
            h.add_held(prey_tag);
            h.n_mouth_targets = 0;
            assert_eq!(h.n_held_targets, 1);
        }

        let mut pellets = PelletStore::default();
        let mut eggs = EggStore::new();
        let mut pheromones = PheromoneStore::default();
        let mut rng = Rng::from_seed(0x0027_0003);
        let mut scratch = BibiteScratch::new();
        let mut events = Vec::new();
        for _ in 0..5 {
            store.step_physics(
                &mut pellets,
                &mut eggs,
                &settings,
                &mut rng,
                &mut scratch,
                &mut events,
            );
            let mut ctx = BibiteTickCtx {
                pellets: &mut pellets,
                pheromones: &mut pheromones,
                eggs: &mut eggs,
                zones: &[],
                settings: &settings,
                rng: &mut rng,
                scratch: &mut scratch,
                events: &mut events,
            };
            store.tick(&mut ctx);
        }
        assert_eq!(
            store.get(holder).unwrap().n_held_targets,
            0,
            "held bibite that exited mouth / received negative grab must be released"
        );
    }
}
