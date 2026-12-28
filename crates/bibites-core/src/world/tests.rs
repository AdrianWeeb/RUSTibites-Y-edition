#![allow(clippy::module_inception)]

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::body::EggSpawn;
    use crate::rng::Rng;

    const CLASSES: [SpatialClass; 4] = [
        SpatialClass::Bibite,
        SpatialClass::Pellet,
        SpatialClass::Pheromone,
        SpatialClass::Egg,
    ];

    fn handle(slot: u32) -> Handle {
        Handle::new(slot, 0)
    }

    fn test_hash() -> SpatialHash {
        SpatialHash::new(Vec2::new(-100.0, -100.0), Vec2::new(100.0, 100.0), 10.0)
    }

    #[test]
    fn insert_contains_remove_update() {
        let mut hash = test_hash();
        let h = handle(0);
        assert!(hash.insert(h, SpatialClass::Pellet, Vec2::new(1.0, 2.0), 3.0));
        assert_eq!(hash.len(), 1);
        assert!(hash.contains(h, SpatialClass::Pellet));
        assert!(!hash.contains(h, SpatialClass::Bibite));
        assert_eq!(
            hash.pos_of(h, SpatialClass::Pellet),
            Some(Vec2::new(1.0, 2.0))
        );
        assert_eq!(hash.radius_of(h, SpatialClass::Pellet), Some(3.0));
        assert!(!hash.insert(h, SpatialClass::Pellet, Vec2::ZERO, 0.0));

        assert!(hash.update(h, SpatialClass::Pellet, Vec2::new(50.0, 50.0), 1.0));
        assert_eq!(
            hash.pos_of(h, SpatialClass::Pellet),
            Some(Vec2::new(50.0, 50.0))
        );
        assert!(hash.remove(h, SpatialClass::Pellet));
        assert!(!hash.remove(h, SpatialClass::Pellet));
        assert!(hash.is_empty());
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        let mut hash = test_hash();
        let h = handle(0);
        assert!(!hash.insert(h, SpatialClass::Pellet, Vec2::new(f32::NAN, 0.0), 1.0));
        assert!(!hash.insert(h, SpatialClass::Pellet, Vec2::ZERO, -1.0));
        assert!(!hash.update(h, SpatialClass::Pellet, Vec2::ZERO, f32::NAN));
        assert!(!hash.contains(h, SpatialClass::Pellet));
    }

    #[test]
    fn same_slot_different_classes_are_distinct() {
        let mut hash = test_hash();
        let slot = handle(5);
        assert!(hash.insert(slot, SpatialClass::Bibite, Vec2::ZERO, 1.0));
        assert!(hash.insert(slot, SpatialClass::Pellet, Vec2::new(5.0, 5.0), 1.0));
        assert_eq!(hash.len(), 2);
        let mut scratch = QueryScratch::new();
        let result = hash.query_circle(Vec2::ZERO, 100.0, ClassMask::ALL, &mut scratch);
        assert_eq!(result.len(), 2);
        let classes: Vec<_> = result.hits.iter().map(|hit| hit.class).collect();
        assert_eq!(classes, vec![SpatialClass::Bibite, SpatialClass::Pellet]);
        assert!(hash.remove(slot, SpatialClass::Bibite));
        assert!(hash.contains(slot, SpatialClass::Pellet));
    }

    #[test]
    fn class_masks_filter_results() {
        let mut hash = test_hash();
        hash.insert(handle(0), SpatialClass::Bibite, Vec2::ZERO, 1.0);
        hash.insert(handle(1), SpatialClass::Pellet, Vec2::new(1.0, 0.0), 1.0);
        hash.insert(handle(2), SpatialClass::Pheromone, Vec2::new(2.0, 0.0), 1.0);
        hash.insert(handle(3), SpatialClass::Egg, Vec2::new(3.0, 0.0), 1.0);
        let mut scratch = QueryScratch::new();
        let mask = ClassMask::BIBITE | ClassMask::PELLET;
        let result = hash.query_circle(Vec2::ZERO, 50.0, mask, &mut scratch);
        assert_eq!(result.len(), 2);
        assert!(
            result
                .hits
                .iter()
                .all(|hit| hit.class == SpatialClass::Bibite || hit.class == SpatialClass::Pellet)
        );
        assert_eq!(ClassMask::ALL.bits(), 0b1111);
        assert!(!ClassMask::NONE.contains(SpatialClass::Egg));
        assert!(ClassMask::from_class(SpatialClass::Egg).contains(SpatialClass::Egg));
        assert!(ClassMask::NONE.is_empty());
    }

    fn brute_force_circle(
        entries: &[(Handle, SpatialClass, Vec2, f32)],
        center: Vec2,
        radius: f32,
        mask: ClassMask,
    ) -> Vec<(SpatialClass, Handle)> {
        let mut hits: Vec<_> = entries
            .iter()
            .filter(|(_, class, pos, entry_radius)| {
                mask.contains(*class)
                    && pos.distance_sq(center)
                        <= (radius + *entry_radius) * (radius + *entry_radius)
            })
            .map(|(handle, class, _, _)| (*class, *handle))
            .collect();
        hits.sort_unstable_by_key(|(class, handle)| {
            (class.index(), handle.slot(), handle.generation())
        });
        hits
    }

    fn brute_force_aabb(
        entries: &[(Handle, SpatialClass, Vec2, f32)],
        min: Vec2,
        max: Vec2,
        mask: ClassMask,
    ) -> Vec<(SpatialClass, Handle)> {
        let mut hits: Vec<_> = entries
            .iter()
            .filter(|(_, class, pos, entry_radius)| {
                mask.contains(*class)
                    && pos.x + entry_radius >= min.x
                    && pos.x - entry_radius <= max.x
                    && pos.y + entry_radius >= min.y
                    && pos.y - entry_radius <= max.y
            })
            .map(|(handle, class, _, _)| (*class, *handle))
            .collect();
        hits.sort_unstable_by_key(|(class, handle)| {
            (class.index(), handle.slot(), handle.generation())
        });
        hits
    }

    fn brute_force_rotated_box(
        entries: &[(Handle, SpatialClass, Vec2, f32)],
        center: Vec2,
        half: Vec2,
        rotation: f32,
        mask: ClassMask,
    ) -> Vec<(SpatialClass, Handle)> {
        let (sin, cos) = rotation.sin_cos();
        let mut hits: Vec<_> = entries
            .iter()
            .filter(|(_, class, pos, entry_radius)| {
                if !mask.contains(*class) {
                    return false;
                }
                let local = *pos - center;
                let local_x = local.x * cos + local.y * sin;
                let local_y = -local.x * sin + local.y * cos;
                local_x.abs() <= half.x + entry_radius && local_y.abs() <= half.y + entry_radius
            })
            .map(|(handle, class, _, _)| (*class, *handle))
            .collect();
        hits.sort_unstable_by_key(|(class, handle)| {
            (class.index(), handle.slot(), handle.generation())
        });
        hits
    }

    #[test]
    fn queries_match_brute_force() {
        let mut hash = test_hash();
        let mut rng = Rng::from_seed(0xBEEF);
        let mut entries: Vec<(Handle, SpatialClass, Vec2, f32)> = Vec::new();
        for i in 0..300u32 {
            let class = CLASSES[(i as usize) % CLASSES.len()];
            let pos = Vec2::new(rng.f32_range(-100.0, 100.0), rng.f32_range(-100.0, 100.0));
            let radius = rng.f32_range(0.0, 8.0);
            let handle = handle(i);
            assert!(hash.insert(handle, class, pos, radius));
            entries.push((handle, class, pos, radius));
        }
        let mut scratch = QueryScratch::new();
        for _ in 0..200 {
            let center = Vec2::new(rng.f32_range(-100.0, 100.0), rng.f32_range(-100.0, 100.0));
            let radius = rng.f32_range(0.0, 30.0);
            let mask = if rng.f32() < 0.5 {
                ClassMask::ALL
            } else {
                ClassMask::BIBITE | ClassMask::PHEROMONE
            };
            let result = hash.query_circle(center, radius, mask, &mut scratch);
            let got: Vec<_> = result
                .hits
                .iter()
                .map(|hit| (hit.class, hit.handle))
                .collect();
            let expected = brute_force_circle(&entries, center, radius, mask);
            assert_eq!(got, expected);

            let min = center - Vec2::splat(10.0);
            let max = center + Vec2::splat(10.0);
            let result = hash.query_aabb(min, max, mask, &mut scratch);
            let got: Vec<_> = result
                .hits
                .iter()
                .map(|hit| (hit.class, hit.handle))
                .collect();
            let expected = brute_force_aabb(&entries, min, max, mask);
            assert_eq!(got, expected);

            let rotation = rng.f32_range(-3.0, 3.0);
            let half = Vec2::new(rng.f32_range(0.0, 25.0), rng.f32_range(0.0, 25.0));
            let result = hash.query_rotated_box(center, half, rotation, mask, &mut scratch);
            let got: Vec<_> = result
                .hits
                .iter()
                .map(|hit| (hit.class, hit.handle))
                .collect();
            let expected = brute_force_rotated_box(&entries, center, half, rotation, mask);
            assert_eq!(got, expected);
        }
    }

    #[test]
    fn large_entities_outside_the_query_box_are_found() {
        let mut hash = test_hash();
        hash.insert(handle(0), SpatialClass::Pellet, Vec2::new(20.0, 0.0), 30.0);
        let mut scratch = QueryScratch::new();
        let result = hash.query_circle(Vec2::ZERO, 5.0, ClassMask::PELLET, &mut scratch);
        assert_eq!(result.len(), 1);
        let result = hash.query_aabb(
            Vec2::new(-1.0, -1.0),
            Vec2::new(1.0, 1.0),
            ClassMask::PELLET,
            &mut scratch,
        );
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_results_are_sorted_and_history_independent() {
        let mut a = test_hash();
        let mut b = test_hash();
        let mut rng = Rng::from_seed(123);
        let mut entries = Vec::new();
        for i in 0..200u32 {
            let class = CLASSES[(i as usize) % CLASSES.len()];
            let pos = Vec2::new(rng.f32_range(-100.0, 100.0), rng.f32_range(-100.0, 100.0));
            let radius = rng.f32_range(0.0, 5.0);
            entries.push((handle(i), class, pos, radius));
        }
        for (handle, class, pos, radius) in &entries {
            a.insert(*handle, *class, *pos, *radius);
        }
        for (handle, class, pos, radius) in entries.iter().rev() {
            b.insert(*handle, *class, *pos, *radius);
        }
        b.remove(handle(10), SpatialClass::Pheromone);
        b.insert(
            handle(10),
            SpatialClass::Pheromone,
            entries[10].2,
            entries[10].3,
        );
        let mut scratch_a = QueryScratch::new();
        let mut scratch_b = QueryScratch::new();
        let result_a = a.query_circle(Vec2::ZERO, 100.0, ClassMask::ALL, &mut scratch_a);
        let got_a: Vec<_> = result_a.hits.to_vec();
        let result_b = b.query_circle(Vec2::ZERO, 100.0, ClassMask::ALL, &mut scratch_b);
        let got_b: Vec<_> = result_b.hits.to_vec();
        assert_eq!(got_a, got_b);
        let mut sorted = got_a.clone();
        sorted.sort_unstable_by_key(QueryHit::sort_key);
        assert_eq!(got_a, sorted);
    }

    #[test]
    fn cap_truncates_deterministically() {
        let mut hash = test_hash();
        for i in 0..200u32 {
            hash.insert(
                handle(i),
                SpatialClass::Pellet,
                Vec2::new((i % 10) as f32, (i / 10) as f32),
                0.1,
            );
        }
        let mut scratch = QueryScratch::with_capacity(DEFAULT_QUERY_CAP);
        let first = {
            let result = hash.query_circle(Vec2::ZERO, 100.0, ClassMask::PELLET, &mut scratch);
            assert_eq!(result.len(), DEFAULT_QUERY_CAP);
            assert!(result.truncated);
            result.hits.to_vec()
        };
        let second = {
            let result = hash.query_circle(Vec2::ZERO, 100.0, ClassMask::PELLET, &mut scratch);
            result.hits.to_vec()
        };
        assert_eq!(first, second);
        let mut big = QueryScratch::with_capacity(512);
        let result = hash.query_circle(Vec2::ZERO, 100.0, ClassMask::PELLET, &mut big);
        assert_eq!(result.len(), 200);
        assert!(!result.truncated);
        let mut zero = QueryScratch::with_capacity(0);
        let result = hash.query_circle(Vec2::ZERO, 100.0, ClassMask::PELLET, &mut zero);
        assert_eq!(result.len(), 0);
        assert!(result.truncated);
    }

    #[test]
    fn query_path_reuses_scratch_capacity() {
        let mut hash = test_hash();
        let mut rng = Rng::from_seed(99);
        for i in 0..500u32 {
            hash.insert(
                handle(i),
                CLASSES[(i as usize) % CLASSES.len()],
                Vec2::new(rng.f32_range(-100.0, 100.0), rng.f32_range(-100.0, 100.0)),
                rng.f32_range(0.0, 4.0),
            );
        }
        let mut scratch = QueryScratch::new();
        let _ = hash.query_circle(Vec2::ZERO, 100.0, ClassMask::ALL, &mut scratch);
        let capacity = scratch.cap();
        let pointer = scratch.as_slice().as_ptr();
        for _ in 0..1000 {
            let _ = hash.query_circle(Vec2::ZERO, 100.0, ClassMask::ALL, &mut scratch);
            let _ = hash.query_aabb(
                Vec2::new(-50.0, -50.0),
                Vec2::new(50.0, 50.0),
                ClassMask::ALL,
                &mut scratch,
            );
            let _ = hash.query_rotated_box(
                Vec2::ZERO,
                Vec2::new(20.0, 10.0),
                0.3,
                ClassMask::ALL,
                &mut scratch,
            );
        }
        assert_eq!(scratch.cap(), capacity);
        assert_eq!(scratch.as_slice().as_ptr(), pointer);
    }

    #[test]
    fn update_moves_between_cells() {
        let mut hash = test_hash();
        let h = handle(0);
        hash.insert(h, SpatialClass::Egg, Vec2::new(-90.0, -90.0), 1.0);
        let mut scratch = QueryScratch::new();
        assert_eq!(
            hash.query_circle(Vec2::new(-90.0, -90.0), 1.0, ClassMask::EGG, &mut scratch)
                .len(),
            1
        );
        hash.update(h, SpatialClass::Egg, Vec2::new(90.0, 90.0), 1.0);
        assert_eq!(
            hash.query_circle(Vec2::new(-90.0, -90.0), 1.0, ClassMask::EGG, &mut scratch)
                .len(),
            0
        );
        assert_eq!(
            hash.query_circle(Vec2::new(90.0, 90.0), 1.0, ClassMask::EGG, &mut scratch)
                .len(),
            1
        );
    }

    #[test]
    fn clear_retains_capacity_and_empties() {
        let mut hash = test_hash();
        let capacity_before = hash.cells.len();
        for i in 0..100u32 {
            hash.insert(handle(i), SpatialClass::Pellet, Vec2::ZERO, 1.0);
        }
        hash.clear();
        assert!(hash.is_empty());
        assert_eq!(hash.max_entry_radius(), 0.0);
        assert_eq!(hash.cells.len(), capacity_before);
        assert!(!hash.contains(handle(0), SpatialClass::Pellet));
    }

    #[test]
    fn out_of_bounds_entities_are_clamped_but_exact() {
        let mut hash = test_hash();
        hash.insert(handle(0), SpatialClass::Pellet, Vec2::new(500.0, 0.0), 1.0);
        let mut scratch = QueryScratch::new();
        assert_eq!(
            hash.query_circle(Vec2::new(500.0, 0.0), 2.0, ClassMask::PELLET, &mut scratch)
                .len(),
            1
        );
        assert_eq!(
            hash.query_circle(Vec2::ZERO, 2.0, ClassMask::PELLET, &mut scratch)
                .len(),
            0
        );
    }

    #[test]
    fn bitset_basics() {
        let mut bits = BitSet::new();
        assert!(!bits.get(0));
        bits.set(0, true);
        bits.set(65, true);
        assert!(bits.get(0));
        assert!(!bits.get(64));
        assert!(bits.get(65));
        bits.set(0, false);
        assert!(!bits.get(0));
        bits.clear();
        assert!(!bits.get(65));
        bits.ensure(200);
        assert!(!bits.get(199));
    }

    #[test]
    fn random_inside_unit_circle_is_in_disc() {
        let mut rng = Rng::from_seed(5);
        for _ in 0..10_000 {
            let p = random_inside_unit_circle(&mut rng);
            assert!(p.length_sq() <= 1.0 + 1e-5);
        }
    }

    #[test]
    fn world_bounds_shade_and_wrap_constants() {
        let bounds = WorldBounds::new(2000.0);
        assert_eq!(bounds.sim_size(), 2000.0);
        assert_eq!(bounds.shade_start(), 3000.0);
        assert_eq!(bounds.shade_end(), 4000.0);
        assert_eq!(bounds.pellet_cull_radius(), 3500.0);
        assert!(bounds.contains(Vec2::new(2000.0, -2000.0)));
        assert!(!bounds.contains(Vec2::new(2000.1, 0.0)));
        assert_eq!(
            bounds.clamp_position(Vec2::new(5000.0, -5000.0)),
            Vec2::new(2000.0, -2000.0)
        );
        assert!(!bounds.pellet_out_of_bounds(Vec2::new(3000.0, 0.0)));
        assert!(bounds.pellet_out_of_bounds(Vec2::new(3501.0, 0.0)));

        // World wrap triggers at |pos| - bodyLength >= 1.5S + 1000.
        let body_length = 10.0;
        assert!(
            bounds
                .wrap_position(Vec2::new(0.0, 4000.0), body_length)
                .is_none()
        );
        let wrapped = bounds
            .wrap_position(Vec2::new(0.0, 4010.0), body_length)
            .expect("wrap");
        assert!(wrapped.y < 0.0);
        assert!((wrapped.length() - (4000.0 - 0.95 * body_length)).abs() < 1e-3);
        assert_eq!(bounds.zone_centre_limit(500.0), 1500.0);
        assert_eq!(
            bounds.zone_rect_centre_limit(Vec2::new(100.0, 250.0)),
            Vec2::new(1900.0, 1750.0)
        );
    }

    #[test]
    fn hash_retain_drops_missing_entries() {
        let mut hash = test_hash();
        for slot in 0..10u32 {
            hash.insert(
                handle(slot),
                SpatialClass::Pellet,
                Vec2::splat(slot as f32),
                1.0,
            );
        }
        assert_eq!(hash.len(), 10);
        hash.retain(SpatialClass::Pellet, |h| matches!(h.slot(), 0 | 2 | 4 | 6));
        assert_eq!(hash.len(), 4);
        let mut scratch = QueryScratch::new();
        let result = hash.query_circle(Vec2::ZERO, 100.0, ClassMask::PELLET, &mut scratch);
        let slots: Vec<u32> = result.hits.iter().map(|hit| hit.handle.slot()).collect();
        assert_eq!(slots, vec![0, 2, 4, 6]);
        // Retaining a different class does not touch pellets.
        hash.retain(SpatialClass::Pheromone, |_| false);
        assert_eq!(hash.len(), 4);
    }

    fn zone_with(
        base: crate::zone::ZoneConfig,
        apply: impl FnOnce(&mut settings::ZoneSettings),
    ) -> crate::zone::ZoneConfig {
        let mut zone = base;
        apply(&mut zone.0);
        zone
    }

    fn globals_with(base: ZoneGlobals, apply: impl FnOnce(&mut SimSettings)) -> ZoneGlobals {
        let mut globals = base;
        apply(&mut globals.0);
        globals
    }

    fn default_zip_world() -> World {
        use crate::zone::{SpawnDistribution, ZoneConfig, ZoneStore};
        let bounds = WorldBounds::new(2000.0);
        let globals = globals_with(ZoneGlobals::game_defaults(), |settings| {
            settings.independents.biomass_density = 0.01;
            settings.independents.pellet_growth = 1e-5;
        });
        let config = zone_with(ZoneConfig::default_zone(), |zone| {
            zone.name = "World".to_owned();
            zone.radius_relative = 1.0;
            zone.fertility = 0.7827918;
            zone.biomass_density = 1.0;
            zone.pellet_size = 1.0;
            zone.distribution = SpawnDistribution::CentricGradual;
        });
        let zones = ZoneStore::from_configs(vec![config], bounds, globals, 7);
        World::from_zone_store(bounds, zones, 7)
    }

    #[test]
    fn pellet_placer_matches_game_pile_rules() {
        let mut world = default_zip_world();
        let origin = Vec2::new(100.0, 100.0);
        // A single pellet lands exactly on the click.
        let one = world.place_pellets_like_game(MaterialKind::Plant, origin, 1, 1.0);
        assert_eq!(one.len(), 1);
        assert_eq!(world.pellets.get(one[0]).unwrap().pos, origin);
        // A pile stays inside its radius and has the requested size.
        let radius = world.pellet_placer_pile_radius(MaterialKind::Plant, 5, 10.0);
        assert!(radius > 0.0);
        let pile = world.place_pellets_like_game(MaterialKind::Plant, origin, 5, 10.0);
        assert_eq!(pile.len(), 5);
        for id in pile {
            let view = world.pellets.get(id).unwrap();
            assert!(view.pos.distance(origin) <= radius + 1e-3);
        }
    }

    #[test]
    fn data_logger_records_one_point_per_simulated_minute() {
        let mut world = default_zip_world();
        let _ = world.initial_seeding();
        let ticks = (world.settings.sim_tps * 65) as usize;
        for _ in 0..ticks {
            world.tick();
        }
        use crate::datalog::group;
        let count = &world.data_logger.groups[group::COUNT].history;
        assert_eq!(count.n_data_at_scale(0), 1, "one point after 65 s");
        let plants = count.get(0, 0)[1];
        assert!(plants > 300.0, "plants logged: {plants}");
        let biomass = &world.data_logger.groups[group::BIOMASS].history;
        assert!(biomass.get(0, 0)[3].is_finite());
        for group in &world.data_logger.groups {
            assert_eq!(group.history.n_data_at_scale(0), 1, "{}", group.title);
        }
    }

    #[test]
    fn zones_log_with_the_species_every_five_simulated_minutes() {
        let mut world = default_zip_world();
        let _ = world.initial_seeding();
        assert_eq!(
            world.zones.zones[0].log.total_index_of_apparition(),
            -1,
            "nothing is logged yet"
        );
        let ticks = (world.settings.sim_tps * 305) as usize;
        for _ in 0..ticks {
            world.tick();
        }
        let zone = &world.zones.zones[0];
        assert_eq!(
            zone.log.total_index_of_apparition(),
            0,
            "one point after five minutes"
        );
        let point = zone.log.at(0);
        assert!(point.present());
        assert_eq!((point.pos_x, point.pos_y), (0, 0));
        assert_eq!(point.radius, 32767, "a zone as big as the world");
        assert!((point.fertility - zone.total_growth).abs() < 1e-3);
        assert!(point.biomass > 0.0, "the zone owns the pellets it seeded");
    }

    #[test]
    fn the_zone_logs_travel_through_data_bin_and_checkpoints() {
        let mut world = default_zip_world();
        let _ = world.initial_seeding();
        for step in 0..30 {
            world.zones.zones[0].config.pos_x = 0.01 * step as f32;
            world.zones.log_all();
        }
        let log = world.zones.zones[0].log.clone();
        // 12 points at full resolution and 9 compressed in twos.
        assert_eq!(log.total_index_of_apparition(), 20);
        // A world that was not loaded from a save writes a blank history around the zone block.
        let data = world.data_bin_for_save();
        assert!(!data.is_empty());
        let blocks = crate::data_bin::split_blocks(&data).expect("a data.bin");
        let entries = crate::data_bin::zone_entries(blocks[crate::data_bin::ZONE_BLOCK]);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, 0, "the zone's id");
        // A world loaded from it has the same history.
        let mut loaded = default_zip_world();
        loaded.data_bin = data.clone();
        loaded.scenario_version = "0.6.3a3".to_owned();
        loaded.load_zone_logs();
        for index in 0..=20 {
            assert_eq!(
                loaded.zones.zones[0].log.at(index),
                log.at(index),
                "point {index}"
            );
        }
        // A log that has not changed is written back as it was loaded; a log that has is not.
        assert_eq!(loaded.data_bin_for_save(), data);
        let before = loaded.zones.zones[0].log.at(0);
        loaded.zones.log_all();
        assert_ne!(loaded.data_bin_for_save(), data);
        assert_eq!(
            loaded.zones.zones[0].log.at(1),
            before,
            "the old newest point is index 1"
        );
        // A save from before the zone block was added is not read.
        let mut old = default_zip_world();
        old.data_bin = data;
        old.scenario_version = "0.6.0a9".to_owned();
        old.load_zone_logs();
        assert_eq!(old.zones.zones[0].log.total_index_of_apparition(), -1);
        // A checkpoint carries the logs too.
        let bytes = world.zones.encode_logs();
        let mut restored = default_zip_world();
        restored.zones.restore_logs(&bytes).expect("restores");
        assert_eq!(restored.zones.encode_logs(), bytes);
        for index in 0..=20 {
            assert_eq!(restored.zones.zones[0].log.at(index), log.at(index));
        }
        // The same logs do not fit a world with other zones.
        let mut two = default_zip_world();
        let extra = two.zones.zones[0].config.clone();
        two.zones.add_zone(extra);
        assert!(two.zones.restore_logs(&bytes).is_err());
    }

    #[test]
    fn a_save_from_an_older_stack_exports_the_whole_current_stack() {
        // SPEC-002: the game always writes the four blocks (`SaveSystem.Start` stack); a data.bin loaded from a
        // version with fewer blocks must not be written back with the missing ones absent.
        let mut world = default_zip_world();
        let logger = world.data_logger.clone().save_state_bin();
        let tracker = world.data_logger.clone().save_tracker_bin(0, 0);
        let old = crate::data_bin::join_blocks(&[&logger, &tracker]);
        world.data_bin = old;
        world.scenario_version = "0.6.0a12".to_owned();
        let data = world.data_bin_for_save();
        let blocks = crate::data_bin::split_blocks(&data).expect("a data.bin");
        assert_eq!(blocks.len(), 4, "logger, tracker, species and zones");
        assert_eq!(blocks[crate::data_bin::LOGGER_BLOCK], logger.as_slice());
        assert_eq!(
            crate::data_bin::zone_entries(blocks[crate::data_bin::ZONE_BLOCK]).len(),
            world.zones.zones.len(),
            "every zone has its log"
        );
        // Idempotent: loading what was written and writing it again changes nothing.
        let mut again = default_zip_world();
        again.data_bin = data.clone();
        again.scenario_version = "0.6.3a3".to_owned();
        assert_eq!(again.data_bin_for_save(), data);
        // A block of the stack the core does not know (past the four it writes) is kept as loaded.
        let mut extra = default_zip_world();
        let unknown: &[u8] = &[1, 2, 3, 4, 5];
        let with_extra = [logger.as_slice(), tracker.as_slice(), &[], &[], unknown];
        extra.data_bin = crate::data_bin::join_blocks(&with_extra);
        extra.scenario_version = "0.6.0a12".to_owned();
        let kept = extra.data_bin_for_save();
        let kept_blocks = crate::data_bin::split_blocks(&kept).expect("a data.bin");
        assert_eq!(kept_blocks.len(), 5);
        assert_eq!(kept_blocks[4], unknown);
    }

    #[test]
    fn the_genes_are_logged_when_an_hour_is_full() {
        use crate::datalog::group;
        let mut world = default_zip_world();
        let _ = world.initial_seeding();
        // The 59th minute of the hour has been logged; the next one fills it.
        world.data_logger.n_minutes = 59;
        assert_eq!(world.data_logger.genes.n_data(), 0);
        let ticks = (world.settings.sim_tps * 65) as usize;
        for _ in 0..ticks {
            world.tick();
        }
        assert_eq!(
            world.data_logger.genes.n_data(),
            1,
            "one point for the hour"
        );
        assert_eq!(
            world.data_logger.save_state_bin()[4..8],
            0_i32.to_le_bytes(),
            "the minutes start over"
        );
        // Every gene's histogram counts each living bibite and egg once: the same population as the count stream logged that minute.
        let logged = world.data_logger.groups[group::COUNT].history.get(0, 0)[0];
        let point = world.data_logger.genes.get(0).expect("the newest point");
        for (gene, histogram) in point.genes.iter().enumerate() {
            let sum: u32 = histogram.data.iter().map(|n| u32::from(*n)).sum();
            assert_eq!(sum as f32, logged, "gene {gene}");
        }
        // The page's "Now" is the same distribution of the population as it is.
        let now = world.current_genes_buckets();
        let now_sum: u32 = now[0].data.iter().map(|n| u32::from(*n)).sum();
        assert_eq!(
            now_sum as usize,
            world
                .bibites
                .iter()
                .filter(|(_, record)| !record.body.dead)
                .count()
                + world.eggs.len()
        );
    }

    #[test]
    fn the_graphs_history_travels_through_data_bin() {
        use crate::datalog::group;
        let mut world = default_zip_world();
        let _ = world.initial_seeding();
        // A world that has not logged anything writes no history.
        assert!(!world.data_logger.has_history());
        // Two simulated minutes log two points of every stream.
        let ticks = (world.settings.sim_tps * 125) as usize;
        for _ in 0..ticks {
            world.tick();
        }
        assert_eq!(
            world.data_logger.groups[group::COUNT]
                .history
                .n_data_at_scale(0),
            2
        );
        // The births and deaths since the last point wait in the tracker.
        world.data_logger.hatches_since_log = 4;
        world.data_logger.deaths_since_log = 3;
        let data = world.data_bin_for_save();
        let blocks = crate::data_bin::split_blocks(&data).expect("a data.bin");
        assert_eq!(blocks.len(), 4);
        assert_ne!(
            blocks[crate::data_bin::LOGGER_BLOCK].len(),
            188,
            "more than a blank game's block"
        );

        // A world loaded from it has the same history, the same pending counts and writes the same bytes again.
        let mut loaded = default_zip_world();
        loaded.data_bin = data.clone();
        loaded.scenario_version = "0.6.3a3".to_owned();
        loaded.load_logger_blocks();
        for (index, group) in world.data_logger.groups.iter().enumerate() {
            assert_eq!(
                loaded.data_logger.groups[index].history.all_points(),
                group.history.all_points(),
                "{}",
                group.title
            );
        }
        // The progress to the next point and the minutes are the first 8 bytes of the logger block.
        assert_eq!(
            loaded.data_logger.save_state_bin()[..8],
            world.data_logger.save_state_bin()[..8]
        );
        assert_eq!(loaded.data_logger.hatches_since_log, 4);
        assert_eq!(
            loaded.data_logger.deaths_since_log, 3,
            "3 deaths since the last point"
        );
        assert_eq!(loaded.data_points()[group::BIRTH_DEATH], [4.0, 3.0]);
        assert_eq!(
            crate::data_bin::split_blocks(&loaded.data_bin_for_save()).expect("a data.bin")[..2],
            blocks[..2],
            "the history is written back as it was loaded"
        );
        // A save from before the format was changed is not read: the history stays empty.
        let mut old = default_zip_world();
        old.data_bin = data;
        old.scenario_version = "0.6.0a8".to_owned();
        old.load_logger_blocks();
        assert!(!old.data_logger.has_history());
    }

    #[test]
    fn the_point_of_one_species_is_its_sample_and_a_species_without_members_has_none() {
        use crate::brain::Brain;
        use crate::genome::Genome;
        use crate::species_log::SpeciesDataPoint;
        let mut world = default_zip_world();
        let first = spawn_test_bibite(&mut world, Vec2::new(100.0, 50.0));
        let second = spawn_test_bibite(&mut world, Vec2::new(-40.0, 10.0));
        let other = spawn_test_bibite(&mut world, Vec2::new(10.0, 10.0));
        let ours = world.species.add_template_species(
            "Zzpoint zzspecies",
            "",
            &Genome::starter(),
            &Brain::starter(),
        );
        let theirs = world.species.add_template_species(
            "Zzother zzspecies",
            "",
            &Genome::starter(),
            &Brain::starter(),
        );
        for (bibite, species) in [(first, ours), (second, ours), (other, theirs)] {
            world
                .bibites
                .get_mut(bibite)
                .expect("the bibite")
                .meta
                .species = Some(species);
        }
        let samples = world.species_samples();
        assert_eq!(samples.len(), 2);
        for (id, sample) in &samples {
            assert_eq!(world.species_point_now(*id), *sample);
        }
        // Two bibites, their mean position and a spread around it.
        let point = world.species_point_now(ours);
        assert_eq!(point.count, 2);
        assert_eq!(world.species_point_now(theirs).count, 1);
        assert!(point.avg_pos[0] > -40.0 && point.avg_pos[0] < 100.0);
        assert!(point.pos_std_dev[0] > 0.0);
        // A species without members has no point.
        assert_eq!(
            world.species_point_now(crate::ids::SpeciesId::new(99_999)),
            SpeciesDataPoint::default()
        );
    }

    #[test]
    fn the_current_data_points_follow_the_groups_and_a_death_feeds_the_age_of_death_stream() {
        use crate::datalog::group;
        let mut world = default_zip_world();
        let _ = world.initial_seeding();
        let points = world.data_points();
        assert_eq!(points.len(), world.data_logger.groups.len());
        for (point, stream) in points.iter().zip(&world.data_logger.groups) {
            assert_eq!(point.len(), stream.streams.len(), "{}", stream.title);
        }
        // Peeking logs nothing and changes nothing.
        assert_eq!(world.data_points(), points);
        assert!(
            world
                .data_logger
                .groups
                .iter()
                .all(|stream| stream.history.n_data_at_scale(0) == 0)
        );
        assert_eq!(points[group::DEATH_AGE], vec![0.0; 4], "nobody died yet");

        // A bibite that lived two hours and dies feeds the stream with its age (`BibiteDeath`).
        let bibite = spawn_test_bibite(&mut world, Vec2::new(0.0, 10.0));
        world
            .bibites
            .get_mut(bibite)
            .expect("the bibite")
            .clock
            .time_alive = 7200.0;
        assert!(world.kill_bibite(bibite));
        world.run(5);
        let dead = world.data_points()[group::DEATH_AGE].clone();
        assert!(
            dead.iter().all(|age| (age - 2.0).abs() < 0.01),
            "the only death was at 2 hours: {dead:?}"
        );
        // The births and deaths since the last log are the current value of the last group.
        let birth_death = &world.data_points()[group::BIRTH_DEATH];
        assert!(birth_death[1] >= 1.0, "{birth_death:?}");
    }

    #[test]
    fn world_default_scenario_seeds_and_ticks() {
        let mut world = default_zip_world();
        let report = world.initial_seeding();
        assert!(!report.capped);
        let seeded = world.pellets.counts().plant_count;
        assert!(seeded > 380 && seeded < 520, "seeded {seeded}");
        assert_eq!(world.pellets.len(), seeded as usize);
        assert_eq!(world.hash.len(), seeded as usize);
        assert_eq!(world.zones.zones[0].owned_pellets.len(), seeded as usize);

        // Every seeded pellet is owned by the zone and findable in the hash.
        let zone_id = world.zones.zones[0].id;
        let mut scratch = QueryScratch::with_capacity(4096);
        let result = world
            .hash
            .query_circle(Vec2::ZERO, 2100.0, ClassMask::PELLET, &mut scratch);
        assert_eq!(result.len(), seeded as usize);
        assert!(!result.truncated);
        for id in world.pellets.ids() {
            assert_eq!(world.pellets.owner_zone(id), Some(Some(zone_id)));
        }

        let before = world.pellets.counts().plant_count;
        for _ in 0..200 {
            world.tick();
        }
        assert!(world.pellets.counts().plant_count > before);
        assert_eq!(world.pellets.len(), world.hash.len());
        assert_eq!(
            world.pellets.len(),
            world.zones.zones[0].owned_pellets.len()
        );
        // Under 10 s of simulated time: no recount yet (the lag is intentional).
        assert!(world.zones.zones[0].time_since_recount < 10.0);
        assert!(world.zones.zones[0].pellet_biomass > 0.0);
        assert!(world.free_biomass() < world.total_max_biomass());
        assert_eq!(world.zone_at(Vec2::ZERO), Some(world.zones.zones[0].id));
    }

    #[test]
    fn world_spawn_change_despawn_keeps_hash_in_sync() {
        use crate::pellet::MaterialKind;
        let mut world =
            World::new_ecology(WorldBounds::new(100.0), ZoneGlobals::game_defaults(), 1);
        let id = world
            .spawn_pellet(PelletSpawn::new(
                MaterialKind::Plant,
                40.0,
                Vec2::new(5.0, 5.0),
            ))
            .expect("spawn");
        assert!(world.hash.contains(id.handle(), SpatialClass::Pellet));
        assert_eq!(world.hash.len(), 1);

        let before_radius = world.pellets.radius(id).unwrap();
        world.change_pellet_amount(id, -20.0);
        let after_radius = world.pellets.radius(id).unwrap();
        assert!(after_radius < before_radius);
        assert_eq!(
            world.hash.radius_of(id.handle(), SpatialClass::Pellet),
            Some(after_radius)
        );

        world.move_pellet(id, Vec2::new(50.0, 0.0));
        assert_eq!(
            world.hash.pos_of(id.handle(), SpatialClass::Pellet),
            Some(Vec2::new(50.0, 0.0))
        );

        world.despawn_pellet(id);
        assert!(!world.pellets.contains(id));
        assert!(!world.hash.contains(id.handle(), SpatialClass::Pellet));
        assert!(world.hash.is_empty());
    }

    #[test]
    fn world_spawn_pellet_at_zone_owner_is_recyclable() {
        use crate::pellet::MaterialKind;
        use crate::zone::{SpawnDistribution, ZoneConfig, ZoneStore};
        let bounds = WorldBounds::new(100.0);
        let globals = globals_with(ZoneGlobals::game_defaults(), |settings| {
            settings.independents.biomass_density = 0.1;
        });
        let config = zone_with(ZoneConfig::default_zone(), |zone| {
            zone.radius_is_relative = false;
            zone.radius_absolute = 10.0;
            zone.distribution = SpawnDistribution::Flat;
        });
        let zones = ZoneStore::from_configs(vec![config], bounds, globals, 1);
        let mut world = World::from_zone_store(bounds, zones, 1);
        let zone_id = world.zones.zones[0].id;
        let id = world
            .spawn_pellet(PelletSpawn {
                material: MaterialKind::Plant,
                amount: 6.0,
                pos: Vec2::ZERO,
                velocity: Vec2::ZERO,
                rotation: 0.0,
                angular_velocity: 0.0,
                owner_zone: Some(zone_id),
                held: false,
            })
            .expect("spawn");
        assert_eq!(world.zones.zones[0].owned_pellets, vec![id]);
        world.despawn_pellet(id);
        assert!(world.zones.zones[0].owned_pellets.is_empty());
    }

    /// A chunk ripped off a zone's pellet becomes a child of that zone's holder at the end of the step (`MatterPellet.RipChunkOff`).
    #[test]
    fn a_ripped_chunk_is_handed_to_the_zone_of_its_pellet() {
        use crate::pellet::MaterialKind;
        use crate::zone::{SpawnDistribution, ZoneConfig, ZoneStore};
        let bounds = WorldBounds::new(100.0);
        let globals = globals_with(ZoneGlobals::game_defaults(), |settings| {
            settings.independents.biomass_density = 0.1;
        });
        let config = zone_with(ZoneConfig::default_zone(), |zone| {
            zone.radius_is_relative = false;
            zone.radius_absolute = 10.0;
            zone.distribution = SpawnDistribution::Flat;
        });
        let zones = ZoneStore::from_configs(vec![config], bounds, globals, 1);
        let mut world = World::from_zone_store(bounds, zones, 1);
        let zone_id = world.zones.zones[0].id;
        let id = world
            .spawn_pellet(PelletSpawn {
                material: MaterialKind::Plant,
                amount: 6.0,
                pos: Vec2::ZERO,
                velocity: Vec2::ZERO,
                rotation: 0.0,
                angular_velocity: 0.0,
                owner_zone: Some(zone_id),
                held: false,
            })
            .expect("spawn");
        let mut rng = crate::rng::Rng::from_seed(3);
        let chunk = world
            .pellets
            .rip_chunk(id, 2.0, Some(Vec2::X), 0.1, &mut rng)
            .expect("rip")
            .new_pellet;
        world.tick();
        let zone = &world.zones.zones[0];
        assert!(zone.owned_pellets.contains(&chunk) && zone.chunk_pellets.contains(&chunk));
        assert!(world.pellets.take_ripped_chunks().is_empty(), "drained");
    }

    #[test]
    fn world_phero_tower_syncs_spot_and_hash() {
        use crate::math::PI;
        use crate::tools::{PheroTower, Tool};
        let mut world =
            World::new_ecology(WorldBounds::new(2000.0), ZoneGlobals::game_defaults(), 1);
        let mut tower = PheroTower::new(1, Vec2::new(10.0, 10.0));
        tower.red = 3.0;
        tower.heading = PI / 2.0;
        world.add_phero_tower(tower);
        world.step_tools(0.0);
        assert_eq!(world.pheromones.len(), 1);
        assert_eq!(world.hash.len(), 1);
        let spot = world.pheromones.ids().next().expect("spot");
        assert!(!world.pheromones.dissipates(spot).unwrap());
        assert!(world.hash.contains(spot.handle(), SpatialClass::Pheromone));

        // Non-dissipating tower spot survives many dissipation ticks.
        for _ in 0..100 {
            world.step_pheromones(1.0);
        }
        assert!(world.pheromones.contains(spot));

        // Moving the tower recreates the spot at the new position and updates
        // the spatial hash.
        let tool_id = crate::tools::ToolStore::tool_id_at(0).expect("tool id");
        let Tool::Phero(tower) = world.tools.get_mut(tool_id).unwrap() else {
            panic!("not a phero tower");
        };
        tower.base.pos = Vec2::new(100.0, 0.0);
        world.step_tools(0.0);
        assert_eq!(world.pheromones.len(), 1);
        let moved = world.pheromones.ids().next().unwrap();
        assert_ne!(moved, spot);
        assert!(!world.pheromones.contains(spot));
        assert_eq!(world.pheromones.pos(moved), Some(Vec2::new(100.0, 0.0)));
        assert_eq!(world.hash.len(), 1);
        assert!(world.hash.contains(moved.handle(), SpatialClass::Pheromone));
        assert!(!world.hash.contains(spot.handle(), SpatialClass::Pheromone));
    }

    /// `Pherosense` finds spots with `Physics2D.OverlapCircleNonAlloc`: a spot whose trigger collider (radius 0.001 for the spots bibites emit, 0.1
    /// for a tower's) touches the sense circle is sensed although its centre lies outside it.
    #[test]
    fn a_spots_collider_reaches_into_the_sense_circle() {
        use crate::tools::PheroTower;
        let mut world =
            World::new_ecology(WorldBounds::new(2000.0), ZoneGlobals::game_defaults(), 1);
        // A tower's spot at 100.05 from the sensing bibite, a bibite-emitted one at 100.0005 on the other side.
        let mut tower = PheroTower::new(1, Vec2::new(100.05, 0.0));
        tower.red = 3.0;
        world.add_phero_tower(tower);
        world.step_tools(0.0);
        let emitted = world
            .pheromones
            .emit(PheroEmission {
                pos: Vec2::new(-100.0005, 0.0),
                heading: Vec2::Y,
                strength: [1.0, 0.0, 0.0],
                dissipate: true,
                owner_tool: None,
            })
            .expect("spot");
        world.register_pheromone(emitted);
        let mut scratch = QueryScratch::default();
        let mut hits_at = |radius: f32| -> usize {
            world
                .hash
                .query_circle_unsorted(Vec2::ZERO, radius, ClassMask::PHEROMONE, &mut scratch)
                .hits
                .len()
        };
        assert_eq!(hits_at(99.9), 0, "both centres and colliders are outside");
        // The tower's collider (0.1) reaches 100.05 - 0.1 = 99.95; the emitted one (0.001) reaches 99.9995.
        assert_eq!(hits_at(99.96), 1);
        assert_eq!(hits_at(99.9996), 2);
        assert_eq!(hits_at(100.1), 2);
    }

    #[test]
    fn world_rad_dose_collection_uses_tower_cadence() {
        use crate::ids::BibiteId;
        use crate::tools::{BibiteTarget, RadTower};
        let mut world =
            World::new_ecology(WorldBounds::new(2000.0), ZoneGlobals::game_defaults(), 1);
        let mut tower = RadTower::new(1, Vec2::ZERO, 2000.0);
        tower.radius = 100.0;
        tower.count_rate = 0.01;
        world.add_rad_tower(tower);
        let target = BibiteTarget {
            id: BibiteId::from_handle(Handle::new(3, 0)),
            pos: Vec2::new(10.0, 0.0),
        };
        // 0.25 s -> not due.
        assert!(world.collect_rad_doses(0.25, [target]).is_empty());
        // Next 0.25 s -> one dose with the taper factor at d=10/100 -> 0.9.
        let doses = world.collect_rad_doses(0.25, [target]);
        assert_eq!(doses.len(), 1);
        assert!((doses[0].count - 0.01 * 0.5 * 0.9).abs() < 1e-6);
    }

    #[test]
    fn world_red_death_defaults_to_disabled() {
        let mut world =
            World::new_ecology(WorldBounds::new(2000.0), ZoneGlobals::game_defaults(), 1);
        assert!(!world.red_death().enabled);
        assert_eq!(world.red_death().safe_radius, f32::INFINITY);
        assert!(!world.step_red_death_timer(100.0));
        world.red_death_mut().set_enabled(true);
        world.red_death_mut().set_fill(0.75);
        // shade_end = 1.5*2000+1000 = 4000; safe radius = 4000*sqrt(0.25)=2000.
        assert!((world.red_death().safe_radius - 2000.0).abs() < 1e-3);
        assert!(world.step_red_death_timer(0.5));
    }

    /// A world made from settings that have the Red Death bloom on starts with it on (`RedDeathBloomManager` reads the loaded settings): a saved world with
    /// Red Death enabled hurt nothing, was not smelled and drew nothing until some setting was edited.
    #[test]
    fn a_world_made_from_settings_with_red_death_on_has_the_bloom() {
        let mut settings = default_settings();
        settings.scenario.enable_red_death = true;
        settings.scenario.red_death_fill = 0.75;
        settings.scenario.red_death_base_damages = 2.0;
        let world = World::new(settings, ScenarioData::default(), 1).expect("world");
        let bloom = world.red_death();
        assert!(bloom.enabled);
        assert!((bloom.fill - 0.75).abs() < 1e-6 && (bloom.base_damage - 2.0).abs() < 1e-6);
        assert!(
            bloom.safe_radius.is_finite()
                && (bloom.safe_radius - bloom.shade_end * 0.5).abs() < 1e-3
        );
        // Switched off in the settings, it stays off.
        let off = World::new(default_settings(), ScenarioData::default(), 1).expect("world");
        assert!(!off.red_death().enabled && off.red_death().safe_radius == f32::INFINITY);
    }

    // ----- World::new / ScenarioData -----

    fn default_settings() -> SimSettings {
        SimSettings::game_defaults()
    }

    #[test]
    fn new_world_from_defaults_is_empty_and_settings_driven() {
        use crate::body::BibiteStore;
        let settings = default_settings();
        let world = World::new(settings.clone(), ScenarioData::default(), 42).expect("world");
        assert_eq!(world.settings, settings);
        assert_eq!(world.clock.tps(), settings.sim_tps);
        assert_eq!(world.clock.dt(), settings.fixed_dt());
        assert_eq!(world.decay_tps, settings.decay_tps);
        assert_eq!(
            world.bounds.sim_size(),
            settings.independents.simulation_size
        );
        assert!(world.zones.zones.is_empty());
        assert!(world.pellets.is_empty());
        assert!(world.pheromones.is_empty());
        assert_eq!(world.bibites.len(), 0);
        assert_eq!(world.eggs.len(), 0);
        assert_eq!(world.species.species_count(), 0);
        assert_eq!(world.tools.len(), 0);
        assert_eq!(world.bibites.settings(), &settings);
        assert_eq!(BibiteStore::new().len(), 0);
        // Scenario metadata defaults are empty.
        assert!(world.scenario_name.is_empty());
        assert!(world.scenario_version.is_empty());
        assert!(world.tags.is_empty());
        assert!(world.bibite_spawns.is_empty());
    }

    #[test]
    fn new_world_applies_material_settings() {
        let mut settings = default_settings();
        settings.materials.meat.energy_density = 12.5;
        let world = World::new(settings, ScenarioData::default(), 1).expect("world");
        let meat = world
            .pellets
            .materials()
            .get(crate::pellet::MaterialKind::Meat);
        assert_eq!(meat.energy_density, 12.5);
        assert!(meat.decay);
        assert_eq!(meat.fresh_time, 2000.0);
        assert_eq!(world.settings.materials.meat.energy_density, 12.5);
    }

    // ----- Live edits of a material's decay settings (`SettingsUpdater`) -----

    /// Settings with plant decay `on`, quick and strong enough to show in a few seconds of game time: fresh for 1 s, then 5 u2/s.
    fn plant_decay_settings(on: bool) -> SimSettings {
        let mut settings = default_settings();
        settings.materials.plant.decay = on;
        settings.materials.plant.fresh_time = 1.0;
        settings.materials.plant.decay_rate = 5.0;
        settings
    }

    /// Ticks the world for `seconds` of game time.
    fn tick_for(world: &mut World, seconds: f32) {
        let ticks = (seconds / world.clock.dt()).ceil() as usize;
        for _ in 0..ticks {
            world.tick();
        }
    }

    #[test]
    fn plants_rot_in_a_world_that_starts_with_plant_decay_on() {
        let mut world =
            World::new(plant_decay_settings(true), ScenarioData::default(), 1).expect("world");
        let id = world
            .spawn_pellet_with_amount(
                crate::pellet::MaterialKind::Plant,
                Vec2::new(10.0, 10.0),
                20.0,
            )
            .expect("pellet");
        assert!(world.pellets.is_decaying(id));
        tick_for(&mut world, 30.0);
        assert!(
            !world.pellets.contains(id),
            "20 u2 at 5 u2/s after 1 s are gone in 30 s"
        );
        assert!(world.accounting.decayed_plant_energy > 0.0);
    }

    #[test]
    fn switching_plant_decay_on_while_the_world_runs_makes_the_plants_already_there_rot() {
        // `SettingsUpdater.UpdateDecay`: the toggle registers EVERY pellet of the material with the decay processor, fresh timer from the
        // material (not only the ones spawned afterwards).
        let mut world =
            World::new(plant_decay_settings(false), ScenarioData::default(), 1).expect("world");
        let id = world
            .spawn_pellet_with_amount(
                crate::pellet::MaterialKind::Plant,
                Vec2::new(10.0, 10.0),
                20.0,
            )
            .expect("pellet");
        assert!(!world.pellets.is_decaying(id));
        tick_for(&mut world, 30.0);
        assert!(
            world.pellets.contains(id),
            "no decay yet: the plant is still there"
        );
        world
            .apply_settings(plant_decay_settings(true))
            .expect("settings");
        assert!(
            world.pellets.is_decaying(id),
            "the toggle registered the existing plant"
        );
        assert!((world.pellets.fresh_time_remaining(id).expect("pellet") - 1.0).abs() < 1e-4);
        assert_eq!(world.pellets.rot_amount(id), Some(0.0));
        tick_for(&mut world, 30.0);
        assert!(
            !world.pellets.contains(id),
            "the plant that was there before the toggle rotted away"
        );
    }

    #[test]
    fn switching_plant_decay_off_stops_the_rot_of_the_plants_already_there() {
        let mut world =
            World::new(plant_decay_settings(true), ScenarioData::default(), 1).expect("world");
        let id = world
            .spawn_pellet_with_amount(
                crate::pellet::MaterialKind::Plant,
                Vec2::new(10.0, 10.0),
                20.0,
            )
            .expect("pellet");
        tick_for(&mut world, 2.0);
        world
            .apply_settings(plant_decay_settings(false))
            .expect("settings");
        assert!(!world.pellets.is_decaying(id));
        let amount = world.pellets.amount(id).expect("pellet");
        tick_for(&mut world, 30.0);
        assert_eq!(
            world.pellets.amount(id),
            Some(amount),
            "a plant that does not decay keeps its amount"
        );
        // Switching it on again starts the fresh timer over (`TryAddUnique`).
        world
            .apply_settings(plant_decay_settings(true))
            .expect("settings");
        assert!((world.pellets.fresh_time_remaining(id).expect("pellet") - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_new_freshness_time_moves_the_fresh_timers_of_the_decaying_plants_by_the_difference() {
        let mut settings = plant_decay_settings(true);
        settings.materials.plant.fresh_time = 1000.0;
        let mut world = World::new(settings.clone(), ScenarioData::default(), 1).expect("world");
        let id = world
            .spawn_pellet_with_amount(
                crate::pellet::MaterialKind::Plant,
                Vec2::new(10.0, 10.0),
                20.0,
            )
            .expect("pellet");
        let meat = world
            .spawn_pellet_with_amount(
                crate::pellet::MaterialKind::Meat,
                Vec2::new(-10.0, 10.0),
                20.0,
            )
            .expect("pellet");
        let meat_fresh = world.pellets.fresh_time_remaining(meat).expect("pellet");
        // `UpdateFreshValueDifference` (new - old) then `UpdateDecayParameters`: every decaying pellet of the material gets the difference.
        settings.materials.plant.fresh_time = 400.0;
        world.apply_settings(settings.clone()).expect("settings");
        assert!((world.pellets.fresh_time_remaining(id).expect("pellet") - 400.0).abs() < 1e-3);
        assert_eq!(
            world.pellets.fresh_time_remaining(meat),
            Some(meat_fresh),
            "the other material is not touched"
        );
        // The decay rate's own handler runs `UpdateDecayParameters` with the LAST difference again (the game's quirk: `freshValueDifference`
        // is a field that stays): -600 once more.
        settings.materials.plant.decay_rate = 6.0;
        world.apply_settings(settings).expect("settings");
        assert!((world.pellets.fresh_time_remaining(id).expect("pellet") - (-200.0)).abs() < 1e-3);
    }

    #[test]
    fn an_edit_that_leaves_the_decay_settings_alone_does_not_touch_the_pellets() {
        let mut world =
            World::new(plant_decay_settings(true), ScenarioData::default(), 1).expect("world");
        let id = world
            .spawn_pellet_with_amount(
                crate::pellet::MaterialKind::Plant,
                Vec2::new(10.0, 10.0),
                20.0,
            )
            .expect("pellet");
        tick_for(&mut world, 2.0);
        let (fresh, rot) = (
            world.pellets.fresh_time_remaining(id),
            world.pellets.rot_amount(id),
        );
        let mut settings = plant_decay_settings(true);
        settings.materials.plant.energy_density = 6.0;
        world.apply_settings(settings).expect("settings");
        assert_eq!(
            (
                world.pellets.fresh_time_remaining(id),
                world.pellets.rot_amount(id)
            ),
            (fresh, rot)
        );
        assert!(world.pellets.is_decaying(id));
    }

    #[test]
    fn new_world_builds_zones_pellets_and_tools() {
        use crate::pellet::MaterialKind;
        use crate::settings::{ZoneGroupSettings, ZoneSettings};
        use crate::tools::{ColorKiller, PheroTower, RadTower};

        let mut zone = ZoneSettings::game_defaults();
        zone.name = "explicit".to_owned();
        zone.zone_id = Some(1);
        zone.pos_x = 0.25;
        zone.pos_y = -0.25;
        let scenario = ScenarioData {
            name: "scenario".to_owned(),
            version: "1.2.3".to_owned(),
            zones: vec![zone],
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            bibite_spawns: vec![crate::settings::BibiteSpawn::game_defaults()],
            initial_pellets: vec![PelletSpawn::new(
                MaterialKind::Plant,
                20.0,
                Vec2::new(100.0, 0.0),
            )],
            rad_towers: vec![RadTower::new(1, Vec2::ZERO, 2000.0)],
            phero_towers: vec![PheroTower::new(2, Vec2::new(10.0, 0.0))],
            color_killers: vec![ColorKiller::new(3, Vec2::new(-10.0, 0.0))],
            settings_changers: Vec::new(),
            challenge: None,
            tags: vec!["tag".to_owned()],
        };
        let world = World::new(default_settings(), scenario, 7).expect("world");
        // One explicit zone + the default group's generated zones.
        assert_eq!(world.zones.zones.len(), 1 + 10);
        assert_eq!(world.zones.zones[0].config.name, "explicit");
        assert_eq!(world.zones.zones[1].config.name, "_0");
        assert_eq!(world.pellets.len(), 1);
        assert_eq!(world.hash.len(), 1);
        assert_eq!(world.tools.len(), 3);
        assert_eq!(world.scenario_name, "scenario");
        assert_eq!(world.scenario_version, "1.2.3");
        assert_eq!(world.tags, vec!["tag".to_owned()]);
        assert_eq!(world.bibite_spawns.len(), 1);
    }

    #[test]
    fn new_world_seed_is_deterministic() {
        use crate::settings::ZoneGroupSettings;
        let scenario = || ScenarioData {
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            ..ScenarioData::default()
        };
        let a = World::new(default_settings(), scenario(), 99).expect("a");
        let b = World::new(default_settings(), scenario(), 99).expect("b");
        let c = World::new(default_settings(), scenario(), 100).expect("c");
        assert_eq!(a.zones.zones.len(), b.zones.zones.len());
        for (za, zb) in a.zones.zones.iter().zip(&b.zones.zones) {
            assert_eq!(za.pos, zb.pos);
            assert_eq!(za.config.name, zb.config.name);
            assert_eq!(za.id, zb.id);
        }
        assert!(
            a.zones
                .zones
                .iter()
                .zip(&c.zones.zones)
                .any(|(za, zc)| za.pos != zc.pos)
        );
    }

    #[test]
    fn new_world_seed_scenario_seeds_pellets_when_configured() {
        use crate::settings::{ZoneGroupSettings, ZoneSettings};
        let mut zone = ZoneSettings::game_defaults();
        zone.name = "seed".to_owned();
        zone.fertility = 1.0;
        let scenario = ScenarioData {
            zones: vec![zone],
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            ..ScenarioData::default()
        };
        let mut world = World::new(default_settings(), scenario, 3).expect("world");
        let before = world.pellets.len();
        let report = world.seed_scenario_world().expect("seeded");
        assert_eq!(report.spawned as usize, world.pellets.len() - before);
        assert!(report.spawned > 0);
        // Second call refuses: already-seeded world is the caller's decision, but
        // the settings gate is still open, so it seeds again (documented).
        assert!(world.seed_scenario_world().is_some());
    }

    #[test]
    fn seed_scenario_world_respects_disabled_initial_seeding() {
        let mut settings = default_settings();
        settings.scenario.initial_seeding = 0.0;
        let mut world =
            World::new(settings, ScenarioData::with_default_zone_group(), 3).expect("world");
        assert!(world.seed_scenario_world().is_none());
        assert!(world.pellets.is_empty());
    }

    #[test]
    fn new_world_rejects_invalid_settings() {
        let mut settings = default_settings();
        settings.sim_tps = 0;
        assert!(matches!(
            World::new(settings, ScenarioData::default(), 1),
            Err(crate::error::Error::InvalidData(_))
        ));
    }

    #[test]
    fn new_world_rejects_invalid_scenario_rows() {
        use crate::settings::BibiteSpawn;
        let mut scenario = ScenarioData::default();
        scenario.initial_pellets.push(PelletSpawn::new(
            crate::pellet::MaterialKind::Plant,
            0.0,
            Vec2::ZERO,
        ));
        assert!(matches!(
            World::new(default_settings(), scenario, 1),
            Err(Error::InvalidData(_))
        ));

        let mut scenario = ScenarioData {
            bibite_spawns: vec![BibiteSpawn::game_defaults()],
            ..ScenarioData::default()
        };
        scenario.bibite_spawns[0].minimum = -1;
        assert!(matches!(
            World::new(default_settings(), scenario, 1),
            Err(Error::InvalidData(_))
        ));

        let mut scenario = ScenarioData::default();
        let mut killer = crate::tools::ColorKiller::new(1, Vec2::ZERO);
        killer.period = 0.0;
        scenario.color_killers.push(killer);
        assert!(matches!(
            World::new(default_settings(), scenario, 1),
            Err(Error::InvalidData(_))
        ));
    }

    // ----- W4a: full tick pipeline / stats / determinism -----

    fn spawn_test_bibite(world: &mut World, pos: Vec2) -> BibiteId {
        use crate::body::{BibiteSpawn, SpawnVitals};
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut spawn =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = pos;
        let id = world.bibites.spawn(spawn).expect("spawn bibite");
        world.register_bibite(id);
        id
    }

    fn scenario_with_zone_group() -> ScenarioData {
        use crate::settings::ZoneGroupSettings;
        ScenarioData {
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            ..ScenarioData::default()
        }
    }

    #[test]
    fn settings_animator_applies_scenario_and_zone_settings() {
        use crate::settings::{SettingBase, SettingsChanger, SplinePoint, ZoneSettings};
        let mut zone = ZoneSettings::game_defaults();
        zone.name = "animated".to_owned();
        zone.pos_x = 0.1;
        zone.fertility = 1.0;
        let changer = SettingsChanger {
            name: "anim".to_owned(),
            settings_bases: vec![
                SettingBase {
                    key: "pelletEnergy".to_owned(),
                    base: 200.0,
                },
                SettingBase {
                    key: "Zone(0).fertility".to_owned(),
                    base: 1.0,
                },
            ],
            points: vec![SplinePoint::new(0.0, 1.0), SplinePoint::new(10.0, 3.0)],
            repeat: false,
            start: 0.0,
        };
        let scenario = ScenarioData {
            zones: vec![zone],
            settings_changers: vec![changer],
            ..ScenarioData::default()
        };
        let mut world = World::new(default_settings(), scenario, 41).expect("world");
        assert_eq!(world.settings.scenario.pellet_energy, 200.0);
        world.run(30); // 1.0 s -> factor 1.2
        assert!((world.settings.scenario.pellet_energy - 240.0).abs() < 1e-2);
        assert!((world.zones.zones[0].config.fertility - 1.2).abs() < 1e-4);
        // Run past the spline's end: the last written factor is near 3.0 (the
        // manager may stop one 0.1 s step before/after the exact end).
        world.run(300);
        assert!(world.settings.scenario.pellet_energy > 590.0);
        assert!(world.settings.scenario.pellet_energy <= 600.0);
        assert!(world.zones.zones[0].config.fertility > 2.95);
    }

    #[test]
    fn settings_animator_start_delay_and_repeat_wrap() {
        use crate::settings::{SettingBase, SettingsChanger, SplinePoint};
        let changer = SettingsChanger {
            name: "delayed".to_owned(),
            settings_bases: vec![SettingBase {
                key: "pelletEnergy".to_owned(),
                base: 100.0,
            }],
            points: vec![SplinePoint::new(0.0, 1.0), SplinePoint::new(1.0, 2.0)],
            repeat: true,
            start: 1.0,
        };
        let mut world = World::new(
            default_settings(),
            ScenarioData {
                settings_changers: vec![changer],
                ..ScenarioData::default()
            },
            43,
        )
        .expect("world");
        // Before the start gate no writes.
        world.run(15); // 0.5 s
        assert_eq!(world.settings.scenario.pellet_energy, 200.0);
        world.run(30); // 1.5 s -> time-start = 0.5 -> factor 1.5
        assert!((world.settings.scenario.pellet_energy - 150.0).abs() < 1e-2);
        // Repeat: 2.0 s later wraps (period 1 s) back to factor 1.0 at the
        // wrapped x = 0.
        world.run(60); // total 3.5 s -> time-start = 2.5 -> wrap 0.5 -> 1.5
        assert!((world.settings.scenario.pellet_energy - 150.0).abs() < 1.0);
    }

    /// A negative `start` is a phase shift, not an error (`SettingsChanger.Update` only holds the animator back while `time - start` is below zero): the
    /// published scenario "Seasonal Desert v3" starts its winter animators at -43,200 and its world refused to build (the tester's Start returned to the menu).
    #[test]
    fn a_negative_animator_start_has_the_curve_already_under_way() {
        use crate::settings::{SettingBase, SettingsChanger, SplinePoint};
        let changer = SettingsChanger {
            name: "shifted".to_owned(),
            settings_bases: vec![SettingBase {
                key: "pelletEnergy".to_owned(),
                base: 100.0,
            }],
            points: vec![SplinePoint::new(0.0, 1.0), SplinePoint::new(2.0, 3.0)],
            repeat: false,
            start: -1.0,
        };
        let mut world = World::new(
            default_settings(),
            ScenarioData {
                settings_changers: vec![changer],
                ..ScenarioData::default()
            },
            44,
        )
        .expect("a negative start is a valid animator");
        world.run(15); // 0.5 s: the curve is 1.5 s along -> factor 2.5
        let energy = world.settings.scenario.pellet_energy;
        assert!((230.0..=255.0).contains(&energy), "{energy}");
    }

    #[test]
    fn full_tick_empty_world_is_stable_and_samples_schema() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 5).expect("world");
        world.run(60);
        assert_eq!(world.clock.tick(), 60);
        let sample = world.sample_stats();
        assert_eq!(sample.tick, 60);
        assert!((sample.t - 2.0).abs() < 1e-5);
        assert_eq!(sample.counts.bibites, 0);
        assert_eq!(sample.counts.eggs, 0);
        assert_eq!(sample.counts.corpses, 0);
        assert_eq!(sample.pellets.plant_n, 0);
        assert_eq!(sample.genes.mean.len(), crate::genome::N_GENES);
        assert_eq!(sample.behavior.outputs.len(), crate::brain::N_OUTPUTS);
        assert_eq!(sample.species.n, 0);
        assert!(sample.metrics.is_empty());
        // Stats reset the since-sample lifecycle counters.
        let next = world.sample_stats();
        assert_eq!(next.lifecycle.births, 0);
        assert_eq!(next.lifecycle.deaths, 0);
    }

    #[test]
    fn full_tick_deterministic_repeat_run() {
        let run = |seed: u64| {
            let mut world =
                World::new(default_settings(), scenario_with_zone_group(), seed).expect("world");
            world.seed_scenario_world();
            spawn_test_bibite(&mut world, Vec2::new(100.0, 100.0));
            spawn_test_bibite(&mut world, Vec2::new(-100.0, 50.0));
            world.run(300);
            let sample = world.sample_stats();
            (
                crate::sim::sample_fingerprint(&sample),
                crate::sim::state_fingerprint(&world),
            )
        };
        let a = run(1234);
        let b = run(1234);
        assert_eq!(a, b, "same settings/scenario/seed must be bit-identical");
        let c = run(99);
        assert_ne!(
            a.1, c.1,
            "a different seed should produce a different world trajectory"
        );
    }

    /// A bibite's spatial-hash entry follows the bibite (the others find it where it is, not where it was spawned or loaded).
    #[test]
    fn the_bibites_hash_entries_follow_the_bibites() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 7).expect("world");
        world.seed_scenario_world();
        let ids = [
            spawn_test_bibite(&mut world, Vec2::new(100.0, 100.0)),
            spawn_test_bibite(&mut world, Vec2::new(-100.0, 50.0)),
        ];
        let start: Vec<Vec2> = ids
            .iter()
            .map(|id| world.bibites.motion(*id).expect("bibite").pos)
            .collect();
        world.run(400);
        let mut moved = 0.0_f32;
        for (id, from) in ids.iter().zip(&start) {
            let Some(motion) = world.bibites.motion(*id) else {
                continue;
            };
            moved = moved.max((motion.pos - *from).length());
            let entry = world
                .hash
                .pos_of(id.handle(), SpatialClass::Bibite)
                .expect("an entry");
            // (The entries are refreshed when the senses are due, a few ticks apart.)
            assert!(
                (entry - motion.pos).length() < 60.0,
                "entry {entry:?} but the bibite is at {:?}",
                motion.pos
            );
        }
        assert!(moved > 200.0, "the bibites moved ({moved})");
    }

    #[test]
    fn full_tick_multi_system_smoke() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 7).expect("world");
        world.seed_scenario_world();
        assert!(
            !world.pellets.is_empty(),
            "initial seeding should spawn plants"
        );
        let a = spawn_test_bibite(&mut world, Vec2::new(50.0, 50.0));
        let b = spawn_test_bibite(&mut world, Vec2::new(80.0, 50.0));
        let start_energy: f32 = [a, b]
            .iter()
            .filter_map(|id| world.bibites.get(*id).map(|r| r.body.energy.amount))
            .sum();
        world.run(600);
        let sample = world.sample_stats();
        assert!(sample.counts.bibites <= 2);
        assert!(sample.pellets.plant_n > 0, "zones keep producing plants");
        assert!(sample.vitals.energy_mean.is_finite());
        assert!(sample.genes.mean.iter().all(|value| value.is_finite()));
        assert!(
            sample
                .behavior
                .outputs
                .iter()
                .all(|value| value.is_finite())
        );
        assert!(sample.pellets.plant_biomass.is_finite());
        assert!(sample.vitals.energy_mean >= 0.0 && start_energy >= 0.0);
        // Every live entity has a spatial-hash entry after reconciliation.
        for id in world.bibites.ids() {
            assert!(world.hash.contains(id.handle(), SpatialClass::Bibite));
        }
        for id in world.pellets.ids() {
            assert!(world.hash.contains(id.handle(), SpatialClass::Pellet));
        }
        // No NaN in any live bibite's core state.
        for (_, record, motion) in world.bibites.iter_with_motion() {
            assert!(motion.pos.is_finite());
            assert!(motion.vel.is_finite());
            assert!(record.body.energy.amount.is_finite());
            assert!(record.body.health.amount.is_finite());
        }
    }

    #[test]
    fn sensing_prefilter_includes_bibites_whose_brain_senses_pheromones() {
        use crate::body::{BibiteSpawn, SpawnVitals};
        use crate::brain::{Brain, FIRST_OUTPUT, Input, Output, SynapseRecord};
        use crate::genome::{Genome, GenomeMeta};
        let mut world = World::new(default_settings(), ScenarioData::default(), 5).expect("world");
        let starter = Brain::starter();
        let nodes = starter.to_node_records();
        let mut synapses = starter.to_synapse_records();
        synapses.push(SynapseRecord {
            innovation: 10,
            node_in: Input::PheroSense1.index() as u32,
            node_out: (FIRST_OUTPUT + Output::Accelerate.index()) as u32,
            weight: 1.0,
            enabled: true,
        });
        let sniffer = Brain::from_template_records(&nodes, &synapses, 0.5).expect("a valid brain");
        assert!(sniffer.needs_pheromone_sensing());
        for (index, brain) in [starter, sniffer.clone(), sniffer].into_iter().enumerate() {
            let mut spawn = BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), brain);
            spawn.vitals = SpawnVitals::Adult;
            spawn.pos = Vec2::new(10.0 * index as f32, 10.0);
            let id = world.bibites.spawn(spawn).expect("spawn bibite");
            world.register_bibite(id);
        }
        // `step_sensing` compares its prefilter with the plain scan on every tick of a test build; on the brain ticks where
        // neither the vision lookup nor the sense is due, only the pheromone bit puts a bibite in the list.
        world.run(60);
    }

    #[test]
    fn a_rad_bibite_marks_the_bibites_inside_its_zone() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 5).expect("world");
        let carrier = spawn_test_bibite(&mut world, Vec2::new(10.0, 10.0));
        let near = spawn_test_bibite(&mut world, Vec2::new(60.0, 10.0));
        let far = spawn_test_bibite(&mut world, Vec2::new(700.0, 700.0));
        world.bibites.get_mut(carrier).expect("carrier").meta.is_rad = true;
        world.run(3);
        assert!(world.bibites.get(near).expect("near").rad_zone);
        assert!(!world.bibites.get(far).expect("far").rad_zone);
        assert!(!world.bibites.get(carrier).expect("carrier").rad_zone);
    }

    #[test]
    fn full_tick_egg_hatches_into_bibite() {
        use crate::body::EggSpawn;
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world = World::new(default_settings(), ScenarioData::default(), 11).expect("world");
        let genome = Genome::starter();
        let brain = Brain::starter();
        let egg = world.eggs.spawn(EggSpawn {
            pos: Vec2::new(25.0, 25.0),
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome,
            meta: GenomeMeta::default(),
            brain,
            energy: 50.0,
            hatch_time: 0.1,
            total_required_energy: 1.0,
            birth_orientation: -Vec2::Y,
        });
        world.sync_egg_hash();
        assert!(world.hash.contains(egg.handle(), SpatialClass::Egg));
        world.run(10);
        assert_eq!(world.eggs.len(), 0);
        assert_eq!(world.bibites.len(), 1);
        assert!(!world.hash.contains(egg.handle(), SpatialClass::Egg));
        let child = world.bibites.ids().next().expect("child");
        assert!(world.hash.contains(child.handle(), SpatialClass::Bibite));
    }

    #[test]
    fn census_and_cull_removes_out_of_bounds_pellets() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 3).expect("world");
        let pellet = world.pellets.spawn(crate::pellet::PelletSpawn::new(
            crate::pellet::MaterialKind::Plant,
            10.0,
            Vec2::new(9000.0, 0.0),
        ));
        world.sync_pellet_hash();
        assert!(world.hash.contains(pellet.handle(), SpatialClass::Pellet));
        let culled = world.census_and_cull();
        assert_eq!(culled, 1);
        assert!(world.conservation_totals().culled_plant_energy > 0.0);
        assert!(!world.pellets.contains(pellet));
        assert!(!world.hash.contains(pellet.handle(), SpatialClass::Pellet));
    }

    #[test]
    fn full_tick_rad_tower_mutates_bibite() {
        use crate::tools::RadTower;
        let mut world = World::new(default_settings(), ScenarioData::default(), 13).expect("world");
        let id = spawn_test_bibite(&mut world, Vec2::ZERO);
        let mut tower = RadTower::new(1, Vec2::ZERO, 2000.0);
        tower.radius = 100.0;
        tower.count_rate = 1.0;
        tower.intensity_rate = 1.0;
        world.add_rad_tower(tower);
        world.run(40);
        let record = world.bibites.get(id).expect("bibite still alive");
        assert!(record.mutation_factor.probability_increase > 0.0);
        assert!(record.mutation_factor.intensity_increase > 0.0);
    }

    #[test]
    fn full_tick_color_killer_kills_matching_victim() {
        use crate::tools::ColorKiller;
        let mut world = World::new(default_settings(), ScenarioData::default(), 17).expect("world");
        let mut killer = ColorKiller::new(1, Vec2::ZERO);
        killer.hue = 0.0; // keep red band; kills non-red
        killer.tolerance = 0.1;
        killer.radius = 2000.0;
        killer.period = 0.1;
        world.add_color_killer(killer);
        let red = spawn_test_bibite(&mut world, Vec2::new(0.0, 10.0));
        {
            // Make it red so the killer spares it.
            let record = world.bibites.get_mut(red).unwrap();
            record.genome.set_gene(Gene::ColorR, 1.0);
            record.genome.set_gene(Gene::ColorG, 0.0);
            record.genome.set_gene(Gene::ColorB, 0.0);
            record.color = [1.0, 0.0, 0.0];
        }
        let blue = spawn_test_bibite(&mut world, Vec2::new(0.0, 20.0));
        {
            let record = world.bibites.get_mut(blue).unwrap();
            record.genome.set_gene(Gene::ColorR, 0.0);
            record.genome.set_gene(Gene::ColorG, 0.0);
            record.genome.set_gene(Gene::ColorB, 1.0);
            record.color = [0.0, 0.0, 1.0];
        }
        world.run(30);
        assert!(
            world
                .bibites
                .get(red)
                .is_some_and(|record| !record.body.dead),
            "red bibite should be inside the tolerance band"
        );
        assert!(
            world
                .bibites
                .get(blue)
                .is_none_or(|record| record.body.dead),
            "blue bibite should have been killed"
        );
        assert!(world.stats.deaths_total >= 1);
    }

    /// `OverlapCircleNonAlloc` finds colliders, not centres (`ColorKiller.cs:80`): a bibite whose body touches the circle while its
    /// centre is outside it is a victim; one the circle does not reach is spared.
    #[test]
    fn color_killer_reaches_a_bibite_whose_collider_touches_but_whose_centre_is_outside() {
        use crate::tools::ColorKiller;
        let centre_distance = 300.0;
        let killed_with_radius = |radius_of: &dyn Fn(f32) -> f32| {
            let mut world =
                World::new(default_settings(), ScenarioData::default(), 17).expect("world");
            let blue = spawn_test_bibite(&mut world, Vec2::new(0.0, centre_distance));
            let length = {
                let record = world.bibites.get_mut(blue).unwrap();
                record.genome.set_gene(Gene::ColorR, 0.0);
                record.genome.set_gene(Gene::ColorG, 0.0);
                record.genome.set_gene(Gene::ColorB, 1.0);
                record.color = [0.0, 0.0, 1.0];
                record.body.geometry.body_length
            };
            let radius = radius_of(length);
            let mut killer = ColorKiller::new(1, Vec2::ZERO);
            killer.hue = 0.0;
            killer.tolerance = 0.1;
            killer.radius = radius;
            killer.period = 0.1;
            world.add_color_killer(killer);
            let touches = world
                .bibites
                .get_with_motion(blue)
                .map(|(record, motion)| record.touches_circle(motion, Vec2::ZERO, radius))
                .unwrap();
            world.step_tools(0.1);
            world.run(3);
            let dead = world
                .bibites
                .get(blue)
                .is_none_or(|record| record.body.dead || record.body.dying);
            (touches, dead)
        };
        let (touches, dead) = killed_with_radius(&|length| centre_distance - 0.25 * length);
        assert!(touches, "the circle reaches the body's collider");
        assert!(dead, "a collider inside the circle is a victim");
        let (touches, dead) = killed_with_radius(&|length| centre_distance - 3.0 * length);
        assert!(!touches, "the circle stops short of the body");
        assert!(!dead, "no contact, no victim");
    }

    /// SPEC-022 stage 2 (CORE-P1-3): with corpses on, a corpse keeps its collider and `GetBodyColor` reads only the genes, so the
    /// killer scans it and the (no-op) kill still counts; with corpses off nothing dead is scanned.
    #[test]
    fn color_killer_scans_a_corpse_only_while_corpses_are_enabled() {
        use crate::tools::ColorKiller;
        let scanned_corpse = |corpses_enabled: bool| {
            let mut settings = default_settings();
            settings.scenario.corpses_enabled = corpses_enabled;
            let mut world = World::new(settings, ScenarioData::default(), 29).expect("world");
            let victim = spawn_test_bibite(&mut world, Vec2::new(0.0, 10.0));
            {
                let record = world.bibites.get_mut(victim).unwrap();
                record.genome.set_gene(Gene::ColorR, 0.0);
                record.genome.set_gene(Gene::ColorG, 0.0);
                record.genome.set_gene(Gene::ColorB, 1.0);
                record.color = [0.0, 0.0, 1.0];
            }
            world.bibites.kill(victim, DeathCause::Hazard);
            world.run(2);
            let is_corpse = world.bibites.view(victim).is_some_and(|view| view.dead);
            let mut killer = ColorKiller::new(1, Vec2::ZERO);
            killer.hue = 0.0;
            killer.tolerance = 0.1;
            killer.radius = 2000.0;
            killer.period = 0.1;
            world.add_color_killer(killer);
            let deaths = world.stats.deaths_total;
            world.step_tools(0.1);
            world.run(2);
            let scanned = world
                .color_candidates
                .iter()
                .any(|candidate| candidate.id == victim);
            (is_corpse, scanned, world.stats.deaths_total == deaths)
        };
        let (is_corpse, scanned, no_new_death) = scanned_corpse(true);
        assert!(is_corpse, "with corpses on the body stays as a corpse");
        assert!(scanned, "a corpse is a candidate for the killer");
        assert!(no_new_death, "killing a corpse is no new death");
        let (is_corpse, scanned, _) = scanned_corpse(false);
        assert!(!is_corpse, "with corpses off the body bursts into meat");
        assert!(!scanned, "nothing dead is scanned");
    }

    /// `OnDeathStatusChange` lays the completed eggs of the womb inside `Die` (`BibiteBody.cs:788-798`); with corpses on the dead body lays
    /// them on its first turn.
    #[test]
    fn a_dying_body_lays_its_completed_eggs_with_corpses_on() {
        assert_eq!(eggs_laid_by_a_body_that_dies(true), 2);
    }

    /// With corpses off the game lays the eggs before the body bursts into meat (`Die` fires the event before `ExplodeToMeat`); `die_now`
    /// lays them before it removes the record (SPEC-022 stage 2b).
    #[test]
    fn a_dying_body_lays_its_completed_eggs_with_corpses_off() {
        assert_eq!(eggs_laid_by_a_body_that_dies(false), 2);
    }

    fn eggs_laid_by_a_body_that_dies(corpses_enabled: bool) -> usize {
        let mut settings = default_settings();
        settings.scenario.corpses_enabled = corpses_enabled;
        let mut world = World::new(settings, ScenarioData::default(), 31).expect("world");
        let id = spawn_test_bibite(&mut world, Vec2::new(0.0, 10.0));
        {
            let record = world.bibites.get_mut(id).unwrap();
            record.egg_layer.is_mature = true;
            record.egg_layer.capacity = record.egg_layer.capacity.max(2);
            record.egg_layer.progress = 2.0;
        }
        assert!(world.kill_bibite(id));
        world.run(3);
        world.eggs.ids().count()
    }

    /// SPEC-022 stage 2 (CORE-P1-3): `RadioArea` keeps every collider in its circle and doses their genes (`RadioArea.cs:31-72`), dead
    /// bodies included; with corpses off nothing dead is left to dose.
    #[test]
    fn a_rad_tower_doses_a_corpse_only_while_corpses_are_enabled() {
        use crate::tools::RadTower;
        let dose_of_a_corpse = |corpses_enabled: bool| {
            let mut settings = default_settings();
            settings.scenario.corpses_enabled = corpses_enabled;
            let mut world = World::new(settings, ScenarioData::default(), 37).expect("world");
            let id = spawn_test_bibite(&mut world, Vec2::ZERO);
            assert!(world.kill_bibite(id));
            world.run(2);
            let corpse = world.bibites.get(id).is_some_and(|record| record.body.dead);
            let mut tower = RadTower::new(1, Vec2::ZERO, 2000.0);
            tower.radius = 100.0;
            tower.count_rate = 1.0;
            tower.intensity_rate = 1.0;
            world.add_rad_tower(tower);
            world.run(40);
            let dose = world
                .bibites
                .get(id)
                .map_or(0.0, |record| record.mutation_factor.probability_increase);
            (corpse, dose)
        };
        let (corpse, dose) = dose_of_a_corpse(true);
        assert!(corpse, "with corpses on the body stays as a corpse");
        assert!(dose > 0.0, "the corpse's genes are dosed");
        let (corpse, dose) = dose_of_a_corpse(false);
        assert!(!corpse, "with corpses off the body is gone");
        assert_eq!(dose, 0.0);
    }

    #[test]
    fn color_killer_candidates_carry_the_games_body_colour_not_the_raw_pigment_genes() {
        use crate::tools::ColorKiller;
        let mut world = World::new(default_settings(), ScenarioData::default(), 23).expect("world");
        let mut killer = ColorKiller::new(1, Vec2::ZERO);
        killer.radius = 2000.0;
        killer.period = 1000.0; // not due: only the colours handed to the scan matter here
        world.add_color_killer(killer);
        let basic = spawn_test_bibite(&mut world, Vec2::new(0.0, 10.0));
        {
            // The basic bibite: pigment genes 0.1 / 0.1 / 0.1.
            let record = world.bibites.get_mut(basic).unwrap();
            for gene in [Gene::ColorR, Gene::ColorG, Gene::ColorB] {
                record.genome.set_gene(gene, 0.1);
            }
            record.color = [0.1, 0.1, 0.1];
        }
        let pale_red = spawn_test_bibite(&mut world, Vec2::new(0.0, 20.0));
        {
            let record = world.bibites.get_mut(pale_red).unwrap();
            record.genome.set_gene(Gene::ColorR, 0.5);
            record.genome.set_gene(Gene::ColorG, 0.2);
            record.genome.set_gene(Gene::ColorB, 0.2);
            record.color = [0.5, 0.2, 0.2];
        }
        world.run(2);
        let colour_of = |id: BibiteId| {
            world
                .color_candidates
                .iter()
                .find(|candidate| candidate.id == id)
                .map(|candidate| candidate.color)
                .expect("the killer scanned the bibite")
        };
        let near = |actual: [f32; 3], expected: [f32; 3]| {
            actual
                .iter()
                .zip(expected)
                .all(|(a, e)| (a - e).abs() < 1e-5)
        };
        let basic_colour = colour_of(basic);
        assert!(near(basic_colour, [0.9, 0.9, 0.9]), "{basic_colour:?}");
        let pale_colour = colour_of(pale_red);
        assert!(near(pale_colour, [0.8, 0.5, 0.5]), "{pale_colour:?}");
        // The vision cones keep reading the raw pigment genes.
        assert_eq!(world.bibites.view(basic).unwrap().color, [0.1, 0.1, 0.1]);
    }

    #[test]
    fn full_tick_red_death_damages_pellets_outside_safe_radius() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 19).expect("world");
        let pellet = world.pellets.spawn(crate::pellet::PelletSpawn::new(
            crate::pellet::MaterialKind::Plant,
            100.0,
            Vec2::new(5000.0, 0.0),
        ));
        world.sync_pellet_hash();
        world.red_death_mut().set_enabled(true);
        world.red_death_mut().set_fill(0.75); // safe radius 2000
        let before = world.pellets.get(pellet).map_or(0.0, |view| view.amount);
        world.run(20);
        let after = world.pellets.get(pellet).map_or(0.0, |view| view.amount);
        assert!(after < before, "bloom should remove pellet amount");
    }

    /// `RedDeathBloomManager.cs:161-178`: a bibite that is dead after its `Hurting` leaves the damage list, so a corpse takes one
    /// hit and no more, until it leaves the trigger and enters again (crossing the safe radius here).
    #[test]
    fn red_death_hits_a_corpse_once_until_it_re_enters() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 19).expect("world");
        let corpse = spawn_test_bibite(&mut world, Vec2::new(2500.0, 0.0));
        {
            let record = world.bibites.get_mut(corpse).unwrap();
            record.body.dead = true;
            record.is_corpse = true;
            record.body.health.amount = record.body.health.max_amount;
        }
        world.red_death_mut().set_enabled(true);
        world.red_death_mut().set_fill(0.75); // safe radius 2000
        let health = |world: &World| world.bibites.get(corpse).unwrap().body.health.amount;
        let full = health(&world);
        // The first interval is the one hit.
        assert!(world.step_red_death_timer(0.5));
        world.step_red_death_phase(0.5);
        let after_first = health(&world);
        assert!(after_first < full, "the corpse takes the first hit");
        for _ in 0..2 {
            world.step_red_death_phase(0.5);
            assert_eq!(health(&world), after_first, "and no hit after it");
        }
        // Leaving and entering again is a new `OnTriggerEnter2D`.
        world.bibites.motion_mut(corpse).unwrap().pos = Vec2::ZERO;
        world.step_red_death_phase(0.5);
        world.bibites.motion_mut(corpse).unwrap().pos = Vec2::new(2500.0, 0.0);
        world.step_red_death_phase(0.5);
        assert!(health(&world) < after_first, "a new entry is hit again");
    }

    /// A bibite that dies of the bloom is not seeded again the next interval.
    #[test]
    fn red_death_does_not_seed_a_bibite_it_killed() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 19).expect("world");
        let victim = spawn_test_bibite(&mut world, Vec2::new(2500.0, 0.0));
        world.bibites.get_mut(victim).unwrap().body.health.amount = 0.001;
        world.red_death_mut().set_enabled(true);
        world.red_death_mut().set_fill(0.75);
        world.step_red_death_phase(0.5);
        assert!(world.bibites.get(victim).unwrap().body.dying);
        let population = world.bibites.len();
        world.bibites.resolve_pending_deaths(
            &mut world.pellets,
            &mut world.eggs,
            population,
            &world.settings,
            &mut world.rng,
            &mut Vec::new(),
        );
        let corpse_health = world.bibites.get(victim).unwrap().body.health.amount;
        world.step_red_death_phase(0.5);
        assert_eq!(
            world.bibites.get(victim).unwrap().body.health.amount,
            corpse_health,
            "the dead victim is out of the damage list"
        );
    }

    /// `safeRadius` and the `RadTower` taper keep the game's `f32` / double steps bit for bit.
    #[test]
    fn red_death_radius_and_rad_taper_keep_the_games_float_steps() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 19).expect("world");
        world.red_death_mut().set_enabled(true);
        for fill in [0.1_f32, 0.3, 0.75] {
            world.red_death_mut().set_fill(fill);
            let shade_end = world.red_death().shade_end;
            let t_radius = 1.0_f32 - (1.0_f32 - fill).sqrt();
            assert_eq!(
                world.red_death().safe_radius.to_bits(),
                (shade_end * (1.0_f32 - t_radius)).to_bits(),
                "fill {fill}"
            );
        }
        let mut tower = crate::tools::RadTower::new(1, Vec2::ZERO, 2000.0);
        tower.radius = 100.0;
        tower.taper = 0.37;
        for distance in [3.0_f32, 41.0, 77.7, 99.9] {
            let ratio = distance / tower.radius;
            let expected = 1.0_f32 - f64::from(ratio).powf(f64::from(1.0_f32 / tower.taper)) as f32;
            assert_eq!(tower.taper_factor(distance).to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn checkpoint_round_trip_preserves_populated_world() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::settings::{BibiteSpawn as SettingsSpawn, SpawnType};

        let mut source =
            World::new(default_settings(), scenario_with_zone_group(), 74).expect("world");
        source.seed_scenario_world();
        source.set_templates(vec![TemplateSource::new(
            "starter",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        )]);
        let row = SettingsSpawn {
            path: "starter".to_owned(),
            minimum: 4,
            spawn_type: SpawnType::Continuous,
            ..SettingsSpawn::game_defaults()
        };
        source.bibite_spawns = vec![row];
        source.start_fresh_scenario_spawner();
        source.run(120);
        source.forget_contact_impulses();
        let snapshot = source.capture_checkpoint_state().expect("capture");
        let bytes = snapshot.encode().expect("encode");
        let decoded = crate::sim::SimSnapshot::decode(&bytes).expect("decode");
        let mut restored =
            World::new(default_settings(), scenario_with_zone_group(), 74).expect("world");
        restored.seed_scenario_world();
        restored.bibite_spawns.clone_from(&source.bibite_spawns);
        restored
            .restore_checkpoint_state(&decoded)
            .expect("restore");
        assert_eq!(restored.bibites.len(), source.bibites.len());
        assert_eq!(restored.eggs.len(), source.eggs.len());
        assert_eq!(
            crate::sim::state_fingerprint(&restored),
            crate::sim::state_fingerprint(&source)
        );
        // The next ticks must stay bit-identical (RNG/arena/timers/caches).
        source.run(10);
        restored.run(10);
        assert_eq!(
            crate::sim::state_fingerprint(&restored),
            crate::sim::state_fingerprint(&source)
        );
        assert_eq!(
            restored.bibites.capture_checkpoint(),
            source.bibites.capture_checkpoint()
        );
        // (A restored world starts with every pellet awake: the pellets of the source that rest have stopped turning by rounding noise, the restored
        // ones turn by it until they rest too, so their rotations are put back to zero.)
        for world in [&mut source, &mut restored] {
            let ids: Vec<PelletId> = world.pellets.ids().collect();
            for id in ids {
                world.pellets.set_rotation(id, 0.0);
            }
        }
        assert_eq!(
            restored.pellets.capture_checkpoint(),
            source.pellets.capture_checkpoint()
        );
        assert_eq!(restored.rng.state(), source.rng.state());
    }

    #[test]
    fn checkpoint_chunked_resume_matches_single_run() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::ids::SpeciesId;
        use crate::settings::{BibiteSpawn as SettingsSpawn, SpawnType};

        // Spawner-focused world: no zones/pellets/collisions, so a split during
        // virgin spawning exercises spawner active-state restore, not physics.
        fn fresh(seed: u64) -> World {
            let mut world =
                World::new(default_settings(), ScenarioData::default(), seed).expect("world");
            world.set_templates(vec![TemplateSource::new(
                "starter",
                Genome::starter(),
                GenomeMeta {
                    species: Some(SpeciesId::new(1)),
                    ..GenomeMeta::default()
                },
                Brain::starter(),
            )]);
            world.bibite_spawns = vec![SettingsSpawn {
                path: "starter".to_owned(),
                minimum: 2,
                spawn_type: SpawnType::Continuous,
                ..SettingsSpawn::game_defaults()
            }];
            world.start_fresh_scenario_spawner();
            world
        }

        for seed in [91u64, 92] {
            let mut single = fresh(seed);
            single.run(30);
            let expected = crate::sim::state_fingerprint(&single);
            for chunks in [2usize] {
                let mut chunked = fresh(seed);
                let ticks_per_chunk = 30 / chunks;
                for _ in 0..chunks {
                    chunked.run(ticks_per_chunk as u64);
                    let snapshot = chunked.capture_checkpoint_state().expect("capture");
                    let bytes = snapshot.encode().expect("encode");
                    let decoded = crate::sim::SimSnapshot::decode(&bytes).expect("decode");
                    let mut next = fresh(seed);
                    next.restore_checkpoint_state(&decoded).expect("restore");
                    assert!(
                        next.fresh_scenario_spawner_started(),
                        "restore must re-activate the fresh spawner"
                    );
                    chunked = next;
                }
                assert_eq!(
                    crate::sim::state_fingerprint(&chunked),
                    expected,
                    "seed {seed}, {chunks} chunks diverged"
                );
            }
        }
    }

    #[test]
    #[ignore = "long Default-like chunked resume (10k ticks)"]
    fn checkpoint_long_chunked_resume_matches_single_run() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::settings::{BibiteSpawn as SettingsSpawn, SpawnType};

        fn fresh(seed: u64) -> World {
            let mut world =
                World::new(default_settings(), scenario_with_zone_group(), seed).expect("world");
            world.seed_scenario_world();
            world.set_templates(vec![TemplateSource::new(
                "starter",
                Genome::starter(),
                GenomeMeta::default(),
                Brain::starter(),
            )]);
            world.bibite_spawns = vec![SettingsSpawn {
                path: "starter".to_owned(),
                minimum: 10,
                spawn_type: SpawnType::Continuous,
                ..SettingsSpawn::game_defaults()
            }];
            world.start_fresh_scenario_spawner();
            world
        }

        let mut single = fresh(123);
        single.run(10_000);
        let expected = crate::sim::state_fingerprint(&single);
        let mut chunked = fresh(123);
        for _ in 0..5 {
            chunked.run(2000);
            let snapshot = chunked.capture_checkpoint_state().expect("capture");
            let bytes = snapshot.encode().expect("encode");
            let decoded = crate::sim::SimSnapshot::decode(&bytes).expect("decode");
            let mut next = fresh(123);
            next.restore_checkpoint_state(&decoded).expect("restore");
            chunked = next;
        }
        assert_eq!(
            crate::sim::state_fingerprint(&chunked),
            expected,
            "long chunked resume must be bit-identical"
        );
    }

    /// SPEC-044 D1: holding the pool tuner's probes only moves them to other ticks; what the world computes does not change.
    #[test]
    fn holding_pool_probes_leaves_the_world_bit_identical() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::settings::{BibiteSpawn as SettingsSpawn, SpawnType};

        fn fresh() -> World {
            let mut world =
                World::new(default_settings(), scenario_with_zone_group(), 77).expect("world");
            world.seed_scenario_world();
            world.set_templates(vec![TemplateSource::new(
                "starter",
                Genome::starter(),
                GenomeMeta::default(),
                Brain::starter(),
            )]);
            world.bibite_spawns = vec![SettingsSpawn {
                path: "starter".to_owned(),
                minimum: 40,
                spawn_type: SpawnType::Continuous,
                ..SettingsSpawn::game_defaults()
            }];
            world.start_fresh_scenario_spawner();
            world.set_threads(4);
            world
        }

        let mut plain = fresh();
        let mut held = fresh();
        for tick in 0..600_u32 {
            plain.tick();
            held.hold_pool_probes(tick % 3 != 0);
            held.tick();
        }
        assert_eq!(
            crate::sim::state_fingerprint(&held),
            crate::sim::state_fingerprint(&plain)
        );
    }

    /// SPEC-051 D1: a pool whose threads run a start hook (the OS request for fast cores) computes what the default pool computes.
    #[test]
    fn a_pool_with_a_start_hook_leaves_the_world_bit_identical() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::settings::{BibiteSpawn as SettingsSpawn, SpawnType};

        fn run(pool: &rayon::ThreadPool) -> u64 {
            let mut world =
                World::new(default_settings(), scenario_with_zone_group(), 77).expect("world");
            world.seed_scenario_world();
            world.set_templates(vec![TemplateSource::new(
                "starter",
                Genome::starter(),
                GenomeMeta::default(),
                Brain::starter(),
            )]);
            world.bibite_spawns = vec![SettingsSpawn {
                path: "starter".to_owned(),
                minimum: 40,
                spawn_type: SpawnType::Continuous,
                ..SettingsSpawn::game_defaults()
            }];
            world.start_fresh_scenario_spawner();
            world.set_threads(4);
            pool.install(|| {
                for _ in 0..300 {
                    world.tick();
                }
            });
            crate::sim::state_fingerprint(&world)
        }

        let plain = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        let hooked = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .start_handler(|_| {
                std::hint::black_box(());
            })
            .build()
            .unwrap();
        assert_eq!(run(&plain), run(&hooked));
    }

    #[test]
    #[ignore = "very long chunked resume (100k ticks); run manually"]
    fn checkpoint_100k_chunked_resume_matches_single_run() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::settings::{BibiteSpawn as SettingsSpawn, SpawnType};

        fn fresh(seed: u64) -> World {
            let mut world =
                World::new(default_settings(), scenario_with_zone_group(), seed).expect("world");
            world.seed_scenario_world();
            world.set_templates(vec![TemplateSource::new(
                "starter",
                Genome::starter(),
                GenomeMeta::default(),
                Brain::starter(),
            )]);
            world.bibite_spawns = vec![SettingsSpawn {
                path: "starter".to_owned(),
                minimum: 10,
                spawn_type: SpawnType::Continuous,
                ..SettingsSpawn::game_defaults()
            }];
            world.start_fresh_scenario_spawner();
            world
        }

        let mut single = fresh(123);
        single.run(100_000);
        let expected = crate::sim::state_fingerprint(&single);
        let mut chunked = fresh(123);
        for _ in 0..50 {
            chunked.run(2000);
            let snapshot = chunked.capture_checkpoint_state().expect("capture");
            let bytes = snapshot.encode().expect("encode");
            let decoded = crate::sim::SimSnapshot::decode(&bytes).expect("decode");
            let mut next = fresh(123);
            next.restore_checkpoint_state(&decoded).expect("restore");
            chunked = next;
        }
        assert_eq!(
            crate::sim::state_fingerprint(&chunked),
            expected,
            "100k chunked resume must be bit-identical"
        );
    }

    #[test]
    fn ui_spawn_pellet_pile_registers_hash_and_ledger() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 17).expect("world");
        let before = world.pellets.counts();
        let ids =
            world.spawn_pellet_pile(MaterialKind::Plant, Vec2::new(10.0, 20.0), 5, 100.0, 50.0);
        assert_eq!(ids.len(), 5);
        let after = world.pellets.counts();
        assert_eq!(after.plant_count, before.plant_count + 5);
        for id in &ids {
            assert!(world.hash.contains(id.handle(), SpatialClass::Pellet));
        }
        assert!(world.conservation_totals().produced_plant_energy > 0.0);
    }

    #[test]
    fn ui_place_and_remove_tools() {
        use crate::tools::Tool;
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 18).expect("world");
        let zone = world.zones.zones[0].id;
        let rad = world.place_rad_tower_at(Vec2::new(50.0, 50.0), Some(zone));
        assert_eq!(world.tools.len(), 1);
        match world.tools.get(rad) {
            Some(Tool::Rad(tower)) => {
                assert_eq!(tower.base.attached_zone, Some(zone));
                assert_eq!(tower.base.pos, world.zones.zones[0].pos);
            }
            _ => panic!("rad tower missing"),
        }
        let phero = world.place_phero_tower_at(Vec2::new(10.0, 10.0), None);
        let spot = match world.tools.get(phero) {
            Some(Tool::Phero(tower)) => tower.spot,
            _ => panic!("phero tower missing"),
        };
        assert!(spot.is_some());
        assert!(
            world
                .hash
                .contains(spot.unwrap().handle(), SpatialClass::Pheromone)
        );
        assert!(world.remove_tool(phero));
        assert!(!world.pheromones.contains(spot.unwrap()));
        assert_eq!(world.tools.len(), 1);
        let _ = world.place_color_killer_at(Vec2::ZERO, Some(zone));
        assert_eq!(world.tools.len(), 2);
    }

    #[test]
    fn ui_kill_and_abort_actions() {
        use crate::genome::{Genome, GenomeMeta};
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 19).expect("world");
        let id = spawn_test_bibite(&mut world, Vec2::ZERO);
        assert!(world.kill_bibite(id));
        assert!(world.bibites.get(id).expect("record").body.dying);
        assert!(!world.kill_bibite(id));
        let egg = world.eggs.spawn(EggSpawn {
            pos: Vec2::new(25.0, 25.0),
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome: Genome::starter(),
            meta: GenomeMeta::default(),
            brain: Brain::starter(),
            energy: 50.0,
            hatch_time: 100.0,
            total_required_energy: 1.0,
            birth_orientation: -Vec2::Y,
        });
        assert!(world.abort_egg(egg));
        assert!(world.eggs.get(egg).expect("egg").hatch.aborting);
        assert!(!world.abort_egg(egg));
    }

    #[test]
    fn removing_half_of_the_pellets_removes_about_half_and_recounts() {
        use crate::pellet::{MaterialKind, PelletSpawn};
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 22).expect("world");
        let before = world.pellets.ids().count();
        for index in 0..400 {
            let pos = Vec2::new(index as f32 * 0.5, 3.0);
            let _ = world.spawn_pellet(PelletSpawn::new(MaterialKind::Plant, 5.0, pos));
        }
        let total = world.pellets.ids().count();
        assert!(total >= before + 300, "pellets spawned: {total}");
        let removed = world.remove_random_half_pellets();
        let left = world.pellets.ids().count();
        assert_eq!(total - removed, left);
        let share = removed as f32 / total as f32;
        assert!((0.35..0.65).contains(&share), "removed {share}");
    }

    #[test]
    fn aborting_a_hatching_egg_removes_it_on_the_next_tick() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 21).expect("world");
        let parent = spawn_test_bibite(&mut world, Vec2::ZERO);
        assert_eq!(world.lay_egg_once(parent), 1);
        let egg = world.eggs.ids().next().expect("a laid egg");
        assert!(
            world.eggs.get(egg).expect("egg").hatch.is_hatching,
            "laid eggs incubate"
        );
        assert!(world.abort_egg(egg));
        world.tick();
        assert!(world.eggs.get(egg).is_none(), "the aborted egg is gone");
        assert!(world.take_hatched_children().is_empty());
    }

    /// `BibiteBody.Born`: a bibite born with a brain of 100 hidden nodes or more is counted (`ACH_BIBITE_EINSTEIN`); an ordinary
    /// newborn is not.
    #[test]
    fn a_newborn_with_a_hundred_hidden_nodes_is_counted_once() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 22).expect("world");
        let parent = spawn_test_bibite(&mut world, Vec2::ZERO);
        let hatch = |world: &mut World, brain: Option<crate::brain::Brain>| -> bool {
            assert_eq!(world.lay_egg_once(parent), 1);
            let egg = world.eggs.ids().last().expect("a laid egg");
            if let Some(brain) = brain {
                world.eggs.get_mut(egg).expect("egg").brain = brain;
            }
            for _ in 0..30_000 {
                world.tick();
                if world.eggs.get(egg).is_none() {
                    return !world.take_hatched_children().is_empty();
                }
            }
            false
        };
        assert!(hatch(&mut world, None), "an egg hatches");
        assert_eq!(
            world.take_einstein_births(),
            0,
            "an ordinary brain is not counted"
        );
        let mut big = crate::brain::Brain::starter();
        while big.hidden_count() < 100 {
            big.add_hidden_node(crate::brain::NodeType::Linear, None)
                .expect("a hidden node");
        }
        assert!(hatch(&mut world, Some(big)), "the second egg hatches");
        assert_eq!(world.take_einstein_births(), 1);
        assert_eq!(world.take_einstein_births(), 0, "the count is taken");
    }

    #[test]
    fn ui_apply_settings_safe_fields_and_reject_structural() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 20).expect("world");
        let mut settings = world.settings.clone();
        assert!(
            settings
                .independents
                .set_raw("biomassDensity", SettingValue::Float(0.02))
                .is_some()
        );
        world.apply_settings(settings).expect("safe settings");
        assert!(world.zones.globals.global_biomass_density() > 0.015);
        let mut red = world.settings.clone();
        assert!(
            red.scenario
                .set_raw("enableRedDeath", SettingValue::Bool(true))
                .is_some()
        );
        world.apply_settings(red).expect("red death apply");
        assert!(world.red_death().enabled);
        let mut bad = world.settings.clone();
        assert!(
            bad.independents
                .set_raw("SimulationSize", SettingValue::Float(3000.0))
                .is_some()
        );
        assert!(world.apply_settings(bad).is_err());
        // The ticks per second change while the world runs (the game's `simTPS` subscribers): the clock follows.
        let mut tps = world.settings.clone();
        assert!(
            tps.independents
                .set_raw("simTPS", SettingValue::Int(60))
                .is_some()
        );
        world.apply_settings(tps).expect("simTPS apply");
        assert_eq!((world.clock.tps(), world.settings.sim_tps), (60, 60));
        assert_eq!(world.clock.dt(), world.settings.fixed_dt());
    }

    /// SPEC-052 H1: the per-tick recount of species members goes through the species that have members (or had them), not through every species
    /// ever recorded: a world that ran for hours holds thousands of extinct ones and its tick cost must not grow with them.
    #[test]
    fn the_species_recount_does_not_visit_extinct_species() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 5).expect("world");
        let (genome, brain) = (Genome::starter(), Brain::starter());
        for n in 0..3000 {
            world
                .species
                .add_template_species(&format!("Zz{n} zzspecies"), "", &genome, &brain);
        }
        world.reconcile_species_counts();
        world.reconcile_species_counts();
        assert!(
            world.species.recount_visits() <= 64,
            "the recount visited {} of {} species",
            world.species.recount_visits(),
            world.species.species_count()
        );
    }

    /// `GlobalLineageManager.Awake` subscribes `UpdateEffectiveSpeciesSpan` to the `OnChange` of `speciesGeneticSpan` and of
    /// `speciesSpanScalingFactor`: an edit of either recounts the active species, so the species that died out since the span was last read (the
    /// species log drops them without recounting) stop being counted. An edit of any other setting does not.
    #[test]
    fn editing_a_span_setting_recounts_the_active_species() {
        let stale_world = || {
            let mut world =
                World::new(default_settings(), ScenarioData::default(), 21).expect("world");
            let (genome, brain) = (Genome::starter(), Brain::starter());
            let species: Vec<_> = (0..25)
                .map(|n| {
                    world.species.add_template_species(
                        &format!("Zz{} zzspecies", "a".repeat(n + 1)),
                        "",
                        &genome,
                        &brain,
                    )
                })
                .collect();
            // 22 of the 25 have a member; the log (five of them) drops the three that have none, and does not recount.
            world
                .species
                .reconcile_counts_by_species(species.iter().take(22).map(|id| (*id, 1_u32)));
            for _ in 0..5 {
                world.species.log_stats_with(&[]);
            }
            assert_eq!(world.species.active_species_count(), 22);
            world
        };
        let span = |world: &World| world.species.current_used_span(&world.settings);
        let expected = |world: &World, species: f32| {
            world.settings.independents.species_genetic_span
                + species * world.settings.independents.species_span_scaling_factor
        };
        let mut world = stale_world();
        assert!(
            (span(&world) - expected(&world, 5.0)).abs() < 1e-6,
            "still counting the 25 it was last computed with"
        );
        let mut other = world.settings.clone();
        assert!(
            other
                .independents
                .set_raw("biomassDensity", SettingValue::Float(0.02))
                .is_some()
        );
        world.apply_settings(other).expect("another setting");
        assert!(
            (span(&world) - expected(&world, 5.0)).abs() < 1e-6,
            "an edit of another setting does not recount"
        );
        for (key, value) in [
            ("speciesGeneticSpan", 2.0_f32),
            ("speciesSpanScalingFactor", 0.1),
        ] {
            let mut world = stale_world();
            let mut edited = world.settings.clone();
            assert!(
                edited
                    .independents
                    .set_raw(key, SettingValue::Float(value))
                    .is_some(),
                "{key}"
            );
            world
                .apply_settings(edited)
                .expect("the span setting applies");
            assert!(
                (span(&world) - expected(&world, 2.0)).abs() < 1e-6,
                "{key}: an edit recounts the 22 active species"
            );
        }
        // The same value written again is no edit: the count it holds stays.
        let mut world = stale_world();
        let same = world.settings.clone();
        world.apply_settings(same).expect("the same settings");
        assert!(
            (span(&world) - expected(&world, 5.0)).abs() < 1e-6,
            "no setting changed: no recount"
        );
    }

    #[test]
    fn the_ticks_per_second_change_while_the_world_runs() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 42).expect("world");
        let id = spawn_test_bibite(&mut world, Vec2::new(10.0, 10.0));
        for _ in 0..30 {
            world.tick();
        }
        let (tick, time) = (world.clock.tick(), world.simulated_time());
        let age = world.bibites.get(id).expect("record").clock.time_alive;
        assert_eq!(world.clock.tps(), 30);
        // 60 ticks a second from here: the in-game panel's "Ticks Per Second", edited in the middle of a simulation.
        world.set_sim_tps(60).expect("rate change");
        assert_eq!(
            (
                world.clock.tps(),
                world.settings.sim_tps,
                world.settings.independents.sim_tps
            ),
            (60, 60, 60)
        );
        assert_eq!(world.clock.dt(), 1.0 / 60.0);
        assert_eq!(world.settings.fixed_dt(), 1.0 / 60.0);
        // The change itself moves nothing: the tick count and the time are where they were.
        assert_eq!((world.clock.tick(), world.simulated_time()), (tick, time));
        for _ in 0..60 {
            world.tick();
        }
        // 60 ticks of 1/60 s are one more second, for the world's time, the clock's and the bibite's age alike.
        assert_eq!(world.clock.tick(), tick + 60);
        assert!(
            (world.simulated_time() - (time + 1.0)).abs() < 1e-4,
            "{} after {time}",
            world.simulated_time()
        );
        assert!((world.clock.time_secs() - world.simulated_time()).abs() < 1e-4);
        let aged = world.bibites.get(id).expect("record").clock.time_alive - age;
        assert!(
            (aged - 1.0).abs() < 1e-3,
            "the bibite aged {aged} s in a simulated second"
        );
        // And back to 15: 15 ticks make the next second.
        world.set_sim_tps(15).expect("rate change back");
        let time = world.simulated_time();
        for _ in 0..15 {
            world.tick();
        }
        assert!((world.simulated_time() - (time + 1.0)).abs() < 1e-4);
        assert_eq!(world.clock.tps(), 15);
    }

    #[test]
    fn a_tool_that_writes_the_rate_itself_is_followed_at_the_next_tick() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 43).expect("world");
        world.settings.sim_tps = 45;
        assert_eq!(world.clock.tps(), 30, "nothing has ticked yet");
        world.tick();
        assert_eq!(world.clock.tps(), 45);
        assert!(
            (world.simulated_time() - 1.0 / 45.0).abs() < 1e-6,
            "{}",
            world.simulated_time()
        );
    }

    #[test]
    fn the_other_performance_factors_change_while_the_world_runs_too() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 44).expect("world");
        let id = spawn_test_bibite(&mut world, Vec2::new(-20.0, 5.0));
        for _ in 0..10 {
            world.tick();
        }
        let mut settings = world.settings.clone();
        for (key, value) in [
            ("simTPS", 40),
            ("brainTPS", 5),
            ("decayTPS", 3),
            ("visionLookupUpdateFactor", 4),
            ("visionSenseUpdateFactor", 3),
        ] {
            assert!(
                settings
                    .independents
                    .set_raw(key, SettingValue::Int(value))
                    .is_some(),
                "{key}"
            );
        }
        world.apply_settings(settings).expect("the factors apply");
        assert_eq!(
            (
                world.clock.tps(),
                world.settings.brain_tps,
                world.decay_tps,
                world.settings.vision_lookup_updates,
                world.settings.vision_sense_updates
            ),
            (40, 5, 3, 4, 3)
        );
        // The brains' period is `brain_tps / sim_tps` seconds: 5 ticks of 1/40 s.
        assert_eq!(world.settings.brain_period(), 5.0 / 40.0);
        for _ in 0..80 {
            world.tick();
        }
        assert!(world.bibites.get(id).is_some(), "the bibite goes on living");
        assert_eq!(world.clock.tick(), 90);
    }

    #[test]
    fn any_rate_is_taken_but_never_less_than_one() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 45).expect("world");
        // The game's setter does not clamp to the slider's 5 to 100.
        world.set_sim_tps(240).expect("240");
        assert_eq!((world.clock.tps(), world.settings.sim_tps), (240, 240));
        world.tick();
        // Zero would make an infinite tick: it is taken as 1.
        world.set_sim_tps(0).expect("0");
        assert_eq!((world.clock.tps(), world.settings.sim_tps), (1, 1));
        world.tick();
        assert!((world.clock.dt() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn ui_spawner_row_actions_validate_and_append() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 21).expect("world");
        let before = world.bibite_spawns.len();
        let row = crate::settings::BibiteSpawn::game_defaults();
        world.add_bibite_spawn(row).expect("add row");
        assert_eq!(world.bibite_spawns.len(), before + 1);
        world.set_bibite_spawns(Vec::new()).expect("clear rows");
        assert!(world.bibite_spawns.is_empty());
    }

    #[test]
    fn ui_tool_attach_and_settings_changer_actions() {
        use crate::settings::{SettingBase, SettingsChanger, SplinePoint};
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 22).expect("world");
        let zone = world.zones.zones[1].id;
        let id = world.place_rad_tower_at(Vec2::new(5.0, 5.0), None);
        assert!(world.set_tool_attached_zone(id, Some(zone)));
        assert_eq!(
            world.tools.get(id).expect("tool").base().attached_zone,
            Some(zone)
        );
        assert!(world.set_tool_attached_zone(id, None));
        let mut changer = SettingsChanger::game_defaults();
        changer.name = "ui".to_owned();
        changer.points = vec![SplinePoint::new(0.0, 1.0), SplinePoint::new(10.0, 2.0)];
        changer.settings_bases = vec![SettingBase {
            key: "biomassDensity".to_owned(),
            base: 0.0075,
        }];
        let index = world.add_settings_changer(changer).expect("add changer");
        assert_eq!(world.settings_changers.len(), 1);
        assert!(world.remove_settings_changer(index).is_some());
        assert!(world.settings_changers.is_empty());
        assert!(
            world
                .add_settings_changer(SettingsChanger::game_defaults())
                .is_err()
        );
    }

    #[test]
    fn viewer_placement_flow_integration() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 23).expect("world");
        world.set_templates(vec![TemplateSource::new(
            "starter",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        )]);
        let zone = world.zones.zones[0].id;
        let before = world.pellets.counts();
        let pile =
            world.spawn_pellet_pile(MaterialKind::Plant, Vec2::new(100.0, 50.0), 6, 120.0, 40.0);
        assert_eq!(pile.len(), 6);
        assert_eq!(world.pellets.counts().plant_count, before.plant_count + 6);
        assert!(world.conservation_totals().produced_plant_energy >= 6.0 * 90.0);
        let rad = world.place_rad_tower_at(Vec2::new(20.0, 20.0), Some(zone));
        let phero = world.place_phero_tower_at(Vec2::new(30.0, 30.0), Some(zone));
        let killer = world.place_color_killer_at(Vec2::new(40.0, 40.0), Some(zone));
        assert_eq!(world.tools.len(), 3);
        assert!(world.set_tool_attached_zone(rad, Some(zone)));
        assert!(world.set_tool_attached_zone(killer, None));
        assert!(world.remove_tool(phero));
        assert_eq!(world.tools.len(), 2);
        let bibite = world
            .spawn_bibite_by_template_path(
                "starter",
                GrowthAtSpawn::Adult,
                Tagging::NoTagging,
                "",
                Vec2::new(10.0, 20.0),
            )
            .expect("spawn template");
        assert!(world.bibites.get(bibite).is_some());
        assert!(world.kill_bibite(bibite));
        let mut zone_settings = world.zones.zones[0].config.0.clone();
        zone_settings.fertility = 2.0;
        world
            .apply_zone_settings(zone, zone_settings)
            .expect("apply zone");
        assert!((world.zones.zones[0].config.0.fertility - 2.0).abs() < 1e-6);
        let mut settings = world.settings.clone();
        settings
            .independents
            .set_raw("biomassDensity", SettingValue::Float(0.02))
            .expect("setting key");
        world.apply_settings(settings).expect("apply settings");
    }

    #[test]
    fn a_template_is_found_from_an_absolute_path_with_either_separator() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 25).expect("world");
        world.set_templates(vec![TemplateSource::new(
            "Accept.bb8template",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        )]);
        // A champion row of the game keeps the absolute path of the player's own machine (`BibiteSettings.fullPath`).
        for path in [
            "Accept.bb8template",
            "Accept",
            "C:\\Users\\me\\AppData\\LocalLow\\The Bibites\\The Bibites\\Bibites\\Templates\\Accept.bb8template",
            "/home/me/Bibites/Templates/Accept.bb8template",
        ] {
            assert!(
                world
                    .spawn_bibite_by_template_path(
                        path,
                        GrowthAtSpawn::Adult,
                        Tagging::NoTagging,
                        "",
                        Vec2::ZERO,
                    )
                    .is_ok(),
                "{path}"
            );
        }
        assert!(
            world
                .spawn_bibite_by_template_path(
                    "C:\\somewhere\\Other.bb8template",
                    GrowthAtSpawn::Adult,
                    Tagging::NoTagging,
                    "",
                    Vec2::ZERO,
                )
                .is_err()
        );
    }

    #[test]
    fn ui_typed_tool_property_setters_apply_and_reject() {
        use crate::tools::Tool;
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 24).expect("world");
        let rad = world.place_rad_tower_at(Vec2::ZERO, None);
        let sim_size = world.bounds.sim_size();
        assert!(world.set_rad_tower_params(rad, 0.01, 0.02, 1.0e9, 2.0));
        match world.tools.get(rad) {
            Some(Tool::Rad(tower)) => {
                assert!((tower.radius - sim_size / 2.0).abs() < 1e-3);
                assert_eq!(tower.taper, 2.0);
            }
            _ => panic!("rad missing"),
        }
        assert!(!world.set_rad_tower_params(rad, f32::NAN, 0.0, 100.0, 1.0));
        let phero = world.place_phero_tower_at(Vec2::ZERO, None);
        assert!(world.set_phero_tower_params(phero, [1.0, 2.0, 3.0], 0.5));
        match world.tools.get(phero) {
            Some(Tool::Phero(tower)) => {
                assert_eq!(tower.strength(), [1.0, 2.0, 3.0]);
                assert_eq!(tower.heading, 0.5);
            }
            _ => panic!("phero missing"),
        }
        assert!(!world.set_phero_tower_params(phero, [f32::NAN, 0.0, 0.0], 0.0));
        let killer = world.place_color_killer_at(Vec2::ZERO, None);
        assert!(world.set_color_killer_params(killer, 1.25, 0.1, true, true, 500.0, 10.0));
        match world.tools.get(killer) {
            Some(Tool::Killer(k)) => {
                assert!((k.hue - 0.25).abs() < 1e-6);
                assert_eq!(k.radius, 500.0);
                assert_eq!(k.period, 10.0);
            }
            _ => panic!("killer missing"),
        }
        assert!(!world.set_color_killer_params(killer, 0.0, 0.0, false, false, -1.0, 10.0));
        assert!(!world.set_color_killer_params(killer, 0.0, 0.0, false, false, 100.0, 0.0));
        let before = world.pellets.counts();
        let pellet = world
            .spawn_pellet_with_amount(MaterialKind::Plant, Vec2::new(1.0, 2.0), 40.5)
            .expect("amount spawn");
        assert_eq!(world.pellets.counts().plant_count, before.plant_count + 1);
        assert!(world.hash.contains(pellet.handle(), SpatialClass::Pellet));
        assert!(
            world
                .spawn_pellet_with_amount(MaterialKind::Plant, Vec2::ZERO, 0.0)
                .is_none()
        );
    }

    #[test]
    fn a_tool_moves_unless_it_follows_a_zone() {
        use crate::tools::Tool;
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 26).expect("world");
        let phero = world.place_phero_tower_at(Vec2::ZERO, None);
        assert!(world.set_tool_position(phero, Vec2::new(30.0, 40.0)));
        let Some(Tool::Phero(tower)) = world.tools.get(phero) else {
            panic!("phero tower missing");
        };
        assert_eq!(tower.base.pos, Vec2::new(30.0, 40.0));
        // The persistent spot moved with the tower.
        let spot = tower.spot.expect("spot");
        assert_eq!(world.pheromones.pos(spot), Some(Vec2::new(30.0, 40.0)));
        assert!(!world.set_tool_position(phero, Vec2::new(f32::NAN, 0.0)));
        // A tool that follows a zone is put back on it every tick, so it cannot be moved.
        let zone = world.zones.zones[0].id;
        let rad = world.place_rad_tower_at(Vec2::new(5.0, 5.0), Some(zone));
        let at = world.tools.get(rad).map(|tool| tool.base().pos);
        assert!(!world.set_tool_position(rad, Vec2::new(500.0, 500.0)));
        assert_eq!(world.tools.get(rad).map(|tool| tool.base().pos), at);
        assert!(world.set_tool_attached_zone(rad, None));
        assert!(world.set_tool_position(rad, Vec2::new(500.0, 500.0)));
    }

    #[test]
    fn ui_zone_add_remove_and_persistence() {
        use crate::tools::Tool;
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 25).expect("world");
        let before = world.zones.zones.len();
        let mut settings = world.zones.zones[0].config.0.clone();
        settings.zone_id = Some(999);
        settings.pos_x = 0.2;
        settings.pos_y = -0.2;
        settings.name = "live".to_owned();
        let id = world.add_zone(settings.clone()).expect("add zone");
        assert_eq!(world.zones.zones.len(), before + 1);
        // An explicit zone goes in front of the zones of the group.
        assert_eq!(world.zones.index_of(id), Some(0));
        assert_eq!(world.zone_at(world.zones.zones[0].pos), Some(id));
        let mut spawn = PelletSpawn::new(MaterialKind::Plant, 30.0, world.zones.zones[0].pos);
        spawn.owner_zone = Some(id);
        let pellet = world.spawn_pellet(spawn).expect("pellet");
        let rad = world.place_rad_tower_at(Vec2::ZERO, Some(id));
        let destroyed = world.remove_zone(id).expect("remove zone");
        assert_eq!(destroyed, 1);
        assert!(!world.pellets.contains(pellet));
        assert_eq!(world.zones.zones.len(), before);
        match world.tools.get(rad) {
            Some(Tool::Rad(tower)) => assert_eq!(tower.base.attached_zone, None),
            _ => panic!("rad missing"),
        }
        let contents = world.to_contents();
        let loaded = World::from_contents(contents).expect("persist");
        assert_eq!(loaded.zones.zones.len(), before);
        assert_eq!(
            loaded.settings.independents.biomass_density,
            world.settings.independents.biomass_density
        );
    }

    #[test]
    fn removing_a_zone_keeps_spawner_rows_on_their_zone() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 27).expect("world");
        let base = world.zones.zones.len() as u32;
        let template = world.zones.zones[0].config.0.clone();
        // The explicit zones are numbered before the zones of the group: they are zones 0, 1 and 2.
        for _ in 0..3 {
            world.add_zone(template.clone()).expect("add zone");
        }
        let mut rows = vec![SpawnRow::game_defaults(); 3];
        rows[0].spawn_zone = Some(0); // the zone that goes
        rows[1].spawn_zone = Some(2); // a later zone: its id drops by one
        rows[2].spawn_zone = None; // all zones
        world.set_bibite_spawns(rows).expect("rows");
        let first = world.zones.zone_id_at(0).expect("zone 0");
        world.remove_zone(first).expect("remove zone");
        let zones: Vec<Option<u32>> = world.bibite_spawns.iter().map(|r| r.spawn_zone).collect();
        assert_eq!(zones, vec![None, Some(1), None]);
        // The row still names the zone it named: the last one.
        assert_eq!(world.zones.zones.len() as u32, base + 2);
    }

    #[test]
    fn editing_a_zone_to_follow_another_one_takes_effect() {
        use crate::settings::MovementType;
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 28).expect("world");
        assert!(world.zones.zones.len() >= 2);
        let id = world.zones.zones[1].id;
        let mut settings = world.zones.zones[1].config.0.clone();
        settings.movement = MovementType::Attached;
        settings.target = Some(0);
        world.apply_zone_settings(id, settings).expect("apply");
        assert_eq!(world.zones.zones[1].target_index, Some(0));
        // No movement again: the zone stops following.
        let mut settings = world.zones.zones[1].config.0.clone();
        settings.movement = MovementType::None;
        settings.target = None;
        world.apply_zone_settings(id, settings).expect("apply");
        assert_eq!(world.zones.zones[1].target_index, None);
    }

    #[test]
    fn editing_a_zone_position_moves_it_and_the_zones_attached_to_it() {
        use crate::settings::MovementType;
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 29).expect("world");
        assert!(world.zones.zones.len() >= 3);
        let size = world.settings.independents.simulation_size;
        // Zone 2 follows zone 1, which stays where it is unless moved by hand.
        let id1 = world.zones.zones[1].id;
        let mut leader = world.zones.zones[1].config.0.clone();
        leader.movement = MovementType::None;
        world.apply_zone_settings(id1, leader).expect("leader");
        let id2 = world.zones.zones[2].id;
        let mut follower = world.zones.zones[2].config.0.clone();
        follower.movement = MovementType::Attached;
        follower.target = Some(1);
        world.apply_zone_settings(id2, follower).expect("attach");
        let before1 = world.zones.zones[1].pos;
        let before2 = world.zones.zones[2].pos;
        // The leader's position settings change: it is there at once.
        let mut leader = world.zones.zones[1].config.0.clone();
        leader.pos_x = 0.1;
        leader.pos_y = -0.1;
        world.apply_zone_settings(id1, leader).expect("move");
        let after1 = world.zones.zones[1].pos;
        let (x, y) = (
            world.zones.zones[1].config.pos_x,
            world.zones.zones[1].config.pos_y,
        );
        assert!((after1.x - x * size).abs() < 1e-3 && (after1.y - y * size).abs() < 1e-3);
        assert!((x - 0.1).abs() < 1e-6 && (y + 0.1).abs() < 1e-6, "{x} {y}");
        // The follower travelled the same way and its position setting says so.
        let after2 = world.zones.zones[2].pos;
        assert!(((after2 - before2) - (after1 - before1)).length() < 1e-2);
        assert!((world.zones.zones[2].config.pos_x - after2.x / size).abs() < 1e-5);
        // The edit sticks while the world runs (the tick writes the position back to the setting).
        world.tick();
        assert!((world.zones.zones[1].config.pos_x - 0.1).abs() < 1e-5);
        assert!((world.zones.zones[1].pos.x - 0.1 * size).abs() < 1e-2);
    }

    #[test]
    fn ui_scenario_settings_snapshot_reflects_edits() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 26).expect("world");
        world
            .set_independent_setting("biomassDensity", SettingValue::Float(0.02))
            .expect("density");
        let mut zone = world.zones.zones[0].config.0.clone();
        zone.fertility = 3.0;
        world
            .apply_zone_settings(world.zones.zones[0].id, zone)
            .expect("zone");
        let snap = world.scenario_settings_snapshot();
        assert_eq!(snap.settings.independents.biomass_density, 0.02);
        assert_eq!(snap.zones.len(), world.zones.zones.len());
        assert_eq!(snap.zones[0].fertility, 3.0);
        assert_eq!(snap.spawn_rows.len(), world.bibite_spawns.len());
        assert_eq!(snap.settings_changers.len(), world.settings_changers.len());
    }

    #[test]
    fn new_fresh_scenario_seeds_and_starts_spawner() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let template = TemplateSource::new(
            "starter",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        );
        let mut scenario = scenario_with_zone_group();
        let mut row = crate::settings::BibiteSpawn::game_defaults();
        row.path = "starter".to_owned();
        row.minimum = 10;
        scenario.bibite_spawns = vec![row];
        let world = World::new_fresh_scenario(default_settings(), scenario, 27, vec![template])
            .expect("fresh scenario");
        assert_eq!(world.templates.len(), 1);
        assert!(world.fresh_scenario_spawner_started());
        assert!(!world.bibites.is_empty());
        assert!(!world.zones.zones.is_empty());
    }

    #[test]
    fn template_node_anchors_round_trip_through_template_source() {
        use std::collections::BTreeMap;
        let mut anchors = BTreeMap::new();
        anchors.insert(42_i64, (12.5, -3.0));
        let template = TemplateSource::new(
            "starter",
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter(),
        )
        .with_node_anchors(anchors);
        assert_eq!(template.node_anchor(42), Some((12.5, -3.0)));
        assert_eq!(template.node_anchor(7), None);
    }

    #[test]
    fn challenge_session_scores_stars_and_ends() {
        use crate::settings::{
            Comparator, ConditionGroup, SimCondition, SimMetric, SimulationMetric,
        };
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 28).expect("world");
        let mut params = ChallengeParameters::game_defaults();
        params.exit_condition = ConditionGroup::single(SimCondition::new(
            SimMetric::Time,
            "",
            Comparator::GreaterThanOrEqual,
            SimMetric::Constant,
            "1",
        ));
        params.scoring_metric = SimulationMetric::new(SimMetric::TagCount, "Champion");
        params.one_star_condition = ConditionGroup::single(SimCondition::new(
            SimMetric::TagCount,
            "Champion",
            Comparator::GreaterThanOrEqual,
            SimMetric::Constant,
            "1",
        ));
        params.two_star_condition = ConditionGroup::single(SimCondition::new(
            SimMetric::TagCount,
            "Champion",
            Comparator::GreaterThanOrEqual,
            SimMetric::Constant,
            "2",
        ));
        params.three_star_condition = ConditionGroup::single(SimCondition::new(
            SimMetric::TagCount,
            "Champion",
            Comparator::GreaterThanOrEqual,
            SimMetric::Constant,
            "3",
        ));
        let id = spawn_test_bibite(&mut world, Vec2::ZERO);
        world.bibites.get_mut(id).expect("record").meta.species_tag = Some("Champion".to_owned());
        world.simulated_time = 1.0;
        assert_eq!(world.challenge_metric(&params.scoring_metric), 1.0);
        assert_eq!(world.challenge_stars(&params), 1);
        let mut session = ChallengeSession::new(params, "test", "desc", "champ", "/tmp/champ", 0.0);
        assert!(session.tick(&world, 1.0));
        assert_eq!(session.state, ChallengeState::Ended);
        assert_eq!(session.outcome, ChallengeOutcome::Completed);
        assert_eq!(session.stars, 1);
        assert_eq!(session.score, 1.0);
        let info = session.score_info();
        assert!(info.beats(None, true));
        let low = ChallengeScoreInfo {
            score: 0.0,
            ..info.clone()
        };
        assert!(info.beats(Some(&low), true));
        assert!(!low.beats(Some(&info), true));
    }

    /// `ChallengesProgress.TrySetHighScoreOfChallenge`: stars take precedence
    /// over score, NaN is rejected, ties do not replace, `highIsBetter` flips
    /// the comparison, and the key ignores spaces and case.
    #[test]
    fn high_score_rule_matches_challenges_progress() {
        let record = |stars: u8, score: f32| ChallengeScoreInfo {
            challenge_name: "Big Lake".to_owned(),
            star_attained: stars,
            score,
            elapsed_s: 0.0,
            champion_name: String::new(),
            champion_path: String::new(),
        };
        let stored = record(2, 100.0);
        // Fewer stars never replace, even with a much better score.
        assert!(!record(1, 1_000.0).beats(Some(&stored), true));
        // Same stars: strictly better score replaces, a tie does not.
        assert!(record(2, 101.0).beats(Some(&stored), true));
        assert!(!record(2, 100.0).beats(Some(&stored), true));
        // More stars still need a strictly better score (stars only block fewer stars).
        assert!(!record(3, 1.0).beats(Some(&stored), true));
        assert!(record(3, 200.0).beats(Some(&stored), true));
        // Lower is better flips only the score comparison.
        assert!(record(2, 99.0).beats(Some(&stored), false));
        assert!(!record(2, 101.0).beats(Some(&stored), false));
        // NaN is rejected; a stored NaN (never scored) is replaced.
        assert!(!record(3, f32::NAN).beats(None, true));
        assert!(record(0, 5.0).beats(Some(&record(0, f32::NAN)), true));
        assert_eq!(ChallengeScoreInfo::name_to_key("Big Lake"), "biglake");
    }

    #[test]
    fn challenge_metric_material_and_time() {
        use crate::settings::{SimMetric, SimulationMetric};
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 29).expect("world");
        world.simulated_time = 12.5;
        assert_eq!(world.metric_value(SimMetric::Time, ""), 12.5);
        let before = world.metric_value(SimMetric::MaterialCount, "Plant");
        let _ = world.spawn_pellet_with_energy(MaterialKind::Plant, Vec2::ZERO, 100.0);
        assert_eq!(
            world.metric_value(SimMetric::MaterialCount, "Plant"),
            before + 1.0
        );
        assert_eq!(
            world.metric_value(SimMetric::MaterialBiomass, "Plant"),
            100.0
        );
        let metric = SimulationMetric::new(SimMetric::Constant, "7.5");
        assert_eq!(world.challenge_metric(&metric), 7.5);
    }

    #[test]
    fn challenge_champion_row_spawns_from_loaded_template() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut scenario = scenario_with_zone_group();
        scenario.bibite_spawns.clear();
        let mut world = World::new(default_settings(), scenario, 30).expect("world");
        world.set_templates(vec![TemplateSource::new(
            "champion_template",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        )]);
        let mut champion = crate::settings::BibiteSpawn::champion_defaults();
        champion.path = "champion_template".to_owned();
        champion.minimum = 1;
        world.add_bibite_spawn(champion).expect("champion row");
        let _ = world.seed_scenario_world();
        world.start_fresh_scenario_spawner();
        assert!(!world.bibites.is_empty());
        assert!(
            world
                .bibites
                .iter()
                .any(|(_, record)| record.meta.species_tag.as_deref() == Some("Champion"))
        );
    }

    #[test]
    fn challenge_star_threshold_editor_helpers() {
        let mut params = ChallengeParameters::game_defaults();
        assert_eq!(
            params.star_thresholds(),
            [Some(50.0), Some(100.0), Some(200.0)]
        );
        params
            .set_star_thresholds([10.0, 20.0, 30.0])
            .expect("set thresholds");
        assert_eq!(
            params.star_thresholds(),
            [Some(10.0), Some(20.0), Some(30.0)]
        );
        params.validate().expect("valid");
        let mut composite = params.clone();
        composite.one_star_condition =
            crate::settings::ConditionGroup::new(crate::settings::ConditionGroupLogic::And);
        assert!(composite.star_thresholds()[0].is_none());
        assert!(composite.set_star_thresholds([1.0, 2.0, 3.0]).is_err());
    }

    /// SPEC-060 T2: an update that moves nothing leaves the hash as it was, the order inside the cell included, also after a
    /// checkpoint round trip; one that changes a bit of the position or the radius is written.
    #[test]
    fn an_update_that_moves_nothing_leaves_the_spatial_hash_as_it_was() {
        let empty = || SpatialHash::new(Vec2::splat(-100.0), Vec2::splat(100.0), 10.0);
        let mut hash = empty();
        let places: Vec<(crate::arena::Handle, Vec2, f32)> = (0..6u32)
            .map(|slot| {
                let handle = crate::arena::Handle::new(slot, 0);
                (handle, Vec2::new(1.0 + slot as f32, 2.0), 3.0 + slot as f32)
            })
            .collect();
        for &(handle, pos, radius) in &places {
            assert!(hash.insert(handle, SpatialClass::Bibite, pos, radius));
        }
        let before = hash.clone();
        for &(handle, pos, radius) in places.iter().rev() {
            assert!(hash.update(handle, SpatialClass::Bibite, pos, radius));
        }
        assert!(hash.same_as(&before));
        let (handle, pos, radius) = places[2];
        let mut restored = empty();
        restored
            .restore_checkpoint_bytes(&hash.capture_checkpoint_bytes())
            .expect("restore hash");
        assert!(restored.update(handle, SpatialClass::Bibite, pos, radius));
        assert_eq!(
            restored.capture_checkpoint_bytes(),
            before.capture_checkpoint_bytes()
        );
        let nudged = Vec2::new(f32::from_bits(pos.x.to_bits() + 1), pos.y);
        assert!(hash.update(handle, SpatialClass::Bibite, nudged, radius));
        assert!(!hash.same_as(&before));
        assert!(hash.update(handle, SpatialClass::Bibite, pos, radius));
        assert!(hash.same_as(&before));
        assert!(hash.update(handle, SpatialClass::Bibite, pos, radius * 2.0));
        assert!(!hash.same_as(&before));
    }

    #[test]
    fn spatial_hash_checkpoint_preserves_class_slot_maps() {
        let mut hash = SpatialHash::new(Vec2::ZERO, Vec2::splat(2000.0), 100.0);
        let bibite = crate::arena::Handle::new(6, 1);
        let pellet = crate::arena::Handle::new(4, 9);
        let egg = crate::arena::Handle::new(3, 7);
        let phero = crate::arena::Handle::new(5, 2);
        hash.insert(bibite, SpatialClass::Bibite, Vec2::new(5.0, 5.0), 2.0);
        hash.insert(pellet, SpatialClass::Pellet, Vec2::new(7.0, 7.0), 1.5);
        hash.insert(egg, SpatialClass::Egg, Vec2::new(10.0, 10.0), 1.0);
        hash.insert(phero, SpatialClass::Pheromone, Vec2::new(20.0, 20.0), 0.0);
        let bytes = hash.capture_checkpoint_bytes();
        let mut restored = SpatialHash::new(Vec2::ZERO, Vec2::splat(2000.0), 100.0);
        restored
            .restore_checkpoint_bytes(&bytes)
            .expect("restore hash");
        assert_eq!(restored.capture_checkpoint_bytes(), bytes);
        assert_eq!(restored.slot_maps[SpatialClass::Bibite as usize].len(), 7);
        assert_eq!(restored.slot_maps[SpatialClass::Pellet as usize].len(), 5);
        assert_eq!(
            restored.slot_maps[SpatialClass::Pheromone as usize].len(),
            6
        );
        assert_eq!(restored.slot_maps[SpatialClass::Egg as usize].len(), 4);
    }

    #[test]
    fn fov_sense_before_lookup_uses_empty_cache() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::pellet::MaterialKind;

        let mut world = World::new(default_settings(), ScenarioData::default(), 63).expect("world");
        let mut spawn =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::ZERO;
        spawn.rot = 0.0;
        let id = world.bibites.spawn(spawn).expect("bibite");
        world.register_bibite(id);
        world
            .pellets
            .spawn_with_energy(MaterialKind::Plant, 200.0, Vec2::Y * 6.0)
            .expect("pellet");
        world.sync_pellet_hash();
        // Sense phase due (5th brain update), lookup phase not due (1/10):
        // the game's first senses come from the empty loaded cache.
        {
            let throttle = world.bibites.sense_throttle_mut(id).expect("throttle");
            throttle.brain_counter = world.settings.brain_tps - 1;
            throttle.lookup_counter = 0;
            throttle.sense_counter = world.settings.vision_sense_updates - 1;
        }
        world.step_sensing();
        let senses = world.bibites.senses(id).copied().unwrap_or_default();
        assert_eq!(senses.plant_closeness, 0.0);
        assert!(world.bibites.get(id).unwrap().fov_seen.pellets.is_empty());
        // Now make both due: lookup fills the cache, then senses use it.
        {
            let throttle = world.bibites.sense_throttle_mut(id).expect("throttle");
            throttle.lookup_counter = world.settings.vision_lookup_updates - 1;
            throttle.sense_counter = world.settings.vision_sense_updates - 1;
        }
        world.step_sensing();
        let record = world.bibites.get(id).expect("record");
        assert!(!record.fov_seen.pellets.is_empty());
        assert!(record.senses.plant_closeness > 0.0);
    }

    /// SPEC-058: a handle slot holds one entry. When a newer generation of the slot is inserted while the older
    /// generation's entry is still in the hash (a bibite died and an egg hatched into its slot before the end-of-tick
    /// sync), the older entry has to go: otherwise it stays in its cell, unreachable through the slot map, for ever.
    #[test]
    fn a_new_generation_in_a_hash_slot_drops_the_old_entry() {
        let mut hash = SpatialHash::new(Vec2::splat(-100.0), Vec2::splat(100.0), 10.0);
        let old = crate::arena::Handle::new(3, 0);
        let new = crate::arena::Handle::new(3, 1);
        assert!(hash.insert(old, SpatialClass::Bibite, Vec2::new(1.0, 1.0), 2.0));
        assert!(hash.insert(new, SpatialClass::Bibite, Vec2::new(50.0, 50.0), 2.0));
        assert_eq!(hash.len(), 1);
        assert!(!hash.contains(old, SpatialClass::Bibite));
        let mut scratch = QueryScratch::new();
        let hits = hash.query_circle(Vec2::new(1.0, 1.0), 5.0, ClassMask::ALL, &mut scratch);
        assert!(
            hits.hits.is_empty(),
            "the dead generation is still in its cell"
        );
        // `update` inserts when the handle is absent: same rule.
        let newer = crate::arena::Handle::new(3, 2);
        assert!(hash.update(newer, SpatialClass::Bibite, Vec2::new(-50.0, -50.0), 2.0));
        assert_eq!(hash.len(), 1);
        let hits = hash.query_circle(Vec2::new(50.0, 50.0), 5.0, ClassMask::ALL, &mut scratch);
        assert!(
            hits.hits.is_empty(),
            "the older generation is still in its cell"
        );
    }

    /// SPEC-058 stage 2: a checkpoint written by a build that left ghosts (a save's `.bb8state` sidecar) restores
    /// without them, so a world saved while affected does not stay blind.
    #[test]
    fn a_hash_checkpoint_with_a_ghost_restores_without_it() {
        let min = Vec2::splat(-100.0);
        let max = Vec2::splat(100.0);
        let mut hash = SpatialHash::new(min, max, 10.0);
        let old = crate::arena::Handle::new(3, 0);
        let new = crate::arena::Handle::new(3, 1);
        let other = crate::arena::Handle::new(4, 0);
        hash.insert(old, SpatialClass::Bibite, Vec2::new(1.0, 1.0), 2.0);
        hash.insert(other, SpatialClass::Bibite, Vec2::new(1.5, 1.5), 2.0);
        // What the old `insert` did: the slot map forgot the older generation and the entry stayed in its cell.
        hash.slot_maps[SpatialClass::Bibite.index()][3] = u32::MAX;
        hash.insert(new, SpatialClass::Bibite, Vec2::new(50.0, 50.0), 2.0);
        assert_eq!(hash.len(), 3);
        let bytes = hash.capture_checkpoint_bytes();

        let mut restored = SpatialHash::new(min, max, 10.0);
        restored.restore_checkpoint_bytes(&bytes).expect("restore");
        assert_eq!(restored.len(), 2);
        assert!(restored.contains(new, SpatialClass::Bibite));
        assert!(restored.contains(other, SpatialClass::Bibite));
        let mut scratch = QueryScratch::new();
        let near = restored.query_circle(Vec2::new(1.0, 1.0), 5.0, ClassMask::ALL, &mut scratch);
        assert_eq!(
            near.hits.len(),
            1,
            "only the live neighbour is left near the ghost's place"
        );
        assert_eq!(near.hits[0].handle, other);
        // The pruned layout stays consistent: removing and re-adding entries works and a clean checkpoint round-trips.
        assert!(restored.remove(other, SpatialClass::Bibite));
        assert!(restored.insert(other, SpatialClass::Bibite, Vec2::new(2.0, 2.0), 2.0));
        let clean = restored.capture_checkpoint_bytes();
        let mut again = SpatialHash::new(min, max, 10.0);
        again
            .restore_checkpoint_bytes(&clean)
            .expect("restore clean");
        assert_eq!(again.capture_checkpoint_bytes(), clean);
    }

    /// SPEC-058 (tester report: "some bibites can't see anything within their field of view", 8000 bibites, Vision
    /// Lookup Factor 5X): a bibite that dies in the body phase frees its slot, an egg that hatches in the same tick
    /// takes it, and the dead bibite's hash entry was left behind as a ghost. Ghosts pile up where bibites die and fill
    /// the 128-slot overlap buffer of `FindSeenEntities`, so a bibite looking at a ghost pile sees nothing. Every
    /// bibite with a plant in its cone has to see it within one lookup period, serial and multithreaded.
    #[test]
    fn a_slot_reused_in_the_tick_it_was_freed_leaves_no_ghost_that_blinds_vision() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::pellet::MaterialKind;

        fn run(threads: usize) -> (Vec<u32>, u64) {
            let mut world =
                World::new(default_settings(), ScenarioData::default(), 63).expect("world");
            world.set_threads(threads);
            world.settings.vision_lookup_updates = 5;
            // An omnivore's brain: the starter's, plus a bibite input wired, so bibites and pellets share the buffer.
            let mut brain = Brain::starter();
            brain
                .add_synapse_connection(
                    crate::brain::Input::BibiteCloseness.index(),
                    crate::brain::FIRST_OUTPUT + crate::brain::Output::Rotate.index(),
                    0.5,
                    true,
                )
                .expect("synapse");
            let adult = |pos: Vec2, rot: f32| {
                let mut spawn =
                    BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), brain.clone());
                spawn.vitals = SpawnVitals::Adult;
                spawn.pos = pos;
                spawn.rot = rot;
                spawn
            };
            // Viewers in a row, each looking up (+y) at a plant 6 units ahead.
            let mut viewers = Vec::new();
            for i in 0..8 {
                let pos = Vec2::new(-280.0 + 80.0 * i as f32, 0.0);
                let id = world.bibites.spawn(adult(pos, 0.0)).expect("viewer");
                world.register_bibite(id);
                viewers.push(id);
            }
            assert!(
                crate::senses::FovMask::from_brain(&world.bibites.get(viewers[0]).unwrap().brain)
                    .bibite,
                "the starter brain looks at bibites, so bibite entries share the overlap buffer"
            );
            // Death and birth churn in front of every viewer: a bibite dies there, a newborn far away takes its slot
            // before the hashes are synced (body phase, then egg phase, then the end-of-tick sync).
            for &viewer in &viewers {
                let at = world.bibites.motion(viewer).unwrap().pos;
                for k in 0..200 {
                    let spot = at + Vec2::new(-1.0 + 0.01 * k as f32, 3.0);
                    let doomed = world.bibites.spawn(adult(spot, 0.0)).expect("doomed");
                    world.register_bibite(doomed);
                    world.bibites.remove(doomed);
                    let far = Vec2::new(at.x, -300.0 - 0.5 * k as f32);
                    let newborn = world.bibites.spawn(adult(far, 0.0)).expect("newborn");
                    world.register_bibite(newborn);
                }
            }
            world.sync_all_hashes();
            let mut plants = Vec::new();
            for &viewer in &viewers {
                let at = world.bibites.motion(viewer).unwrap().pos;
                let plant = world
                    .pellets
                    .spawn_with_energy(MaterialKind::Plant, 200.0, at + Vec2::Y * 6.0)
                    .expect("plant");
                plants.push(plant);
            }
            world.sync_pellet_hash();
            // One lookup period: each viewer's lookup comes due once, at a different brain tick.
            for t in 0..5_u32 {
                for (n, &viewer) in viewers.iter().enumerate() {
                    let throttle = world.bibites.sense_throttle_mut(viewer).expect("throttle");
                    throttle.brain_counter = world.settings.brain_tps - 1;
                    throttle.lookup_counter = (t + n as u32) % 5;
                    throttle.sense_counter = world.settings.vision_sense_updates - 1;
                }
                world.step_sensing();
            }
            let mut closeness = Vec::new();
            for (&viewer, plant) in viewers.iter().zip(&plants) {
                let record = world.bibites.get(viewer).expect("viewer");
                assert!(
                    record.fov_seen.pellets.contains(plant),
                    "the viewer's lookup missed the plant in front of it"
                );
                assert!(record.senses.plant_closeness > 0.0, "the viewer is blind");
                closeness.push(record.senses.plant_closeness.to_bits());
            }
            assert_eq!(
                world.hash.len(),
                world.bibites.len() + world.pellets.len(),
                "the hash holds one entry per live bibite and pellet"
            );
            (closeness, crate::sim::state_fingerprint(&world))
        }

        let serial = run(1);
        let parallel = run(4);
        assert_eq!(serial, parallel);
    }

    #[test]
    fn fov_targets_are_what_the_sensor_sees_with_the_weights_it_computes() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::pellet::{MaterialKind, NORMAL_AMOUNT_AT_SCALE1};
        use crate::senses::TargetKind;

        let mut world = World::new(default_settings(), ScenarioData::default(), 63).expect("world");
        let mut spawn =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::ZERO;
        spawn.rot = 0.0;
        let id = world.bibites.spawn(spawn).expect("bibite");
        world.register_bibite(id);
        // Before any lookup there is nothing to list (the cache is empty, as it is for the sensor).
        assert_eq!(
            world.fov_targets(id).expect("targets"),
            crate::senses::FovTargets::default()
        );
        // A plant straight ahead and one straight behind the bibite (outside its cone).
        let ahead = world
            .pellets
            .spawn_with_energy(MaterialKind::Plant, 200.0, Vec2::Y * 6.0)
            .expect("pellet");
        let behind = world
            .pellets
            .spawn_with_energy(MaterialKind::Plant, 200.0, Vec2::Y * -6.0)
            .expect("pellet");
        world.sync_pellet_hash();
        {
            let throttle = world.bibites.sense_throttle_mut(id).expect("throttle");
            throttle.brain_counter = world.settings.brain_tps - 1;
            throttle.lookup_counter = world.settings.vision_lookup_updates - 1;
            throttle.sense_counter = world.settings.vision_sense_updates - 1;
        }
        world.step_sensing();
        let record = world.bibites.get(id).expect("record");
        let view = world.pellets.get(ahead).expect("pellet");
        let view_radius = record.genome.gene(Gene::ViewRadius) * record.derived.d1_size;
        // The weight of `FieldOfView.ComputeSenses`: (1.05 - d / R)^2 * size term * (1.05 - |angle| / (A / 2)), here at angle 0.
        let distance = 6.0 - view.radius;
        let size_term = view.amount / NORMAL_AMOUNT_AT_SCALE1;
        let expected = (1.05 - distance / view_radius).powi(2) * size_term * 1.05;
        let targets = world.fov_targets(id).expect("targets");
        let (plants, sum, max) = targets.channel(TargetKind::Plant);
        assert_eq!(plants.len(), 1, "only the plant ahead is in the cone");
        assert_ne!(plants[0].key, crate::body::pellet_tag(behind));
        assert_eq!(plants[0].key, crate::body::pellet_tag(ahead));
        assert!(
            (plants[0].weight - expected).abs() <= 1e-4 * expected.abs().max(1.0),
            "{} vs {expected}",
            plants[0].weight
        );
        assert_eq!((sum, max), (plants[0].weight, plants[0].weight));
        assert!((plants[0].scale - size_term.sqrt()).abs() < 1e-6);
        assert_eq!(plants[0].pos, view.pos);
        // The sensor agrees on the geometry: one plant in view, so its closeness is 1 - distance / R.
        assert!((record.senses.plant_closeness - (1.0 - distance / view_radius)).abs() < 1e-4);
        // A bibite that is not there has no targets.
        let gone = BibiteId::from_handle(crate::arena::Handle::new(999, 1));
        assert!(world.fov_targets(gone).is_none());
    }

    #[test]
    fn checkpoint_100k_scale_is_rejected_by_preflight() {
        // ~425 MB estimated for 100k, beyond the 256 MiB payload cap; capture
        // must return LimitExceeded instead of panicking.
        let estimate = checkpoint_payload_estimate(100_000, 10_000);
        assert!(estimate > crate::sim::MAX_PAYLOAD_BYTES);
        let ok = checkpoint_payload_estimate(10_000, 2_000);
        assert!(ok < crate::sim::MAX_PAYLOAD_BYTES);
    }

    #[test]
    #[ignore = "large checkpoint scale (5k/10k entities)"]
    fn checkpoint_large_world_5k_10k_roundtrip() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::settings::{BibiteSpawn as SettingsSpawn, SpawnType};

        fn large(count: usize) -> World {
            let mut settings = default_settings();
            settings.independents.simulation_size = 2000.0 * (count as f32 / 2000.0).sqrt();
            let mut world = World::new(settings, scenario_with_zone_group(), 123).expect("world");
            world.seed_scenario_world();
            world.set_templates(vec![TemplateSource::new(
                "starter",
                Genome::starter(),
                GenomeMeta::default(),
                Brain::starter(),
            )]);
            world.bibite_spawns = vec![SettingsSpawn {
                path: "starter".to_owned(),
                minimum: count as i32,
                spawn_type: SpawnType::OneTime,
                ..SettingsSpawn::game_defaults()
            }];
            let spawned = world.spawn_initial_population();
            assert_eq!(spawned, count);
            world
        }

        for count in [5000usize, 10000] {
            let world = large(count);
            let started = std::time::Instant::now();
            let snapshot = world
                .capture_checkpoint_state()
                .expect("capture large checkpoint");
            let captured = started.elapsed();
            let encode_started = std::time::Instant::now();
            let bytes = snapshot.encode().expect("encode large snapshot");
            let encoded = encode_started.elapsed();
            let decode_started = std::time::Instant::now();
            let decoded = crate::sim::SimSnapshot::decode(&bytes).expect("decode large snapshot");
            let decoded_time = decode_started.elapsed();
            let mut restored = large(count);
            let restored_started = std::time::Instant::now();
            restored
                .restore_checkpoint_state(&decoded)
                .expect("restore large checkpoint");
            let restored_time = restored_started.elapsed();
            assert_eq!(
                crate::sim::state_fingerprint(&restored),
                crate::sim::state_fingerprint(&world)
            );
            eprintln!(
                "large checkpoint {count}: capture={captured:?} encode={encoded:?} decode={decoded_time:?} restore={restored_time:?} bytes={} extensions={} chunks={}",
                bytes.len(),
                snapshot.extensions.len(),
                decoded.extensions.len()
            );
        }
    }

    #[test]
    fn checkpoint_round_trip_preserves_empty_world_control_state() {
        let mut source =
            World::new(default_settings(), scenario_with_zone_group(), 73).expect("world");
        source.seed_scenario_world();
        source.run(10);
        let snapshot = source.capture_checkpoint_state().expect("capture");
        let bytes = snapshot.encode().expect("encode");
        let decoded = crate::sim::SimSnapshot::decode(&bytes).expect("decode");
        let mut restored =
            World::new(default_settings(), scenario_with_zone_group(), 73).expect("world");
        restored.seed_scenario_world();
        restored
            .restore_checkpoint_state(&decoded)
            .expect("restore");
        assert_eq!(restored.clock.tick(), source.clock.tick());
        assert_eq!(restored.simulated_time, source.simulated_time);
        assert_eq!(restored.rng.state(), source.rng.state());
        assert_eq!(
            crate::sim::state_fingerprint(&restored),
            crate::sim::state_fingerprint(&source)
        );
        assert_eq!(
            restored.zones.encode_runtime(),
            source.zones.encode_runtime()
        );
    }

    #[test]
    fn conservation_identity_holds_without_feeding() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 71).expect("world");
        let seeded = world.seed_scenario_world().expect("seeded");
        assert!(seeded.seeded_plant_energy > 0.0);
        let start = world.conservation_snapshot();
        world.run(300);
        let end = world.conservation_snapshot();
        let residual = end.totals.plant_energy_residual(
            &start.totals,
            start.stock_plant_energy,
            end.stock_plant_energy,
        );
        let scale = start.stock_plant_energy.max(1.0);
        assert!(
            residual.abs() <= scale * 1e-9,
            "plant conservation residual {residual} (stock {scale})"
        );
        assert!(end.totals.produced_plant_energy >= start.totals.produced_plant_energy);
    }

    #[test]
    fn conservation_identity_includes_eaten_matter() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::pellet::MaterialKind;

        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 72).expect("world");
        world.seed_scenario_world();
        let mut spawn =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::ZERO;
        spawn.rot = 0.0;
        let id = world.bibites.spawn(spawn).expect("bibite");
        world.register_bibite(id);
        let pellet = world
            .pellets
            .spawn_with_energy(MaterialKind::Plant, 200.0, Vec2::Y * 6.0)
            .expect("pellet");
        world.sync_pellet_hash();
        let start = world.conservation_snapshot();
        world.run(300);
        let end = world.conservation_snapshot();
        assert!(
            end.totals.consumed_plant_u2 > start.totals.consumed_plant_u2,
            "expected plant intake to be accounted"
        );
        let residual = end.totals.plant_energy_residual(
            &start.totals,
            start.stock_plant_energy,
            end.stock_plant_energy,
        );
        let scale = start.stock_plant_energy.max(1.0);
        assert!(
            residual.abs() <= scale * 1e-9,
            "plant conservation residual with feeding {residual} (stock {scale}, pellet {pellet:?})"
        );
    }

    /// A tester's report: "no bibites spawned from this spawner". A default bibite added to a world that is already running (the in-game Default Bibites panel
    /// adds the row with `set_bibite_spawns`), or one a save carries, spawns its lineage up to the row's minimum (`BibiteSpawner.SpawnEntity`).
    #[test]
    fn a_spawner_row_added_to_a_running_world_spawns() {
        use crate::settings::{BibiteSpawn, SpawnType, ZoneGroupSettings};
        let template = |name: &str| {
            TemplateSource::new(
                name,
                crate::genome::Genome::starter(),
                crate::genome::GenomeMeta::default(),
                crate::brain::Brain::starter(),
            )
        };
        let scenario = ScenarioData {
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            ..ScenarioData::default()
        };
        let mut world = World::new(default_settings(), scenario, 41).expect("world");
        world.set_templates(vec![template("Basic bibite.bb8template")]);
        assert!(world.bibites.is_empty());
        let row = BibiteSpawn {
            path: "Basic bibite.bb8template".to_owned(),
            minimum: 5,
            spawn_type: SpawnType::Continuous,
            ..BibiteSpawn::game_defaults()
        };
        world.set_bibite_spawns(vec![row]).expect("row");
        world.run(30 * 12);
        assert_eq!(
            world.bibites.len(),
            5,
            "the spawner brings the lineage to the row's minimum"
        );
    }

    /// The game resumes the spawner after a load (`SaveSystem` -> `SimulationManager.ResumeSpawners` -> `BibiteSpawner.StartSpawner`): a save whose scenario has a
    /// default bibite below its minimum spawns more.
    #[test]
    fn a_loaded_world_resumes_its_spawner() {
        use crate::settings::{BibiteSpawn, SpawnType, ZoneGroupSettings};
        let row = BibiteSpawn {
            path: "starter".to_owned(),
            minimum: 4,
            spawn_type: SpawnType::Continuous,
            ..BibiteSpawn::game_defaults()
        };
        let scenario = ScenarioData {
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            bibite_spawns: vec![row],
            ..ScenarioData::default()
        };
        let template = TemplateSource::new(
            "starter",
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter(),
        );
        let mut world = World::new(default_settings(), scenario, 43).expect("world");
        world.set_templates(vec![template]);
        assert!(!world.fresh_scenario_spawner_started());
        world.resume_spawner_after_load();
        assert!(world.fresh_scenario_spawner_started());
        world.run(30 * 10);
        assert_eq!(
            world.bibites.len(),
            4,
            "a loaded world's spawner brings the lineage to the minimum"
        );
    }

    #[test]
    fn fresh_scenario_spawner_matches_game_cadence() {
        use crate::settings::{BibiteSpawn, SpawnType, ZoneGroupSettings};
        let row = BibiteSpawn {
            path: "starter".to_owned(),
            minimum: 10,
            spawn_type: SpawnType::Continuous,
            ..BibiteSpawn::game_defaults()
        };
        let scenario = ScenarioData {
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            bibite_spawns: vec![row],
            ..ScenarioData::default()
        };
        let template = TemplateSource::new(
            "starter",
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter(),
        );
        let mut world = World::new(default_settings(), scenario, 39).expect("world");
        world.set_templates(vec![template]);
        assert!(!world.fresh_scenario_spawner_started());
        // Game coroutine's first iteration is immediate (`yield return null`):
        // a fresh scenario has 1 bibite at t=0.
        assert_eq!(world.start_fresh_scenario_spawner(), 1);
        assert_eq!(world.bibites.len(), 1);
        assert!(world.fresh_scenario_spawner_started());

        // One bibite per simulated second at virginSpawnRate=1 (30 TPS default).
        world.run(29);
        assert_eq!(world.bibites.len(), 1);
        world.run(1);
        assert_eq!(world.bibites.len(), 2, "first 1 s interval");
        world.run(30 * 7);
        assert_eq!(world.bibites.len(), 9, "8 s after start");
        world.run(30);
        assert_eq!(world.bibites.len(), 10, "minimum reached at 9 s");
        world.run(30 * 5);
        assert_eq!(world.bibites.len(), 10, "spawner pauses at the minimum");
        assert_eq!(world.bibite_spawns[0].total_spawned, 10);
    }

    #[test]
    fn scenario_spawn_positions_are_inside_zone_shapes() {
        use crate::settings::{BibiteSpawn, SpawnDistribution};

        // Ring-like long thin Rect: the old generic-disc sampler used the shape
        // radius (48,750 for Ring) and spawned thousands of units outside it.
        let mut zone = crate::settings::ZoneSettings::game_defaults();
        zone.name = "strip".to_owned();
        zone.zone_id = Some(0);
        zone.material = Some(crate::settings::MaterialKind::Plant);
        zone.distribution = SpawnDistribution::Rect;
        zone.pos_x = 0.0;
        zone.pos_y = 0.0;
        zone.radius_is_relative = true;
        zone.width_relative = 1.9;
        zone.height_relative = 0.05;
        let row = BibiteSpawn {
            path: "starter".to_owned(),
            minimum: 10,
            ..BibiteSpawn::game_defaults()
        };
        let scenario = ScenarioData {
            zones: vec![zone],
            bibite_spawns: vec![row],
            ..ScenarioData::default()
        };
        let template = TemplateSource::new(
            "starter",
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter(),
        );

        let mut world = World::new(default_settings(), scenario.clone(), 45).expect("world");
        world.seed_scenario_world();
        world.set_templates(vec![template.clone()]);
        world.start_fresh_scenario_spawner();
        while world.bibites.len() < 10 {
            world.step_spawner(1.0);
        }
        assert_eq!(world.bibites.len(), 10);
        for (_, _, motion) in world.bibites.iter_with_motion() {
            assert!(
                world.zones.zones[0].contains(motion.pos),
                "spawn outside zone: {:?}",
                motion.pos
            );
        }

        // The legacy immediate path must use the same sampler.
        let mut world = World::new(default_settings(), scenario, 46).expect("world");
        world.set_templates(vec![template]);
        assert_eq!(world.spawn_initial_population(), 10);
        for (_, _, motion) in world.bibites.iter_with_motion() {
            assert!(
                world.zones.zones[0].contains(motion.pos),
                "initial spawn outside zone: {:?}",
                motion.pos
            );
        }
    }

    #[test]
    fn runtime_spawned_starter_eats_pellet_at_mouth() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::pellet::MaterialKind;

        // Deterministic feeding-path regression: place the pellet directly at
        // the mouth instead of relying on a starter brain to forage (Ring
        // starters are known-poor foragers; see docs/PARITY_ROUND2.md §8/§9).
        let mut world = World::new(default_settings(), ScenarioData::default(), 48).expect("world");
        let mut spawn =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::ZERO;
        spawn.rot = 0.0;
        let id = world.bibites.spawn(spawn).expect("bibite");
        world.register_bibite(id);
        let up = Vec2::Y;
        let pellet = world
            .pellets
            .spawn_with_energy(MaterialKind::Plant, 200.0, up * 6.0)
            .expect("pellet");
        world.sync_pellet_hash();
        let before = world.pellets.get(pellet).expect("pellet").amount;
        let mut max_stomach = 0.0f32;
        for _ in 0..300 {
            world.tick();
            if let Some(record) = world.bibites.get(id) {
                max_stomach =
                    max_stomach.max(record.stomach.contents().map(|c| c.amount).sum::<f32>());
            }
        }
        let after = world.pellets.get(pellet).map_or(0.0, |p| p.amount);
        assert!(
            after < before - 1.0 || max_stomach > 0.0,
            "runtime-spawned starter did not feed: amount {before}->{after}, stomach {max_stomach}"
        );
    }

    #[test]
    fn spawn_row_zone_is_honoured() {
        use crate::settings::{BibiteSpawn, SpawnDistribution};

        let mut zones = Vec::new();
        for x in [-0.5f32, 0.5] {
            let mut zone = crate::settings::ZoneSettings::game_defaults();
            zone.name = format!("zone{x}");
            zone.material = Some(crate::settings::MaterialKind::Plant);
            zone.distribution = SpawnDistribution::Rect;
            zone.pos_x = x;
            zone.pos_y = 0.0;
            zone.radius_is_relative = true;
            zone.width_relative = 0.1;
            zone.height_relative = 0.1;
            zones.push(zone);
        }
        let row = BibiteSpawn {
            path: "starter".to_owned(),
            minimum: 6,
            spawn_zone: Some(1),
            ..BibiteSpawn::game_defaults()
        };
        let scenario = ScenarioData {
            zones,
            bibite_spawns: vec![row],
            ..ScenarioData::default()
        };
        let mut world = World::new(default_settings(), scenario, 49).expect("world");
        world.set_templates(vec![TemplateSource::new(
            "starter",
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter(),
        )]);
        world.start_fresh_scenario_spawner();
        while world.bibites.len() < 6 {
            world.step_spawner(1.0);
        }
        for (_, _, motion) in world.bibites.iter_with_motion() {
            assert!(
                world.zones.zones[1].contains(motion.pos),
                "spawn_zone=1 but spawn landed outside target zone: {:?}",
                motion.pos
            );
        }
    }

    #[test]
    fn fresh_scenario_spawner_is_deterministic_and_off_for_loaded_worlds() {
        use crate::settings::{BibiteSpawn, ZoneGroupSettings};
        let row = BibiteSpawn {
            path: "starter".to_owned(),
            minimum: 5,
            ..BibiteSpawn::game_defaults()
        };
        let scenario = ScenarioData {
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            bibite_spawns: vec![row],
            ..ScenarioData::default()
        };
        let template = TemplateSource::new(
            "starter",
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter(),
        );
        let build = || {
            let mut world = World::new(default_settings(), scenario.clone(), 41).expect("world");
            world.set_templates(vec![template.clone()]);
            world.start_fresh_scenario_spawner();
            world.run(30 * 4);
            world
        };
        let a = build();
        let b = build();
        let positions_a: Vec<Vec2> = a
            .bibites
            .iter_with_motion()
            .map(|(_, _, motion)| motion.pos)
            .collect();
        let positions_b: Vec<Vec2> = b
            .bibites
            .iter_with_motion()
            .map(|(_, _, motion)| motion.pos)
            .collect();
        assert_eq!(positions_a, positions_b);
        assert_eq!(a.bibites.len(), b.bibites.len());

        // A freshly constructed world (the save-load path) has no fresh spawner.
        let loaded = World::new(default_settings(), ScenarioData::default(), 42).expect("world");
        assert!(!loaded.fresh_scenario_spawner_started());
    }

    #[test]
    fn spawner_initial_population_is_deterministic_and_limited() {
        use crate::settings::{BibiteSpawn, SpawnType, ZoneGroupSettings};
        let row = BibiteSpawn {
            path: "starter".to_owned(),
            minimum: 3,
            spawn_type: SpawnType::Continuous,
            ..BibiteSpawn::game_defaults()
        };
        let scenario = ScenarioData {
            zone_groups: vec![ZoneGroupSettings::game_defaults()],
            bibite_spawns: vec![row],
            ..ScenarioData::default()
        };
        let template = TemplateSource::new(
            "starter",
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter(),
        );
        let mut a = World::new(default_settings(), scenario.clone(), 31).expect("world a");
        a.set_templates(vec![template.clone()]);
        assert_eq!(a.spawn_initial_population(), 3);
        assert_eq!(a.bibites.len(), 3);
        assert_eq!(a.bibite_spawns[0].total_spawned, 3);
        // The table is satisfied; the continuous spawner tops nothing up.
        assert_eq!(a.step_spawner(5.0), 0);
        assert_eq!(a.spawn_initial_population(), 0);

        let mut b = World::new(default_settings(), scenario, 31).expect("world b");
        b.set_templates(vec![template]);
        b.spawn_initial_population();
        let positions_a: Vec<Vec2> = a
            .bibites
            .iter_with_motion()
            .map(|(_, _, motion)| motion.pos)
            .collect();
        let positions_b: Vec<Vec2> = b
            .bibites
            .iter_with_motion()
            .map(|(_, _, motion)| motion.pos)
            .collect();
        assert_eq!(positions_a, positions_b);
    }

    #[test]
    fn scene_round_trip_time_and_loaded_egg() {
        use crate::body::EggSave;
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world = World::new(default_settings(), ScenarioData::default(), 21).expect("world");
        world.run(30);
        let scene = world.scene();
        assert!((scene.simulated_time - 1.0).abs() < 1e-6);

        let mut loaded =
            World::new(default_settings(), ScenarioData::default(), 22).expect("world");
        loaded.restore_scene(scene.clone());
        assert_eq!(loaded.scene(), scene);
        loaded.set_simulated_time(123.5);
        let sample = loaded.sample_stats();
        assert!((sample.t - 123.5).abs() < 1e-3);

        let egg = loaded.spawn_loaded_egg(EggSave {
            pos: Vec2::new(5.0, 5.0),
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome: Genome::starter(),
            meta: GenomeMeta::default(),
            brain: Brain::starter(),
            energy: 10.0,
            hatch_progress: 0.0,
            hatch_time: 100.0,
            total_required_energy: 5.0,
            is_hatching: true,
            aborting: false,
            birth_orientation: -Vec2::Y,
            size_gene: 1.0,
        });
        assert!(loaded.eggs.get(egg).is_some());
        assert!(loaded.hash.contains(egg.handle(), SpatialClass::Egg));
        loaded.rebuild_hashes();
        assert!(loaded.hash.contains(egg.handle(), SpatialClass::Egg));
    }

    // ----- W4c: WorldContents round-trip -----

    #[test]
    fn contents_round_trip_empty_world() {
        let world = World::new(default_settings(), ScenarioData::default(), 5).expect("world");
        let contents = world.to_contents();
        assert_eq!(contents.seed, 5);
        assert_eq!(contents.scene, world.scene());
        let loaded = World::from_contents(contents).expect("load");
        assert_eq!(loaded.to_contents().zones, world.to_contents().zones);
        assert_eq!(loaded.settings, world.settings);
        assert_eq!(loaded.scene(), world.scene());
        assert_eq!(loaded.bibites.len(), 0);
        assert_eq!(loaded.eggs.len(), 0);
        assert_eq!(loaded.pellets.len(), 0);
        assert_eq!(loaded.tools.len(), 0);
        assert_eq!(loaded.species.species_count(), 0);
        assert_eq!(loaded.seed, 5);
    }

    #[test]
    fn loaded_save_seeds_conservation_ledger_with_initial_stock() {
        let mut source =
            World::new(default_settings(), scenario_with_zone_group(), 37).expect("world");
        source.seed_scenario_world();
        source.run(10);
        let stock = source.pellets.counts().plant_biomass;
        let loaded = World::from_contents(source.to_contents()).expect("load");
        assert!(loaded.conservation_totals().seeded_plant_energy >= stock);
    }

    #[test]
    fn parent_links_follow_the_saved_positions_through_the_contents() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};

        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 43).expect("world");
        world.seed_scenario_world();
        let first = spawn_test_bibite(&mut world, Vec2::new(10.0, 20.0));
        let second = spawn_test_bibite(&mut world, Vec2::new(-10.0, 20.0));
        let third = spawn_test_bibite(&mut world, Vec2::new(0.0, -20.0));
        let orphan = spawn_test_bibite(&mut world, Vec2::new(0.0, 30.0));
        let gone = spawn_test_bibite(&mut world, Vec2::new(0.0, 40.0));
        let lost = spawn_test_bibite(&mut world, Vec2::new(0.0, 50.0));
        world.bibites.get_mut(second).expect("second").meta.parent1 = Some(first);
        {
            let meta = &mut world.bibites.get_mut(third).expect("third").meta;
            meta.parent1 = Some(first);
            meta.parent2 = Some(second);
        }
        // The second parent counts only with a first one (`SaveSystem`).
        world.bibites.get_mut(orphan).expect("orphan").meta.parent2 = Some(first);
        // A parent that is gone leaves no link, and then the second one does not count either.
        {
            let meta = &mut world.bibites.get_mut(lost).expect("lost").meta;
            meta.parent1 = Some(gone);
            meta.parent2 = Some(first);
        }
        assert!(world.bibites.remove(gone).is_some());
        world.eggs.spawn(crate::body::EggSpawn {
            pos: Vec2::new(-10.0, 5.0),
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome: Genome::starter(),
            meta: GenomeMeta {
                parent1: Some(third),
                ..GenomeMeta::default()
            },
            brain: Brain::starter(),
            energy: 20.0,
            hatch_time: 100.0,
            total_required_energy: 5.0,
            birth_orientation: -Vec2::Y,
        });
        let contents = world.to_contents();
        assert_eq!(contents.bibites.len(), 5);
        assert_eq!(
            contents.bibite_parents,
            vec![
                [None, None],
                [Some(0), None],
                [Some(0), Some(1)],
                [None, None],
                [None, None]
            ]
        );
        assert_eq!(contents.egg_parents, vec![[Some(2), None]]);

        let loaded = World::from_contents(contents).expect("load");
        let ids: Vec<BibiteId> = loaded.bibites.ids().collect();
        let meta = |index: usize| loaded.bibites.get(ids[index]).expect("record").meta.clone();
        assert_eq!(meta(0).parent1, None);
        assert_eq!(meta(1).parent1, Some(ids[0]));
        assert_eq!(meta(1).parent2, None);
        assert_eq!(meta(2).parent1, Some(ids[0]));
        assert_eq!(meta(2).parent2, Some(ids[1]));
        assert_eq!((meta(3).parent1, meta(3).parent2), (None, None));
        assert_eq!((meta(4).parent1, meta(4).parent2), (None, None));
        let egg = loaded.eggs.ids().next().expect("egg");
        assert_eq!(
            loaded.eggs.get(egg).expect("egg").meta.parent1,
            Some(ids[2])
        );
    }

    #[test]
    fn contents_round_trip_populated_world() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        use crate::pheromone::PheroEmission;
        use crate::tools::{ColorKiller, PheroTower, RadTower};

        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 41).expect("world");
        world.seed_scenario_world();
        let _bibite = spawn_test_bibite(&mut world, Vec2::new(10.0, 20.0));
        world.eggs.spawn(crate::body::EggSpawn {
            pos: Vec2::new(-10.0, 5.0),
            vel: Vec2::ZERO,
            rot: 0.0,
            ang_vel: 0.0,
            genome: Genome::starter(),
            meta: GenomeMeta::default(),
            brain: Brain::starter(),
            energy: 20.0,
            hatch_time: 100.0,
            total_required_energy: 5.0,
            birth_orientation: -Vec2::Y,
        });
        world.add_rad_tower(RadTower::new(1, Vec2::ZERO, 2000.0));
        world.add_phero_tower(PheroTower::new(2, Vec2::new(5.0, 0.0)));
        world.add_color_killer(ColorKiller::new(3, Vec2::new(-5.0, 0.0)));
        // Attach the rad tower to zone 0 (runtime id) for attachment remapping.
        let zone0 = world.zones.zones[0].id;
        if let Some(tool) = world
            .tools
            .get_mut(crate::tools::ToolStore::tool_id_at(0).unwrap())
        {
            tool.base_mut().attached_zone = Some(zone0);
        }
        if let Some(spot) = world.pheromones.emit(PheroEmission {
            pos: Vec2::new(1.0, 2.0),
            heading: Vec2::Y,
            strength: [3.0, 2.0, 1.0],
            dissipate: true,
            owner_tool: None,
        }) {
            world.register_pheromone(spot);
        }
        world.run(5);
        let contents = world.to_contents();
        assert_eq!(contents.bibites.len(), 1);
        assert_eq!(contents.eggs.len(), 1);
        assert!(contents.pellets.len() > 10);
        assert!(!contents.pheromones.is_empty());
        assert_eq!(
            (
                contents.rad_towers.len(),
                contents.phero_towers.len(),
                contents.color_killers.len()
            ),
            (1, 1, 1)
        );

        let loaded = World::from_contents(contents.clone()).expect("load");
        // Save-shape (generation-0) attached zone is remapped to the runtime id.
        assert_eq!(
            loaded
                .tools
                .get(crate::tools::ToolStore::tool_id_at(0).unwrap())
                .map(|tool| tool.base().attached_zone),
            Some(Some(loaded.zones.zones[0].id))
        );
        let again = loaded.to_contents();
        assert_eq!(again.settings, contents.settings);
        assert_eq!(again.scene, contents.scene);
        assert_eq!(again.zones, contents.zones);
        assert_eq!(again.zone_groups, contents.zone_groups);
        assert_eq!(again.settings_changers, contents.settings_changers);
        assert_eq!(again.rad_towers, contents.rad_towers);
        assert_eq!(again.phero_towers, contents.phero_towers);
        assert_eq!(again.color_killers, contents.color_killers);
        assert_eq!(again.pellets, contents.pellets);
        assert_eq!(again.pheromones, contents.pheromones);
        assert_eq!(again.eggs.len(), contents.eggs.len());
        assert_eq!(again.bibites.len(), contents.bibites.len());
        assert_eq!(again.seed, contents.seed);
        assert_eq!(again.data_bin, contents.data_bin);
        assert_eq!(again.species, contents.species);
        // Loaded entity gets a valid hash entry and the same body-save data.
        let loaded_bibite = loaded.bibites.ids().next().expect("bibite");
        assert!(
            loaded
                .hash
                .contains(loaded_bibite.handle(), SpatialClass::Bibite)
        );
        assert_eq!(
            loaded.bibites.to_save(loaded_bibite).map(|save| save.pos),
            Some(contents.bibites[0].pos)
        );
    }

    #[test]
    fn contents_load_then_run_is_deterministic() {
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 43).expect("world");
        world.seed_scenario_world();
        spawn_test_bibite(&mut world, Vec2::new(30.0, 30.0));
        spawn_test_bibite(&mut world, Vec2::new(-30.0, 10.0));
        world.run(20);
        let contents = world.to_contents();
        let mut a = World::from_contents(contents.clone()).expect("a");
        let mut b = World::from_contents(contents).expect("b");
        a.run(100);
        b.run(100);
        let sample_a = a.sample_stats();
        let sample_b = b.sample_stats();
        assert_eq!(
            crate::sim::sample_fingerprint(&sample_a),
            crate::sim::sample_fingerprint(&sample_b)
        );
        assert_eq!(
            crate::sim::state_fingerprint(&a),
            crate::sim::state_fingerprint(&b)
        );
        for id in a.bibites.ids() {
            assert!(a.hash.contains(id.handle(), SpatialClass::Bibite));
        }
        for id in a.pellets.ids() {
            assert!(a.hash.contains(id.handle(), SpatialClass::Pellet));
        }
    }

    #[test]
    fn contents_rejects_invalid_pellet() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 7).expect("world");
        world
            .pellets
            .spawn(PelletSpawn::new(MaterialKind::Plant, 10.0, Vec2::ZERO));
        let mut contents = world.to_contents();
        contents.pellets[0].amount = 0.0;
        assert!(matches!(
            World::from_contents(contents),
            Err(Error::InvalidData(_))
        ));
    }

    // ----- PERF-31: phase audit harness (manual, release) -----

    fn audit_world(count: usize) -> World {
        audit_world_with(count, default_settings())
    }

    fn audit_world_with(count: usize, settings: SimSettings) -> World {
        use crate::body::SpawnVitals;
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world =
            World::new(settings.clone(), scenario_with_zone_group(), 1234).expect("world");
        world.seed_scenario_world();
        let genome = Genome::starter();
        let brain = Brain::starter();
        let min = world.bounds.min();
        let max = world.bounds.max();
        let margin = (max - min).length() * 0.05;
        let low = min + Vec2::splat(margin);
        let high = max - Vec2::splat(margin);
        for index in 0..count {
            // Match the CLI synthetic spawner: deterministic spread positions.
            let mut rng = world
                .rng
                .fork(0xB1B1_7E50 ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let pos = Vec2::new(rng.f32_range(low.x, high.x), rng.f32_range(low.y, high.y));
            let rot = rng.f32_range(0.0, std::f32::consts::TAU);
            let mut spawn = BibiteSpawn::new(genome.clone(), GenomeMeta::default(), brain.clone());
            spawn.vitals = SpawnVitals::Adult;
            spawn.pos = pos;
            spawn.rot = rot;
            if let Ok(id) = world.bibites.spawn(spawn) {
                // Worst-case sensing cadence: next body tick is a brain tick and
                // a sense refresh is due.
                if let Some(throttle) = world.bibites.sense_throttle_mut(id) {
                    throttle.brain_counter = settings.brain_tps.saturating_sub(1);
                    throttle.lookup_counter = settings.vision_lookup_updates;
                    throttle.sense_counter = settings.vision_sense_updates;
                }
                world.register_bibite(id);
            }
        }
        world
    }

    fn print_phase_table(label: &str, world: &World, wall: std::time::Duration) {
        let timings = world.phase_timings();
        let ticks = timings.ticks.max(1);
        println!(
            "{label}: ticks={} wall={:.3} ms/tick={:.3}",
            timings.ticks,
            wall.as_secs_f64() * 1000.0,
            wall.as_secs_f64() * 1000.0 / ticks as f64
        );
        let mut rows: Vec<(crate::sim::Phase, f64, f64)> = crate::sim::Phase::ALL
            .iter()
            .map(|&phase| {
                (
                    phase,
                    timings.nanos(phase) as f64 / ticks as f64 / 1_000_000.0,
                    timings.share(phase) * 100.0,
                )
            })
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (phase, ms, pct) in rows {
            if ms > 0.000_1 {
                println!("  {:<16} {:>9.3} ms/tick  {:>5.1}%", phase.name(), ms, pct);
            }
        }
    }

    // ----- PERF-35: serial/parallel sensing equivalence -----

    #[test]
    fn parallel_sensing_is_bit_identical_to_serial() {
        let build = || audit_world(500);
        let mut serial = build();
        serial.set_threads(1);
        let mut parallel4 = build();
        parallel4.set_threads(4);
        let mut parallel8 = build();
        parallel8.set_threads(8);
        assert_eq!(serial.threads(), 1);
        assert_eq!(parallel4.threads(), 4);
        assert_eq!(parallel8.threads(), 8);

        serial.run(100);
        parallel4.run(100);
        parallel8.run(100);

        let serial_state = crate::sim::state_fingerprint(&serial);
        assert_eq!(
            serial_state,
            crate::sim::state_fingerprint(&parallel4),
            "4-thread sensing must match serial state"
        );
        assert_eq!(
            serial_state,
            crate::sim::state_fingerprint(&parallel8),
            "8-thread sensing must match serial state"
        );
        let serial_sample = serial.sample_stats();
        let parallel_sample = parallel4.sample_stats();
        assert_eq!(
            crate::sim::sample_fingerprint(&serial_sample),
            crate::sim::sample_fingerprint(&parallel_sample)
        );
        for (a, b) in serial.bibites.iter().zip(parallel4.bibites.iter()) {
            assert_eq!(a.0, b.0);
            assert_eq!(a.1.senses, b.1.senses);
        }
    }

    /// The first byte at which two encoded checkpoints differ (for a readable failure).
    fn first_difference(a: &[u8], b: &[u8]) -> String {
        match a.iter().zip(b.iter()).position(|(x, y)| x != y) {
            Some(at) => format!("first difference at byte {at} of {} / {}", a.len(), b.len()),
            None => format!(
                "one is a prefix of the other ({} / {} bytes)",
                a.len(),
                b.len()
            ),
        }
    }

    /// A world of `count` adults packed into a square `side` units wide, so that bodies overlap, bite and collide (the
    /// spread `audit_world` has almost no contacts).
    fn packed_world(count: usize, side: f32) -> World {
        packed_world_with(count, side, default_settings())
    }

    /// [`packed_world`] with other settings.
    fn packed_world_with(count: usize, side: f32, settings: SimSettings) -> World {
        packed_world_of(count, side, settings, |_| crate::body::SpawnVitals::Adult)
    }

    /// [`packed_world`] with other settings and `vitals(index)` for the spawn modes (babies grow, which changes what a biter
    /// sees of them from one moment of the tick to the next).
    fn packed_world_of(
        count: usize,
        side: f32,
        settings: SimSettings,
        vitals: impl Fn(usize) -> crate::body::SpawnVitals,
    ) -> World {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world = World::new(settings, scenario_with_zone_group(), 4321).expect("world");
        world.seed_scenario_world();
        for index in 0..count {
            let mut rng = world
                .rng
                .fork(0xB1B1_7E50 ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut spawn =
                BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
            spawn.vitals = vitals(index);
            spawn.pos = Vec2::new(
                rng.f32_range(-side / 2.0, side / 2.0),
                rng.f32_range(-side / 2.0, side / 2.0),
            );
            spawn.rot = rng.f32_range(0.0, std::f32::consts::TAU);
            if let Ok(id) = world.bibites.spawn(spawn) {
                world.register_bibite(id);
            }
        }
        world
    }

    /// A bibite out of energy that is set to produce eggs, with a Want2Heal output that is a number (0, 0.5) and one that is NaN: in
    /// every case it starves to death and lays nothing. The healing runs last in a turn and adds `hp` after its own spend, and a NaN
    /// output makes `hp` the whole missing health (`min` of a NaN is the other number, in the game's `Mathf.Min` too): the lethal spends
    /// of the turn were undone, and the bibite lived on, and laid eggs, on health alone. That is how the glitch save of 2026-11-13
    /// grew 257,000 bibites that no ecology could feed (a death in a `UseEnergy` stands, as in the game's `Hurting` -> `Die()`).
    #[test]
    fn a_bibite_out_of_energy_dies_whatever_its_want2heal_output_is() {
        use crate::body::SpawnVitals;
        use crate::brain::{ALL_OUTPUTS, Brain, N_OUTPUTS, Output};
        use crate::genome::{Genome, GenomeMeta};
        let mut settings = default_settings();
        // The brains never step, so the outputs set by hand stay as they are.
        settings.brain_tps = 1_000_000;
        settings.independents.limit_bibite_birth = false;
        let mut world = World::new(settings, ScenarioData::default(), 5).expect("world");
        let want = [0.0, 0.5, f32::NAN];
        let mut ids = Vec::new();
        for index in 0..want.len() {
            let mut spawn =
                BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
            spawn.vitals = SpawnVitals::Adult;
            spawn.pos = Vec2::new(index as f32 * 3000.0, 0.0);
            let id = world.bibites.spawn(spawn).expect("spawn");
            world.register_bibite(id);
            ids.push(id);
        }
        for (id, heal) in ids.iter().zip(want) {
            let record = world.bibites.get_mut(*id).expect("record");
            let mut out = [0.0f32; N_OUTPUTS];
            out[Output::Want2Lay.index()] = 1.0;
            out[Output::EggProduction.index()] = 1.0;
            out[Output::Want2Heal.index()] = heal;
            for output in ALL_OUTPUTS {
                record.brain.set_output_value(output, out[output.index()]);
            }
            record.body.energy.amount = 0.0;
            record.egg_layer.is_mature = true;
        }
        world.run(900);
        for (id, heal) in ids.iter().zip(want) {
            let record = world.bibites.get(*id);
            assert!(
                record.is_none_or(|record| record.body.dead),
                "Want2Heal {heal}: the bibite without energy is alive after 30 s"
            );
            assert_eq!(
                record.map_or(0, |record| record.egg_layer.n_laid),
                0,
                "Want2Heal {heal}: a bibite without energy laid eggs"
            );
        }
        assert_eq!(world.eggs.len(), 0);
    }

    /// `count` upright adults on one vertical line (`spacing` apart): every body's box starts at exactly the same x, so the
    /// broadphase's x order is all ties and its result must not depend on how the sort or the sweep is split.
    fn lined_world(count: usize, spacing: f32) -> World {
        use crate::body::SpawnVitals;
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 777).expect("world");
        world.seed_scenario_world();
        for index in 0..count {
            let mut spawn =
                BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
            spawn.vitals = SpawnVitals::Adult;
            spawn.pos = Vec2::new(0.0, index as f32 * spacing);
            spawn.rot = 0.0;
            if let Ok(id) = world.bibites.spawn(spawn) {
                world.register_bibite(id);
            }
        }
        world
    }

    /// Runs the worlds `rounds` times `ticks` ticks and compares their whole checkpoints (every body, pellet, egg and
    /// RNG state, as bytes) with the first one's after each round.
    fn assert_same_checkpoints(worlds: Vec<(String, World)>, rounds: usize, ticks: u64) {
        let _ = run_same_checkpoints(worlds, rounds, ticks, |_, _| {});
    }

    /// [`assert_same_checkpoints`] with `prepare(world, round)` called on every world before each round; hands the worlds
    /// back for a look at their counters.
    fn run_same_checkpoints(
        mut worlds: Vec<(String, World)>,
        rounds: usize,
        ticks: u64,
        prepare: impl Fn(&mut World, usize),
    ) -> Vec<(String, World)> {
        for round in 1..=rounds {
            for (_, world) in &mut worlds {
                prepare(world, round);
                world.run(ticks);
            }
            let encode = |world: &World| {
                world
                    .capture_checkpoint_state()
                    .expect("checkpoint")
                    .encode()
                    .expect("encoded checkpoint")
            };
            let expected = encode(&worlds[0].1);
            for (name, world) in &worlds[1..] {
                let actual = encode(world);
                assert!(
                    actual == expected,
                    "{name} differs from {} after {} ticks: {}",
                    worlds[0].0,
                    round as u64 * ticks,
                    first_difference(&expected, &actual)
                );
            }
        }
        worlds
    }

    /// Every stage that can run on the worker pool (body pass A, the physics bridge and stages, the brain batches,
    /// sensing) with its gate lowered to 1, against the serial tick: the whole checkpoint, byte for byte, as the run goes
    /// on.
    #[test]
    fn every_parallel_stage_is_bit_identical_to_serial() {
        let build = |threads: usize| {
            let mut world = audit_world(700);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world
        };
        assert_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1)),
                ("3 threads".to_owned(), build(3)),
                ("8 threads".to_owned(), build(8)),
            ],
            5,
            12,
        );
    }

    /// The pellet decay, the producers' look at every record and the zones' recounts on the pool (their gates lowered to 1), against
    /// the serial tick, with twenty source bibites, plenty of meat that rots at once and a decay pass in every tick (so the chops, the
    /// removals and the pellets that take the freed slots follow each other all the time): the whole checkpoint, byte for byte.
    #[test]
    fn decay_producers_and_recounts_on_the_pool_give_the_serial_worlds_results() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let build = |threads: usize| {
            let mut world = audit_world(200);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            for index in 0..20 {
                let meta = GenomeMeta {
                    is_source: true,
                    ..GenomeMeta::default()
                };
                let mut spawn = BibiteSpawn::new(Genome::starter(), meta, Brain::starter());
                spawn.vitals = crate::body::SpawnVitals::Adult;
                spawn.pos = Vec2::new(index as f32 * 40.0 - 400.0, 25.0);
                let id = world.bibites.spawn(spawn).expect("source bibite");
                world.register_bibite(id);
            }
            for index in 0..1_500usize {
                let pos = Vec2::new(
                    ((index * 37) % 900) as f32 - 450.0,
                    ((index * 91) % 700) as f32 - 350.0,
                );
                let amount = 3.0 + ((index * 13) % 40) as f32;
                let _ = world.spawn_pellet_with_amount(MaterialKind::Meat, pos, amount);
            }
            world.decay = DecayThrottle::new(1);
            world.pellets.materials_mut().meat.decay_rate = 30.0;
            world
                .pellets
                .update_decay_parameters(MaterialKind::Meat, -5_000.0);
            world
        };
        let worlds = run_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1)),
                ("3 threads".to_owned(), build(3)),
                ("8 threads".to_owned(), build(8)),
            ],
            4,
            15,
            |_, _| {},
        );
        for (name, world) in &worlds {
            assert!(world.has_sources, "{name}");
            assert!(
                world.accounting.decayed_meat_energy > 0.0,
                "{name}: nothing decayed, the test does not look at the decay"
            );
        }
    }

    /// The grid broadphase (from a handful of bodies, the way the pool's gates lowered to 1 ask for it, on a pool of four workers or more) against the sweep
    /// (a grid gate no world reaches): the whole checkpoint, byte for byte, in a spread world and a packed one.
    #[test]
    fn the_grid_broadphase_gives_the_sweeps_worlds() {
        let build = |packed: bool, threads: usize, sweep_only: bool| {
            let mut world = if packed {
                packed_world(400, 300.0)
            } else {
                audit_world(700)
            };
            let mut gates = crate::sim::ParallelGates::EAGER;
            if sweep_only {
                gates.grid_bodies = usize::MAX;
            }
            world.set_parallel_gates(gates);
            world.set_threads(threads);
            world
        };
        for packed in [false, true] {
            assert_same_checkpoints(
                vec![
                    ("sweep".to_owned(), build(packed, 1, true)),
                    ("sweep, 8 threads".to_owned(), build(packed, 8, true)),
                    ("grid, serial".to_owned(), build(packed, 1, false)),
                    ("grid, 4 threads".to_owned(), build(packed, 4, false)),
                    ("grid, 8 threads".to_owned(), build(packed, 8, false)),
                ],
                4,
                10,
            );
        }
    }

    /// A world of sixty bibites has no stage that pays for the pool: with the sizes a world starts with (and no measuring) it ticks on
    /// the calling thread, every stage inline (the body sweep never runs on the pool), and a world of sixteen hundred bibites puts the
    /// sweep (from 1,500 records) and the rest of its stages that have the work on the pool. A world that measures its own ticks (what a
    /// new world does), whichever way it ends up running them, and the gates that put every stage on the pool from one item, give the
    /// serial worlds' checkpoints byte for byte.
    #[test]
    fn the_gates_a_world_starts_with_size_the_pool_to_the_work_with_the_serial_worlds_results() {
        let build = |bibites: usize, threads: usize, gates: Option<crate::sim::ParallelGates>| {
            let mut world = audit_world(bibites);
            assert_eq!(
                world.parallel_gates(),
                crate::sim::ParallelGates::SCALED,
                "the gates a new world has"
            );
            assert!(world.parallel_gates().adaptive, "a new world measures");
            if let Some(gates) = gates {
                world.set_parallel_gates(gates);
            }
            world.set_threads(threads);
            world
        };
        let fixed = Some(crate::sim::ParallelGates::FIXED);
        let worlds = run_same_checkpoints(
            vec![
                ("serial".to_owned(), build(60, 1, None)),
                ("8 threads, fixed sizes".to_owned(), build(60, 8, fixed)),
                ("8 threads, measuring".to_owned(), build(60, 8, None)),
                (
                    "8 threads, every stage on the pool".to_owned(),
                    build(60, 8, Some(crate::sim::ParallelGates::ALWAYS)),
                ),
            ],
            4,
            10,
            |_, _| {},
        );
        assert_eq!(
            worlds[0].1.pass_b_lanes(),
            crate::body::PassBLanes::default(),
            "serial"
        );
        assert_eq!(
            worlds[1].1.pass_b_lanes(),
            crate::body::PassBLanes::default(),
            "a world of 60 bibites has no stage with the work for the pool"
        );
        assert_eq!(
            worlds[1].1.pool_tuner_stats(),
            PoolTunerStats::default(),
            "fixed sizes do not measure"
        );
        assert!(
            worlds[3].1.pass_b_lanes().ticks > 0,
            "the gates that put every stage on the pool did not put the sweep of a world of 60 there: {:?}",
            worlds[3].1.pass_b_lanes()
        );
        let worlds = run_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1_600, 1, None)),
                ("8 threads, fixed sizes".to_owned(), build(1_600, 8, fixed)),
                ("8 threads, measuring".to_owned(), build(1_600, 8, None)),
            ],
            3,
            8,
            |_, _| {},
        );
        assert!(
            worlds[1].1.pass_b_lanes().ticks > 0,
            "no tick of a world of 1,600 bibites ran its sweep on the pool: {:?}",
            worlds[1].1.pass_b_lanes()
        );
        // The world that measures starts the way its size says (the pool, from the sizes of the first guess), so the same holds for it.
        assert!(
            worlds[2].1.pass_b_lanes().ticks > 0,
            "the measuring world of 1,600 bibites never ran a tick on the pool: {:?}",
            worlds[2].1.pass_b_lanes()
        );
    }

    /// The way a tick runs never changes what it computes, and a world may change from one way to the other tick by tick (what the
    /// pool tuner does when it probes): ticks that run inline (no handle to the pool: every stage inline) and ticks that run on the
    /// pool with every stage on it from one item, in runs of one to seven ticks of each, give the serial world's checkpoint byte for
    /// byte, in a spread of bibites and in a dense pile (contacts, welds and the solver), as the run goes on.
    #[test]
    fn a_world_switching_between_inline_and_pooled_ticks_has_the_serial_worlds_results() {
        let arms: Vec<Arm> = {
            let mut state = 0x9E37_79B9_u32;
            let mut arm = Arm::Pooled(0);
            let mut arms = Vec::new();
            while arms.len() < 70 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                for _ in 0..(1 + (state >> 28) % 7) {
                    arms.push(arm);
                }
                arm = if arm.is_pooled() {
                    Arm::Inline
                } else {
                    Arm::Pooled(0)
                };
            }
            arms
        };
        assert!(arms.contains(&Arm::Inline) && arms.contains(&Arm::Pooled(0)));
        let encode = |world: &World| {
            world
                .capture_checkpoint_state()
                .expect("checkpoint")
                .encode()
                .expect("encoded checkpoint")
        };
        type Make = fn() -> World;
        let makes: [(&str, Make); 2] = [
            ("spread of bibites", || audit_world(300)),
            ("dense pile", || packed_world(300, 70.0)),
        ];
        for (label, make) in makes {
            let mut serial = make();
            serial.set_threads(1);
            let mut mixed = make();
            mixed.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            mixed.set_threads(8);
            let mut ticks = 0;
            let mut pooled_ticks = 0;
            for round in arms.chunks(10) {
                for &arm in round {
                    serial.tick();
                    mixed.tick_in(Choice { arm, timed: false });
                    ticks += 1;
                    match arm {
                        Arm::Inline => assert!(
                            mixed.sensing_pool.is_none(),
                            "{label}: an inline tick has a handle to the pool"
                        ),
                        Arm::Pooled(_) => {
                            pooled_ticks += 1;
                            assert!(
                                mixed.sensing_pool.is_some(),
                                "{label}: a tick on the pool has no pool"
                            );
                        }
                    }
                }
                let (expected, actual) = (encode(&serial), encode(&mixed));
                assert!(
                    actual == expected,
                    "{label}: the world that changes ways differs from serial after {ticks} ticks: {}",
                    first_difference(&expected, &actual)
                );
            }
            assert!(
                mixed.pass_b_lanes().ticks > 0,
                "{label}: no tick ran its sweep on the pool"
            );
            assert!(pooled_ticks > 10 && pooled_ticks < ticks - 10);
        }
    }

    /// Every level of the pool, and inline, in runs of one to seven ticks each (the levels are different stage sizes: in a world of 300
    /// bibites level 0 has only a few stages on the pool and the last level has them all), give the serial world's checkpoint byte for byte,
    /// with the sizes a world starts with.
    #[test]
    fn a_world_that_changes_level_of_the_pool_tick_by_tick_has_the_serial_worlds_results() {
        let arms: Vec<Arm> = {
            let mut state = 0x1234_5678_u32;
            let mut arms = Vec::new();
            while arms.len() < 80 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let arm = Arm::from_index((state >> 24) as usize % crate::pool_tuner::ARMS);
                for _ in 0..(1 + (state >> 8) % 4) {
                    arms.push(arm);
                }
            }
            arms
        };
        for arm in Arm::ALL {
            assert!(arms.contains(&arm), "{arm:?} is not in the sequence");
        }
        let encode = |world: &World| {
            world
                .capture_checkpoint_state()
                .expect("checkpoint")
                .encode()
                .expect("encoded checkpoint")
        };
        type Make = fn() -> World;
        let makes: [(&str, Make); 2] = [
            ("spread of bibites", || audit_world(300)),
            ("dense pile", || packed_world(300, 70.0)),
        ];
        for (label, make) in makes {
            let mut serial = make();
            serial.set_threads(1);
            // The sizes a world starts with (measuring: the levels are made from them), the arms forced by hand.
            let mut mixed = make();
            assert!(mixed.parallel_gates().adaptive);
            mixed.set_threads(8);
            let mut ticks = 0;
            for round in arms.chunks(10) {
                for &arm in round {
                    serial.tick();
                    mixed.tick_in(Choice { arm, timed: false });
                    ticks += 1;
                    if let Arm::Pooled(level) = arm {
                        assert_eq!(
                            mixed.active_gates,
                            mixed.parallel_gates().pooled_level(level),
                            "{label}: the tick at level {level} ran with other sizes"
                        );
                        assert!(
                            mixed.sensing_pool.is_some(),
                            "{label}: no pool on level {level}"
                        );
                    } else {
                        assert!(
                            mixed.sensing_pool.is_none(),
                            "{label}: an inline tick has the pool"
                        );
                    }
                }
                let (expected, actual) = (encode(&serial), encode(&mixed));
                assert!(
                    actual == expected,
                    "{label}: the world that changes levels differs from serial after {ticks} ticks: {}",
                    first_difference(&expected, &actual)
                );
            }
            assert!(
                mixed.pass_b_lanes().ticks > 0,
                "{label}: no tick ran its sweep on the pool"
            );
        }
    }

    /// A world too small for any pool to matter (under a quarter of the sizes of the first guess) ticks inline, is not timed and is never
    /// probed: nothing is spent on looking at the pool.
    #[test]
    fn a_world_too_small_for_any_pool_ticks_inline_untimed_and_is_never_probed() {
        let mut world = audit_world(20);
        world.set_threads(8);
        assert!(world.parallel_gates().adaptive);
        let prior = world.parallel_gates().pool_prior();
        let bodies = world.bibites.len() + world.pellets.len() + world.eggs.len();
        assert!(
            world.bibites.len() < prior.bibites / 4 && bodies < prior.bodies / 4,
            "the world is not below the floor: {} bibites, {bodies} bodies",
            world.bibites.len()
        );
        world.run(80);
        let stats = world.pool_tuner_stats();
        assert_eq!(stats.inline_ticks, 80, "{stats:?}");
        assert_eq!(stats.pooled_ticks, 0, "{stats:?}");
        assert_eq!(stats.probes, 0, "{stats:?}");
        assert!(stats.inline_ns().is_none() && stats.pooled_ns().is_none());
        assert!(world.sensing_pool.is_none());
        assert_eq!(world.pass_b_lanes(), crate::body::PassBLanes::default());
    }

    /// A world above the floor times its own ticks: it starts the way its size says, looks at the other way for a block of ticks, has
    /// both means afterwards, and the results are the serial world's whichever way it runs. Changing the threads or the gates makes it
    /// start measuring again, and a world of one thread, or with fixed sizes, measures nothing.
    #[test]
    fn a_measuring_world_times_its_ticks_tries_the_other_way_and_keeps_the_results() {
        // Sizes a tenth of the reference ones: the first guess says the pool for this world and the floor is far below it.
        let gates = crate::sim::ParallelGates::SCALED.scaled_by(10);
        assert!(gates.adaptive);
        let build = |threads: usize| {
            let mut world = audit_world(300);
            world.set_parallel_gates(gates);
            world.set_threads(threads);
            world
        };
        let mut worlds = run_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1)),
                ("8 threads, measuring".to_owned(), build(8)),
            ],
            5,
            25,
            |_, _| {},
        );
        let stats = worlds[1].1.pool_tuner_stats();
        assert_eq!(stats.inline_ticks + stats.pooled_ticks, 125, "{stats:?}");
        assert!(
            stats.pooled_ticks > 0 && stats.inline_ticks > 0,
            "{stats:?}"
        );
        assert!(stats.probes >= 1, "{stats:?}");
        assert!(
            stats.inline_ns().is_some() && stats.pooled_ns().is_some(),
            "both ways were not measured: {stats:?}"
        );
        assert_eq!(
            worlds[0].1.pool_tuner_stats(),
            PoolTunerStats::default(),
            "a world of one thread measures nothing"
        );
        worlds[1].1.set_threads(4);
        assert_eq!(worlds[1].1.pool_tuner_stats(), PoolTunerStats::default());
        worlds[1].1.run(20);
        assert!(worlds[1].1.pool_tuner_stats().pooled_ticks > 0);
        worlds[1]
            .1
            .set_parallel_gates(crate::sim::ParallelGates::FIXED.scaled_by(10));
        worlds[1].1.run(20);
        assert_eq!(
            worlds[1].1.pool_tuner_stats(),
            PoolTunerStats::default(),
            "fixed sizes do not measure"
        );
        assert_eq!(worlds[1].1.pool_arm(), Arm::Inline);
        assert!(worlds[1].1.take_pool_switches().is_empty());
    }

    /// The stages on the pool at their smallest and emptiest: no bibite at all (only pellets), one, two, three, and a world whose
    /// bibites all die partway (the pool goes on with nothing but pellets and corpses): every checkpoint is the serial one, and
    /// from two bibites on (a chunk each) the fused body sweep runs on the pool.
    #[test]
    fn a_world_with_no_bibite_or_one_ticks_on_the_pool_as_it_does_serially() {
        for count in [0usize, 1, 2, 3] {
            let build = |threads: usize| {
                let mut world = audit_world(count);
                world.set_parallel_gates(crate::sim::ParallelGates::ALWAYS);
                world.set_threads(threads);
                world
            };
            let worlds = run_same_checkpoints(
                vec![
                    ("serial".to_owned(), build(1)),
                    ("3 threads".to_owned(), build(3)),
                    ("8 threads".to_owned(), build(8)),
                ],
                3,
                15,
                |_, _| {},
            );
            if count >= 2 {
                for (name, world) in &worlds[1..] {
                    assert!(
                        world.pass_b_lanes().ticks > 0,
                        "{count} bibites, {name}: no tick ran on the pool"
                    );
                }
            }
        }
        // Everyone dies partway.
        let build = |threads: usize| {
            let mut world = audit_world(24);
            world.set_parallel_gates(crate::sim::ParallelGates::ALWAYS);
            world.set_threads(threads);
            world.run(5);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for id in ids {
                assert!(world.kill_bibite(id));
            }
            world
        };
        assert_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1)),
                ("4 threads".to_owned(), build(4)),
            ],
            3,
            10,
        );
    }

    /// The same with a dense pile, where the narrowphase finds many contacts and the solver, the contact bookkeeping
    /// and the collision damage all work.
    #[test]
    fn parallel_stages_are_bit_identical_to_serial_in_a_dense_pile() {
        let build = |threads: usize| {
            let mut world = packed_world(400, 90.0);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world
        };
        assert_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1)),
                ("4 threads".to_owned(), build(4)),
                ("8 threads".to_owned(), build(8)),
            ],
            4,
            10,
        );
    }

    /// SPEC-023 stage 1: the load counters are read from the world's own work, so they do not depend on the thread count.
    #[test]
    fn load_stats_count_due_senses_and_islands_like_the_serial_world() {
        let run = |threads: usize| {
            let mut world = packed_world(400, 90.0);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world.run(30);
            world
        };
        let serial = run(1);
        let stats = serial.load_stats();
        assert!(stats.sense_due > 0, "{stats:?}");
        assert!(stats.solver_ticks > 0, "{stats:?}");
        assert!(stats.islands >= stats.solver_ticks, "{stats:?}");
        assert!(stats.largest_island >= 2, "{stats:?}");
        assert!(
            stats.island_bodies >= u64::from(stats.largest_island),
            "{stats:?}"
        );
        assert!(
            stats.largest_island_bodies >= u64::from(stats.largest_island),
            "{stats:?}"
        );
        // (The x-order counters say how the broadphase got there - grid or sweep, pool or not - so they do depend on the threads.)
        let without_order = |stats: crate::sim::LoadStats| crate::sim::LoadStats {
            order: crate::sim::OrderStats::default(),
            ..stats
        };
        assert_eq!(without_order(stats), without_order(run(4).load_stats()));
    }

    #[test]
    fn resetting_phase_timings_clears_the_load_stats_and_sensing_stages_are_timed() {
        use crate::sim::Stage;
        let mut world = packed_world(400, 90.0);
        world.run(30);
        let timings = world.phase_timings();
        for stage in [Stage::SenseDue, Stage::SenseHash, Stage::SenseQuery] {
            assert!(timings.stage_nanos[stage as usize] > 0, "{}", stage.name());
        }
        world.reset_phase_timings();
        assert_eq!(world.load_stats(), crate::sim::LoadStats::default());
    }

    const PINNED_BRIDGE_FINGERPRINT: u64 = 17_432_946_795_432_055_399;

    /// SPEC-048 D3: the stages that split `build-eggs+held`, `solve` and `bridge-after` are timed, and what they add up to is at most the
    /// stage they split (they are laps of the same run, started inside it).
    #[test]
    fn nested_physics_stages_are_timed_and_add_up_to_at_most_their_parent() {
        use crate::sim::Stage;
        let mut world = packed_world(400, 90.0);
        world.run(30);
        let timings = world.phase_timings();
        for stage in [
            Stage::PhysPromote,
            Stage::PhysWelds,
            Stage::PhysAfterBibites,
            Stage::PhysAfterPellets,
            Stage::PhysAfterContacts,
        ] {
            assert!(
                timings.stage_nanos[stage as usize] > 0,
                "{} was not timed: {:?}",
                stage.name(),
                timings.stage_nanos
            );
        }
        for parent in Stage::ALL {
            let parts: u64 = Stage::ALL
                .into_iter()
                .filter(|stage| stage.parent() == Some(parent))
                .map(|stage| timings.stage_nanos[stage as usize])
                .sum();
            assert!(
                parts <= timings.stage_nanos[parent as usize],
                "the parts of {} add up to more than it",
                parent.name()
            );
        }
        for stage in Stage::ALL {
            if let Some(parent) = stage.parent() {
                assert_eq!(parent.phase(), stage.phase(), "{}", stage.name());
                assert!(parent.parent().is_none(), "{}", stage.name());
            }
        }
    }

    /// SPEC-048 D1: a world with eggs, bibites that hold things and sleeping corpses ends every tick in the same state serial and on the pool,
    /// and in the state the bridge made before SPEC-048 touched it (the fingerprint was fixed from the code of `develop`).
    #[test]
    fn bridge_world_with_eggs_corpses_and_grabs_keeps_its_fingerprint_serial_and_pooled() {
        let build = |threads: usize| {
            let mut settings = default_settings();
            settings.brain_tps = 1_000_000;
            settings.independents.limit_bibite_birth = false;
            let mut world = packed_world_with(240, 300.0, settings);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world.run(2);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                if index % 3 != 0 {
                    continue;
                }
                if index % 9 == 0 {
                    let record = world.bibites.get_mut(id).expect("record");
                    record.egg_layer.is_mature = true;
                    record.egg_layer.capacity = record.egg_layer.capacity.max(2);
                    record.egg_layer.progress = record.egg_layer.progress.max(2.0);
                }
                assert!(world.kill_bibite(id));
            }
            world.run(40);
            world
        };
        let serial = crate::sim::state_fingerprint(&build(1));
        for threads in [4, 8] {
            assert_eq!(
                serial,
                crate::sim::state_fingerprint(&build(threads)),
                "{threads} threads"
            );
        }
        assert_eq!(serial, PINNED_BRIDGE_FINGERPRINT);
    }

    /// Bodies whose boxes start at exactly the same x (a line of upright bibites) have an x order that is all ties: the
    /// sort and the sweep are cut differently in parallel, yet the contacts, the order of the solver and everything
    /// after it must come out the same.
    #[test]
    fn parallel_stages_are_bit_identical_to_serial_with_tied_positions() {
        let build = |threads: usize| {
            let mut world = lined_world(250, 1.0);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world
        };
        assert_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1)),
                ("4 threads".to_owned(), build(4)),
                ("8 threads".to_owned(), build(8)),
            ],
            4,
            10,
        );
    }

    /// A world with a thousand pellets or more (the zone's biomass density raised), for the pellet stages.
    fn pelleted_world(bibites: usize) -> World {
        let mut settings = default_settings();
        settings.independents.biomass_density *= 60.0;
        audit_world_with(bibites, settings)
    }

    /// Thousands of pellets next to the bibites: the pellet bodies, the broadphase's x order and sweep, the poses and
    /// the write-back all see far more bodies than there are bibites.
    #[test]
    fn parallel_stages_are_bit_identical_to_serial_with_thousands_of_pellets() {
        assert!(
            pelleted_world(10).pellets.len() >= 1_000,
            "{} pellets",
            pelleted_world(10).pellets.len()
        );
        let build = |threads: usize| {
            let mut world = pelleted_world(150);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world
        };
        assert_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1)),
                ("3 threads".to_owned(), build(3)),
                ("8 threads".to_owned(), build(8)),
            ],
            4,
            10,
        );
    }

    /// Sets the brain outputs (and a little state: a loaded stomach, a full womb, a pheromone clock about to strike) of every
    /// bibite to one of nine hand-made profiles, shifted by `shift` so that each bibite goes through all of them over the
    /// rounds: vomiting, laying, emitting pheromone, biting, grabbing, letting go, moving and growing, or random outputs.
    fn force_pass_b_profiles(world: &mut World, shift: usize) {
        use crate::brain::{ALL_OUTPUTS, N_OUTPUTS, Output};
        use crate::organs::{PHEROMONE_EMIT_PERIOD, StomachContent, StomachMaterial};
        let ids: Vec<BibiteId> = world.bibites.ids().collect();
        for (index, id) in ids.into_iter().enumerate() {
            let Some(record) = world.bibites.get_mut(id) else {
                continue;
            };
            let mut out = [0.0f32; N_OUTPUTS];
            match (index + shift) % 9 {
                0 => {}
                1 => {
                    out[Output::Want2Eat.index()] = -0.6;
                    record.stomach.set_contents(&[StomachContent {
                        material: StomachMaterial::Plant,
                        amount: 4.0,
                        average_chunk_amount: 1.0,
                        ..StomachContent::new()
                    }]);
                    record.mouth.bite_progress = record.mouth_derived.bite_period * 2.0;
                }
                2 => {
                    out[Output::Want2Lay.index()] = 1.0;
                    out[Output::EggProduction.index()] = 1.0;
                    record.egg_layer.is_mature = true;
                    record.egg_layer.capacity = record.egg_layer.capacity.max(2);
                    record.egg_layer.progress = record.egg_layer.progress.max(1.0);
                }
                3 => {
                    out[Output::PhereOut1.index()] = 1.0;
                    out[Output::PhereOut2.index()] = 0.5;
                    out[Output::PhereOut3.index()] = 0.5;
                    record.pheromone.progress = PHEROMONE_EMIT_PERIOD - 0.01;
                }
                4 => {
                    out[Output::Want2Attack.index()] = 1.0;
                    out[Output::Want2Eat.index()] = 1.0;
                }
                5 => {
                    out[Output::Grab.index()] = 1.0;
                    out[Output::Want2Eat.index()] = 0.3;
                }
                6 => {
                    out[Output::Grab.index()] = -0.9;
                    out[Output::Want2Eat.index()] = 0.2;
                }
                7 => {
                    out[Output::Accelerate.index()] = 1.0;
                    out[Output::Rotate.index()] = 0.5;
                    out[Output::Digestion.index()] = 1.0;
                    out[Output::Want2Grow.index()] = 1.0;
                    out[Output::Want2Heal.index()] = 1.0;
                }
                _ => {
                    for (salt, value) in out.iter_mut().enumerate() {
                        let hash = (index as u64 + 1)
                            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                            .wrapping_add(
                                (salt as u64 + shift as u64 * 31)
                                    .wrapping_mul(0xBF58_476D_1CE4_E5B9),
                            );
                        *value = ((hash >> 40) % 2001) as f32 / 1000.0 - 1.0;
                    }
                }
            }
            for output in ALL_OUTPUTS {
                record.brain.set_output_value(output, out[output.index()]);
            }
        }
    }

    /// A dense pile whose bibites go through every kind of pass-B turn (see [`force_pass_b_profiles`]): the turns that run on
    /// the pool and the turns that run in dense order, each kind of the latter, and the targets that come before and after
    /// a biter in dense order, must leave the very same world as the serial tick.
    #[test]
    fn parallel_stages_are_bit_identical_to_serial_with_every_kind_of_pass_b_turn() {
        let build = |threads: usize| {
            let mut settings = default_settings();
            // The brains never step, so the outputs set by hand stay as they are.
            settings.brain_tps = 1_000_000;
            settings.independents.limit_bibite_birth = false;
            // One bibite in three is a baby: it grows, so its size (what a biter reads) changes within the tick.
            let mut world = packed_world_of(260, 350.0, settings, |index| {
                if index % 3 == 1 {
                    crate::body::SpawnVitals::Baby
                } else {
                    crate::body::SpawnVitals::Adult
                }
            });
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                if index % 29 == 5 {
                    assert!(world.kill_bibite(id));
                }
            }
            world
        };
        let mut worlds = vec![
            ("serial".to_owned(), build(1)),
            ("4 threads".to_owned(), build(4)),
            ("8 threads".to_owned(), build(8)),
        ];
        let encode = |world: &World| {
            world
                .capture_checkpoint_state()
                .expect("checkpoint")
                .encode()
                .expect("encoded checkpoint")
        };
        for round in 1..=9usize {
            for (_, world) in &mut worlds {
                force_pass_b_profiles(world, round);
                world.run(6);
            }
            let expected = encode(&worlds[0].1);
            for (name, world) in &worlds[1..] {
                let actual = encode(world);
                assert!(
                    actual == expected,
                    "{name} differs from serial after round {round}: {}",
                    first_difference(&expected, &actual)
                );
            }
            // What the dense-order turns saw of their targets, entry by entry (not only what came of it).
            let seen = std::mem::take(&mut worlds[0].1.bibite_scratch.snapshot_log);
            assert!(!seen.is_empty() || round == 1);
            for (name, world) in &mut worlds[1..] {
                let theirs = std::mem::take(&mut world.bibite_scratch.snapshot_log);
                assert!(
                    theirs == seen,
                    "{name}: a target looked different to a biter than in the serial tick (round {round}, {} entries against {}, first difference at entry {:?})",
                    theirs.len(),
                    seen.len(),
                    theirs.iter().zip(&seen).position(|(a, b)| a != b)
                );
            }
        }
        assert_eq!(
            worlds[0].1.pass_b_lanes(),
            crate::body::PassBLanes::default()
        );
        for (name, world) in &worlds[1..] {
            let lanes = world.pass_b_lanes();
            assert!(
                lanes.ticks > 0
                    && lanes.light > 0
                    && lanes.mouth > 0
                    && lanes.held > 0
                    && lanes.vomit > 0
                    && lanes.eggs > 0
                    && lanes.emit > 0
                    && lanes.dead > 0,
                "{name}: some kind of turn never happened: {lanes:?}"
            );
            // The heavy turns were cut in parts: the sweep took heads, and the pool took the last part of some of them.
            assert!(
                lanes.head_in_sweep > 0 && lanes.post_on_pool > 0,
                "{name}: no heavy turn was cut in parts: {lanes:?}"
            );
            assert!(!world.eggs.is_empty(), "{name}: no egg was ever laid");
        }
    }

    /// With corpses off every death is a burst (a meat pile, a spilled stomach, a removal): bibites that starve and bibites bitten to
    /// death in a dense pile must leave the serial world's results on the pool, deviation D33 included.
    #[test]
    fn deaths_without_corpses_are_bit_identical_serial_and_multithreaded() {
        use crate::brain::Output;
        let build = |threads: usize| {
            let mut settings = default_settings();
            settings.scenario.corpses_enabled = false;
            // The brains never step, so the outputs set by hand stay as they are.
            settings.brain_tps = 1_000_000;
            settings.independents.limit_bibite_birth = false;
            let mut world = packed_world_with(240, 300.0, settings);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world
        };
        let start = build(1).bibites.len();
        let worlds = run_same_checkpoints(
            vec![
                ("serial".to_owned(), build(1)),
                ("4 threads".to_owned(), build(4)),
            ],
            6,
            6,
            |world, round| {
                force_pass_b_profiles(world, round);
                let ids: Vec<BibiteId> = world.bibites.ids().collect();
                for (index, id) in ids.into_iter().enumerate() {
                    let record = world.bibites.get_mut(id).expect("record");
                    if index % 11 == round {
                        // Starves in its next turn.
                        record.body.energy.amount = 0.0;
                        record.body.health.amount = 1e-6;
                    } else if index % 3 == 0 {
                        // One bite away from death.
                        record.body.health.amount = 0.01;
                    } else if index % 3 == 1 {
                        // Bites whatever its mouth touches.
                        record.brain.set_output_value(Output::Want2Attack, 1.0);
                        record.brain.set_output_value(Output::Want2Eat, 0.0);
                        record.mouth.bite_progress = record.mouth_derived.bite_period * 2.0;
                    }
                }
            },
        );
        let world = &worlds[0].1;
        let lost = start - world.bibites.len();
        let kills: u64 = world
            .bibites
            .iter()
            .map(|(_, record)| record.feeding.bibite_kills)
            .sum();
        // About twenty bibites starve in each of the six rounds; the other deaths are the biters'.
        assert!(lost > 60, "only {lost} bibites died");
        assert!(kills > 0, "no bibite was bitten to death");
        assert!(!world.pellets.is_empty(), "the deaths left meat");
    }

    /// A corpse's decay runs in the body sweep on the pool (its own record only); a corpse that bursts (meat pile, spilled stomach,
    /// removal) and a body that lays the eggs of its womb as it dies keep that part in dense order. Corpses that burst at different
    /// ticks, bodies dying with eggs, and live bibites biting, eating and grabbing corpses before and after them in dense order must
    /// leave the serial world's results, and every biter must see its targets as the serial tick shows them.
    #[test]
    fn corpses_decaying_in_the_sweep_leave_the_serial_worlds_results() {
        let build = |threads: usize| {
            let mut settings = default_settings();
            // The brains never step, so the outputs set by hand stay as they are.
            settings.brain_tps = 1_000_000;
            settings.independents.limit_bibite_birth = false;
            let mut world = packed_world_with(240, 300.0, settings);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            // Let the bodies touch first, so that mouths have targets.
            world.run(2);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                if index % 3 != 0 {
                    continue;
                }
                if index % 9 == 0 {
                    // Eggs in the womb: the body lays them as it dies, in dense order.
                    let record = world.bibites.get_mut(id).expect("record");
                    record.egg_layer.is_mature = true;
                    record.egg_layer.capacity = record.egg_layer.capacity.max(2);
                    record.egg_layer.progress = record.egg_layer.progress.max(2.0);
                }
                assert!(world.kill_bibite(id));
            }
            // The kills become corpses at the next tick (the ones with eggs lay them at their turn).
            world.run(1);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                let record = world.bibites.get_mut(id).expect("record");
                if record.body.dead && index % 4 == 3 {
                    // A corpse whose health is below zero bursts at its first decay, with the energy it has left (what the decay spent shows in
                    // the meat pile).
                    record.body.energy.amount = record.body.energy.amount.max(1.0);
                    record.body.health.amount = -0.01 * record.body.health.max_amount;
                } else if record.body.dead && index % 2 == 1 {
                    // Corpses with little left: their decay bursts them within the first ticks, a few at a time.
                    record.body.energy.amount = 0.0;
                    record.body.health.amount =
                        record.body.health.max_amount * 0.002 * (index % 5) as f32;
                }
            }
            world
        };
        let mut worlds = vec![
            ("serial".to_owned(), build(1)),
            ("4 threads".to_owned(), build(4)),
            ("8 threads".to_owned(), build(8)),
        ];
        let corpses_at_start = worlds[0]
            .1
            .bibites
            .iter()
            .filter(|(_, record)| record.body.dead)
            .count();
        let encode = |world: &World| {
            world
                .capture_checkpoint_state()
                .expect("checkpoint")
                .encode()
                .expect("encoded checkpoint")
        };
        for round in 1..=8usize {
            for (_, world) in &mut worlds {
                force_pass_b_profiles(world, round);
                world.run(4);
            }
            let expected = encode(&worlds[0].1);
            for (name, world) in &worlds[1..] {
                let actual = encode(world);
                assert!(
                    actual == expected,
                    "{name} differs from serial after round {round}: {}",
                    first_difference(&expected, &actual)
                );
            }
            let seen = std::mem::take(&mut worlds[0].1.bibite_scratch.snapshot_log);
            for (name, world) in &mut worlds[1..] {
                let theirs = std::mem::take(&mut world.bibite_scratch.snapshot_log);
                assert!(
                    theirs == seen,
                    "{name}: a target looked different to a biter than in the serial tick (round {round}, {} entries against {}, first difference at entry {:?})",
                    theirs.len(),
                    seen.len(),
                    theirs.iter().zip(&seen).position(|(a, b)| a != b)
                );
            }
        }
        // Corpses burst (they are gone) and the dying bodies laid eggs.
        let corpses_now = worlds[0]
            .1
            .bibites
            .iter()
            .filter(|(_, record)| record.body.dead)
            .count();
        assert!(
            corpses_at_start >= 60 && corpses_now + 10 < corpses_at_start,
            "corpses {corpses_at_start} -> {corpses_now}: too few burst"
        );
        assert!(
            !worlds[0].1.eggs.is_empty(),
            "no body laid its eggs as it died"
        );
        for (name, world) in &worlds[1..] {
            let lanes = world.pass_b_lanes();
            assert!(
                lanes.corpses_in_sweep > 1_000 && lanes.dead > 10 && lanes.mouth > 0,
                "{name}: the corpses' decay did not run in the sweep, or no corpse burst or laid eggs in dense order: {lanes:?}"
            );
        }
    }

    /// Bibites whose health is not a number starve at the end of their turn: on the pool or in dense order, the deaths must be
    /// queued in dense order after pass A's (with corpses off each death spawns a meat pile from the world's random stream, so
    /// the order shows).
    #[test]
    fn starvation_deaths_from_every_lane_come_out_in_dense_order() {
        let build = |threads: usize| {
            let mut settings = default_settings();
            settings.scenario.corpses_enabled = false;
            let mut world = packed_world_with(240, 300.0, settings);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            // Let the bodies touch first, so that some turns have mouth targets and the rest do not.
            world.run(3);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                if index % 4 == 1 {
                    world
                        .bibites
                        .get_mut(id)
                        .expect("record")
                        .body
                        .health
                        .amount = f32::NAN;
                }
            }
            world
        };
        let mut worlds = vec![
            ("serial".to_owned(), build(1)),
            ("4 threads".to_owned(), build(4)),
            ("8 threads".to_owned(), build(8)),
        ];
        let alive_before = worlds[0].1.bibites.len();
        for (_, world) in &mut worlds {
            world.run(1);
        }
        let encode = |world: &World| {
            world
                .capture_checkpoint_state()
                .expect("checkpoint")
                .encode()
                .expect("encoded checkpoint")
        };
        let expected = encode(&worlds[0].1);
        assert!(
            worlds[0].1.bibites.len() + 40 < alive_before,
            "{} of {alive_before} left: the starving bibites did not die",
            worlds[0].1.bibites.len()
        );
        for (name, world) in &worlds[1..] {
            let actual = encode(world);
            assert!(
                actual == expected,
                "{name} differs from serial: {}",
                first_difference(&expected, &actual)
            );
            let lanes = world.pass_b_lanes();
            assert!(lanes.mouth > 0 && lanes.light > 0, "{name}: {lanes:?}");
        }
    }

    /// The starvation deaths pass A finds (a bibite that is out of energy and whose health runs out with it) are queued in dense
    /// order, whichever stretch of records they are found in. With corpses off each death spawns a meat pile from the world's
    /// random stream, so the order shows; the dense order is made different from the slot order first (removing a bibite puts
    /// the last one in its place).
    #[test]
    fn starvation_deaths_found_by_pass_a_come_out_in_dense_order() {
        let build = |threads: usize| {
            let mut settings = default_settings();
            settings.scenario.corpses_enabled = false;
            let mut world = packed_world_with(240, 300.0, settings);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world.run(3);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for id in ids.iter().take(12) {
                world.bibites.remove(*id);
            }
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                if index % 4 == 1 {
                    let record = world.bibites.get_mut(id).expect("record");
                    record.body.energy.amount = 0.0;
                    record.body.health.amount = 1e-6;
                }
            }
            world
        };
        let mut worlds = vec![
            ("serial".to_owned(), build(1)),
            ("4 threads".to_owned(), build(4)),
            ("8 threads".to_owned(), build(8)),
        ];
        let alive_before = worlds[0].1.bibites.len();
        for (_, world) in &mut worlds {
            world.run(1);
        }
        let encode = |world: &World| {
            world
                .capture_checkpoint_state()
                .expect("checkpoint")
                .encode()
                .expect("encoded checkpoint")
        };
        let expected = encode(&worlds[0].1);
        assert!(
            worlds[0].1.bibites.len() + 40 < alive_before,
            "{} of {alive_before} left: the starving bibites did not die",
            worlds[0].1.bibites.len()
        );
        for (name, world) in &worlds[1..] {
            let actual = encode(world);
            assert!(
                actual == expected,
                "{name} differs from serial: {}",
                first_difference(&expected, &actual)
            );
        }
    }

    /// Pellets that rest are left out of the physics step; the world must come out exactly as when the step sees every pellet
    /// every tick. Bibites wander through the pellets, eat them, and sleepers wake and fall asleep again.
    #[test]
    fn resting_pellets_leave_the_world_as_it_would_be_without_the_sleeping_layer() {
        let build = |threads: usize, gates: crate::sim::ParallelGates| {
            // Several hundred pellets, spread out enough for most of them to be left alone.
            let mut settings = default_settings();
            settings.independents.biomass_density *= 10.0;
            let mut world = audit_world_with(150, settings);
            world.set_parallel_gates(gates);
            world.set_threads(threads);
            world
        };
        // (The exact layer: the relaxed one is checked by `relaxed_resting_pellets_change_nothing_but_the_rotation_of_the_pellets`.)
        let eager = crate::sim::ParallelGates {
            settle_rotation: false,
            ..crate::sim::ParallelGates::EAGER
        };
        let worlds = run_same_checkpoints(
            vec![
                ("no sleeping".to_owned(), build(1, eager.without_sleep())),
                ("sleeping".to_owned(), build(1, eager)),
                ("sleeping, 8 threads".to_owned(), build(8, eager)),
            ],
            8,
            12,
            |world, round| {
                // Writes from outside to pellets that mostly rest: a kick, a resize, a nudge, a spin, a removal.
                if round == 3 || round == 6 {
                    let ids: Vec<PelletId> = world.pellets.ids().collect();
                    for (index, id) in ids.into_iter().enumerate() {
                        match index % 40 {
                            0 => {
                                world.pellets.set_velocity(id, Vec2::new(40.0, -25.0));
                            }
                            7 => {
                                world.pellets.add_amount(id, 5.0);
                            }
                            14 => {
                                if let Some(pos) = world.pellets.pos(id) {
                                    world.pellets.set_pos(id, pos + Vec2::new(3.0, 1.0));
                                }
                            }
                            21 => {
                                world.pellets.set_angular_velocity(id, 2.5);
                            }
                            28 => world.despawn_pellet(id),
                            _ => {}
                        }
                    }
                }
            },
        );
        assert_eq!(
            worlds[0].1.pellet_sleep_stats(),
            crate::pellet_sleep::SleepStats::default()
        );
        for (name, world) in &worlds[1..] {
            let stats = world.pellet_sleep_stats();
            assert!(
                stats.asleep > 300 && stats.slept > 300 && stats.promoted > 0 && stats.woken > 0,
                "{name}: the layer hardly did anything: {stats:?}"
            );
            // The kicked pellets coast while the drag takes their speed (SPEC-041 etapa 4), and the world is still the same.
            assert!(stats.coasted > 50, "{name}: nothing coasted: {stats:?}");
        }
    }

    /// SPEC-041 etapa 4: the default layer (relaxed) with coasting pellets leaves the world byte for byte as the same layer without
    /// coasting, serial and on the pool, while bibites wander through pellets that are kicked, spun, resized and removed.
    #[test]
    fn coasting_pellets_leave_the_world_as_the_layer_without_coasting() {
        for relaxed in [false, true] {
            let build = |threads: usize, coasting: bool| {
                let mut settings = default_settings();
                settings.independents.biomass_density *= 10.0;
                let mut world = audit_world_with(150, settings);
                world.set_parallel_gates(crate::sim::ParallelGates {
                    settle_rotation: relaxed,
                    ..crate::sim::ParallelGates::EAGER
                });
                world.set_threads(threads);
                world.set_pellet_coasting(coasting);
                world
            };
            let worlds = run_same_checkpoints(
                vec![
                    ("without coasting".to_owned(), build(1, false)),
                    ("coasting".to_owned(), build(1, true)),
                    ("coasting, 8 threads".to_owned(), build(8, true)),
                ],
                10,
                15,
                |world, round| {
                    if round % 3 == 1 {
                        let ids: Vec<PelletId> = world.pellets.ids().collect();
                        for (index, id) in ids.into_iter().enumerate() {
                            match (index + round) % 23 {
                                0 => {
                                    world.pellets.set_velocity(id, Vec2::new(12.0, -7.0));
                                }
                                5 => {
                                    world.pellets.set_angular_velocity(id, 1.5);
                                }
                                9 => {
                                    world.pellets.add_amount(id, 3.0);
                                }
                                17 => world.despawn_pellet(id),
                                _ => {}
                            }
                        }
                    }
                },
            );
            assert_eq!(worlds[0].1.pellet_sleep_stats().coasted, 0);
            for (name, world) in &worlds[1..] {
                let stats = world.pellet_sleep_stats();
                assert!(
                    stats.coasted > 1_000,
                    "{name} (relaxed {relaxed}): hardly anything coasted: {stats:?}"
                );
            }
        }
    }

    /// SPEC-041 etapa 5: corpses at rest left out of the step leave the world byte for byte as it is without the layer, serial and on the
    /// pool, while the living wander among them and the corpses are pushed, moved, eaten and killed anew.
    #[test]
    fn resting_corpses_leave_the_world_as_it_would_be_without_the_layer() {
        let build = |threads: usize, on: bool| {
            let mut settings = default_settings();
            settings.scenario.corpses_enabled = true;
            let mut world = audit_world_with(160, settings);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world.set_corpse_sleep(on);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                if index % 2 == 0 {
                    assert!(world.kill_bibite(id));
                }
            }
            world.step_death_resolution();
            // The dead lie still at once (a corpse that slides takes a thousand ticks to come to rest).
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for id in ids {
                if let Some((record, motion)) = world.bibites.get_with_motion_mut(id)
                    && record.is_corpse
                {
                    motion.vel = Vec2::ZERO;
                    motion.ang_vel = 0.0;
                }
            }
            world
        };
        let worlds = run_same_checkpoints(
            vec![
                ("without the layer".to_owned(), build(1, false)),
                ("layer".to_owned(), build(1, true)),
                ("layer, 8 threads".to_owned(), build(8, true)),
            ],
            12,
            20,
            |world, round| {
                let ids: Vec<BibiteId> = world.bibites.ids().collect();
                let mut corpse_number = 0usize;
                for id in ids {
                    let Some((record, motion)) = world.bibites.get_with_motion_mut(id) else {
                        continue;
                    };
                    if !record.is_corpse {
                        if round == 6 && corpse_number % 3 == 0 {
                            record.body.health.amount = -1.0;
                        }
                        continue;
                    }
                    corpse_number += 1;
                    match (corpse_number + round) % 9 {
                        0 if round % 2 == 1 => motion.vel = Vec2::new(6.0, -4.0),
                        4 if round % 3 == 2 => motion.pos += Vec2::new(1.5, 0.0),
                        7 if round % 4 == 3 => motion.ang_vel = 0.8,
                        _ => {}
                    }
                }
            },
        );
        assert_eq!(worlds[0].1.corpse_sleep_stats().skipped, 0);
        for (name, world) in &worlds[1..] {
            let stats = world.corpse_sleep_stats();
            assert!(
                stats.skipped > 5_000 && stats.slept > 50 && stats.touched > 0 && stats.changed > 0,
                "{name}: the layer hardly did anything: {stats:?}"
            );
        }
    }

    /// SPEC-077 D6 and D7: a bibite or a pellet that touches nothing gets no physics body. The world must be byte for byte the one where
    /// every body is made, serial and on the pool, while bibites cross the world's edge, die and carry what they hold.
    #[test]
    fn bodies_that_are_not_made_leave_the_world_as_if_all_were() {
        let build = |threads: usize, make_all: bool| {
            let mut settings = default_settings();
            settings.scenario.corpses_enabled = true;
            let mut world = audit_world_with(120, settings);
            world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
            world.set_threads(threads);
            world.set_make_all_bodies(make_all);
            world
        };
        let worlds = run_same_checkpoints(
            vec![
                ("all made".to_owned(), build(1, true)),
                ("only the touched".to_owned(), build(1, false)),
                ("only the touched, 8 threads".to_owned(), build(8, false)),
            ],
            8,
            15,
            |world, round| {
                let edge = world.bounds.max();
                let ids: Vec<BibiteId> = world.bibites.ids().collect();
                for (index, id) in ids.into_iter().enumerate() {
                    let Some((record, motion)) = world.bibites.get_with_motion_mut(id) else {
                        continue;
                    };
                    match (index + round) % 11 {
                        // Out over the edge, where the world may wrap it.
                        0 => {
                            motion.pos = edge * 1.2;
                            motion.vel = Vec2::new(60.0, 45.0);
                        }
                        3 if round == 4 => record.body.health.amount = -1.0,
                        5 => motion.ang_vel = 4.0,
                        _ => {}
                    }
                }
                let pellets: Vec<PelletId> = world.pellets.ids().collect();
                for (index, id) in pellets.into_iter().enumerate() {
                    match (index + round) % 13 {
                        0 => {
                            world.pellets.set_velocity(id, Vec2::new(12.0, -7.0));
                        }
                        4 => {
                            world.pellets.add_amount(id, 3.0);
                        }
                        _ => {}
                    }
                }
            },
        );
        assert_eq!(worlds[0].1.physics_work().free, 0);
        for (name, world) in &worlds[1..] {
            let work = world.physics_work();
            assert!(
                work.free * 4 > work.bodies && work.free < work.bodies,
                "{name}: {work:?}"
            );
        }
    }

    /// SPEC-041 etapa 6: the resting-pellet layer's rule (pellets against bodies) counts the living only. A world of a few pellets and many
    /// corpses kept the layer off, and every pellet in the step, for as long as the corpses lasted.
    #[test]
    fn corpses_do_not_turn_the_resting_pellet_layer_off() {
        let mut settings = default_settings();
        settings.scenario.corpses_enabled = true;
        let mut world = audit_world_with(300, settings);
        world.set_parallel_gates(crate::sim::ParallelGates::FIXED);
        let pellets: Vec<PelletId> = world.pellets.ids().collect();
        assert!(pellets.len() >= 64, "{} pellets", pellets.len());
        for id in pellets.into_iter().skip(64) {
            world.despawn_pellet(id);
        }
        // 64 pellets: four times that is under the 300 bodies, but over the 20 that live.
        let ids: Vec<BibiteId> = world.bibites.ids().collect();
        for id in ids.into_iter().skip(20) {
            assert!(world.kill_bibite(id));
        }
        world.step_death_resolution();
        assert_eq!(world.bibites.len(), 300, "the dead stay as corpses");
        world.run(5);
        assert!(
            world.pellet_sleep_stats().ticks > 0,
            "the corpses kept the layer off: {:?}",
            world.pellet_sleep_stats()
        );
    }

    /// The same with every kind of pass-B turn (vomited pellets that fly and settle, grabbed ones that follow a mouth,
    /// eaten and bitten ones, meat from the dead) in a pile of bibites among thousands of pellets.
    #[test]
    fn resting_pellets_leave_a_busy_world_as_it_would_be_without_the_sleeping_layer() {
        let build = |threads: usize, gates: crate::sim::ParallelGates| {
            let mut settings = default_settings();
            settings.brain_tps = 1_000_000;
            settings.independents.limit_bibite_birth = false;
            settings.independents.biomass_density *= 20.0;
            let mut world = packed_world_of(260, 350.0, settings, |index| {
                if index % 3 == 1 {
                    crate::body::SpawnVitals::Baby
                } else {
                    crate::body::SpawnVitals::Adult
                }
            });
            world.set_parallel_gates(gates);
            world.set_threads(threads);
            let ids: Vec<BibiteId> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                if index % 29 == 5 {
                    assert!(world.kill_bibite(id));
                }
            }
            world
        };
        let eager = crate::sim::ParallelGates {
            settle_rotation: false,
            ..crate::sim::ParallelGates::EAGER
        };
        let worlds = run_same_checkpoints(
            vec![
                ("no sleeping".to_owned(), build(1, eager.without_sleep())),
                ("sleeping".to_owned(), build(1, eager)),
                ("sleeping, 4 threads".to_owned(), build(4, eager)),
            ],
            9,
            6,
            force_pass_b_profiles,
        );
        for (name, world) in &worlds[1..] {
            let stats = world.pellet_sleep_stats();
            assert!(
                stats.slept > 100 && stats.promoted > 0 && stats.woken > 0,
                "{name}: the layer hardly did anything: {stats:?}"
            );
        }
    }

    /// The relaxed layer (resting pellets whose rotation only drifts by rounding noise rest, and resting pellets that touch rest together, all of them
    /// in the step whole when one of them is touched) changes nothing but the stored rotation of those pellets: with every pellet's rotation put back
    /// to zero after each round, the worlds are the same byte for byte as the world that lets no pellet sleep. Twins are put on top of every fifth
    /// pellet so that there are touching ones that settle into the noise, and bibites wander through them.
    #[test]
    fn relaxed_resting_pellets_change_nothing_but_the_rotation_of_the_pellets() {
        let build = |threads: usize, gates: crate::sim::ParallelGates| {
            let mut settings = default_settings();
            settings.independents.biomass_density *= 10.0;
            let mut world = audit_world_with(150, settings);
            world.set_parallel_gates(gates);
            world.set_threads(threads);
            world
        };
        let eager = crate::sim::ParallelGates::EAGER;
        let relaxed = crate::sim::ParallelGates {
            settle_rotation: true,
            ..eager
        };
        assert_eq!(
            relaxed, eager,
            "the gates of the pool all have the relaxed layer"
        );
        let mut worlds = vec![
            ("no sleeping".to_owned(), build(1, eager.without_sleep())),
            ("relaxed".to_owned(), build(1, relaxed)),
            ("relaxed, 8 threads".to_owned(), build(8, relaxed)),
        ];
        let encode = |world: &World| {
            world
                .capture_checkpoint_state()
                .expect("checkpoint")
                .encode()
                .expect("encoded checkpoint")
        };
        for round in 1..=12 {
            for (_, world) in &mut worlds {
                let ids: Vec<PelletId> = world.pellets.ids().collect();
                if round == 1 {
                    for (index, id) in ids.iter().enumerate() {
                        if index % 5 == 0
                            && let Some(pos) = world.pellets.pos(*id)
                        {
                            world.pellets.spawn(crate::pellet::PelletSpawn::new(
                                crate::pellet::MaterialKind::Plant,
                                20.0,
                                pos + Vec2::new(3.0, 0.5),
                            ));
                        }
                    }
                }
                if round == 6 {
                    // Writes from outside to pellets that mostly rest: a kick, a resize, a nudge, a removal.
                    for (index, id) in ids.into_iter().enumerate() {
                        match index % 40 {
                            0 => {
                                world.pellets.set_velocity(id, Vec2::new(40.0, -25.0));
                            }
                            7 => {
                                world.pellets.add_amount(id, 5.0);
                            }
                            14 => {
                                if let Some(pos) = world.pellets.pos(id) {
                                    world.pellets.set_pos(id, pos + Vec2::new(3.0, 1.0));
                                }
                            }
                            28 => world.despawn_pellet(id),
                            _ => {}
                        }
                    }
                }
                world.run(12);
                // (Nothing reads a pellet's rotation: every one goes back to zero, here and in the reference.)
                let ids: Vec<PelletId> = world.pellets.ids().collect();
                for id in ids {
                    world.pellets.set_rotation(id, 0.0);
                }
            }
            let expected = encode(&worlds[0].1);
            for (name, world) in &worlds[1..] {
                let actual = encode(world);
                assert!(
                    actual == expected,
                    "{name} differs from {} after round {round}: {}",
                    worlds[0].0,
                    first_difference(&expected, &actual)
                );
            }
        }
        for (name, world) in &worlds[1..] {
            let stats = world.pellet_sleep_stats();
            assert!(
                stats.slept > 200 && stats.promoted > 0 && stats.woken > 0 && stats.overlapped > 5,
                "{name}: the layer hardly did anything: {stats:?}"
            );
        }
    }

    /// An animator that gives the drag a new value at every evaluation: up, down to nothing, and up again.
    fn drag_changer() -> SettingsChanger {
        use crate::settings::{SettingBase, SplinePoint};
        SettingsChanger {
            name: "Season Cycle".to_owned(),
            settings_bases: vec![SettingBase {
                key: "dragCoefficient".to_owned(),
                base: 5.0,
            }],
            points: vec![
                SplinePoint::new(0.0, 1.0),
                SplinePoint::new(2.0, 3.0),
                SplinePoint::new(4.0, 0.0),
                SplinePoint::new(5.0, 1.0),
            ],
            repeat: true,
            start: 0.0,
        }
    }

    /// A world of 160 bibites, half of them corpses that lie still, with the drag animated.
    fn corpses_under_an_animated_drag(threads: usize, layer: bool) -> World {
        let mut settings = default_settings();
        settings.scenario.corpses_enabled = true;
        let mut world = audit_world_with(160, settings);
        world.set_parallel_gates(crate::sim::ParallelGates::EAGER);
        world.set_threads(threads);
        world.set_corpse_sleep(layer);
        world
            .add_settings_changer(drag_changer())
            .expect("a valid animator");
        let ids: Vec<BibiteId> = world.bibites.ids().collect();
        for id in ids.into_iter().step_by(2) {
            assert!(world.kill_bibite(id));
        }
        world.step_death_resolution();
        let ids: Vec<BibiteId> = world.bibites.ids().collect();
        for id in ids {
            if let Some((record, motion)) = world.bibites.get_with_motion_mut(id)
                && record.is_corpse
            {
                motion.vel = Vec2::ZERO;
                motion.ang_vel = 0.0;
            }
        }
        world
    }

    /// SPEC-060 T1: the corpse turns leave the world the same serial and on the pool, with corpses at rest, bitten, pushed,
    /// renewed by the animated drag and burst.
    #[test]
    fn corpse_turns_leave_the_world_the_same_serial_and_on_the_pool() {
        for animated in [false, true] {
            let build = |threads: usize| {
                let mut world = corpses_under_an_animated_drag(threads, true);
                if !animated {
                    world.clear_settings_changers();
                }
                world
            };
            let worlds = run_same_checkpoints(
                vec![
                    ("serial".to_owned(), build(1)),
                    ("8 threads".to_owned(), build(8)),
                ],
                8,
                20,
                |world, round| {
                    let ids: Vec<BibiteId> = world.bibites.ids().collect();
                    let mut corpse_number = 0usize;
                    for id in ids {
                        if !world.bibites.get(id).is_some_and(|record| record.is_corpse) {
                            continue;
                        }
                        corpse_number += 1;
                        let choice = (corpse_number + round) % 13;
                        if choice > 2 {
                            continue;
                        }
                        let (record, motion) =
                            world.bibites.get_with_motion_mut(id).expect("record");
                        match choice {
                            // A bite: health only.
                            0 => record.body.health.amount *= 0.8,
                            // A push.
                            1 => motion.vel = Vec2::new(5.0, -3.0),
                            // Too little left: the next decay bursts it.
                            _ if round % 3 == 0 => {
                                record.body.health.amount = -0.01 * record.body.health.max_amount;
                            }
                            _ => {}
                        }
                    }
                },
            );
            let serial = worlds[0].1.bibite_scratch.serial_corpse_turns;
            let pooled = worlds[1].1.pass_b_lanes().corpses_in_sweep;
            assert!(
                serial > 2_000 && pooled > 2_000,
                "hardly any corpse turn ran: serial {serial}, pool {pooled}"
            );
            for (name, world) in &worlds {
                let stats = world.corpse_sleep_stats();
                assert!(
                    stats.asleep > 30,
                    "{name}: hardly any corpse rests: {stats:?}"
                );
            }
            let corpses = worlds[0]
                .1
                .bibites
                .iter()
                .filter(|(_, record)| record.is_corpse)
                .count();
            assert!(corpses < 80, "no corpse burst: {corpses}");
        }
    }

    /// SPEC-060 T3: the HUD's counts and the rad count equal a full recount on every tick of a run where corpses appear, decay
    /// and burst.
    #[test]
    fn the_hud_counts_equal_a_recount_while_corpses_decay_and_burst() {
        for threads in [1, 8] {
            let mut world = corpses_under_an_animated_drag(threads, true);
            let mut corpses_seen = std::collections::BTreeSet::new();
            for tick in 0..120 {
                if tick % 20 == 10 {
                    let ids: Vec<BibiteId> = world.bibites.ids().collect();
                    let living: Vec<BibiteId> = ids
                        .iter()
                        .copied()
                        .filter(|id| world.bibites.get(*id).is_some_and(|r| !r.is_corpse))
                        .take(4)
                        .collect();
                    for id in living {
                        assert!(world.kill_bibite(id));
                    }
                    let burst = ids
                        .iter()
                        .copied()
                        .filter(|id| world.bibites.get(*id).is_some_and(|r| r.is_corpse))
                        .take(3)
                        .collect::<Vec<_>>();
                    for id in burst {
                        let record = world.bibites.get_mut(id).expect("record");
                        record.body.health.amount = -0.01 * record.body.health.max_amount;
                    }
                }
                world.run(1);
                let (population, corpses, generation, age_hours) = world.hud_population_stats();
                let (mut living, mut dead, mut generations, mut ages, mut rad) =
                    (0u32, 0u32, 0u64, 0.0f64, 0usize);
                for (_, record) in world.bibites.iter() {
                    rad +=
                        usize::from(!record.body.dead && !record.is_corpse && record.meta.is_rad);
                    if record.is_corpse {
                        dead += 1;
                        continue;
                    }
                    living += 1;
                    generations += u64::from(record.meta.generation);
                    ages += f64::from(record.clock.time_alive);
                }
                corpses_seen.insert(dead);
                assert_eq!(
                    (population, corpses),
                    (living, dead),
                    "{threads} threads, tick {tick}"
                );
                assert_eq!(world.bibites.rad_bibites(), rad, "tick {tick}");
                let count = f64::from(living.max(1));
                assert!(
                    (f64::from(generation) - generations as f64 / count).abs() < 1e-3,
                    "{threads} threads, tick {tick}: generation {generation}"
                );
                // On the pool the sweep does not mark the summaries of the living, so their mean age lags there (independent of
                // the corpses): the age is checked where it is kept current.
                assert!(
                    threads > 1 || (f64::from(age_hours) - ages / count / 3600.0).abs() < 1e-7,
                    "{threads} threads, tick {tick}: age {age_hours}"
                );
            }
            assert!(corpses_seen.len() > 3, "{corpses_seen:?}");
        }
    }

    /// SPEC-053 D7: an animated drag leaves the corpses at rest asleep. Their damping is made of the drag, and every change of its bits
    /// used to wake nearly all of them for a step that handed back the same pose.
    #[test]
    fn an_animated_drag_does_not_wake_the_resting_corpses() {
        for threads in [1, 8] {
            let mut world = corpses_under_an_animated_drag(threads, true);
            world.run(30);
            let (before, drag) = (
                world.corpse_sleep_stats(),
                world.settings.scenario.drag_coefficient,
            );
            world.run(100);
            let after = world.corpse_sleep_stats();
            assert_ne!(
                drag.to_bits(),
                world.settings.scenario.drag_coefficient.to_bits(),
                "the animator does not move the drag"
            );
            assert!(after.asleep > 30, "hardly any corpse rests: {after:?}");
            let changed = after.changed - before.changed;
            assert!(
                changed < after.asleep as u64,
                "{threads} threads: {changed} wake-ups by a change in 100 ticks, {} corpses asleep: the drag wakes them",
                after.asleep
            );
        }
    }

    /// SPEC-053 D7: with the drag animated (down to nothing and back), the world comes out byte for byte as without the resting-corpse
    /// layer, serial and on the pool, with corpses that are pushed, moved, spun and left with a speed too small to move them.
    #[test]
    fn resting_corpses_under_an_animated_drag_leave_the_world_as_it_would_be_without_the_layer() {
        let worlds = run_same_checkpoints(
            vec![
                (
                    "without the layer".to_owned(),
                    corpses_under_an_animated_drag(1, false),
                ),
                ("layer".to_owned(), corpses_under_an_animated_drag(1, true)),
                (
                    "layer, 8 threads".to_owned(),
                    corpses_under_an_animated_drag(8, true),
                ),
            ],
            12,
            20,
            |world, round| {
                let ids: Vec<BibiteId> = world.bibites.ids().collect();
                let mut corpse_number = 0usize;
                for id in ids {
                    let Some((record, motion)) = world.bibites.get_with_motion_mut(id) else {
                        continue;
                    };
                    if !record.is_corpse {
                        continue;
                    }
                    corpse_number += 1;
                    match (corpse_number + round) % 11 {
                        0 if round % 2 == 1 => motion.vel = Vec2::new(6.0, -4.0),
                        2 => motion.vel = Vec2::new(f32::from_bits(3), -f32::from_bits(40)),
                        4 if round % 3 == 2 => motion.pos += Vec2::new(1.5, 0.0),
                        6 => motion.ang_vel = 1e-30,
                        7 if round % 4 == 3 => motion.ang_vel = 0.8,
                        _ => {}
                    }
                }
            },
        );
        for (name, world) in &worlds[1..] {
            let stats = world.corpse_sleep_stats();
            assert!(
                stats.skipped > 3_000 && stats.slept > 30 && stats.changed > 0,
                "{name}: the layer hardly did anything: {stats:?}"
            );
        }
    }

    /// SPEC-059 T3: parked sleepers (their bodies, boxes and solver copies left where the last step put them) leave the world byte for
    /// byte as without the layer, serial and on the pool, while corpses are bitten, burst (which shifts the dense positions of the
    /// others) and killed anew, under a still and an animated drag.
    #[test]
    fn parked_corpses_leave_the_world_as_it_would_be_without_the_layer() {
        for animated in [false, true] {
            let build = |threads: usize, layer: bool| {
                let mut world = corpses_under_an_animated_drag(threads, layer);
                if !animated {
                    world.clear_settings_changers();
                }
                world
            };
            let before = build(1, true).bibites.len();
            let worlds = run_same_checkpoints(
                vec![
                    ("without the layer".to_owned(), build(1, false)),
                    ("layer".to_owned(), build(1, true)),
                    ("layer, 8 threads".to_owned(), build(8, true)),
                ],
                12,
                15,
                |world, round| {
                    let ids: Vec<BibiteId> = world.bibites.ids().collect();
                    let mut number = 0usize;
                    for id in ids {
                        let Some((record, motion)) = world.bibites.get_with_motion_mut(id) else {
                            continue;
                        };
                        if !record.is_corpse {
                            if round == 5 && number.is_multiple_of(7) {
                                record.body.health.amount = -1.0;
                            }
                            continue;
                        }
                        number += 1;
                        match (number + 3 * round) % 23 {
                            // Burst: gone from the store, so every later dense position moves.
                            0 => record.body.health.amount = -1.0,
                            // Bitten.
                            5 => record.body.health.amount *= 0.6,
                            9 => motion.pos += Vec2::new(1.5, 0.0),
                            _ => {}
                        }
                    }
                },
            );
            assert!(
                worlds[0].1.bibites.len() < before,
                "animated {animated}: no corpse burst"
            );
            for (name, world) in &worlds[1..] {
                let stats = world.corpse_sleep_stats();
                assert!(
                    stats.skipped > 2_000 && stats.slept > 30 && stats.changed > 0,
                    "animated {animated}, {name}: the layer hardly did anything: {stats:?}"
                );
            }
        }
    }

    /// SPEC-053: an animated drag leaves the pellets at rest asleep. Every change of its bits used to wake them all, and a long game with a
    /// season cycle on the drag spent its ticks on thousands of pellets that did not move.
    #[test]
    fn an_animated_drag_does_not_wake_the_resting_pellets() {
        let mut settings = default_settings();
        settings.independents.biomass_density *= 10.0;
        let mut world = audit_world_with(10, settings);
        world.set_threads(1);
        world.set_parallel_gates(crate::sim::ParallelGates::FIXED);
        world
            .add_settings_changer(drag_changer())
            .expect("a valid animator");
        world.run(300);
        let (before, drag) = (
            world.pellet_sleep_stats(),
            world.settings.scenario.drag_coefficient,
        );
        world.run(200);
        let after = world.pellet_sleep_stats();
        assert_ne!(
            drag.to_bits(),
            world.settings.scenario.drag_coefficient.to_bits(),
            "the animator does not move the drag"
        );
        let pellets = world.pellets.len() as u64;
        assert!(pellets > 300, "{pellets} pellets");
        let slept = (after.slept - before.slept) as f64 / 200.0;
        assert!(
            slept < pellets as f64 * 0.02,
            "{slept:.1} of {pellets} pellets fell asleep per tick: the drag wakes them"
        );
        assert!(
            after.asleep as u64 * 10 > pellets * 8,
            "only {} of {pellets} pellets rest",
            after.asleep
        );
    }

    /// SPEC-053: with the drag animated, the world comes out as it would without the resting-pellet layer (but for the rotation of the
    /// pellets, which the relaxed layer lets be: put back to zero every round), serial and on the pool: kicked pellets coast while the
    /// drag changes, piles rest, and the drag goes down to nothing and back.
    #[test]
    fn an_animated_drag_leaves_the_world_as_it_would_be_without_the_sleeping_layer() {
        for relaxed in [false, true] {
            let build = |threads: usize, sleeping: bool| {
                let mut settings = default_settings();
                settings.independents.biomass_density *= 10.0;
                let mut world = audit_world_with(60, settings);
                let gates = crate::sim::ParallelGates {
                    settle_rotation: relaxed,
                    ..crate::sim::ParallelGates::EAGER
                };
                world.set_parallel_gates(if sleeping {
                    gates
                } else {
                    gates.without_sleep()
                });
                world.set_threads(threads);
                world
                    .add_settings_changer(drag_changer())
                    .expect("a valid animator");
                let ids: Vec<PelletId> = world.pellets.ids().collect();
                for (index, id) in ids.into_iter().enumerate() {
                    if index % 5 == 0
                        && let Some(pos) = world.pellets.pos(id)
                    {
                        for offset in [Vec2::new(3.0, 0.5), Vec2::new(0.5, 3.0)] {
                            world.pellets.spawn(crate::pellet::PelletSpawn::new(
                                crate::pellet::MaterialKind::Plant,
                                20.0,
                                pos + offset,
                            ));
                        }
                    }
                }
                world
            };
            let mut worlds = vec![
                ("no sleeping".to_owned(), build(1, false)),
                ("sleeping".to_owned(), build(1, true)),
                ("sleeping, 8 threads".to_owned(), build(8, true)),
            ];
            let encode = |world: &World| {
                world
                    .capture_checkpoint_state()
                    .expect("checkpoint")
                    .encode()
                    .expect("encoded checkpoint")
            };
            for round in 1..=10 {
                for (_, world) in &mut worlds {
                    let ids: Vec<PelletId> = world.pellets.ids().collect();
                    if round % 3 == 1 {
                        for (index, id) in ids.into_iter().enumerate() {
                            match index % 23 {
                                0 => {
                                    world.pellets.set_velocity(id, Vec2::new(12.0, -7.0));
                                }
                                5 => {
                                    world.pellets.set_angular_velocity(id, 1.5);
                                }
                                _ => {}
                            }
                        }
                    }
                    world.run(60);
                    if relaxed {
                        let ids: Vec<PelletId> = world.pellets.ids().collect();
                        for id in ids {
                            world.pellets.set_rotation(id, 0.0);
                        }
                    }
                }
                let expected = encode(&worlds[0].1);
                for (name, world) in &worlds[1..] {
                    let actual = encode(world);
                    assert!(
                        actual == expected,
                        "{name} (relaxed {relaxed}) differs after round {round}: {}",
                        first_difference(&expected, &actual)
                    );
                }
            }
            for (name, world) in &worlds[1..] {
                let stats = world.pellet_sleep_stats();
                assert!(
                    stats.asleep > 300 && stats.coasted > 100 && stats.promoted > 0,
                    "{name} (relaxed {relaxed}): the layer hardly did anything: {stats:?}"
                );
            }
        }
    }

    /// A world of a hundred pellets or so and a few bibites rests its pellets with the default gates (the layer starts at 64 pellets; it was 2,048 until
    /// 2026-11-23, and the scenarios with a few hundred to two thousand pellets spent most of a tick on pellets that did not move) and comes out as it
    /// would without the layer, but for the rotation of the pellets (the default layer is the relaxed one: they are put back to zero every round).
    #[test]
    fn a_small_pellet_world_rests_its_pellets_by_default() {
        let build = |gates: crate::sim::ParallelGates| {
            let mut settings = default_settings();
            settings.independents.biomass_density *= 4.0;
            let mut world = audit_world_with(24, settings);
            world.set_parallel_gates(gates);
            world.set_threads(1);
            world
        };
        let fixed = crate::sim::ParallelGates::FIXED;
        assert_eq!(fixed.sleep_pellets, 64, "the layer's default start");
        assert!(
            fixed.settle_rotation,
            "the default layer is the relaxed one"
        );
        let mut worlds = vec![
            ("no sleeping".to_owned(), build(fixed.without_sleep())),
            ("default gates".to_owned(), build(fixed)),
        ];
        for round in 1..=6 {
            for (_, world) in &mut worlds {
                world.run(15);
                let ids: Vec<PelletId> = world.pellets.ids().collect();
                for id in ids {
                    world.pellets.set_rotation(id, 0.0);
                }
            }
            let encode = |world: &World| {
                world
                    .capture_checkpoint_state()
                    .expect("checkpoint")
                    .encode()
                    .expect("encoded checkpoint")
            };
            let expected = encode(&worlds[0].1);
            let actual = encode(&worlds[1].1);
            assert!(
                actual == expected,
                "default gates differ from no sleeping after round {round}: {}",
                first_difference(&expected, &actual)
            );
        }
        let pellets = worlds[1].1.pellets.len();
        assert!(
            pellets >= 64,
            "{pellets} pellets: the world is too small to start the layer"
        );
        assert_eq!(
            worlds[0].1.pellet_sleep_stats(),
            crate::pellet_sleep::SleepStats::default()
        );
        let stats = worlds[1].1.pellet_sleep_stats();
        assert!(
            stats.asleep > 20 && stats.slept > 20,
            "the layer hardly did anything: {stats:?}"
        );
    }

    #[test]
    fn a_spawn_rows_path_matches_the_templates_it_can_resolve() {
        for (path, name, matches) in [
            ("Basic bibite.bb8template", "Basic bibite.bb8template", true),
            ("Basic bibite", "Basic bibite.bb8template", true),
            (
                "C:\\Users\\x\\Templates\\Basic bibite.bb8template",
                "Basic bibite.bb8template",
                true,
            ),
            ("/home/x/Basic bibite.bb8", "Basic bibite.bb8template", true),
            (
                "Basic bibite.bb8template",
                "Basic bibite 2.bb8template",
                false,
            ),
            ("Basic", "Basic bibite.bb8template", false),
            ("", "Basic bibite.bb8template", false),
            ("", "", false),
        ] {
            assert_eq!(
                World::template_name_matches(path, name),
                matches,
                "{path:?} / {name:?}"
            );
        }
        // The world's lookup is the same rule, first match in list order.
        let mut world = World::new(default_settings(), ScenarioData::default(), 5).expect("world");
        let template = |name: &str| {
            use crate::brain::Brain;
            use crate::genome::{Genome, GenomeMeta};
            TemplateSource::new(
                name,
                Genome::starter(),
                GenomeMeta::default(),
                Brain::starter(),
            )
        };
        world.set_templates(vec![
            template("A.bb8template"),
            template("B.bb8template"),
            template("B.bb8"),
        ]);
        assert_eq!(
            world
                .template_for_path("B")
                .map(|found| found.name.as_str()),
            Some("B.bb8template")
        );
        assert_eq!(
            world
                .template_for_path("C:/x/B.bb8")
                .map(|found| found.name.as_str()),
            Some("B.bb8template")
        );
        assert!(world.template_for_path("").is_none() && world.template_for_path("Z").is_none());
    }

    #[test]
    fn set_threads_auto_and_serial_paths() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 5).expect("world");
        assert_eq!(world.threads(), 1);
        world.set_threads(1);
        assert_eq!(world.threads(), 1);
        world.set_threads(0);
        assert!(world.threads() >= 1);
        world.set_threads(4);
        assert_eq!(world.threads(), 4);
        world.set_threads(1);
        assert_eq!(world.threads(), 1);
        world.tick();
    }

    #[test]
    fn generation_stats_track_live_metas_and_document_the_population_policy() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};

        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 61).expect("world");
        world.seed_scenario_world();
        let mut ids = Vec::new();
        for (index, generation) in [5u32, 10].into_iter().enumerate() {
            let meta = GenomeMeta {
                generation,
                ..GenomeMeta::default()
            };
            let mut spawn = BibiteSpawn::new(Genome::starter(), meta, Brain::starter());
            spawn.vitals = SpawnVitals::Adult;
            spawn.pos = Vec2::new(index as f32 * 10.0, 0.0);
            let id = world.bibites.spawn(spawn).expect("bibite");
            world.register_bibite(id);
            ids.push(id);
        }
        let sample = world.sample_stats();
        assert_eq!(sample.generation.gen_max, 10);
        assert!((sample.generation.gen_mean - 7.5).abs() < 1e-6);

        // Loaded/save metas are preserved by spawn_loaded_bibite.
        let saved = world.bibites.to_save(ids[1]).expect("save record");
        let mut loaded =
            World::new(default_settings(), ScenarioData::default(), 62).expect("loaded world");
        loaded.spawn_loaded_bibite(saved).expect("load bibite");
        let loaded_sample = loaded.sample_stats();
        assert_eq!(loaded_sample.generation.gen_max, 10);
        assert!((loaded_sample.generation.gen_mean - 10.0).abs() < 1e-6);

        // Policy: generation stats aggregate **living** bibites (eggs/corpses
        // excluded), matching the game's living-population tracker. Removing the
        // max-generation bibite therefore lowers the max; it is not a reset.
        world
            .bibites
            .remove(ids[1])
            .expect("remove high-gen bibite");
        world.sync_bibite_hash();
        let sample = world.sample_stats();
        assert_eq!(sample.generation.gen_max, 5);
        assert!((sample.generation.gen_mean - 5.0).abs() < 1e-6);
    }

    #[test]
    fn stats_match_game_definitions() {
        use crate::body::SpawnVitals;
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};

        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 51).expect("world");
        world.seed_scenario_world();
        let genome = Genome::starter();
        let brain = Brain::starter();
        let mut spawn = BibiteSpawn::new(genome, GenomeMeta::default(), brain);
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::new(10.0, 10.0);
        let id = world.bibites.spawn(spawn).expect("bibite");
        world.register_bibite(id);
        let settings = world.settings.clone();
        let expected = {
            let (record, motion) = world.bibites.get_with_motion_mut(id).expect("record");
            record.clock.time_alive = 7200.0; // 2 hours
            motion.vel = Vec2::new(2.0, 0.0);
            record.propulsion.total_travel = 3600.0; // 0.5 u/s lifetime
            record.mouth.bibites_bitten = 36;
            record.mouth.total_damage_dealt = 72.0;
            record.egg_layer.n_laid = 18;
            record.fat.amount = 2.0;
            record.egg_layer.progress = 0.5;
            let extra = record.egg_layer.progress * record.egg_layer.egg_energy
                + record.fat.amount * settings.materials.fat.energy_density;
            let total_energy = record.body.total_energy(extra);
            let outputs: Vec<f32> = crate::brain::ALL_OUTPUTS
                .iter()
                .map(|output| record.brain.output_value(*output))
                .collect();
            (total_energy, outputs)
        };
        let active_nodes = {
            let record = world.bibites.get(id).expect("record");
            record.brain.used_input_mask().count_ones()
                + record.brain.used_output_mask().count_ones()
                + record.brain.hidden_count() as u32
        };
        let sample = world.sample_stats();
        assert!((sample.vitals.age_mean - 2.0).abs() < 1e-5, "age is hours");
        assert!((sample.vitals.age_max - 2.0).abs() < 1e-5);
        assert_eq!(sample.brain.nodes_max, active_nodes);
        assert!((sample.pellets.bibite_biomass - expected.0).abs() < 1e-2);
        assert!((sample.pellets.free_biomass - world.zones.free_biomass()).abs() < 1e-3);
        assert!((sample.behavior.speed_mean - 2.0).abs() < 1e-5);
        assert!((sample.behavior.speed_max - 2.0).abs() < 1e-5);
        assert!((sample.behavior.moving_frac - 1.0).abs() < 1e-5);
        assert!((sample.behavior.travel_rate_mean - 0.5).abs() < 1e-4);
        assert!((sample.behavior.bite_rate_mean - 36.0 / 7200.0).abs() < 1e-6);
        assert!((sample.behavior.damage_dealt_rate_mean - 72.0 / 7200.0).abs() < 1e-6);
        assert!((sample.behavior.egg_rate_mean - 18.0 / 7200.0).abs() < 1e-6);
        for (index, expected_output) in expected.1.iter().enumerate() {
            assert!(
                (sample.behavior.outputs[index] - expected_output).abs() < 1e-6,
                "output {index}"
            );
        }
        // Speed <= 1 counts as not moving.
        if let Some(motion) = world.bibites.motion_mut(id) {
            motion.vel = Vec2::new(0.5, 0.0);
        }
        assert_eq!(world.sample_stats().behavior.moving_frac, 0.0);
    }

    #[test]
    #[ignore = "manual performance audit (run with --release)"]
    fn perf_sensing_tick_profile() {
        for threads in [1usize, 8] {
            let mut world = audit_world(2000);
            world.set_threads(threads);
            let mut due_ticks = 0u64;
            let mut due_total = 0u64;
            let mut sensing_sum = 0u64;
            let mut sensing_due_sum = 0u64;
            let mut zero_ticks = 0u64;
            for _ in 0..100 {
                let mut due = 0u64;
                for id in world.bibites.ids() {
                    if let Some(record) = world.bibites.get(id) {
                        if bibite_senses_due(
                            record,
                            &world.bibites.sense_throttle(id).expect("throttle"),
                            &world.settings,
                        ) {
                            due += 1;
                        }
                    }
                }
                world.reset_phase_timings();
                world.tick();
                let nanos = world.phase_timings().nanos(crate::sim::Phase::Sensing);
                sensing_sum += nanos;
                due_total += due;
                if due > 0 {
                    due_ticks += 1;
                    sensing_due_sum += nanos;
                } else {
                    zero_ticks += 1;
                }
            }
            let ticks = 100.0;
            println!(
                "threads={threads}: due_ticks={due_ticks} zero_ticks={zero_ticks} mean_due={:.1} avg_sensing={:.3} ms due_tick_sensing={:.3} ms per_due={:.3} us pop={} pellets={}",
                due_total as f64 / ticks,
                sensing_sum as f64 / ticks / 1e6,
                sensing_due_sum as f64 / due_ticks.max(1) as f64 / 1e6,
                sensing_due_sum as f64 / due_total.max(1) as f64 / 1e3,
                world.bibites.len(),
                world.pellets.len()
            );
            // Per-bibite FOV microbenchmark on a due bibite (query + accumulate).
            if let Some(due_id) = world.bibites.ids().find(|id| {
                world
                    .bibites
                    .get(*id)
                    .zip(world.bibites.sense_throttle(*id))
                    .is_some_and(|(r, throttle)| bibite_senses_due(r, &throttle, &world.settings))
            }) {
                let (record, motion) = world.bibites.get_with_motion(due_id).expect("record");
                let params = FovParams {
                    view_radius: record.genome.gene(crate::genome::Gene::ViewRadius)
                        * record.derived.d1_size,
                    view_angle: record.genome.gene(crate::genome::Gene::ViewAngle),
                    herd_separation_distance: 0.0,
                    separation_weight: 0.0,
                    cohesion_weight: 0.0,
                    alignment_weight: 0.0,
                };
                let mask = FovMask::from_brain(&record.brain);
                let up = Vec2::Y.rotate(motion.rot);
                let mut scratch = QueryScratch::new();
                let rounds = 1000;
                let start = std::time::Instant::now();
                for _ in 0..rounds {
                    let mut sensor = senses::FovSensor::new(motion.pos, up, params, mask);
                    let hits = world.hash.query_circle_unsorted(
                        motion.pos,
                        params.view_radius,
                        ClassMask::PELLET,
                        &mut scratch,
                    );
                    for hit in hits.hits {
                        let pellet_id = PelletId::from_handle(hit.handle);
                        if let Some(view) = world.pellets.get(pellet_id) {
                            if !view.held && view.amount >= 0.01 {
                                match view.material {
                                    MaterialKind::Plant if mask.plant => {
                                        sensor.add_plant(view.pos, view.radius, view.amount);
                                    }
                                    MaterialKind::Meat if mask.meat => {
                                        sensor.add_meat(view.pos, view.radius, view.amount);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    std::hint::black_box(sensor.finish());
                }
                println!(
                    "threads={threads}: due-bibite FOV {:.3} us",
                    start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds)
                );
            }
            let start = std::time::Instant::now();
            for _ in 0..100 {
                let hash = world.hash.take_same_layout();
                world.hash = hash;
            }
            println!(
                "threads={threads}: hash take/restore {:.3} ms",
                start.elapsed().as_secs_f64() * 1000.0 / 100.0
            );
            let start = std::time::Instant::now();
            for _ in 0..100 {
                let mut due = 0u32;
                for id in world.bibites.ids() {
                    if let Some(record) = world.bibites.get(id) {
                        if bibite_senses_due(
                            record,
                            &world.bibites.sense_throttle(id).expect("throttle"),
                            &world.settings,
                        ) {
                            due += 1;
                        }
                    }
                }
                std::hint::black_box(due);
            }
            println!(
                "threads={threads}: prefilter {:.3} ms/tick",
                start.elapsed().as_secs_f64() * 1000.0 / 100.0
            );
            let mut phero_needs = 0u32;
            let mut sense_due = 0u32;
            for id in world.bibites.ids() {
                if let Some((record, throttle)) =
                    world.bibites.get(id).zip(world.bibites.sense_throttle(id))
                {
                    let brain_tick = throttle.brain_counter + 1 >= world.settings.brain_tps.max(1);
                    if brain_tick && record.brain.needs_pheromone_sensing() {
                        phero_needs += 1;
                    }
                    if brain_tick
                        && throttle.sense_counter + 1 >= world.settings.vision_sense_updates.max(1)
                    {
                        sense_due += 1;
                    }
                }
            }
            println!(
                "threads={threads}: sense_due={sense_due} phero_needs={phero_needs} spots={}",
                world.pheromones.len()
            );
            let mut scratch = QueryScratch::new();
            let start = std::time::Instant::now();
            let mut hits_sum = 0usize;
            for id in world.bibites.ids() {
                if let Some(motion) = world.bibites.motion(id) {
                    let hits = world.hash.query_circle_unsorted(
                        motion.pos,
                        180.0,
                        ClassMask::PELLET,
                        &mut scratch,
                    );
                    hits_sum += hits.hits.len();
                }
            }
            println!(
                "threads={threads}: query-only {:.3} ms / {} bibites, avg_hits={:.1}",
                start.elapsed().as_secs_f64() * 1000.0,
                world.bibites.len(),
                hits_sum as f64 / world.bibites.len().max(1) as f64
            );
        }
    }

    #[test]
    #[ignore = "manual performance audit (run with --release)"]
    fn perf_sensing_breakdown() {
        let force_due = |world: &mut World| {
            let brain_tps = world.settings.brain_tps;
            let sense_updates = world.settings.vision_sense_updates;
            let mut ids = Vec::new();
            ids.extend(world.bibites.ids());
            for id in ids {
                if let Some(throttle) = world.bibites.sense_throttle_mut(id) {
                    throttle.brain_counter = brain_tps.saturating_sub(1);
                    throttle.sense_counter = sense_updates;
                }
            }
        };
        let mut world = audit_world(2000);
        let mut mask_plant = 0;
        let mut mask_meat = 0;
        let mut mask_bibite = 0;
        let mut phero = 0;
        for (_, record) in world.bibites.iter() {
            let mask = FovMask::from_brain(&record.brain);
            mask_plant += u32::from(mask.plant);
            mask_meat += u32::from(mask.meat);
            mask_bibite += u32::from(mask.bibite);
            phero += u32::from(record.brain.needs_pheromone_sensing());
        }
        println!(
            "N=2000 masks: plant={mask_plant} meat={mask_meat} bibite={mask_bibite} phero={phero} spots={}",
            world.pheromones.len()
        );
        for threads in [1usize, 8] {
            world.set_threads(threads);
            force_due(&mut world);
            world.reset_phase_timings();
            let start = std::time::Instant::now();
            world.step_sensing();
            println!(
                "N=2000 threads={threads} forced-due sensing: {:.3} ms",
                start.elapsed().as_secs_f64() * 1000.0
            );
        }
        // Herding off (bibite category likely only queried for the herd).
        world.set_threads(1);
        let mut ids = Vec::new();
        ids.extend(world.bibites.ids());
        for id in ids {
            if let Some(record) = world.bibites.get_mut(id) {
                record.brain.set_herding_enabled(false);
            }
        }
        force_due(&mut world);
        let start = std::time::Instant::now();
        world.step_sensing();
        println!(
            "N=2000 herding-off forced-due sensing: {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
        // No pheromone spots.
        world.pheromones = PheromoneStore::default();
        force_due(&mut world);
        let start = std::time::Instant::now();
        world.step_sensing();
        println!(
            "N=2000 herding-off/no-spots sensing: {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
        // Query-only vs full accumulate cost (one serial pass, all due).
        world.set_threads(1);
        let mut scratch = QueryScratch::new();
        let start = std::time::Instant::now();
        for (_, _, motion) in world.bibites.iter_with_motion() {
            let hits = world
                .hash
                .query_circle(motion.pos, 180.0, ClassMask::PELLET, &mut scratch);
            std::hint::black_box(hits.len());
        }
        println!(
            "N=2000 plant query-only serial pass: {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
        // Sort cost: sort 2000 buffers of 128 synthetic hits.
        let start = std::time::Instant::now();
        let mut sort_scratch = QueryScratch::with_capacity(128);
        for round in 0..2000u32 {
            sort_scratch.begin();
            for index in 0..128u32 {
                let _ = sort_scratch.push(QueryHit::new(
                    Handle::new(index ^ round, 0),
                    SpatialClass::Pellet,
                ));
            }
            std::hint::black_box(sort_scratch.finish().len());
        }
        println!(
            "N=2000 sort-128-hit buffers: {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
        // Pool activation overhead: 8 no-op jobs per activation.
        world.set_threads(8);
        if let Some(pool) = world.sensing_pool.as_ref() {
            let start = std::time::Instant::now();
            for _ in 0..1000 {
                let mut jobs: Vec<crate::sim::PoolJob> = Vec::with_capacity(8);
                for _ in 0..8 {
                    jobs.push(Box::new(|| {}));
                }
                pool.execute(jobs);
            }
            println!(
                "pool 8 no-op jobs: {:.1} us/activation",
                start.elapsed().as_secs_f64() * 1e6 / 1000.0
            );
        }
    }

    #[test]
    fn pellet_producers_skip_source_free_worlds_but_run_for_sources() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};

        let mut world =
            World::new(default_settings(), scenario_with_zone_group(), 77).expect("world");
        world.seed_scenario_world();
        assert!(!world.has_sources);
        let before = world.pellets.len();
        world.step_pellet_producers(1.0);
        assert_eq!(world.pellets.len(), before, "source-free world must skip");

        let meta = GenomeMeta {
            is_source: true,
            ..GenomeMeta::default()
        };
        let mut spawn = BibiteSpawn::new(Genome::starter(), meta, Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::ZERO;
        let id = world.bibites.spawn(spawn).expect("source bibite");
        world.register_bibite(id);
        assert!(world.has_sources);
        let before = world.pellets.len();
        world.step_pellet_producers(1.0);
        assert!(
            world.pellets.len() > before,
            "source bibite must emit plant pellets"
        );
    }

    #[test]
    #[ignore = "manual performance audit (run with --release)"]
    fn perf_scale_sizes() {
        use crate::body::BibiteRecord;
        use crate::brain::Brain;
        use core::mem::size_of;
        println!(
            "sizes: BibiteRecord={} Brain={} SenseOutputs={} SteeringInputs={} Entry={} QueryHit={}",
            size_of::<BibiteRecord>(),
            size_of::<Brain>(),
            size_of::<SenseOutputs>(),
            size_of::<SteeringInputs>(),
            size_of::<Entry>(),
            size_of::<QueryHit>(),
        );
        println!(
            "sizes: BibiteEvent={} PelletRecord={} EggRecord={} StatsSample={}",
            size_of::<BibiteEvent>(),
            size_of::<crate::pellet::PelletView>(),
            size_of::<crate::body::EggRecord>(),
            size_of::<StatsSample>(),
        );
        let brain = Brain::starter();
        println!(
            "starter brain: nodes={} syns={}",
            brain.node_count(),
            brain.synapse_count()
        );
    }

    #[test]
    #[ignore = "manual performance audit (run with --release)"]
    fn perf_phase_audit() {
        for (count, ticks) in [(500usize, 50u64), (2000, 100)] {
            let mut world = audit_world(count);
            world.reset_phase_timings();
            let start = std::time::Instant::now();
            world.run(ticks);
            print_phase_table(&format!("N={count}"), &world, start.elapsed());
        }
        {
            let mut world = audit_world(2000);
            world.set_threads(8);
            world.reset_phase_timings();
            let start = std::time::Instant::now();
            world.run(100);
            print_phase_table("N=2000 threads=8", &world, start.elapsed());
        }
        // Non-physics-only audit for the 5000-bibite case (physics is being fixed
        // separately by body-dev; a full tick is too slow to measure here).
        let mut world = audit_world(5000);
        let dt = world.clock.dt();
        let start = std::time::Instant::now();
        world.step_sensing();
        let sensing = start.elapsed();
        let start = std::time::Instant::now();
        world.step_events_and_stats(dt);
        let events = start.elapsed();
        let start = std::time::Instant::now();
        world.sync_all_hashes();
        let hash = start.elapsed();
        println!(
            "N=5000 non-physics: sensing={:.3} ms, events-stats={:.3} ms, hash-sync={:.3} ms",
            sensing.as_secs_f64() * 1000.0,
            events.as_secs_f64() * 1000.0,
            hash.as_secs_f64() * 1000.0
        );
        println!(
            "N=5000 per-bibite: sensing={:.3} us, events-stats={:.3} us, hash-sync={:.3} us",
            sensing.as_secs_f64() * 1e6 / 5000.0,
            events.as_secs_f64() * 1e6 / 5000.0,
            hash.as_secs_f64() * 1e6 / 5000.0
        );
        // Second sensing pass (sense counters now reset) measures the cheap path.
        let start = std::time::Instant::now();
        world.step_sensing();
        println!(
            "N=5000 second sensing (no sense due): {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    /// `SpawnEggFromTemplate` runs `Mutate((int)genes[9])` (`WorldObjectsSpawner.cs:162`): the easter-egg roll comes before the fixed
    /// count, so a template egg can carry a flag, and the same seed gives the same egg.
    #[test]
    fn a_template_egg_rolls_the_easter_egg_before_its_fixed_mutations() {
        use crate::brain::Brain;
        use crate::genome::{Gene, Genome, GenomeMeta};
        let flags = |m: &GenomeMeta| {
            usize::from(m.is_rad)
                + usize::from(m.is_rain)
                + usize::from(m.is_source)
                + usize::from(m.is_killer)
        };
        let mut genome = Genome::starter();
        genome.set_gene(Gene::AverageMutationNumber, 0.0);
        let template = TemplateSource::new(
            "egg-template",
            genome,
            GenomeMeta::default(),
            Brain::starter(),
        );
        let egg_meta = |allow: bool, period: u32| {
            let mut settings = default_settings();
            settings.allow_easter_eggs = allow;
            settings.easter_eggs_period = period;
            let mut world = World::new(settings, ScenarioData::default(), 7).expect("world");
            let spawned = world
                .spawn_template_at(
                    &template,
                    Vec2::ZERO,
                    None,
                    GrowthAtSpawn::Egg,
                    Tagging::NoTagging,
                    "",
                )
                .expect("spawn egg");
            let TemplateSpawn::Egg(id) = spawned else {
                panic!("egg growth spawned a live bibite");
            };
            world.eggs.get(id).expect("egg").meta.clone()
        };
        assert_eq!(flags(&egg_meta(true, 1)), 1, "the roll always hits");
        assert_eq!(flags(&egg_meta(false, 1)), 0, "off: no roll");
        assert_eq!(flags(&egg_meta(true, 1_000_000)), 0, "a rare roll misses");
        assert_eq!(egg_meta(true, 1), egg_meta(true, 1), "deterministic");
    }

    #[test]
    fn ui_template_spawn_stats_and_selection_helpers() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world = World::new(default_settings(), ScenarioData::default(), 7).expect("world");
        let template = TemplateSource::new(
            "ui-template",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        );
        let first = world
            .spawn_template_at(
                &template,
                Vec2::new(11.0, -7.0),
                Some(0.5),
                GrowthAtSpawn::Adult,
                Tagging::NoTagging,
                "",
            )
            .expect("spawn adult");
        let first_id = match first {
            TemplateSpawn::Bibite(id) => id,
            TemplateSpawn::Egg(_) => panic!("adult template spawned an egg"),
        };
        let (record, motion) = world.bibites.get_with_motion(first_id).expect("record");
        assert!((motion.pos - Vec2::new(11.0, -7.0)).length() < 1e-4);
        assert!((motion.rot - 0.5).abs() < 1e-4);
        let stats = record.stats_view(motion);
        assert_eq!(stats.generation, 0);
        assert!(stats.body_length > 0.0 && stats.mass > 0.0);
        assert!(!stats.dead);
        let second = world
            .spawn_template_at(
                &template,
                Vec2::new(-20.0, 3.0),
                Some(0.0),
                GrowthAtSpawn::Baby,
                Tagging::CustomTagging,
                "ui-tag",
            )
            .expect("spawn baby");
        let second_id = match second {
            TemplateSpawn::Bibite(id) => id,
            TemplateSpawn::Egg(_) => panic!("baby template spawned an egg"),
        };
        assert_eq!(
            world
                .bibites
                .get(second_id)
                .unwrap()
                .meta
                .species_tag
                .as_deref(),
            Some("ui-tag")
        );
        // Kill the first and verify cycle/selection helpers skip it.
        world.bibites.get_mut(first_id).unwrap().body.dead = true;
        assert_eq!(world.live_bibite_ids(), vec![second_id]);
        assert_eq!(world.next_live_bibite(None), Some(second_id));
        assert_eq!(world.next_live_bibite(Some(second_id)), Some(second_id));
        assert_eq!(world.previous_live_bibite(Some(second_id)), Some(second_id));
        assert_eq!(world.oldest_live_bibite(), Some(second_id));
        assert_eq!(world.highest_generation_live_bibite(), Some(second_id));
        assert_eq!(
            world.nearest_live_bibite(Vec2::new(-20.0, 3.0)),
            Some(second_id)
        );
        // Egg mode: template placed as an incubating egg with LayBodyEnergy.
        let egg = world
            .spawn_template_at(
                &template,
                Vec2::new(5.0, 5.0),
                None,
                GrowthAtSpawn::Egg,
                Tagging::NoTagging,
                "",
            )
            .expect("spawn egg");
        let egg_id = match egg {
            TemplateSpawn::Egg(id) => id,
            TemplateSpawn::Bibite(_) => panic!("egg growth spawned a live bibite"),
        };
        let egg_stats = world
            .eggs
            .get(egg_id)
            .expect("egg")
            .stats_view(&world.settings);
        assert!(egg_stats.energy > 0.0 && egg_stats.egg_mass > 0.0);
        assert!(egg_stats.egg_area > 0.0 && egg_stats.hatch_time > 0.0);
        // The status bars of a selected egg: spent share of the required energy over what is stored.
        assert!(egg_stats.total_required_energy > 0.0);
        assert!(egg_stats.total_required_energy <= 2.0 * egg_stats.energy);
        assert_eq!(egg_stats.free_energy, egg_stats.energy);
    }
    /// "Mutate Genes: All Genes ... spawning wayyy too big of bibites": the size a growth mode asks for is read from the TEMPLATE's genes
    /// (`SpawnBibiteFromTemplate`: `StartBodyAtGrowthAndNormalize(GrowthAtMature(template.genes))`), however every gene was randomised. The spawned
    /// genome's own `GrowthAtMature` is not the game's answer: a random womb share makes it reach the hundreds.
    #[test]
    fn an_all_genes_spawn_takes_its_size_from_the_templates_genes() {
        use crate::brain::Brain;
        let mut world = World::new(default_settings(), ScenarioData::default(), 5).expect("world");
        let template = TemplateSource::new(
            "all-genes",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        );
        let wanted_adult = template.genome.growth_at_mature();
        let wanted_baby = template.genome.growth_at_birth();
        let mut own_growth_differed = false;
        for _ in 0..40 {
            for (mode, wanted) in [
                (GrowthAtSpawn::Adult, wanted_adult),
                (GrowthAtSpawn::Baby, wanted_baby),
                (GrowthAtSpawn::Elder, 2.0 * wanted_adult),
            ] {
                let id = world
                    .spawn_bibite_from_template(
                        &template,
                        mode,
                        Tagging::NoTagging,
                        "",
                        Vec2::ZERO,
                        RandomizeGenes::AllGenes,
                    )
                    .expect("spawn");
                let record = world.bibites.get(id).expect("record");
                assert!(
                    (record.growth.growth - wanted).abs() < 1e-3 * wanted.max(1.0),
                    "{mode:?}: growth {} for the template's {wanted}",
                    record.growth.growth
                );
                own_growth_differed |=
                    (record.genome.growth_at_mature() - wanted_adult).abs() > 1.0;
            }
        }
        // The test would not notice the old behaviour if no random genome had a growth of its own to go wrong with.
        assert!(
            own_growth_differed,
            "forty random genomes all had the template's growth at mature"
        );
    }

    /// Applies a change of the scenario settings the way the settings panel does (`SettingsUpdater` reacts to the change).
    fn change_pellet_settings(world: &mut World, rotation: bool, collision: bool) {
        let mut settings = world.settings.clone();
        settings.scenario.pellet_rotation = rotation;
        settings.scenario.pellet_collision = collision;
        world.apply_settings(settings).expect("valid settings");
    }

    fn spinning_pellet(world: &mut World, pos: Vec2) -> crate::ids::PelletId {
        let mut spawn = crate::pellet::PelletSpawn::new(MaterialKind::Plant, 20.0, pos);
        spawn.rotation = 1.0;
        spawn.angular_velocity = 3.0;
        let id = world.pellets.spawn(spawn);
        world.sync_pellet_hash();
        id
    }

    #[test]
    fn toggling_pellet_rotation_in_a_running_world_freezes_and_frees_the_spin() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 21).expect("world");
        let id = spinning_pellet(&mut world, Vec2::ZERO);

        // ON: the pellet keeps turning.
        world.run(5);
        let spinning = world.pellets.pose(id).expect("pose");
        assert!(spinning.rotation != 1.0 && spinning.angular_velocity != 0.0);

        // ON -> OFF (`UpdatePelletRotation(false)`): rotation to zero and frozen from then on.
        change_pellet_settings(&mut world, false, true);
        world.run(5);
        let frozen = world.pellets.pose(id).expect("pose");
        assert_eq!((frozen.rotation, frozen.angular_velocity), (0.0, 0.0));

        // OFF -> ON: spin applied again turns the pellet.
        change_pellet_settings(&mut world, true, true);
        let mut pose = world.pellets.pose(id).expect("pose");
        pose.angular_velocity = 3.0;
        assert!(world.pellets.set_pose(id, pose));
        world.run(5);
        let freed = world.pellets.pose(id).expect("pose");
        assert!(freed.rotation != 0.0 && freed.angular_velocity != 0.0);
    }

    /// D4: `pelletRotation` OFF freezes only the pellets that exist when it changes; each new pellet starts through
    /// `StartPellet` -> `ToggleCollision(pelletCollision)`, which with collision ON leaves its rotation free.
    #[test]
    fn pellet_rotation_off_freezes_only_the_pellets_that_exist_and_collision_decides_the_new_ones()
    {
        let mut world = World::new(default_settings(), ScenarioData::default(), 22).expect("world");
        let old = spinning_pellet(&mut world, Vec2::new(-40.0, 0.0));
        change_pellet_settings(&mut world, false, true);
        assert!(world.pellets.is_rotation_frozen(old));
        assert_eq!(world.pellets.pose(old).expect("pose").rotation, 0.0);

        // A pellet created after the change, with collision ON, turns.
        let fresh = spinning_pellet(&mut world, Vec2::new(40.0, 0.0));
        assert!(!world.pellets.is_rotation_frozen(fresh));
        world.run(5);
        let fresh_pose = world.pellets.pose(fresh).expect("pose");
        assert!(fresh_pose.rotation != 1.0 && fresh_pose.angular_velocity != 0.0);
        let old_pose = world.pellets.pose(old).expect("pose");
        assert_eq!((old_pose.rotation, old_pose.angular_velocity), (0.0, 0.0));

        // Collision OFF: the existing pellets freeze and every new one is born frozen (a trigger collider, no spin).
        change_pellet_settings(&mut world, false, false);
        assert!(world.pellets.is_rotation_frozen(fresh));
        let born_frozen = spinning_pellet(&mut world, Vec2::new(0.0, 40.0));
        assert!(world.pellets.is_rotation_frozen(born_frozen));
        world.run(5);
        assert_eq!(
            world
                .pellets
                .pose(born_frozen)
                .expect("pose")
                .angular_velocity,
            0.0
        );

        // Collision back ON (`ToggleCollision(true)`): the rotation is released although `pelletRotation` is still OFF.
        change_pellet_settings(&mut world, false, true);
        for id in [old, fresh, born_frozen] {
            assert!(!world.pellets.is_rotation_frozen(id));
        }
    }

    /// A world made with `pelletRotation` OFF and collision ON (a save or a scenario that says so) creates its pellets through `StartPellet`,
    /// so they turn: the game applies `UpdatePelletRotation` only when the setting changes, never to the pellets it loads.
    #[test]
    fn pellets_of_a_world_made_with_rotation_off_and_collision_on_are_free() {
        let mut settings = default_settings();
        settings.scenario.pellet_rotation = false;
        settings.scenario.pellet_collision = true;
        let mut world = World::new(settings, ScenarioData::default(), 23).expect("world");
        let id = spinning_pellet(&mut world, Vec2::ZERO);
        assert!(!world.pellets.is_rotation_frozen(id));
        let restored = World::from_contents(world.to_contents()).expect("round trip");
        let restored_id = restored.pellets.ids().next().expect("a pellet");
        assert!(!restored.pellets.is_rotation_frozen(restored_id));

        let mut no_collision = default_settings();
        no_collision.scenario.pellet_collision = false;
        let mut world = World::new(no_collision, ScenarioData::default(), 24).expect("world");
        let id = spinning_pellet(&mut world, Vec2::ZERO);
        assert!(world.pellets.is_rotation_frozen(id));
    }

    #[test]
    fn the_frozen_rotation_of_each_pellet_survives_a_checkpoint() {
        let mut world = World::new(default_settings(), ScenarioData::default(), 25).expect("world");
        let old = spinning_pellet(&mut world, Vec2::new(-40.0, 0.0));
        change_pellet_settings(&mut world, false, true);
        let fresh = spinning_pellet(&mut world, Vec2::new(40.0, 0.0));
        let snapshot = world.capture_checkpoint_state().expect("capture");
        let mut other = World::new(default_settings(), ScenarioData::default(), 25).expect("world");
        other.restore_checkpoint_state(&snapshot).expect("restore");
        assert!(other.pellets.is_rotation_frozen(old));
        assert!(!other.pellets.is_rotation_frozen(fresh));
        assert_eq!(
            other.pellets.capture_checkpoint(),
            world.pellets.capture_checkpoint()
        );
    }

    #[test]
    fn a_template_spawn_joins_the_species_its_template_names() {
        use crate::brain::Brain;
        let mut world = World::new(default_settings(), ScenarioData::default(), 9).expect("world");
        let named = |name: &str| {
            let mut template = TemplateSource::new(
                "file name",
                Genome::starter(),
                GenomeMeta::default(),
                Brain::starter(),
            );
            template.species_name = Some(name.to_owned());
            template
        };
        let spawn = |world: &mut World, template: &TemplateSource| {
            let id = world
                .spawn_bibite_from_template(
                    template,
                    GrowthAtSpawn::Adult,
                    Tagging::NoTagging,
                    "",
                    Vec2::ZERO,
                    RandomizeGenes::No,
                )
                .expect("spawn");
            world
                .bibites
                .get(id)
                .expect("record")
                .meta
                .species
                .expect("a species")
        };
        // A new name founds a species with that name.
        let alpha = named("Alpha species");
        let first = spawn(&mut world, &alpha);
        assert_eq!(
            world.species.get(first).expect("record").name(),
            "Alpha species"
        );
        // The same name again joins it instead of founding another.
        let count = world.species.species_count();
        assert_eq!(spawn(&mut world, &alpha), first);
        assert_eq!(world.species.species_count(), count);
        // Another name founds its own species.
        let beta = spawn(&mut world, &named("Beta species"));
        assert_ne!(beta, first);
        assert_eq!(
            world.species.get(beta).expect("record").name(),
            "Beta species"
        );
    }

    /// `BibiteGenes.StartGenesFromTemplate` tags what it spawns (`speciesTag = tagStyle switch ...`): the species name, `Bibite` and a random number,
    /// the custom text, or no tag. Random and Species tagging did nothing in a live spawn or an egg (only None and Custom were handled). The original's
    /// live All Genes spawn never calls it (it only copies the generation) and stays untagged; this port tags that one too, on the player's request.
    #[test]
    fn a_template_spawn_is_tagged_the_way_start_genes_from_template_tags_it() {
        use crate::brain::Brain;
        let mut world = World::new(default_settings(), ScenarioData::default(), 9).expect("world");
        let template = TemplateSource::new(
            "tagged template",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        );
        let live_tag =
            |world: &mut World, tagging: Tagging, custom: &str, randomize: RandomizeGenes| {
                let id = world
                    .spawn_bibite_from_template(
                        &template,
                        GrowthAtSpawn::Adult,
                        tagging,
                        custom,
                        Vec2::ZERO,
                        randomize,
                    )
                    .expect("spawn");
                let record = world.bibites.get(id).expect("record");
                (record.meta.species_tag.clone(), record.meta.species)
            };
        let egg_tag =
            |world: &mut World, tagging: Tagging, custom: &str, randomize: RandomizeGenes| {
                let id = match world
                    .spawn_template_at_randomized(
                        &template,
                        Vec2::ZERO,
                        None,
                        GrowthAtSpawn::Egg,
                        tagging,
                        custom,
                        randomize,
                    )
                    .expect("spawn egg")
                {
                    TemplateSpawn::Egg(id) => id,
                    TemplateSpawn::Bibite(_) => panic!("an egg was asked for"),
                };
                let egg = world.eggs.get(id).expect("egg");
                (egg.meta.species_tag.clone(), egg.meta.species)
            };
        // None and Custom.
        assert_eq!(
            live_tag(&mut world, Tagging::NoTagging, "", RandomizeGenes::No).0,
            None
        );
        assert_eq!(
            live_tag(
                &mut world,
                Tagging::CustomTagging,
                "mine",
                RandomizeGenes::No
            )
            .0
            .as_deref(),
            Some("mine")
        );
        assert_eq!(
            egg_tag(
                &mut world,
                Tagging::CustomTagging,
                "mine",
                RandomizeGenes::No
            )
            .0
            .as_deref(),
            Some("mine")
        );
        // Random: `Bibite` and a number, a different one each time.
        let mut seen = Vec::new();
        for _ in 0..4 {
            for tag in [
                live_tag(&mut world, Tagging::RandomTagging, "", RandomizeGenes::No).0,
                egg_tag(
                    &mut world,
                    Tagging::RandomTagging,
                    "",
                    RandomizeGenes::NormalMutations,
                )
                .0,
            ] {
                let tag = tag.expect("a random tag");
                let number = tag.strip_prefix("Bibite").expect("starts with Bibite");
                assert!(
                    !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()),
                    "{tag}"
                );
                assert!(
                    number.parse::<u64>().expect("a number") < i32::MAX as u64,
                    "{tag}"
                );
                seen.push(tag);
            }
        }
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 8, "every random tag is its own: {seen:?}");
        // Species: the name of the species the spawn joined.
        let (tag, species) = live_tag(&mut world, Tagging::SpeciesTagging, "", RandomizeGenes::No);
        let name = world
            .species
            .get(species.expect("a species"))
            .expect("record")
            .name();
        assert_eq!(tag.as_deref(), Some(name.as_str()));
        let (tag, species) = egg_tag(&mut world, Tagging::SpeciesTagging, "", RandomizeGenes::No);
        let name = world
            .species
            .get(species.expect("a species"))
            .expect("record")
            .name();
        assert_eq!(tag.as_deref(), Some(name.as_str()));
        // All Genes plus a tag style tags too (the original leaves a live All Genes spawn untagged; the player wants it tagged), live and egg alike.
        let all_genes_tag = live_tag(
            &mut world,
            Tagging::RandomTagging,
            "",
            RandomizeGenes::AllGenes,
        )
        .0
        .expect("a random tag on an All Genes spawn");
        assert!(all_genes_tag.starts_with("Bibite"), "{all_genes_tag}");
        assert_eq!(
            live_tag(
                &mut world,
                Tagging::CustomTagging,
                "mine",
                RandomizeGenes::AllGenes
            )
            .0
            .as_deref(),
            Some("mine")
        );
        assert_eq!(
            live_tag(&mut world, Tagging::NoTagging, "", RandomizeGenes::AllGenes).0,
            None
        );
        assert!(
            egg_tag(
                &mut world,
                Tagging::RandomTagging,
                "",
                RandomizeGenes::AllGenes
            )
            .0
            .is_some()
        );
    }

    /// A placed egg takes the spawn row's "Mutate Genes" choice (`SpawnEggFromTemplate`): AllGenes replaces every gene, the others mutate as an egg always does.
    #[test]
    fn an_all_genes_egg_has_every_gene_redrawn() {
        use crate::brain::Brain;
        let mut world = World::new(default_settings(), ScenarioData::default(), 13).expect("world");
        let template = TemplateSource::new(
            "egg template",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        );
        let id = match world
            .spawn_template_at_randomized(
                &template,
                Vec2::ZERO,
                None,
                GrowthAtSpawn::Egg,
                Tagging::NoTagging,
                "",
                RandomizeGenes::AllGenes,
            )
            .expect("egg")
        {
            TemplateSpawn::Egg(id) => id,
            TemplateSpawn::Bibite(_) => panic!("an egg was asked for"),
        };
        let genome = &world.eggs.get(id).expect("egg").genome;
        let moved = crate::genome::ALL_GENES
            .iter()
            .filter(|gene| (genome.gene(**gene) - template.genome.gene(**gene)).abs() > 1e-4)
            .count();
        assert!(
            moved >= 25,
            "{moved} of {} genes differ from the template's",
            crate::genome::N_GENES
        );
    }

    #[test]
    fn inspector_actions_tags_force_lay_revive_and_save_views() {
        use crate::brain::Brain;
        use crate::genome::{Genome, GenomeMeta};
        let mut world = World::new(default_settings(), ScenarioData::default(), 21).expect("world");
        let template = TemplateSource::new(
            "inspector",
            Genome::starter(),
            GenomeMeta::default(),
            Brain::starter(),
        );
        let id = match world
            .spawn_template_at(
                &template,
                Vec2::new(3.0, 4.0),
                Some(0.0),
                GrowthAtSpawn::Adult,
                Tagging::NoTagging,
                "",
            )
            .expect("spawn")
        {
            TemplateSpawn::Bibite(id) => id,
            TemplateSpawn::Egg(_) => panic!("adult expected"),
        };
        // Stats/EDIT/SAVE views.
        let stats = world.bibite_stats(id).expect("stats");
        assert_eq!(stats.generation, 0);
        assert!(stats.body_length > 0.0 && stats.mass > 0.0);
        let save = world.bibite_save(id).expect("save snapshot");
        assert_eq!(save.meta.generation, 0);
        assert!(!world.bibite_template_source(id).unwrap().name.is_empty());
        // Tag set/clear + manager summaries.
        assert!(world.set_bibite_species_tag(id, Some(" ui-tag ")));
        assert_eq!(
            world.bibite_stats(id).unwrap().species_tag.as_deref(),
            Some("ui-tag")
        );
        assert_eq!(world.bibites_with_tag("ui-tag"), vec![id]);
        assert_eq!(world.species_tags(), vec!["ui-tag".to_owned()]);
        let summary = world.tag_summaries().pop().expect("tag summary");
        assert_eq!((summary.bibites, summary.eggs), (1, 0));
        assert!(summary.energy > 0.0);
        assert!(world.set_bibite_species_tag(id, None));
        assert!(world.species_tags().is_empty());
        // Forced lay: one completed egg in the womb.
        {
            let record = world.bibites.get_mut(id).expect("record");
            record.egg_layer.is_mature = true;
            record.egg_layer.progress = 1.0;
        }
        assert_eq!(world.force_lay_eggs(id), 1);
        let egg_id = world.eggs.ids().next().expect("laid egg");
        let egg_stats = world.egg_stats(egg_id).expect("egg stats");
        assert!(egg_stats.energy > 0.0 && egg_stats.egg_area > 0.0);
        let egg_save = world.egg_save(egg_id).expect("egg save");
        assert_eq!(egg_save.meta.parent1, Some(id));
        assert!(!world.egg_template_source(egg_id).unwrap().name.is_empty());
        // Tag manager includes eggs.
        assert!(world.set_egg_species_tag(egg_id, Some("ui-tag")));
        let summary = world.tag_summaries().pop().expect("tag summary");
        assert_eq!((summary.bibites, summary.eggs), (0, 1));
        assert!(summary.energy > 0.0);
        assert_eq!(world.eggs_with_tag("ui-tag"), vec![egg_id]);
        // Revive: corpse restored to full health/energy and re-registered.
        {
            let record = world.bibites.get_mut(id).expect("record");
            record.body.dead = true;
            record.is_corpse = true;
            record.body.dying = true;
            record.body.health.amount = 0.0;
            record.body.energy.amount = 0.0;
            record.body.corpse_decay = 0.5;
        }
        assert!(world.revive_bibite(id));
        let record = world.bibites.get(id).expect("revived");
        assert!(!record.body.dead && !record.is_corpse && !record.body.dying);
        // The first step of `Revival` ran at once: health follows the decay it started from, the decay has begun to fall.
        assert!(
            (record.body.health.amount - record.body.health.max_amount * (1.0 - 0.5 / 1.1)).abs()
                < 1e-3
        );
        assert_eq!(record.body.energy.amount, record.body.energy.max_amount);
        assert!((record.body.corpse_decay - (0.5 - 1.0 / 150.0)).abs() < 1e-6);
        assert!(
            !world.revive_bibite(id),
            "revive is idempotent for live bibites"
        );
    }

    // ----- zone groups: membership, generation, editing, saving -----

    fn group_world(groups: usize, explicit: usize) -> World {
        use crate::settings::{ZoneGroupSettings, ZoneSettings};
        let mut scenario = ScenarioData::default();
        for index in 0..explicit {
            let mut zone = ZoneSettings::game_defaults();
            zone.name = format!("explicit {index}");
            scenario.zones.push(zone);
        }
        for index in 0..groups {
            let mut group = ZoneGroupSettings::game_defaults();
            group.name = format!("Pockets{index}");
            group.zone_count = 3 + index as i32;
            scenario.zone_groups.push(group);
        }
        World::new(default_settings(), scenario, 5).expect("world")
    }

    #[test]
    fn zones_of_a_group_follow_the_explicit_ones_and_know_their_group() {
        let world = group_world(2, 2);
        let groups: Vec<Option<u32>> = world.zones.zones.iter().map(|zone| zone.group).collect();
        assert_eq!(
            groups,
            vec![
                None,
                None,
                Some(0),
                Some(0),
                Some(0),
                Some(1),
                Some(1),
                Some(1),
                Some(1)
            ]
        );
        assert_eq!(world.zones.explicit_count(), 2);
        assert_eq!(world.zones.group_span(0), (2, 3));
        assert_eq!(world.zones.group_span(1), (5, 4));
        // The ids are the list positions and the names `<group>_<i>`.
        for (index, zone) in world.zones.zones.iter().enumerate() {
            assert_eq!(zone.config.runtime_zone_id() as usize, index);
        }
        assert_eq!(world.zones.zones[3].config.name, "Pockets0_1");
        assert_eq!(world.zones.zones[8].config.name, "Pockets1_3");
        // The groups keep no copy of their zones.
        assert!(world.zone_groups.iter().all(|group| group.zones.is_empty()));
    }

    #[test]
    fn a_new_explicit_zone_goes_in_front_of_the_groups_zones_and_everything_follows() {
        use crate::pellet::{MaterialKind, PelletSpawn};
        use crate::settings::ZoneSettings;
        let mut world = group_world(1, 1);
        // A pellet of the last group zone and a tower attached to it, a spawn row limited to it.
        let last = world.zones.zones.len() - 1;
        let owner = world.zones.zones[last].id;
        let pellet = world
            .spawn_pellet(PelletSpawn {
                material: MaterialKind::Plant,
                amount: 6.0,
                pos: Vec2::ZERO,
                velocity: Vec2::ZERO,
                rotation: 0.0,
                angular_velocity: 0.0,
                owner_zone: Some(owner),
                held: false,
            })
            .expect("spawn");
        let mut tower = crate::tools::RadTower::new(1, Vec2::ZERO, 2000.0);
        tower.base.attached_zone = Some(owner);
        let tool = world.tools.add_rad_tower(tower);
        let mut row = crate::settings::BibiteSpawn::game_defaults();
        row.spawn_zone = Some(last as u32);
        world.bibite_spawns.push(row);
        // The template of the group follows its zone 1 as a target.
        world.zone_groups[0].template.target = Some(1);

        let mut zone = ZoneSettings::game_defaults();
        zone.name = "new".to_owned();
        let id = world.add_zone(zone).expect("added");
        assert_eq!(
            world.zones.index_of(id),
            Some(1),
            "after the explicit zone, before the group's"
        );
        assert_eq!(world.zones.zones[1].config.name, "new");
        assert_eq!(world.zones.zones[1].group, None);
        assert_eq!(world.zones.explicit_count(), 2);
        let moved = world.zones.zones.len() - 1;
        assert_eq!(moved, last + 1);
        assert_eq!(world.zones.zones[moved].group, Some(0));
        // The pellet still belongs to the same zone (now one place later), the tower is attached to it, the row and the target follow.
        assert_eq!(
            world.pellets.owner_zone(pellet),
            Some(Some(world.zones.zones[moved].id))
        );
        assert_eq!(world.zones.zones[moved].owned_pellets, vec![pellet]);
        assert_eq!(
            world.tools.get(tool).expect("tool").base().attached_zone,
            Some(world.zones.zones[moved].id)
        );
        assert_eq!(world.bibite_spawns[0].spawn_zone, Some(moved as u32));
        assert_eq!(world.zone_groups[0].template.target, Some(2));
    }

    #[test]
    fn adding_and_removing_a_group_generates_and_destroys_its_zones() {
        use crate::settings::ZoneGroupSettings;
        let mut world = group_world(1, 1);
        let before = world.zones.zones.len();
        let mut group = ZoneGroupSettings::game_defaults();
        group.name = "Pockets1".to_owned();
        group.zone_count = 4;
        let index = world.add_zone_group(group).expect("group");
        assert_eq!(index, 1);
        assert_eq!(world.zones.zones.len(), before + 4);
        assert_eq!(world.zones.group_span(1), (before, 4));
        assert_eq!(world.zones.zones[before + 2].config.name, "Pockets1_2");
        // Removing the first group takes its zones and moves the second one up.
        let mapping = world.remove_zone_group(0).expect("removed");
        assert_eq!(world.zone_groups.len(), 1);
        assert_eq!(world.zone_groups[0].name, "Pockets1");
        assert_eq!(world.zones.zones.len(), 1 + 4);
        assert!(
            world.zones.zones[1..]
                .iter()
                .all(|zone| zone.group == Some(0))
        );
        assert_eq!(mapping[0], Some(0));
        assert_eq!(mapping[1], None);
        assert_eq!(mapping[before], Some(1));
        assert!(world.remove_zone_group(5).is_err());
    }

    #[test]
    fn editing_a_group_renames_regenerates_and_applies_its_template() {
        let mut world = group_world(1, 0);
        let sim = world.bounds.sim_size();
        // A new name renames the zones; they stay where they are.
        let places: Vec<(f32, f32)> = world
            .zones
            .zones
            .iter()
            .map(|zone| (zone.config.pos_x, zone.config.pos_y))
            .collect();
        let changed = world
            .edit_zone_group(0, |group| group.name = "Lakes".to_owned())
            .expect("edit");
        assert!(changed.is_none(), "no zone was generated again");
        assert_eq!(world.zones.zones[1].config.name, "Lakes_1");
        let after: Vec<(f32, f32)> = world
            .zones
            .zones
            .iter()
            .map(|zone| (zone.config.pos_x, zone.config.pos_y))
            .collect();
        assert_eq!(places, after);
        // A template change reaches every zone but not their names or places.
        world
            .edit_zone_group(0, |group| {
                group.template.fertility = 7.0;
                group.template.radius_relative = 0.1;
            })
            .expect("edit");
        for (zone, place) in world.zones.zones.iter().zip(&places) {
            assert_eq!(zone.config.fertility, 7.0);
            assert_eq!(zone.config.radius_relative, 0.1);
            assert_eq!((zone.config.pos_x, zone.config.pos_y), *place);
        }
        // A new count generates the zones again; the count follows the density and the other way round.
        let mapping = world
            .edit_zone_group(0, |group| group.zone_count = 5)
            .expect("edit")
            .expect("generated again");
        assert_eq!(world.zones.zones.len(), 5);
        assert!(mapping.iter().all(Option::is_none));
        let density = world.zone_groups[0].zone_density;
        assert!((density - 5.0 / (4.0 * sim * sim / 1_000_000.0)).abs() < 1e-3);
        world
            .edit_zone_group(0, |group| {
                group.scale_with_sim = true;
                group.zone_density = 0.5;
            })
            .expect("edit");
        let wanted = world.zone_groups[0].count(sim) as usize;
        assert_eq!(world.zones.zones.len(), wanted);
        assert_eq!(world.zone_groups[0].zone_count as usize, wanted);
        // Rolling the group again keeps the number and moves the zones.
        let first = (
            world.zones.zones[0].config.pos_x,
            world.zones.zones[0].config.pos_y,
        );
        world.generate_zone_group(0).expect("rerolled");
        assert_eq!(world.zones.zones.len(), wanted);
        assert_ne!(
            (
                world.zones.zones[0].config.pos_x,
                world.zones.zones[0].config.pos_y
            ),
            first
        );
    }

    #[test]
    fn removing_a_zone_keeps_the_owners_of_the_pellets_of_the_others() {
        use crate::pellet::{MaterialKind, PelletSpawn};
        let mut world = group_world(1, 2);
        let keeper = world.zones.zones[3].id;
        let pellet = world
            .spawn_pellet(PelletSpawn {
                material: MaterialKind::Plant,
                amount: 6.0,
                pos: Vec2::ZERO,
                velocity: Vec2::ZERO,
                rotation: 0.0,
                angular_velocity: 0.0,
                owner_zone: Some(keeper),
                held: false,
            })
            .expect("spawn");
        let doomed = world.zones.zones[0].id;
        world.remove_zone(doomed).expect("removed");
        let now = world.zones.zones[2].id;
        assert_eq!(world.pellets.owner_zone(pellet), Some(Some(now)));
        // So the save still knows whose it is: the position of the zone in the list.
        let contents = world.to_contents();
        assert_eq!(
            contents
                .pellets
                .iter()
                .filter(|record| record.owner_zone == Some(2))
                .count(),
            1
        );
    }

    #[test]
    fn groups_and_their_zones_survive_a_save() {
        let mut world = group_world(2, 1);
        world
            .edit_zone_group(1, |group| group.template.fertility = 4.0)
            .expect("edit");
        let contents = world.to_contents();
        assert_eq!(contents.zones.len(), 1);
        assert_eq!(contents.zone_groups.len(), 2);
        assert_eq!(contents.zone_groups[0].zones.len(), 3);
        assert_eq!(contents.zone_groups[1].zones.len(), 4);
        assert_eq!(contents.all_zones().len(), 8);
        let loaded = World::from_contents(contents.clone()).expect("loaded");
        assert_eq!(loaded.zones.zones.len(), 8);
        assert_eq!(loaded.zone_groups.len(), 2);
        assert_eq!(loaded.zone_groups[1].template.fertility, 4.0);
        for (a, b) in world.zones.zones.iter().zip(&loaded.zones.zones) {
            assert_eq!(a.group, b.group);
            assert_eq!(a.config.name, b.config.name);
            assert_eq!(
                (a.config.pos_x, a.config.pos_y),
                (b.config.pos_x, b.config.pos_y)
            );
        }
        // A group saved without its zones has them generated on load.
        let mut bare = contents;
        for group in &mut bare.zone_groups {
            group.zones.clear();
        }
        let generated = World::from_contents(bare).expect("loaded");
        assert_eq!(generated.zones.zones.len(), 8);
    }

    // ----- settings animators: editing -----

    fn linear_changer() -> SettingsChanger {
        use crate::settings::SplinePoint;
        SettingsChanger {
            name: "Linear Animator".to_owned(),
            settings_bases: Vec::new(),
            points: vec![SplinePoint::new(0.0, 1.0), SplinePoint::new(36_000.0, 1.5)],
            repeat: false,
            start: 0.0,
        }
    }

    #[test]
    fn the_graph_reads_the_curve_flat_outside_it_and_starting_over_when_it_repeats() {
        let mut changer = linear_changer();
        assert_eq!(changer.value_at(-5.0), 1.0);
        assert!((changer.value_at(18_000.0) - 1.25).abs() < 1e-5);
        assert_eq!(changer.value_at(36_000.0), 1.5);
        assert_eq!(changer.value_at(1.0e6), 1.5);
        changer.repeat = true;
        // After the last point the curve starts over (`FindValueAtX`).
        assert!((changer.value_at(36_000.0 + 18_000.0) - 1.25).abs() < 1e-4);
    }

    #[test]
    fn an_animator_is_edited_only_into_a_valid_one_and_a_setting_has_one_animator() {
        use crate::settings::SplinePoint;
        let mut world = World::new(default_settings(), ScenarioData::default(), 3).expect("world");
        let first = world.add_settings_changer(linear_changer()).expect("added");
        let second = world.add_settings_changer(linear_changer()).expect("added");
        assert!(!world.is_animated("pelletEnergy"));
        assert!(world.add_changer_base(first, "pelletEnergy", 200.0));
        assert!(world.is_animated("pelletEnergy"));
        // `RequestAnimateSetting`: the second animator cannot take a setting the first one animates.
        assert!(!world.add_changer_base(second, "pelletEnergy", 200.0));
        assert!(world.add_changer_base(second, "globalZoneSpeed", 1.0));
        // A valid edit goes through, an invalid one (a point before its predecessor) leaves the animator as it was.
        world
            .edit_settings_changer(first, |changer| {
                changer.name = "Slow".to_owned();
                changer.points.push(SplinePoint::new(72_000.0, 0.5));
            })
            .expect("valid");
        assert_eq!(world.settings_changers[first].name, "Slow");
        assert_eq!(world.settings_changers[first].points.len(), 3);
        assert!(
            world
                .edit_settings_changer(first, |changer| changer.points[2].x = 1_000.0)
                .is_err()
        );
        assert_eq!(world.settings_changers[first].points[2].x, 72_000.0);
        assert!(world.edit_settings_changer(9, |_| {}).is_err());
    }
}

#[cfg(test)]
mod spline_jump_tests {
    use super::super::*;

    fn jump_points() -> Vec<SplinePoint> {
        // Held at 1 until time 100, then a jump to 3 at the same time, held at 3 to 200.
        vec![
            SplinePoint::new(0.0, 1.0),
            SplinePoint::new(100.0, 1.0),
            SplinePoint::new(100.0, 3.0),
            SplinePoint::new(200.0, 3.0),
        ]
    }

    #[test]
    fn a_curve_with_two_points_at_one_time_jumps_there_as_the_game_does() {
        let points = jump_points();
        // `SettingsChanger.FactorAtTime` takes the first segment whose end is after the time: at the shared time the curve is already
        // at the later point's value, and the zero-width segment between them is never evaluated.
        for (time, expected) in [
            (0.0, 1.0),
            (50.0, 1.0),
            (99.99, 1.0),
            (100.0, 3.0),
            (150.0, 3.0),
            (199.0, 3.0),
        ] {
            let value = spline_factor(&points, time, false);
            assert!((value - expected).abs() < 1e-3, "at {time}: {value}");
            assert!(value.is_finite());
        }
        // The editor's curve (`FindValueAtX`) agrees away from the shared time and shows the first point's value on it.
        assert!((find_value_at_x(&points, 50.0, false) - 1.0).abs() < 1e-3);
        assert!((find_value_at_x(&points, 150.0, false) - 3.0).abs() < 1e-3);
        assert!(find_value_at_x(&points, 100.0, false).is_finite());
    }

    #[test]
    fn an_animator_with_a_jump_is_valid_and_repeats() {
        let mut changer = settings::SettingsChanger::game_defaults();
        changer.name = "Steps".to_owned();
        changer.points = jump_points();
        changer.validate().expect("equal times are allowed");
        // Repeating: the second lap jumps again.
        let lap = |time: f32| spline_factor(&changer.points, time, true);
        assert!((lap(250.0) - 1.0).abs() < 1e-3 || (lap(250.0) - 3.0).abs() < 1e-3);
        assert!((lap(299.0) - 1.0).abs() < 1e-3);
        assert!((lap(301.0) - 3.0).abs() < 1e-3);
        // A point before its predecessor is still refused.
        changer.points.push(SplinePoint::new(50.0, 2.0));
        assert!(changer.validate().is_err());
    }

    /// The game computes the pheromone sense at the END of every fixed update and the next brain tick reads it (`Pherosense.PherosenseAround` / `NEATBrain.UpdateSenses`): a brain
    /// tick sees the values of the tick before, and a tick that is not a brain tick only stores its own.
    #[test]
    fn the_pheromone_sense_is_read_one_tick_late() {
        let sense = |a: f32, b: f32, c: f32| senses::PheroSenses {
            sum: [0.0; 3],
            sense: [a, a, a],
            angle: [b, b, b],
            heading: [c, c, c],
        };
        let mut s = SenseOutputs::zeroed();
        // tick 1 is not a brain tick: the inputs stay as they were, the values wait
        delayed_phero(&mut s, &sense(0.1, 0.2, 0.3), false);
        assert_eq!(
            (s.phero_sense_1, s.phero_1_angle, s.phero_1_heading),
            (0.0, 0.0, 0.0)
        );
        assert_eq!(
            s.pending_phero,
            [0.1, 0.1, 0.1, 0.2, 0.2, 0.2, 0.3, 0.3, 0.3]
        );
        // tick 2 is a brain tick: it reads tick 1's values, and its own wait
        delayed_phero(&mut s, &sense(0.4, 0.5, 0.6), true);
        assert_eq!(
            (s.phero_sense_2, s.phero_2_angle, s.phero_2_heading),
            (0.1, 0.2, 0.3)
        );
        assert_eq!(s.pending_phero[0], 0.4);
        // a bibite that has not sensed before (just loaded) reads zeros on its first brain tick, as a freshly loaded game does
        let mut fresh = SenseOutputs::zeroed();
        delayed_phero(&mut fresh, &sense(0.7, 0.8, 0.9), true);
        assert_eq!(
            (
                fresh.phero_sense_3,
                fresh.phero_3_angle,
                fresh.phero_3_heading
            ),
            (0.0, 0.0, 0.0)
        );
    }
}
