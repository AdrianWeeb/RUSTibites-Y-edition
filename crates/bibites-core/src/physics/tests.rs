#![allow(clippy::module_inception)]

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod contact_solver_tests {
    use super::super::*;

    #[test]
    fn position_solver_rotates_off_centre_contacts() {
        // Dynamic 10x10 box at the origin, static capsule overlapping its
        // top-right corner. Velocities are zero, so only the position solver
        // can separate them; Box2D does so with translation *and* rotation.
        let mut dynamic = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.0, 16.666_668);
        dynamic.pos = Vec2::ZERO;
        let _ = dynamic.add_collider(Collider::solid(Shape::box_from_size(Vec2::new(10.0, 10.0))));
        let mut fixed = PhysicsBody::new_static(2, LAYER_BIBITE);
        fixed.pos = Vec2::new(6.5, 4.0);
        let _ = fixed.add_collider(Collider::solid(Shape::capsule_from_size(Vec2::new(
            5.0, 9.0,
        ))));
        let mut bodies = vec![dynamic, fixed];
        let mut scratch = PhysicsScratch::new();
        let config = PhysicsConfig::default();
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        assert!(
            bodies[0].rot.abs() > 1e-6,
            "off-centre position correction did not rotate the body: rot={}",
            bodies[0].rot
        );
        assert!(bodies[0].pos.length() > 0.0);
    }
}

#[cfg(test)]
mod contact_sensitivity_probe {
    use super::super::*;

    fn head_on(config: &PhysicsConfig) -> (f32, f32) {
        // Two equal capsules meeting head-on; report final gap and relative
        // speed after one step.
        let mut a = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.0, 2.0);
        a.pos = Vec2::new(-1.8, 0.0);
        a.vel = Vec2::new(6.0, 0.0);
        let _ = a.add_collider(Collider::solid(Shape::capsule_from_size(Vec2::new(
            4.0, 8.0,
        ))));
        let mut b = PhysicsBody::new_dynamic(2, LAYER_BIBITE, 1.0, 2.0);
        b.pos = Vec2::new(1.8, 0.0);
        b.vel = Vec2::new(-6.0, 0.0);
        let _ = b.add_collider(Collider::solid(Shape::capsule_from_size(Vec2::new(
            4.0, 8.0,
        ))));
        let mut bodies = vec![a, b];
        let mut scratch = PhysicsScratch::new();
        step(&mut bodies, config, 1.0 / 30.0, &mut scratch);
        let gap = (bodies[1].pos.x - bodies[0].pos.x).abs();
        let rel = (bodies[0].vel.x - bodies[1].vel.x).abs();
        (gap, rel)
    }

    fn resting(config: &PhysicsConfig) -> (f32, f32) {
        // Static floor + dynamic circle dropped from small height; report
        // steady-state penetration and vertical drift after 60 steps.
        let mut floor = PhysicsBody::new_static(1, LAYER_BIBITE);
        floor.add_collider(Collider::solid(Shape::box_from_size(Vec2::new(
            100.0, 10.0,
        ))));
        let mut ball = PhysicsBody::new_dynamic(2, LAYER_BIBITE, 1.0, 1.0);
        ball.pos = Vec2::new(0.0, 8.0);
        let _ = ball.add_collider(Collider::solid(Shape::circle(4.0)));
        let mut bodies = vec![ball, floor];
        let mut scratch = PhysicsScratch::new();
        let mut min_gap = f32::INFINITY;
        for _ in 0..60 {
            step(&mut bodies, config, 1.0 / 30.0, &mut scratch);
            min_gap = min_gap.min(bodies[0].pos.y - 4.0 - 5.0);
        }
        let drift = bodies[0].pos.y - 9.0;
        (min_gap, drift)
    }

    #[test]
    #[ignore = "diagnostic: prints contact solver parameter sensitivity"]
    fn contact_solver_sensitivity_probe() {
        let base = PhysicsConfig::default();
        eprintln!(
            "base: head_on gap/rel={:?} resting pen/drift={:?}",
            head_on(&base),
            resting(&base)
        );
        for iterations in [1u32, 5, 10] {
            let mut config = base;
            config.velocity_iterations = iterations;
            eprintln!(
                "velocity_iterations={iterations}: head_on={:?} resting={:?}",
                head_on(&config),
                resting(&config)
            );
        }
        for iterations in [0u32, 1, 3, 8] {
            let mut config = base;
            config.position_iterations = iterations;
            eprintln!(
                "position_iterations={iterations}: head_on={:?} resting={:?}",
                head_on(&config),
                resting(&config)
            );
        }
        for baumgarte in [0.05f32, 0.2, 0.4] {
            let mut config = base;
            config.baumgarte = baumgarte;
            eprintln!(
                "baumgarte={baumgarte}: head_on={:?} resting={:?}",
                head_on(&config),
                resting(&config)
            );
        }
        for skin in [0.0f32, 0.01, 0.05] {
            let mut config = base;
            config.contact_offset = skin;
            eprintln!(
                "contact_offset={skin}: head_on={:?} resting={:?}",
                head_on(&config),
                resting(&config)
            );
        }
        for angular in [0.0f32, 8.0] {
            let mut config = base;
            config.max_angular_correction = angular;
            eprintln!(
                "max_angular_correction={angular}: head_on={:?} resting={:?}",
                head_on(&config),
                resting(&config)
            );
        }
    }
}

#[cfg(test)]
mod broadphase_tests {
    use super::super::*;

    /// The sweep as it was: every candidate in the x range asked everything.
    fn plain_sweep(entries: &[BodyEntry], start: usize, end: usize) -> (Vec<BodyPair>, bool) {
        let mut pairs = Vec::new();
        for i in start..end {
            let first = entries[i];
            for second in &entries[i + 1..] {
                if second.aabb.min.x > first.aabb.max.x {
                    break;
                }
                if !first.aabb.overlaps(&second.aabb)
                    || first.body == second.body
                    || first.tag == second.tag
                    || !collision_allowed(first.layer, second.layer)
                {
                    continue;
                }
                if pairs.len() >= SWEEP_ABORT_PAIRS {
                    return (pairs, true);
                }
                pairs.push(BodyPair {
                    body_a: first.body,
                    body_b: second.body,
                    tag_a: first.tag,
                    tag_b: second.tag,
                });
            }
        }
        (pairs, false)
    }

    /// Entries in the x order, with boxes of all sizes, equal starts, boxes that start where another ends, infinite and NaN
    /// numbers, repeated tags, layers that do and do not collide.
    fn random_entries(count: usize, seed: u64, wild: bool) -> Vec<BodyEntry> {
        let mut state = seed;
        let mut next = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u32
        };
        let mut entries: Vec<BodyEntry> = (0..count)
            .map(|index| {
                let x = (next() % 400) as f32 * 0.5;
                let y = (next() % 400) as f32 * 0.5;
                let (w, h) = ((next() % 24) as f32 * 0.5, (next() % 24) as f32 * 0.5);
                let mut aabb = Aabb {
                    min: Vec2::new(x, y),
                    max: Vec2::new(x + w, y + h),
                };
                if wild {
                    match next() % 40 {
                        0 => aabb.min.x = f32::NAN,
                        1 => aabb.max.y = f32::NAN,
                        2 => aabb.max.x = f32::INFINITY,
                        3 => aabb.min.x = f32::NEG_INFINITY,
                        4 => aabb.min.y = f32::NAN,
                        5 => aabb.min.x = -f32::NAN,
                        _ => {}
                    }
                }
                BodyEntry {
                    body: index as u32 / 2 * 2 + (next() % 2),
                    tag: u64::from(next() % (count as u32 / 2 + 1)),
                    layer: [6u8, 7, 8, 8, 9, 9, 10][(next() % 7) as usize],
                    aabb,
                }
            })
            .collect();
        entries.sort_by(|a, b| {
            a.aabb
                .min
                .x
                .total_cmp(&b.aabb.min.x)
                .then(a.body.cmp(&b.body))
        });
        entries
    }

    /// The sweep over columns finds the pairs the plain sweep finds, in the same order, for every range of entries it may be
    /// cut into, with boxes of every kind.
    #[test]
    fn the_sweep_over_columns_finds_the_pairs_of_the_plain_sweep() {
        for (seed, count, wild) in [
            (1u64, 40usize, false),
            (2, 300, false),
            (3, 1500, false),
            (4, 40, true),
            (5, 300, true),
            (6, 1500, true),
            (7, 7, true),
            (8, 0, false),
        ] {
            let entries = random_entries(count, seed, wild);
            let mut columns = SweepColumns::default();
            columns.fill(&entries, 1, 1);
            for (start, end) in [
                (0, count),
                (0, count / 3),
                (count / 3, count / 2),
                (count / 2, count),
            ] {
                assert_eq!(
                    sweep_cut(&entries, &columns, start, end),
                    plain_sweep(&entries, start, end),
                    "seed {seed}, {count} entries, wild {wild}, range {start}..{end}"
                );
            }
        }
    }

    /// The columns filled by the pool are the ones filled in a row, from whatever size the pool is asked to take them from (4,096
    /// entries with the gates a world starts with, one with the eager ones).
    #[test]
    fn the_columns_filled_on_the_pool_are_the_columns_filled_in_a_row() {
        for (count, seed, min_parallel) in [
            (9000usize, 11u64, crate::sim::ParallelGates::SCALED.sorts),
            (9000, 11, 1),
            (50, 12, 1),
            (3, 13, 1),
            (0, 14, 1),
        ] {
            let entries = random_entries(count, seed, true);
            let (mut serial, mut pooled) = (SweepColumns::default(), SweepColumns::default());
            serial.fill(&entries, 1, min_parallel);
            pooled.fill(&entries, 4, min_parallel);
            for (a, b) in [
                (&serial.min_x, &pooled.min_x),
                (&serial.max_x, &pooled.max_x),
                (&serial.min_y, &pooled.min_y),
                (&serial.max_y, &pooled.max_y),
            ] {
                assert_eq!(a.len(), b.len(), "{count} entries from {min_parallel}");
                assert!(
                    a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits()),
                    "{count} entries from {min_parallel}"
                );
            }
        }
    }

    fn circle_body(tag: u64, pos: Vec2, layer: u8) -> PhysicsBody {
        let mut body = PhysicsBody::new_dynamic(tag, layer, 1.0, 1.0);
        body.pos = pos;
        let _ = body.add_collider(Collider::solid(Shape::circle(4.0)));
        body
    }

    #[test]
    fn spread_population_pair_count_is_far_below_n_squared() {
        let n = 5000usize;
        let side = (n as f32).sqrt().ceil() as usize;
        let mut bodies = Vec::with_capacity(n);
        for index in 0..n {
            let x = (index % side) as f32 * 24.0;
            let y = (index / side) as f32 * 24.0;
            bodies.push(circle_body(index as u64, Vec2::new(x, y), LAYER_BIBITE));
        }
        let mut scratch = PhysicsScratch::with_capacity(n, n, 1024);
        step(
            &mut bodies,
            &PhysicsConfig::default(),
            1.0 / 30.0,
            &mut scratch,
        );
        let pairs = scratch.candidate_pair_count();
        let all_pairs = n * (n - 1) / 2;
        assert!(
            pairs < 100_000,
            "grid broadphase generated {pairs} pairs for {n} spread bodies"
        );
        assert!(pairs * 100 < all_pairs);
    }

    #[test]
    fn clustered_candidates_are_capped_deterministically() {
        let n = 2000usize;
        let mut scratch = PhysicsScratch::default();
        let aabb = Aabb::around(Vec2::ZERO, 4.0);
        for index in 0..n {
            scratch.entries.push(BodyEntry {
                body: index as u32,
                tag: index as u64,
                layer: LAYER_BIBITE,
                aabb,
            });
        }
        build_broadphase(&mut scratch);
        let pairs = scratch.pairs.len();
        assert!(pairs > 0);
        assert!(pairs <= MAX_BROADPHASE_PAIRS);
        // Same input -> same candidate list (deterministic truncation).
        let mut second = PhysicsScratch::default();
        second.entries.extend_from_slice(&scratch.entries);
        build_broadphase(&mut second);
        assert_eq!(second.pairs, scratch.pairs);
    }

    #[test]
    fn layer_disallowed_pairs_are_pruned_before_final_pairs() {
        let mut scratch = PhysicsScratch::default();
        let aabb = Aabb::around(Vec2::ZERO, 4.0);
        for index in 0..10u32 {
            scratch.entries.push(BodyEntry {
                body: index,
                tag: u64::from(index),
                layer: 0,
                aabb,
            });
        }
        build_broadphase(&mut scratch);
        assert!(scratch.pairs.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::math::PI;
    use crate::rng::Rng;

    const TOL: f32 = 1e-4;

    fn close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() <= TOL * expected.abs().max(1.0),
            "expected {expected}, got {actual}"
        );
    }

    fn circle_body(tag: u64, pos: Vec2, radius: f32, mass: f32, layer: u8) -> PhysicsBody {
        let mut body = PhysicsBody::new_dynamic(tag, layer, mass, mass * 0.5 * radius * radius);
        body.pos = pos;
        let _ = body.add_collider(Collider::solid(Shape::circle(radius)));
        body
    }

    /// The grid broadphase finds the pairs of the sweep, bit for bit once both are in order by tag: the same pairs, the first of each the body whose
    /// box starts first in the sweep's order. Worlds of every size and spread, boxes on whole numbers (so that they touch exactly and start at the
    /// same x), boxes with no size, big boxes, repeated tags, layers that do not collide, bodies that take no part; serial and on the pool.
    #[test]
    fn the_grid_broadphase_finds_the_pairs_of_the_sweep() {
        let mut rng = Rng::from_seed(2026);
        let layers = [LAYER_BIBITE, LAYER_PELLETS, LAYER_SCENE_TRIGGERS, 0u8];
        let key = |pair: &BodyPair| (pair.tag_a, pair.tag_b, pair.body_a, pair.body_b);
        let (mut used, mut with_pairs, mut declined) = (0, 0, 0);
        for case in 0..400usize {
            let n = [12, 60, 300, 1_500, 4_000][case % 5] + (case / 5) % 7;
            let world = [200.0f32, 1_000.0, 6_000.0, 40_000.0][(case / 5) % 4];
            let whole_numbers = case % 3 == 0;
            let mut boxes = Vec::with_capacity(n);
            for index in 0..n {
                let coordinate = |rng: &mut Rng| {
                    let value = rng.f32_range(-world, world);
                    if whole_numbers { value.round() } else { value }
                };
                let (x, y) = (coordinate(&mut rng), coordinate(&mut rng));
                let half = match rng.f32() {
                    r if r < 0.01 => rng.f32_range(80.0, 1_500.0),
                    r if r < 0.05 => 0.0,
                    r if r < 0.3 => rng.f32_range(8.0, 40.0),
                    _ => rng.f32_range(1.0, 8.0),
                };
                let half = if whole_numbers { half.round() } else { half };
                let tag = if rng.f32() < 0.05 {
                    (index / 2) as u64
                } else {
                    index as u64 + 1
                };
                boxes.push(BodyBox {
                    aabb: Aabb {
                        min: Vec2::new(x - half, y - half),
                        max: Vec2::new(x + half, y + half),
                    },
                    tag,
                    layer: layers[(rng.f32() * 4.0) as usize % 4],
                    valid: rng.f32() > 0.05,
                });
            }
            for threads in [0usize, 4] {
                let mut sweep = PhysicsScratch {
                    threads,
                    min_broadphase: 1,
                    min_sort: 1,
                    body_boxes: boxes.clone(),
                    ..Default::default()
                };
                let mut lap = Instant::now();
                sweep_broadphase(&mut sweep, threads, 1, &mut lap);
                let mut grid = PhysicsScratch {
                    threads,
                    min_broadphase: 1,
                    body_boxes: boxes.clone(),
                    ..Default::default()
                };
                if !grid_broadphase(&mut grid, 1) {
                    declined += 1;
                    continue;
                }
                used += 1;
                with_pairs += usize::from(!sweep.pairs.is_empty());
                sweep.pairs.sort_unstable_by_key(key);
                grid.pairs.sort_unstable_by_key(key);
                assert_eq!(
                    grid.pairs, sweep.pairs,
                    "case {case}: {n} bodies in a world of {world}, {threads} threads"
                );
                assert!(!grid.dense_cap_hit);
            }
        }
        assert!(
            used > 200 && with_pairs > 150,
            "the grid took {used} worlds (declined {declined}), {with_pairs} of them with pairs"
        );
    }

    /// A box that is not a finite box, or a world the sweep would hand to the capped grid, is not the grid broadphase's to answer: it declines and
    /// leaves the pairs as they were.
    #[test]
    fn the_grid_broadphase_declines_what_it_cannot_answer_for() {
        let finite = |x: f32| BodyBox {
            aabb: Aabb {
                min: Vec2::new(x, 0.0),
                max: Vec2::new(x + 3.0, 3.0),
            },
            tag: x as u64 + 1,
            layer: LAYER_BIBITE,
            valid: true,
        };
        let spread: Vec<BodyBox> = (0..40).map(|i| finite(i as f32 * 20.0)).collect();
        let mut scratch = PhysicsScratch {
            body_boxes: spread.clone(),
            ..Default::default()
        };
        assert!(
            grid_broadphase(&mut scratch, 8),
            "a plain spread world is the grid's"
        );
        for broken in [f32::NAN, f32::INFINITY] {
            let mut boxes = spread.clone();
            boxes[7].aabb.max.x = broken;
            let mut scratch = PhysicsScratch {
                body_boxes: boxes,
                ..Default::default()
            };
            assert!(
                !grid_broadphase(&mut scratch, 8),
                "a box with {broken} in it"
            );
        }
        // Everything on top of everything: dense.
        let pile: Vec<BodyBox> = (0..300)
            .map(|i| BodyBox {
                aabb: Aabb {
                    min: Vec2::ZERO,
                    max: Vec2::splat(4.0),
                },
                tag: i + 1,
                layer: LAYER_BIBITE,
                valid: true,
            })
            .collect();
        let mut scratch = PhysicsScratch {
            body_boxes: pile,
            ..Default::default()
        };
        assert!(!grid_broadphase(&mut scratch, 8), "a pile of bodies");
        // Too few bodies for the size asked.
        let mut scratch = PhysicsScratch {
            body_boxes: spread,
            ..Default::default()
        };
        assert!(!grid_broadphase(&mut scratch, 100));
    }

    /// The box of a body that is one circle on its origin (a pellet, an egg) is worked out without the rotation: it must be the box the
    /// general path gives, bit for bit, whatever the position (signed zeros and huge values), the rotation, the radius and the speed
    /// are, and the bodies the shortcut does not take (a position that is not a number, an offset collider, two colliders) must come out
    /// the same too.
    #[test]
    fn the_box_of_a_circle_on_the_origin_is_the_general_box() {
        let mut rng = Rng::from_seed(77);
        let specials = [0.0, -0.0, 1e-30, -1e-30, 1e7, -1e7, 0.06, -0.06];
        let mut shortcut_cases = 0;
        for case in 0..40_000 {
            let pick = |rng: &mut Rng| {
                if rng.f32() < 0.15 {
                    specials[(rng.f32() * specials.len() as f32) as usize % specials.len()]
                } else {
                    rng.f32_range(-3000.0, 3000.0)
                }
            };
            let pos = Vec2::new(pick(&mut rng), pick(&mut rng));
            let radius = if rng.f32() < 0.05 {
                [0.0, f32::INFINITY, f32::NAN, -1.0][case % 4]
            } else {
                rng.f32_range(0.001, 60.0)
            };
            let mut body = PhysicsBody::new_dynamic(case as u64 + 1, LAYER_PELLETS, 1.0, 1.0);
            body.pos = pos;
            body.rot = if rng.f32() < 0.1 {
                [0.0, -0.0, 1e6, 1e-9, f32::NAN, f32::INFINITY][case % 6]
            } else {
                rng.f32_range(-60.0, 60.0)
            };
            body.vel = if rng.f32() < 0.3 {
                Vec2::new(rng.f32_range(-200.0, 200.0), rng.f32_range(-200.0, 200.0))
            } else {
                Vec2::new(rng.f32_range(-5.0, 5.0), rng.f32_range(-5.0, 5.0))
            };
            if case % 10 == 0 {
                body.pos = Vec2::new(f32::NAN, pos.y);
            }
            let collider = if case % 17 == 0 {
                Collider::solid(Shape::circle(radius)).with_offset(Vec2::new(1.5, -0.5))
            } else {
                Collider::solid(Shape::circle(radius))
            };
            let _ = body.add_collider(collider);
            if case % 23 == 0 {
                let _ = body.add_collider(Collider::solid(Shape::circle(2.0)));
            }
            let (fast, general) = (body.aabb(), body.aabb_general());
            let bits = |boxed: Option<Aabb>| {
                boxed.map(|b| {
                    [
                        b.min.x.to_bits(),
                        b.min.y.to_bits(),
                        b.max.x.to_bits(),
                        b.max.y.to_bits(),
                    ]
                })
            };
            assert_eq!(bits(fast), bits(general), "case {case}: {body:?}");
            if body.collider_count() == 1
                && radius > 0.0
                && radius.is_finite()
                && body.pos.x.is_finite()
                && body.rot.is_finite()
                && case % 17 != 0
            {
                shortcut_cases += 1;
            }
        }
        assert!(
            shortcut_cases > 20_000,
            "only {shortcut_cases} cases took the shortcut"
        );
    }

    /// SPEC-077 D6: the box made of a body's parts, and the solver's copy made of what drives it, are those of the body, bit for bit.
    #[test]
    fn a_body_that_is_not_made_has_the_box_and_the_solver_copy_of_the_body() {
        let mut rng = Rng::from_seed(770);
        let mut turned = 0;
        for case in 0..20_000u64 {
            let mut body = PhysicsBody::new_dynamic(
                case + 1,
                LAYER_BIBITE,
                rng.f32_range(0.001, 90.0),
                rng.f32_range(0.001, 900.0),
            );
            let count = 1 + (rng.f32() * MAX_COLLIDERS as f32) as usize % MAX_COLLIDERS;
            for _ in 0..count {
                let (a, b) = (rng.f32_range(0.01, 9.0), rng.f32_range(0.01, 9.0));
                let shape = match (rng.f32() * 3.0) as u32 {
                    0 => Shape::circle(a),
                    1 => Shape::Capsule {
                        half_height: a,
                        radius: b,
                    },
                    _ => Shape::Box {
                        half_extents: Vec2::new(a, b),
                    },
                };
                let mut collider = Collider::solid(shape).with_offset(Vec2::new(
                    rng.f32_range(-4.0, 4.0),
                    rng.f32_range(-4.0, 4.0),
                ));
                if rng.f32() < 0.4 {
                    collider.rotation = prefab::PART_ROTATION;
                    turned += 1;
                }
                let _ = body.add_collider(collider);
            }
            body.pos = Vec2::new(
                rng.f32_range(-3000.0, 3000.0),
                rng.f32_range(-3000.0, 3000.0),
            );
            body.rot = rng.f32_range(-60.0, 60.0);
            let speed = if case % 3 == 0 { 200.0 } else { 5.0 };
            body.vel = Vec2::new(rng.f32_range(-speed, speed), rng.f32_range(-speed, speed));
            body.ang_vel = rng.f32_range(-9.0, 9.0);
            body.force = Vec2::new(rng.f32_range(-50.0, 50.0), rng.f32_range(-50.0, 50.0));
            body.torque = rng.f32_range(-50.0, 50.0);
            body.linear_damping = rng.f32();
            body.angular_damping = rng.f32();
            body.box_margin = if case % 2 == 0 { rng.f32() } else { 0.0 };

            let parts = BodyParts::of(&body, 7);
            assert!(parts.known() && parts.generation == 7, "case {case}");
            let turn = body.rot.sin_cos();
            let boxed = BodyBox::of_parts(
                &parts,
                (body.tag, body.layer),
                (body.pos, body.vel),
                turn,
                body.box_margin,
            );
            assert_eq!(
                format!("{boxed:?}"),
                format!("{:?}", BodyBox::of(&body)),
                "case {case}: {body:?}"
            );
            let drive = Drive {
                pos: body.pos,
                rot: body.rot,
                vel: body.vel,
                ang_vel: body.ang_vel,
                inv_mass: inverse(body.mass),
                inv_inertia: inverse(body.inertia),
                linear_damping: body.linear_damping,
                angular_damping: body.angular_damping,
                force: body.force,
                torque: body.torque,
            };
            let mut solved = SolverBody::default();
            mirror_body(&body, &mut solved);
            assert_eq!(
                format!("{:?}", SolverBody::from_drive(&drive, parts.com, turn)),
                format!("{solved:?}"),
                "case {case}"
            );
        }
        assert!(turned > 1_000);

        // A collider turned by any other angle does not fit in the parts: the body is made.
        let mut body = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.0, 1.0);
        let mut collider = Collider::solid(Shape::circle(1.0));
        collider.rotation = 0.3;
        let _ = body.add_collider(collider);
        assert!(!BodyParts::of(&body, 1).known());
    }

    /// SPEC-077 T3: the kept neighbours give the candidate pairs of a full search, step after step, while bodies drift, jump, grow, turn up,
    /// leave, come back, change places in the step, sit out (an invalid box), turn into giants and gather in a pile.
    #[test]
    fn the_kept_neighbours_are_those_of_a_full_search() {
        use super::super::neighbours::{Neighbours, all_pairs};
        struct Thing {
            pos: Vec2,
            vel: Vec2,
            size: f32,
            tag: u64,
            layer: u8,
            out: bool,
        }
        let mut rng = Rng::from_seed(778);
        let mut tag = 0u64;
        let mut thing = |rng: &mut Rng| {
            tag += 1;
            Thing {
                pos: Vec2::new(rng.f32_range(-900.0, 900.0), rng.f32_range(-900.0, 900.0)),
                vel: Vec2::new(rng.f32_range(-3.0, 3.0), rng.f32_range(-3.0, 3.0)),
                size: rng.f32_range(0.5, 12.0),
                tag,
                layer: if tag % 3 == 0 {
                    LAYER_PELLETS
                } else {
                    LAYER_BIBITE
                },
                out: false,
            }
        };
        let mut things: Vec<Thing> = (0..700).map(|_| thing(&mut rng)).collect();
        let mut kept = Neighbours::default();
        let (mut answered, mut found, mut lists, mut bodies) = (0, 0, 0, 0);
        for step in 0..900 {
            for thing in &mut things {
                if thing.tag % 4 != 0 {
                    thing.pos += thing.vel;
                }
                if rng.f32() < 0.002 {
                    // A jump, sometimes far out of the world.
                    let far = if rng.f32() < 0.2 { 1e6 } else { 900.0 };
                    thing.pos = Vec2::new(rng.f32_range(-far, far), rng.f32_range(-far, far));
                }
                if rng.f32() < 0.003 {
                    thing.size = rng.f32_range(0.5, 25.0);
                }
                if rng.f32() < 0.0003 {
                    thing.size = 400.0;
                }
                if rng.f32() < 0.01 {
                    thing.out = !thing.out;
                }
                if rng.f32() < 0.02 {
                    thing.vel *= -1.0;
                }
            }
            for _ in 0..3 {
                let at = (rng.f32() * things.len() as f32) as usize % things.len();
                if rng.f32() < 0.5 {
                    things.remove(at);
                } else {
                    things.insert(at, thing(&mut rng));
                }
                let (a, b) = (at % things.len(), step % things.len());
                things.swap(a, b);
            }
            if step == 500 {
                // Everybody at once somewhere else.
                for thing in &mut things {
                    thing.pos *= 0.5;
                }
            }
            let boxes: Vec<BodyBox> = things
                .iter()
                .map(|thing| {
                    if thing.out {
                        return BodyBox::INVALID;
                    }
                    let half = Vec2::splat(thing.size);
                    let aabb = Aabb {
                        min: thing.pos - half,
                        max: thing.pos + half,
                    };
                    BodyBox::new(aabb, thing.tag, thing.layer)
                })
                .collect();
            let mut pairs = Vec::new();
            let mut work = PhysicsWork::default();
            if !kept.find(&boxes, &mut pairs, &mut work) {
                assert!(pairs.is_empty());
                continue;
            }
            answered += 1;
            found += pairs.len();
            lists += work.neighbour_lists;
            bodies += boxes.len() as u64;
            let key = |pair: &BodyPair| (pair.tag_a, pair.tag_b, pair.body_a, pair.body_b);
            pairs.sort_unstable_by_key(key);
            assert!(
                pairs.iter().map(key).eq(all_pairs(&boxes).iter().map(key)),
                "step {step}: the pairs differ"
            );
        }
        assert!(answered > 700, "only {answered} steps were answered");
        assert!(found > 100_000, "{found} pairs");
        assert!(lists * 4 < bodies, "{lists} searches for {bodies} bodies");
    }

    /// The sweep answers for what the kept neighbours decline: few bodies, a dense world, a box that is not finite, two bodies of one tag.
    /// A world where nothing moves asks for no list after its first step (T7).
    #[test]
    fn the_kept_neighbours_decline_what_only_the_sweep_answers() {
        use super::super::neighbours::Neighbours;
        let row = |count: usize, apart: f32| -> Vec<BodyBox> {
            (0..count)
                .map(|index| {
                    let x = (index % 40) as f32 * apart;
                    let y = (index / 40) as f32 * apart;
                    let aabb = Aabb {
                        min: Vec2::new(x, y),
                        max: Vec2::new(x + 5.0, y + 5.0),
                    };
                    BodyBox::new(aabb, index as u64 + 1, LAYER_BIBITE)
                })
                .collect()
        };
        let ask = |kept: &mut Neighbours, boxes: &[BodyBox]| {
            let mut work = PhysicsWork::default();
            let answered = kept.find(boxes, &mut Vec::new(), &mut work);
            (answered, work.neighbour_lists)
        };
        let mut kept = Neighbours::default();
        let spread = row(400, 6.0);
        assert_eq!(ask(&mut kept, &spread), (true, 400));
        for _ in 0..50 {
            assert_eq!(ask(&mut kept, &spread), (true, 0));
        }
        assert!(!ask(&mut Neighbours::default(), &spread[..10]).0);
        assert!(!ask(&mut Neighbours::default(), &row(400, 0.5)).0);
        let mut broken = spread.clone();
        broken[7].aabb.max.y = f32::NAN;
        assert!(!ask(&mut Neighbours::default(), &broken).0);
        broken[7].aabb.max.y = f32::INFINITY;
        assert!(!ask(&mut Neighbours::default(), &broken).0);
        let mut twice = spread.clone();
        twice[9] = twice[8];
        assert!(!ask(&mut Neighbours::default(), &twice).0);
        // After a decline the sweep takes over for a while, and then the lists start afresh.
        assert!(!ask(&mut kept, &broken).0);
        let declined = (0..1_000)
            .take_while(|_| !ask(&mut kept, &spread).0)
            .count();
        assert!((1..1_000).contains(&declined), "{declined}");
    }

    #[test]
    fn layer_matrix_matches_capture() {
        assert!(collision_allowed(LAYER_UI_PHYSICS, LAYER_UI_PHYSICS));
        assert!(collision_allowed(LAYER_SCENE_TRIGGERS, LAYER_BIBITE));
        assert!(collision_allowed(LAYER_BIBITE, LAYER_SCENE_TRIGGERS));
        assert!(collision_allowed(LAYER_BIBITE, LAYER_BIBITE));
        assert!(collision_allowed(LAYER_BIBITE, LAYER_PELLETS));
        assert!(collision_allowed(LAYER_PELLETS, LAYER_PELLETS));
        assert!(!collision_allowed(LAYER_PHEROMONES, LAYER_BIBITE));
        assert!(!collision_allowed(LAYER_PHEROMONES, LAYER_PHEROMONES));
        assert!(!collision_allowed(
            LAYER_SCENE_TRIGGERS,
            LAYER_SCENE_TRIGGERS
        ));
        assert!(!collision_allowed(0, LAYER_BIBITE));
        assert_eq!(LAYER_NAMES[LAYER_BIBITE as usize], "bibite");
        assert_eq!(LAYER_NAMES.len(), LAYER_COUNT);
    }

    #[test]
    fn combine_rules() {
        close(CombineRule::Mean.combine(0.4, 0.1), 0.2);
        close(CombineRule::Min.combine(0.4, 0.1), 0.1);
        close(CombineRule::Multiply.combine(0.4, 0.1), 0.04);
        close(CombineRule::Maximum.combine(0.4, 0.1), 0.4);
    }

    #[test]
    fn circle_circle_analytic() {
        let a = Shape::circle(2.0);
        let b = Shape::circle(2.0);
        let m = collide(
            &a,
            Pose::new(Vec2::ZERO, 0.0),
            &b,
            Pose::new(Vec2::new(3.0, 0.0), 0.0),
        )
        .unwrap();
        assert_eq!(m.count, 1);
        assert!(m.normal.approx_eq(Vec2::X, TOL));
        close(m.points[0].separation, -1.0);
        close(m.points[0].point.x, 1.5);
        // Exactly touching.
        let m = collide(
            &a,
            Pose::new(Vec2::ZERO, 0.0),
            &b,
            Pose::new(Vec2::new(4.0, 0.0), 0.0),
        )
        .unwrap();
        close(m.points[0].separation, 0.0);
        // Separated.
        assert!(
            collide(
                &a,
                Pose::new(Vec2::ZERO, 0.0),
                &b,
                Pose::new(Vec2::new(5.0, 0.0), 0.0),
            )
            .is_none()
        );
    }

    #[test]
    fn circle_capsule_analytic() {
        let circle = Shape::circle(1.0);
        let capsule = Shape::capsule_from_size(Vec2::new(2.0, 4.0)); // r=1, hl=1
        let m = collide(
            &circle,
            Pose::new(Vec2::ZERO, 0.0),
            &capsule,
            Pose::new(Vec2::new(0.0, 3.0), 0.0),
        )
        .unwrap();
        assert!(m.normal.approx_eq(Vec2::Y, TOL));
        close(m.points[0].separation, 0.0);
        // Reversed order flips the normal.
        let flipped = collide(
            &capsule,
            Pose::new(Vec2::new(0.0, 3.0), 0.0),
            &circle,
            Pose::new(Vec2::ZERO, 0.0),
        )
        .unwrap();
        assert!(flipped.normal.approx_eq(-Vec2::Y, TOL));
    }

    #[test]
    fn capsule_capsule_crossing() {
        let a = Shape::capsule_from_size(Vec2::new(1.0, 5.0)); // r .5, hl 2
        let b = Shape::capsule_from_size(Vec2::new(1.0, 5.0));
        // A horizontal (rotation pi/2), B vertical offset so segments are 0.5 apart.
        let m = collide(
            &a,
            Pose::new(Vec2::ZERO, PI / 2.0),
            &b,
            Pose::new(Vec2::new(1.5, 2.5), 0.0),
        )
        .unwrap();
        close(m.points[0].separation, -0.5);
        assert!(m.normal.y > 0.9);
    }

    #[test]
    fn circle_box_analytic() {
        let circle = Shape::circle(0.5);
        let box_shape = Shape::box_from_size(Vec2::new(2.0, 2.0)); // half (1,1)
        // Overlap 0.1: circle centre 1.4, box face 1.0.
        let m = collide(
            &circle,
            Pose::new(Vec2::new(1.4, 0.0), 0.0),
            &box_shape,
            Pose::new(Vec2::ZERO, 0.0),
        )
        .unwrap();
        assert!(m.normal.approx_eq(-Vec2::X, TOL)); // A=circle -> B=box
        close(m.points[0].separation, -0.1);
        // Reversed order: box -> circle normal +X.
        let flipped = collide(
            &box_shape,
            Pose::new(Vec2::ZERO, 0.0),
            &circle,
            Pose::new(Vec2::new(1.4, 0.0), 0.0),
        )
        .unwrap();
        assert!(flipped.normal.approx_eq(Vec2::X, TOL));
        // Circle centre inside the box: 0.1 to the +x face plus the radius.
        let inside = collide(
            &box_shape,
            Pose::new(Vec2::ZERO, 0.0),
            &circle,
            Pose::new(Vec2::new(0.9, 0.0), 0.0),
        )
        .unwrap();
        assert!(inside.normal.approx_eq(Vec2::X, TOL));
        close(inside.points[0].separation, -0.6);
        // Rotated box: closest point transforms with the pose.
        let rotated = collide(
            &circle,
            Pose::new(Vec2::new(0.0, 1.4), 0.0),
            &box_shape,
            Pose::new(Vec2::ZERO, PI / 2.0),
        )
        .unwrap();
        assert!(rotated.normal.approx_eq(-Vec2::Y, TOL));
        close(rotated.points[0].separation, -0.1);
    }

    #[test]
    fn capsule_box_analytic() {
        let capsule = Shape::capsule_from_size(Vec2::new(2.0, 4.0)); // r1, hl1
        let box_shape = Shape::box_from_size(Vec2::new(4.0, 4.0)); // half (2,2)
        // Capsule pose y = 4 puts the segment end at y = 3, i.e. the cap
        // surface exactly on the box top edge y = 2 (centre-line distance = r).
        let m = collide(
            &capsule,
            Pose::new(Vec2::new(0.0, 4.0), 0.0),
            &box_shape,
            Pose::new(Vec2::ZERO, 0.0),
        )
        .unwrap();
        assert!(m.normal.approx_eq(-Vec2::Y, TOL));
        close(m.points[0].separation, 0.0);
        // Overlap by 0.5.
        let m = collide(
            &capsule,
            Pose::new(Vec2::new(0.0, 3.5), 0.0),
            &box_shape,
            Pose::new(Vec2::ZERO, 0.0),
        )
        .unwrap();
        close(m.points[0].separation, -0.5);
        // Separated.
        assert!(
            collide(
                &capsule,
                Pose::new(Vec2::new(0.0, 5.0), 0.0),
                &box_shape,
                Pose::new(Vec2::ZERO, 0.0),
            )
            .is_none()
        );
    }

    #[test]
    fn contact_skin_generates_gap_contacts() {
        let a = Shape::circle(1.0);
        let b = Shape::circle(1.0);
        let pa = Pose::new(Vec2::ZERO, 0.0);
        let pb = Pose::new(Vec2::new(2.005, 0.0), 0.0);
        assert!(collide(&a, pa, &b, pb).is_none());
        let m = collide_with_skin(&a, pa, &b, pb, 0.01).unwrap();
        close(m.points[0].separation, 2.005 - 2.02);
    }

    #[test]
    fn bounds_helpers() {
        let bounds = WorldBounds::from_half_extent(Vec2::splat(10.0));
        assert!(bounds.contains(Vec2::new(10.0, -10.0)));
        assert!(!bounds.contains(Vec2::new(11.0, 0.0)));
        assert_eq!(
            bounds.clamp_point(Vec2::new(11.0, 5.0)),
            Vec2::new(10.0, 5.0)
        );
        assert!(bounds.overlaps(&Aabb::around(Vec2::new(9.0, 0.0), 2.0)));
        assert!(!bounds.overlaps(&Aabb::around(Vec2::new(13.0, 0.0), 1.0)));
        assert_eq!(bounds.size(), Vec2::splat(20.0));
    }

    #[test]
    fn capsules_side_by_side_make_two_contact_points() {
        let a = Shape::capsule_from_size(Vec2::new(5.0, 9.0));
        let m = collide(
            &a,
            Pose::new(Vec2::ZERO, 0.0),
            &a,
            Pose::new(Vec2::new(4.5, 0.3), 0.0),
        )
        .expect("overlap");
        assert_eq!(m.count, 2, "{m:?}");
        // Both ends of the shared side are on the same side of the middle, symmetrically.
        assert!(m.points[0].point.y != m.points[1].point.y);
        assert!((m.normal.x - 1.0).abs() < 1e-3, "{m:?}");
    }

    #[test]
    fn damping_and_speed_clamps() {
        let _ten = ten_steps_for_this_test();
        let config = PhysicsConfig::default();
        let mut bodies = [circle_body(1, Vec2::ZERO, 1.0, 1.0, LAYER_BIBITE)];
        bodies[0].vel = Vec2::new(10.0, 0.0);
        bodies[0].linear_damping = 1.0;
        let mut scratch = PhysicsScratch::new();
        step(&mut bodies, &config, 0.1, &mut scratch);
        // The game's damping over one step: ten slices of `1 / (1 + h c / 10)`.
        close(
            bodies[0].vel.x,
            10.0 * (1.0_f32 + 0.1 * 1.0 / 10.0).powi(-10),
        );
        // Clamp to max translation speed.
        bodies[0].vel = Vec2::new(900.0, 0.0);
        bodies[0].linear_damping = 0.0;
        step(&mut bodies, &config, 0.1, &mut scratch);
        close(bodies[0].vel.x, 400.0);
        // Angular clamp: 360 deg/s = 2*pi rad/s.
        bodies[0].ang_vel = 100.0;
        step(&mut bodies, &config, 0.1, &mut scratch);
        close(bodies[0].ang_vel, core::f32::consts::TAU);
    }

    #[test]
    fn a_body_turns_about_its_centre_of_mass() {
        // A circle whose centre lies 2 units behind the pivot: the centre of mass is there, so a spinning body's centre stays put and the pivot swings round it.
        let config = PhysicsConfig::default();
        let mut body = circle_body(1, Vec2::ZERO, 1.0, 1.0, LAYER_BIBITE);
        body.colliders_mut()[0].offset = Vec2::new(0.0, -2.0);
        body.ang_vel = 2.0;
        body.linear_damping = 0.0;
        body.angular_damping = 0.0;
        let mut bodies = [body];
        let mut scratch = PhysicsScratch::new();
        for _ in 0..30 {
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        }
        let centre = bodies[0].pos + Vec2::new(0.0, -2.0).rotate(bodies[0].rot);
        assert!(
            centre.distance(Vec2::new(0.0, -2.0)) < 0.02,
            "the centre of mass moved to {centre:?}"
        );
        assert!((bodies[0].rot - 2.0).abs() < 1e-3);
        assert!(
            bodies[0].pos.length() > 1.0,
            "the pivot should swing round the centre of mass"
        );
        // A body that is pushed, not spun, moves like one without an offset.
        let mut pushed = circle_body(2, Vec2::ZERO, 1.0, 1.0, LAYER_BIBITE);
        pushed.colliders_mut()[0].offset = Vec2::new(0.0, -2.0);
        pushed.vel = Vec2::new(3.0, 0.0);
        pushed.linear_damping = 0.0;
        let mut bodies = [pushed];
        step(&mut bodies, &config, 0.1, &mut scratch);
        close(bodies[0].pos.x, 0.3);
        close(bodies[0].pos.y, 0.0);
    }

    #[test]
    fn a_push_follows_the_heading_of_a_turning_body() {
        let _ten = ten_steps_for_this_test();
        // The game adds the force before each of its ten physics steps, along the heading of that moment: a body that turns while it is pushed forward
        // drifts to the side (measured against the original: vx -0.0009 after the first tick of a push of 2.1 u/s with a turn of 0.08 degrees).
        let config = PhysicsConfig::default();
        let mut body = circle_body(1, Vec2::ZERO, 1.0, 1.0, LAYER_BIBITE);
        body.force = Vec2::new(0.0, 60.0);
        body.torque = 5.0;
        body.linear_damping = 0.5;
        body.angular_damping = 0.5;
        let (dt, h) = (1.0 / 30.0, 1.0 / 300.0);
        let (mut v, mut w, mut theta) = (Vec2::ZERO, 0.0f32, 0.0f32);
        for _ in 0..10 {
            let push = body.force.rotate(theta);
            v = (v + push * (h * body.inv_mass)) * (1.0 / (1.0 + h * 0.5));
            w = (w + body.torque * h * body.inv_inertia) * (1.0 / (1.0 + h * 0.5));
            theta += w * h;
        }
        let mut bodies = [body];
        step(&mut bodies, &config, dt, &mut PhysicsScratch::new());
        assert!(bodies[0].vel.x < 0.0);
        assert!(
            (bodies[0].vel.x - v.x).abs() < 1e-4 * v.y.abs().max(1.0)
                && (bodies[0].vel.y - v.y).abs() < 1e-3,
            "{:?} vs {v:?}",
            bodies[0].vel
        );
        assert!((bodies[0].rot - theta).abs() < 1e-5);
    }

    #[test]
    fn overlapping_bodies_separate() {
        let config = PhysicsConfig::default();
        let mut bodies = [
            circle_body(1, Vec2::ZERO, 1.0, 1.0, LAYER_BIBITE),
            circle_body(2, Vec2::new(1.0, 0.0), 1.0, 1.0, LAYER_BIBITE),
        ];
        let start = bodies[0].pos.distance(bodies[1].pos);
        let mut scratch = PhysicsScratch::new();
        for _ in 0..10 {
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        }
        let end = bodies[0].pos.distance(bodies[1].pos);
        assert!(end > start, "bodies did not separate: {start} -> {end}");
        assert!((end - 2.0).abs() < 0.15, "separation not resolved: {end}");
        assert!(
            bodies
                .iter()
                .all(|b| b.pos.is_finite() && b.vel.is_finite())
        );
    }

    fn static_wall(tag: u64) -> PhysicsBody {
        let mut wall = PhysicsBody::new_static(tag, LAYER_BIBITE);
        wall.pos = Vec2::new(2.0, 0.0);
        let _ = wall.add_collider(Collider::solid(Shape::box_from_size(Vec2::new(1.0, 10.0))));
        wall
    }

    #[test]
    fn restitution_bounces_above_threshold_only() {
        let config = PhysicsConfig::default();
        let mut scratch = PhysicsScratch::new();
        let mut bodies = [
            circle_body(1, Vec2::new(1.0, 0.0), 0.5, 1.0, LAYER_BIBITE),
            static_wall(2),
        ];
        bodies[0].vel = Vec2::new(10.0, 0.0);
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        assert!(
            bodies[0].vel.x < 0.0,
            "expected bounce, got {:?}",
            bodies[0].vel
        );
        assert!(!scratch.contacts().is_empty());
        // Below the 1 u/s bounce threshold, restitution is suppressed.
        let mut bodies = [
            circle_body(1, Vec2::new(1.0, 0.0), 0.5, 1.0, LAYER_BIBITE),
            static_wall(2),
        ];
        bodies[0].vel = Vec2::new(0.5, 0.0);
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        assert!(bodies[0].vel.x <= 0.0);
    }

    #[test]
    fn sensor_reports_trigger_without_impulse() {
        let config = PhysicsConfig::default();
        let mut bibite = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.0, 1.0);
        let _ = bibite.add_collider(Collider::sensor(Shape::box_from_size(Vec2::new(2.0, 2.0))));
        let mut pellet = circle_body(2, Vec2::new(0.5, 0.0), 0.5, 1.0, LAYER_PELLETS);
        pellet.vel = Vec2::ZERO;
        let bibite_before = bibite.pos;
        let pellet_before = pellet.pos;
        let mut bodies = [bibite, pellet];
        let mut scratch = PhysicsScratch::new();
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        assert_eq!(scratch.triggers().len(), 1);
        assert!(scratch.contacts().is_empty());
        assert_eq!(bodies[1].vel, Vec2::ZERO);
        assert_eq!(bodies[1].pos, pellet_before);
        assert_eq!(bodies[0].pos, bibite_before);
    }

    #[test]
    fn sensor_sensor_pair_reports_both_owners() {
        let config = PhysicsConfig::default();
        let mut first = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.0, 1.0);
        let _ = first.add_collider(Collider::sensor(Shape::circle(1.0)));
        let mut second = PhysicsBody::new_dynamic(2, LAYER_BIBITE, 1.0, 1.0);
        let _ = second.add_collider(Collider::sensor(Shape::circle(1.0)));
        second.pos = Vec2::new(0.5, 0.0);
        let mut bodies = [first, second];
        let mut scratch = PhysicsScratch::new();
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        let trigger = scratch.triggers().first().expect("sensor overlap");
        assert!(trigger.sensor_a && trigger.sensor_b);
        assert!(scratch.contacts().is_empty());
    }

    #[test]
    fn layer_filtering_blocks_pheromones() {
        let config = PhysicsConfig::default();
        let mut bodies = [
            circle_body(1, Vec2::ZERO, 1.0, 1.0, LAYER_BIBITE),
            circle_body(2, Vec2::new(0.5, 0.0), 1.0, 1.0, LAYER_PHEROMONES),
        ];
        bodies[0].linear_damping = 0.0;
        bodies[1].linear_damping = 0.0;
        bodies[0].vel = Vec2::new(1.0, 0.0);
        let mut scratch = PhysicsScratch::new();
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        assert!(scratch.contacts().is_empty());
        assert!(scratch.triggers().is_empty());
        close(bodies[0].vel.x, 1.0);
    }

    #[test]
    fn static_bodies_never_move() {
        let config = PhysicsConfig::default();
        let mut bodies = [
            circle_body(1, Vec2::new(1.0, 0.0), 1.0, 1.0, LAYER_BIBITE),
            static_wall(2),
        ];
        let wall_pos = bodies[1].pos;
        let wall_rot = bodies[1].rot;
        bodies[0].vel = Vec2::new(10.0, 0.0);
        let mut scratch = PhysicsScratch::new();
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        assert_eq!(bodies[1].pos, wall_pos);
        assert_eq!(bodies[1].rot, wall_rot);
        assert_eq!(bodies[1].vel, Vec2::ZERO);
    }

    #[test]
    fn deterministic_repeated_runs() {
        let config = PhysicsConfig::default();
        let build = || {
            let mut bodies = [
                circle_body(3, Vec2::ZERO, 1.0, 1.5, LAYER_BIBITE),
                circle_body(1, Vec2::new(1.2, 0.4), 0.8, 2.0, LAYER_BIBITE),
                circle_body(2, Vec2::new(-0.7, 1.1), 1.1, 0.7, LAYER_PELLETS),
            ];
            bodies[0].vel = Vec2::new(2.0, 0.0);
            bodies[1].vel = Vec2::new(-1.0, 0.5);
            bodies
        };
        let mut scratch = PhysicsScratch::new();
        let mut first = build();
        let mut second = build();
        for _ in 0..25 {
            step(&mut first, &config, 1.0 / 30.0, &mut scratch);
        }
        for _ in 0..25 {
            step(&mut second, &config, 1.0 / 30.0, &mut scratch);
        }
        for (a, b) in first.iter().zip(second.iter()) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.vel, b.vel);
            assert_eq!(a.rot, b.rot);
            assert_eq!(a.ang_vel, b.ang_vel);
        }
    }

    /// SPEC-037, stage 3: the arrays the steps keep between ticks hold nothing a step reads. A scratch that has stepped a big, crowded scene (so its
    /// arrays are large and full) and then steps a small one gives, bit for bit, what a scratch that never stepped anything gives; on one thread and on the
    /// pool, with one solver step per tick and with ten.
    #[test]
    fn kept_step_buffers_leave_no_trace_in_the_next_scene() {
        fn scene(side: usize, first_tag: u64) -> Vec<PhysicsBody> {
            let mut bodies = Vec::new();
            for row in 0..side {
                for column in 0..side {
                    let at = Vec2::new(column as f32 * 1.7, row as f32 * 1.7);
                    let tag = first_tag + (row * side + column) as u64;
                    let mut body = circle_body(tag, at, 1.0, 1.0, LAYER_BIBITE);
                    body.vel =
                        Vec2::new(((tag * 7) % 5) as f32 - 2.0, ((tag * 3) % 5) as f32 - 2.0);
                    bodies.push(body);
                }
            }
            bodies
        }
        for (threads, fine_steps) in [(1, 1), (4, 1), (1, 10), (4, 10)] {
            let config = PhysicsConfig {
                fine_steps,
                ..PhysicsConfig::default()
            };
            let set_up = |scratch: &mut PhysicsScratch| {
                scratch.threads = threads;
                scratch.min_bodies = 1;
                scratch.min_broadphase = 1;
                scratch.min_narrow_pairs = 1;
                scratch.min_sort = 1;
                scratch.min_island_bodies = 1;
                scratch.min_island_constraints = 1;
            };
            let mut used = PhysicsScratch::new();
            set_up(&mut used);
            let mut crowd = scene(24, 1_000);
            for _ in 0..6 {
                step(&mut crowd, &config, 1.0 / 30.0, &mut used);
            }
            let mut fresh = PhysicsScratch::new();
            set_up(&mut fresh);
            let (mut after_crowd, mut untouched) = (scene(5, 1), scene(5, 1));
            for tick in 0..20 {
                step(&mut after_crowd, &config, 1.0 / 30.0, &mut used);
                step(&mut untouched, &config, 1.0 / 30.0, &mut fresh);
                for (a, b) in after_crowd.iter().zip(untouched.iter()) {
                    assert_eq!(
                        (a.pos, a.vel, a.rot, a.ang_vel),
                        (b.pos, b.vel, b.rot, b.ang_vel),
                        "threads {threads}, fine steps {fine_steps}, tick {tick}: body {} differs",
                        a.tag
                    );
                }
            }
            assert!(
                used.island_place.iter().all(|&place| place == u32::MAX),
                "the map from bodies to places must be left empty"
            );
        }
    }

    #[test]
    fn broadphase_contacts_match_brute_force() {
        let config = PhysicsConfig::default();
        let mut bodies = Vec::new();
        let mut rng = Rng::from_seed(7);
        for i in 0..12u64 {
            let radius = 0.5 + rng.f32();
            let pos = Vec2::new(rng.f32_range(-4.0, 4.0), rng.f32_range(-4.0, 4.0));
            let layer = if i % 2 == 0 {
                LAYER_BIBITE
            } else {
                LAYER_PELLETS
            };
            bodies.push(circle_body(i + 1, pos, radius, 1.0, layer));
        }
        // Brute-force expected pairs from the pre-step poses.
        let mut expected = Vec::new();
        for i in 0..bodies.len() {
            for j in (i + 1)..bodies.len() {
                if bodies[i].tag == bodies[j].tag
                    || !collision_allowed(bodies[i].layer, bodies[j].layer)
                {
                    continue;
                }
                let (Shape::Circle { radius: ra }, Shape::Circle { radius: rb }) = (
                    &bodies[i].colliders()[0].shape,
                    &bodies[j].colliders()[0].shape,
                ) else {
                    unreachable!()
                };
                // Contact skin (0.01 each) means contacts appear for gaps <= 0.02.
                if bodies[i].pos.distance(bodies[j].pos) - ra - rb <= 0.020_1 {
                    expected.push((
                        bodies[i].tag.min(bodies[j].tag),
                        bodies[i].tag.max(bodies[j].tag),
                    ));
                }
            }
        }
        let mut scratch = PhysicsScratch::new();
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        let mut actual: Vec<(u64, u64)> = Vec::new();
        actual.extend(
            scratch
                .contacts()
                .iter()
                .map(|c| (c.tag_a.min(c.tag_b), c.tag_a.max(c.tag_b))),
        );
        actual.extend(
            scratch
                .triggers()
                .iter()
                .map(|c| (c.tag_a.min(c.tag_b), c.tag_a.max(c.tag_b))),
        );
        actual.sort_unstable();
        actual.dedup();
        expected.sort_unstable();
        expected.dedup();
        assert_eq!(actual, expected);
    }

    #[test]
    fn fuzz_never_produces_nan_or_explodes() {
        let config = PhysicsConfig::default();
        let mut rng = Rng::from_seed(0xC0FFEE);
        let mut bodies = Vec::with_capacity(24);
        for i in 0..24u64 {
            let shape = match i % 3 {
                0 => Shape::circle(0.2 + rng.f32() * 1.5),
                1 => Shape::capsule_from_size(Vec2::new(
                    0.5 + rng.f32() * 2.0,
                    1.0 + rng.f32() * 4.0,
                )),
                _ => Shape::box_from_size(Vec2::new(0.5 + rng.f32() * 2.0, 0.5 + rng.f32() * 2.0)),
            };
            let layer = [LAYER_BIBITE, LAYER_PELLETS, LAYER_SCENE_TRIGGERS][(i % 3) as usize];
            let mass = 0.1 + rng.f32() * 5.0;
            let mut body = PhysicsBody::new_dynamic(i + 1, layer, mass, mass * (0.2 + rng.f32()));
            body.pos = Vec2::new(rng.f32_range(-5.0, 5.0), rng.f32_range(-5.0, 5.0));
            body.rot = rng.f32_range(-PI, PI);
            body.vel = Vec2::new(rng.f32_range(-3.0, 3.0), rng.f32_range(-3.0, 3.0));
            body.ang_vel = rng.f32_range(-2.0, 2.0);
            let mut collider = if i % 5 == 0 {
                Collider::sensor(shape)
            } else {
                Collider::solid(shape)
            };
            collider.friction = rng.f32_range(0.0, 1.0);
            collider.restitution = rng.f32_range(0.0, 1.0);
            let _ = body.add_collider(collider);
            bodies.push(body);
        }
        let mut scratch = PhysicsScratch::new();
        for _ in 0..300 {
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            for body in &bodies {
                assert!(body.pos.is_finite(), "non-finite position");
                assert!(body.rot.is_finite(), "non-finite rotation");
                assert!(body.vel.is_finite(), "non-finite velocity");
                assert!(body.ang_vel.is_finite(), "non-finite angular velocity");
                assert!(body.vel.length() <= config.max_translation_speed + 1e-3);
                assert!(body.ang_vel.abs() <= config.max_rotation_speed.to_radians() + 1e-3);
            }
            for contact in scratch.contacts() {
                assert!(contact.normal.is_finite());
                assert!(contact.point.is_finite());
                assert!(contact.normal_impulse.is_finite());
                assert!(contact.normal_impulse >= 0.0);
            }
        }
    }

    #[test]
    fn stacked_overlaps_converge_without_exploding() {
        let config = PhysicsConfig::default();
        let mut bodies = [
            circle_body(1, Vec2::new(0.0, 0.0), 1.0, 1.0, LAYER_BIBITE),
            circle_body(2, Vec2::new(0.0, 1.2), 1.0, 1.0, LAYER_BIBITE),
            circle_body(3, Vec2::new(0.0, 2.4), 1.0, 1.0, LAYER_BIBITE),
            circle_body(4, Vec2::new(0.0, 3.6), 1.0, 1.0, LAYER_BIBITE),
        ];
        let mut scratch = PhysicsScratch::new();
        for _ in 0..30 {
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            for body in &bodies {
                assert!(body.pos.is_finite() && body.vel.is_finite());
            }
        }
        for pair in bodies.windows(2) {
            let gap = pair[0].pos.distance(pair[1].pos);
            assert!(gap >= 2.0 - 0.05, "stack did not separate: gap {gap}");
        }
    }

    #[test]
    fn head_on_collision_does_not_add_kinetic_energy() {
        let config = PhysicsConfig::default();
        let mut bodies = [
            circle_body(1, Vec2::new(-0.6, 0.0), 0.5, 1.0, LAYER_BIBITE),
            circle_body(2, Vec2::new(0.6, 0.0), 0.5, 1.0, LAYER_BIBITE),
        ];
        bodies[0].linear_damping = 0.0;
        bodies[1].linear_damping = 0.0;
        bodies[0].vel = Vec2::new(5.0, 0.0);
        bodies[1].vel = Vec2::new(-5.0, 0.0);
        let kinetic = |b: &[PhysicsBody]| {
            b.iter()
                .map(|body| 0.5 * body.mass * body.vel.length_sq())
                .sum::<f32>()
        };
        let before = kinetic(&bodies);
        let mut scratch = PhysicsScratch::new();
        let mut collided = false;
        for _ in 0..10 {
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            if !scratch.contacts().is_empty() {
                collided = true;
            }
            let after = kinetic(&bodies);
            assert!(
                after <= before * 1.05 + 1e-3,
                "solver injected energy: {before} -> {after}"
            );
        }
        assert!(collided, "the head-on bodies never produced a contact");
    }

    #[test]
    fn world_bounds_from_capture_scale() {
        let bounds = WorldBounds::from_half_extent(Vec2::splat(2000.0));
        assert!(bounds.contains(Vec2::ZERO));
        assert!(!bounds.contains(Vec2::new(2000.1, 0.0)));
        assert_eq!(bounds.size(), Vec2::splat(4000.0));
    }

    /// Circles on a lattice, so that whole columns of boxes start at exactly the same x.
    fn lattice(columns: usize, rows: usize) -> Vec<PhysicsBody> {
        let mut bodies = Vec::new();
        for column in 0..columns {
            for row in 0..rows {
                let mut body =
                    PhysicsBody::new_dynamic(bodies.len() as u64 + 1, LAYER_PELLETS, 1.0, 1.0);
                body.pos = Vec2::new(column as f32 * 10.0, row as f32 * 10.0);
                let _ = body.add_collider(Collider::solid(Shape::circle(2.0)));
                bodies.push(body);
            }
        }
        bodies
    }

    /// The bodies of `scratch.entries`, in order.
    fn x_order_of(scratch: &PhysicsScratch) -> Vec<u32> {
        scratch.entries.iter().map(|entry| entry.body).collect()
    }

    /// The x order is a total order (equal box starts by body index): sorted from scratch serially or on the pool, or carried
    /// from the previous step and repaired (or, far from sorted, sorted from scratch after all), it is always the same.
    #[test]
    fn x_order_is_the_same_however_it_is_reached() {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 30.0;
        let bodies = lattice(80, 60);
        assert!(bodies.len() >= crate::sim::ParallelGates::SCALED.sorts);
        let sorted_by_hand = {
            let mut order: Vec<u32> = (0..bodies.len() as u32).collect();
            order.sort_by(|a, b| {
                let (a, b) = (&bodies[*a as usize], &bodies[*b as usize]);
                a.pos.x.total_cmp(&b.pos.x).then(a.tag.cmp(&b.tag))
            });
            order
        };
        // From scratch, serial.
        let mut serial = PhysicsScratch::new();
        serial.sweep_only = true;
        step(&mut bodies.clone(), &config, dt, &mut serial);
        assert_eq!(x_order_of(&serial), sorted_by_hand);
        // From scratch, on the pool.
        let mut pooled = PhysicsScratch::new();
        pooled.sweep_only = true;
        pooled.threads = 4;
        pooled.min_bodies = 1;
        step(&mut bodies.clone(), &config, dt, &mut pooled);
        assert_eq!(x_order_of(&pooled), sorted_by_hand);
        // Carried: a step with a few bodies moved, then the real positions again (insertion repair).
        let mut carried = PhysicsScratch::new();
        carried.sweep_only = true;
        let mut moved = bodies.clone();
        for index in (0..moved.len()).step_by(97) {
            moved[index].pos.x += 23.0;
        }
        step(&mut moved, &config, dt, &mut carried);
        step(&mut bodies.clone(), &config, dt, &mut carried);
        assert_eq!(x_order_of(&carried), sorted_by_hand);
        // Carried but far from sorted (every body somewhere else): the repair gives up and sorts from scratch.
        let mut scrambled = PhysicsScratch::new();
        scrambled.sweep_only = true;
        let mut shuffled = bodies.clone();
        for index in 0..shuffled.len() {
            shuffled[index].pos.x = ((index * 7919) % shuffled.len()) as f32;
        }
        step(&mut shuffled, &config, dt, &mut scrambled);
        step(&mut bodies.clone(), &config, dt, &mut scrambled);
        assert_eq!(x_order_of(&scrambled), sorted_by_hand);
    }

    /// SPEC-049 D3: every sweep is counted once, by how its x order was reached, and the counters do not change the order.
    #[test]
    fn x_order_counters_add_up_to_the_ticks() {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 30.0;
        let bodies = lattice(40, 30);
        let mut counted = PhysicsScratch::new();
        counted.sweep_only = true;
        // Tick 1: nothing carried yet (from scratch). Tick 2: same bodies, repaired. Tick 3: one body less (carried through it).
        step(&mut bodies.clone(), &config, dt, &mut counted);
        step(&mut bodies.clone(), &config, dt, &mut counted);
        let mut fewer = bodies.clone();
        fewer.pop();
        step(&mut fewer, &config, dt, &mut counted);
        // Tick 4: the whole x order scrambled: the repair spends its budget.
        let mut shuffled = fewer.clone();
        for index in 0..shuffled.len() {
            shuffled[index].pos.x = ((index * 7919) % shuffled.len()) as f32;
        }
        step(&mut shuffled, &config, dt, &mut counted);
        // Tick 5: on the pool, far from the carried order (budget again).
        counted.threads = 4;
        counted.min_bodies = 1;
        step(&mut bodies.clone(), &config, dt, &mut counted);
        let order = counted.load.order;
        assert_eq!(order.ticks(), 5, "{order:?}");
        assert_eq!(order.repaired, 1, "{order:?}");
        assert_eq!(order.carried_changed, 1, "{order:?}");
        assert_eq!(order.scratch_changed, 1, "{order:?}");
        assert_eq!(order.scratch_budget, 2, "{order:?}");
        assert_eq!(order.pooled, 1, "{order:?}");
        // The order itself is the one of the sorted bodies, counters or not.
        let mut plain = PhysicsScratch::new();
        plain.sweep_only = true;
        plain.threads = 4;
        plain.min_bodies = 1;
        step(&mut bodies.clone(), &config, dt, &mut plain);
        assert_eq!(x_order_of(&counted), x_order_of(&plain));
    }

    /// A small deterministic generator for the world sequences below.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 33
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }
    }

    fn sequence_body(tag: u64, rng: &mut Lcg, coarse: bool) -> PhysicsBody {
        let mut body = PhysicsBody::new_dynamic(tag, LAYER_PELLETS, 1.0, 1.0);
        // `coarse` puts the starts on a few columns: many boxes start at exactly the same x.
        let x = if coarse {
            (rng.below(12) * 10) as f32
        } else {
            rng.below(4000) as f32 * 0.1
        };
        body.pos = Vec2::new(x, rng.below(400) as f32 * 0.1);
        let _ = body.add_collider(Collider::solid(Shape::circle(1.0)));
        body
    }

    /// SPEC-049 D1: through ticks where bodies enter at any index, leave, go inactive, lose their colliders, all go and come back in
    /// a mass, the x order and the candidate pairs the carried order gives are the ones of sorting from scratch, serial and on the pool.
    #[test]
    fn carried_x_order_is_the_one_from_scratch_through_entries_and_exits() {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 30.0;
        for (threads, coarse) in [(0usize, false), (4, false), (0, true), (4, true)] {
            let mut rng = Lcg(0x5EED_0000 + threads as u64);
            let mut next_tag = 1u64;
            let mut bodies: Vec<PhysicsBody> = Vec::new();
            let mut carried = PhysicsScratch::new();
            carried.sweep_only = true;
            carried.threads = threads;
            carried.min_bodies = 1;
            let mut carried_ticks = 0u64;
            for tick in 0..60 {
                match tick {
                    // Mass entry (more new bodies than old), a total clearing, then a mass entry again.
                    0 | 31 => {
                        for _ in 0..600 {
                            bodies.push(sequence_body(next_tag, &mut rng, coarse));
                            next_tag += 1;
                        }
                    }
                    20 => {
                        for _ in 0..1500 {
                            let at = rng.below(bodies.len() + 1);
                            bodies.insert(at, sequence_body(next_tag, &mut rng, coarse));
                            next_tag += 1;
                        }
                    }
                    30 => bodies.clear(),
                    _ => {
                        // A few leave, a few enter at random places, a few go inactive or lose their collider, the rest drift.
                        for _ in 0..rng.below(12) {
                            if !bodies.is_empty() {
                                let at = rng.below(bodies.len());
                                bodies.remove(at);
                            }
                        }
                        for _ in 0..rng.below(12) {
                            let at = rng.below(bodies.len() + 1);
                            bodies.insert(at, sequence_body(next_tag, &mut rng, coarse));
                            next_tag += 1;
                        }
                        for _ in 0..rng.below(4) {
                            if !bodies.is_empty() {
                                let at = rng.below(bodies.len());
                                bodies[at].active = !bodies[at].active;
                            }
                        }
                        if tick % 7 == 0 && !bodies.is_empty() {
                            let at = rng.below(bodies.len());
                            bodies[at] = PhysicsBody::new_static(next_tag, LAYER_PELLETS);
                            next_tag += 1;
                        }
                        for body in bodies.iter_mut() {
                            if rng.below(3) == 0 {
                                body.pos.x += (rng.below(21) as f32 - 10.0) * 0.05;
                            }
                        }
                    }
                }
                let mut a = bodies.clone();
                let mut b = bodies.clone();
                step(&mut a, &config, dt, &mut carried);
                let mut fresh = PhysicsScratch::new();
                fresh.sweep_only = true;
                fresh.threads = threads;
                fresh.min_bodies = 1;
                step(&mut b, &config, dt, &mut fresh);
                let label = format!("threads={threads} coarse={coarse} tick={tick}");
                assert_eq!(x_order_of(&carried), x_order_of(&fresh), "{label}");
                assert_eq!(carried.pairs, fresh.pairs, "{label}");
                let bits = |bodies: &[PhysicsBody]| -> Vec<(u32, u32)> {
                    bodies
                        .iter()
                        .map(|body| (body.pos.x.to_bits(), body.pos.y.to_bits()))
                        .collect()
                };
                assert_eq!(bits(&a), bits(&b), "{label}");
                carried_ticks = carried.load.order.ticks();
            }
            let order = carried.load.order;
            // (the tick without any body never reaches the sweep)
            assert_eq!(carried_ticks, 59, "{order:?}");
            assert!(
                order.carried_changed > 20,
                "threads={threads}: the order was hardly ever carried through changes: {order:?}"
            );
            if threads > 0 {
                assert_eq!(order.pooled, 59, "{order:?}");
            }
        }
    }

    /// A bibite holding a maze pellet (a plant of 423,000 u^2 has a collider of radius 364, and in the maze save, with plants at a mass density of 1e35, a mass past the largest
    /// f32): the weld between them is 364 units long, and the holder, which weighs a few units, is the only body of the pair that can move. The weld's anchor used to be the
    /// held body's origin, 364 units from the holder, and the 3 x 3 block that the weld solves (`b2WeldJoint`'s) then has terms of 7,000 and a determinant of 0.02: solved
    /// by cofactors in f32 it left the holder turning at 34 rad/s after the solve that was to stop it, the step turned it 0.3 rad (a hundred units at the anchor), and the
    /// relax solve that follows answered with a velocity of 2,500 u/s and a spin of 570 rad/s (the maze save of 2026-11-15: a bibite that grabbed a meat pellet pressed against
    /// the giant it already held left at 434 u/s, spinning at 414 rad/s, and what it hit died). The game's joint is anchored at the holder's origin: nothing is levered.
    #[test]
    fn a_light_body_welded_to_a_giant_one_far_off_is_not_thrown_by_its_own_turning() {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 20.0;
        let radius = 363.6;
        // (The holder's rotation is an unwrapped angle of the long life of the bibite: -155 rad, as in the save.)
        let rot0 = -155.09f32;
        for (turn, spin_in, speed_in, thrust, torque, label) in [
            (
                0.09f32,
                -1.27f32,
                Vec2::new(9.4, 2.8),
                Vec2::new(18.0, 25.0),
                15.0f32,
                "turning and pushing",
            ),
            (
                -0.09,
                1.9,
                Vec2::new(-6.0, 4.0),
                Vec2::new(-12.0, 30.0),
                -9.0,
                "turning the other way and pushing",
            ),
            (
                0.0,
                0.7,
                Vec2::new(0.0, 12.0),
                Vec2::new(0.0, 40.0),
                0.0,
                "straight and pushing at the giant",
            ),
            (
                0.0,
                -2.5,
                Vec2::new(25.0, 0.0),
                Vec2::new(25.0, 0.0),
                12.0,
                "spinning and pushing along its rim",
            ),
        ] {
            let mut holder = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.7, 17.3);
            holder.pos = Vec2::ZERO;
            let _ = holder.add_collider(Collider::solid(Shape::circle(4.0)));
            // (The maze save's plants have a mass density of 1e35: a pellet of 423,000 u^2 is past the largest f32, an infinite mass with no inverse.)
            let mut giant =
                PhysicsBody::new_dynamic(2, LAYER_PELLETS, f32::INFINITY, f32::INFINITY);
            giant.pos = Vec2::new(78.5, 358.2);
            let _ = giant.add_collider(Collider::solid(Shape::circle(radius)));
            // The weld froze the pose they had: the giant's origin in the holder's frame, and the relative rotation.
            let weld = WeldDef {
                held: 1,
                holder: 0,
                anchor: giant.pos.rotate(-rot0),
                angle: -rot0,
                break_force: 0.0,
            };
            holder.rot = rot0 + turn;
            holder.vel = speed_in;
            holder.ang_vel = spin_in;
            holder.force = thrust;
            holder.torque = torque;
            let mut bodies = vec![holder, giant];
            let mut scratch = PhysicsScratch::new();
            let (mut fastest, mut spin, mut drift) = (0.0f32, 0.0f32, 0.0f32);
            for _ in 0..40 {
                scratch.add_weld(weld);
                step(&mut bodies, &config, dt, &mut scratch);
                fastest = fastest.max(bodies[0].vel.length());
                spin = spin.max(bodies[0].ang_vel.abs());
                drift = drift.max(bodies[0].pos.length());
            }
            assert!(fastest < 30.0, "{label}: the holder left at {fastest} u/s");
            assert!(spin < 3.0, "{label}: the holder spun at {spin} rad/s");
            assert!(drift < 8.0, "{label}: the holder was moved {drift} units");
            assert!(bodies[1].vel.length() < 0.01, "{label}: the giant moved");
        }
    }

    /// A pellet in two mouths is held by two welds. Only the weld whose two ends are far apart gives way (a holder wrapped across the world), and the step names
    /// the holder it was: the other holder keeps its hold (the first holder of the held body used to be the one that let go).
    #[test]
    fn the_holder_of_the_weld_that_gave_way_is_named_when_a_body_has_two() {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 20.0;
        let mut near = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.7, 17.3);
        near.pos = Vec2::ZERO;
        let _ = near.add_collider(Collider::solid(Shape::circle(4.0)));
        let mut far = PhysicsBody::new_dynamic(2, LAYER_BIBITE, 1.7, 17.3);
        far.pos = Vec2::new(1000.0, 0.0);
        let _ = far.add_collider(Collider::solid(Shape::circle(4.0)));
        let mut pellet = PhysicsBody::new_dynamic(3, LAYER_PELLETS, 5.0, 5.0);
        pellet.pos = Vec2::new(12.0, 0.0);
        let _ = pellet.add_collider(Collider::solid(Shape::circle(3.0)));
        // Both welds were made with the pellet 12 units from the holder; the second holder is 1000 units from where the pellet is.
        let weld = |holder: u32| WeldDef {
            held: 2,
            holder,
            anchor: Vec2::new(12.0, 0.0),
            angle: 0.0,
            break_force: 0.0,
        };
        for (order, label) in [
            ([0u32, 1u32], "the holder that stays first"),
            ([1, 0], "the holder that lets go first"),
        ] {
            let mut bodies = vec![near, far, pellet];
            let mut scratch = PhysicsScratch::new();
            for holder in order {
                scratch.add_weld(weld(holder));
            }
            step(&mut bodies, &config, dt, &mut scratch);
            assert_eq!(
                scratch.broken_welds(),
                &[(2, 2)],
                "{label}: the pellet's weld to the holder with tag 2 gave way, and only that one"
            );
        }
    }

    /// A bibite that holds two others (the glitch save of 2026-11-20: a pile of bibites and pellets that threw everything that touched it, and was gone after a reload).
    /// A weld anchors what is held at the holder's origin, so the holder and the bodies it holds overlap by construction, and their contacts have nothing to push apart: the
    /// weld is rigid. Those contacts were still solved as velocity constraints and carried their impulses from tick to tick; a holder that turned (its spin sits on the
    /// clamp) wound them up by 100 to 250 a tick, past a thousand in ten ticks, and the light bodies near them were thrown at the speed limit. The contacts inside a weld
    /// group do not push (`constraint.welded`: not by the soft bias, not by the position solve, and now not by the velocity solve either).
    #[test]
    #[allow(clippy::approx_constant)]
    fn the_contacts_inside_a_weld_group_carry_no_impulse_while_the_holder_turns() {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 30.0;
        // (anchor of the first held body, anchor of the second, holder's spin to begin with, its torque, a light pellet that touches the group)
        for (label, first_at, second_at, spin, torque, pellet) in [
            (
                "overlapping, turning",
                Vec2::new(4.0, 0.0),
                Vec2::new(-3.0, 3.0),
                0.0f32,
                40.0f32,
                false,
            ),
            (
                "overlapping, spin on the clamp",
                Vec2::new(4.0, 0.0),
                Vec2::new(-3.0, 3.0),
                6.28,
                40.0,
                false,
            ),
            (
                "held a little further off",
                Vec2::new(8.0, 0.0),
                Vec2::new(-6.0, 6.0),
                6.28,
                40.0,
                false,
            ),
            (
                "on the holder's origin",
                Vec2::new(0.5, 0.0),
                Vec2::new(-0.5, 0.5),
                6.28,
                40.0,
                false,
            ),
            (
                "with a light pellet touching",
                Vec2::new(4.0, 0.0),
                Vec2::new(-3.0, 3.0),
                6.28,
                40.0,
                true,
            ),
        ] {
            let mut holder = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 0.675, 4.1);
            let _ = holder.add_collider(Collider::solid(Shape::circle(3.5)));
            let mut first = PhysicsBody::new_dynamic(2, LAYER_BIBITE, 2.0, 9.0);
            first.pos = first_at;
            let _ = first.add_collider(Collider::solid(Shape::circle(3.0)));
            let mut second = PhysicsBody::new_dynamic(3, LAYER_BIBITE, 1.85, 8.0);
            second.pos = second_at;
            let _ = second.add_collider(Collider::solid(Shape::circle(3.0)));
            // Both welds froze the pose they were made in: the held body's origin in the holder's frame, and the relative rotation.
            let welds = [
                WeldDef {
                    held: 1,
                    holder: 0,
                    anchor: first_at,
                    angle: 0.0,
                    break_force: 0.0,
                },
                WeldDef {
                    held: 2,
                    holder: 0,
                    anchor: second_at,
                    angle: 0.0,
                    break_force: 0.0,
                },
            ];
            // The holder turns as hard as its muscles let it, and pushes.
            holder.torque = torque;
            holder.ang_vel = spin;
            holder.force = Vec2::new(30.0, 10.0);
            let mut bodies = vec![holder, first, second];
            if pellet {
                let mut light = PhysicsBody::new_dynamic(4, LAYER_PELLETS, 0.0168, 0.0003);
                light.pos = Vec2::new(first_at.x + 3.2, first_at.y + 1.0);
                let _ = light.add_collider(Collider::solid(Shape::circle(0.6)));
                bodies.push(light);
            }
            let mut scratch = PhysicsScratch::new();
            let (mut fastest, mut inside, mut outside) = (0.0f32, 0.0f32, 0.0f32);
            for _ in 0..60 {
                for weld in welds {
                    scratch.add_weld(weld);
                }
                step(&mut bodies, &config, dt, &mut scratch);
                for body in &bodies[..3] {
                    fastest = fastest.max(body.vel.length());
                }
                for contact in scratch.contacts() {
                    if contact.tag_a < 4 && contact.tag_b < 4 {
                        inside = inside.max(contact.normal_impulse.abs());
                    } else {
                        outside = outside.max(contact.normal_impulse.abs());
                    }
                }
            }
            assert_eq!(
                inside, 0.0,
                "{label}: a contact inside the weld group carried an impulse"
            );
            assert!(fastest < 30.0, "{label}: the group left at {fastest} u/s");
            if pellet {
                assert!(
                    outside > 0.0,
                    "{label}: the light pellet that touches the group is not pushed by it any more"
                );
            }
        }
    }

    /// What a held body does to a body outside its group is unchanged: a pellet held by a holder still pushes a free body that it overlaps.
    #[test]
    fn a_held_body_still_pushes_a_body_that_is_not_in_its_weld_group() {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 30.0;
        let mut holder = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.7, 17.3);
        let _ = holder.add_collider(Collider::solid(Shape::circle(4.0)));
        let mut held = PhysicsBody::new_dynamic(2, LAYER_PELLETS, 3.0, 3.0);
        held.pos = Vec2::new(12.0, 0.0);
        let _ = held.add_collider(Collider::solid(Shape::circle(3.0)));
        let mut free = PhysicsBody::new_dynamic(3, LAYER_BIBITE, 1.0, 4.0);
        free.pos = Vec2::new(16.5, 0.0);
        let _ = free.add_collider(Collider::solid(Shape::circle(3.0)));
        let weld = WeldDef {
            held: 1,
            holder: 0,
            anchor: Vec2::new(12.0, 0.0),
            angle: 0.0,
            break_force: 0.0,
        };
        let mut bodies = vec![holder, held, free];
        let mut scratch = PhysicsScratch::new();
        scratch.add_weld(weld);
        for _ in 0..5 {
            scratch.add_weld(weld);
            step(&mut bodies, &config, dt, &mut scratch);
        }
        // (A resting overlap is taken out by the position solve, not by a velocity.)
        assert!(
            bodies[2].pos.x > 16.5 + 0.1,
            "the free body that overlaps the held pellet was not pushed away: {:?}",
            bodies[2].pos
        );
    }

    /// A loop of welds (the "deadly pile" save of 2026-11-22: two clumps of pellets that threw and killed what touched them, and were quiet again after a reload). The island is
    /// the one the solver trace showed at tick 49,967 of a replay of that save: a heavy bibite held a light bibite, a small pellet and a heavy pellet; the light bibite held a
    /// second light bibite; and that one held a pellet and the same heavy pellet again (a body can be held by two mouths, as in the game): six rigid welds between six bodies, with
    /// masses from 11 to 0.05 and inertias from 500 to 0.02, each body pushed by its muscles and slowed by its own drag. Box2D 2.4 solves the joints in every one of its velocity
    /// iterations, which makes a group like that move as one; a single pass over them left the welded bodies' velocities 70-160 u/s apart at the end of every tick (the first pass
    /// threw them to 110-185 u/s and moved them four units, the relax pass put most of the velocities back and the position solve the bodies), and what the muscles added each
    /// tick stayed: within twenty ticks bibites were thrown at the speed limit and what they hit died.
    #[test]
    fn a_loop_of_welds_moves_as_one_body() {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 30.0;
        // (mass, inertia, linear damping, position, rotation, velocity, spin, the muscles' force, their torque), heavy holder first. Linear damping is the drag coefficient
        // (5) times the size over the mass; angular damping is half the coefficient.
        type BodySpec = (f32, f32, f32, Vec2, f32, Vec2, f32, Vec2, f32);
        let specs: [BodySpec; 6] = [
            (
                11.11,
                500.0,
                10.7,
                Vec2::new(-83.49, 248.03),
                -459.67,
                Vec2::new(-22.4, 9.5),
                -1.30,
                Vec2::new(339.48, 220.97),
                -101.26,
            ),
            (
                2.02,
                22.2,
                28.8,
                Vec2::new(-68.44, 247.33),
                -63.07,
                Vec2::new(45.4, 27.2),
                0.08,
                Vec2::new(10.66, 44.60),
                -11.01,
            ),
            (
                2.31,
                26.3,
                25.7,
                Vec2::new(-60.73, 251.18),
                19.40,
                Vec2::new(33.9, 25.9),
                2.78,
                Vec2::new(-83.18, 134.33),
                -80.37,
            ),
            (
                0.256,
                0.685,
                91.0,
                Vec2::new(-61.11, 259.16),
                4.51,
                Vec2::new(51.0, 34.7),
                -0.75,
                Vec2::ZERO,
                0.0,
            ),
            (
                2.72,
                77.0,
                28.0,
                Vec2::new(-68.45, 262.50),
                13.24,
                Vec2::new(7.3, -1.4),
                2.78,
                Vec2::ZERO,
                0.0,
            ),
            (
                0.0546,
                0.0186,
                90.0,
                Vec2::new(-73.32, 250.13),
                -0.10,
                Vec2::new(-42.7, -39.2),
                -3.80,
                Vec2::ZERO,
                0.0,
            ),
        ];
        // (holder, held): 0 holds 5, 1 and 4; 1 holds 2; 2 holds 3 and 4 again.
        let pairs: [(u32, u32); 6] = [(0, 5), (0, 1), (0, 4), (1, 2), (2, 3), (2, 4)];
        let mut bodies: Vec<PhysicsBody> = Vec::new();
        for (index, &(mass, inertia, damping, pos, rot, vel, spin, force, torque)) in
            specs.iter().enumerate()
        {
            let layer = if index < 3 {
                LAYER_BIBITE
            } else {
                LAYER_PELLETS
            };
            let mut body = PhysicsBody::new_dynamic(index as u64 + 1, layer, mass, inertia);
            body.pos = pos;
            body.rot = rot;
            body.vel = vel;
            body.ang_vel = spin;
            body.linear_damping = damping;
            body.angular_damping = 2.5;
            // (The bodies lie as close together as the real ones did: the neighbours touch.)
            let radius = [8.0, 5.0, 5.0, 3.5, 8.0, 0.6][index];
            let _ = body.add_collider(Collider::solid(Shape::circle(radius)));
            body.force = force;
            body.torque = torque;
            bodies.push(body);
        }
        // Each weld froze the held body's pose in the holder's frame when the grab was made.
        let welds: Vec<WeldDef> = pairs
            .iter()
            .map(|&(holder, held)| {
                let (a, b) = (&bodies[holder as usize], &bodies[held as usize]);
                WeldDef {
                    held,
                    holder,
                    anchor: (b.pos - a.pos).rotate(-a.rot),
                    angle: b.rot - a.rot,
                    break_force: 0.0,
                }
            })
            .collect();
        // Two bodies are tied when a weld joins them or one holder holds both (the tags are the places plus one).
        let tag = |index: u32| u64::from(index) + 1;
        let tied = |a: u64, b: u64| {
            pairs.iter().any(|&(holder, held)| {
                (tag(holder) == a && tag(held) == b) || (tag(holder) == b && tag(held) == a)
            }) || pairs.iter().any(|&(first, held)| {
                tag(held) == a
                    && pairs
                        .iter()
                        .any(|&(second, other)| tag(other) == b && second == first)
            })
        };
        let mut scratch = PhysicsScratch::new();
        let (mut residual, mut fastest, mut inside, mut touching) =
            (0.0f32, 0.0f32, 0.0f32, 0usize);
        for tick in 0..40 {
            for weld in &welds {
                scratch.add_weld(*weld);
            }
            step(&mut bodies, &config, dt, &mut scratch);
            for contact in scratch.contacts() {
                if tied(contact.tag_a, contact.tag_b) {
                    touching += 1;
                    inside = inside.max(contact.normal_impulse.abs());
                }
            }
            // The group settles in a few ticks; after that every tick must end with the welded bodies moving together.
            if tick < 10 {
                continue;
            }
            for body in &bodies {
                fastest = fastest.max(body.vel.length());
            }
            for &(holder, held) in &pairs {
                // What a weld keeps at zero: the velocity of the holder's origin as a point of the held body against the holder's own, and the difference of the spins.
                let (a, b) = (&bodies[holder as usize], &bodies[held as usize]);
                residual = residual.max(
                    (b.vel + (a.pos - b.pos).perp() * b.ang_vel - a.vel).length()
                        + (b.ang_vel - a.ang_vel).abs() * 10.0,
                );
            }
        }
        assert!(
            touching > 0,
            "the bodies of the group do not touch: the test checks nothing"
        );
        assert_eq!(
            inside, 0.0,
            "a contact between bodies that a weld ties carried an impulse"
        );
        assert!(
            residual < 30.0,
            "welded bodies ended a tick {residual} (u/s, plus ten times rad/s) apart"
        );
        assert!(fastest < 100.0, "the weld group reached {fastest} u/s");
    }

    #[test]
    fn empty_step_is_noop() {
        let config = PhysicsConfig::default();
        let mut bodies: [PhysicsBody; 0] = [];
        let mut scratch = PhysicsScratch::new();
        step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
        assert!(scratch.contacts().is_empty());
        assert!(scratch.triggers().is_empty());
        step(&mut bodies, &config, 0.0, &mut scratch);
    }
}

#[cfg(test)]
mod trigger_completeness_tests {
    use super::super::*;

    fn lcg(state: &mut u64) -> f32 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((*state >> 33) as u32) as f32 / (u32::MAX >> 1) as f32
    }

    fn build_world(bibites: usize, pellets: usize, spread: f32) -> Vec<PhysicsBody> {
        let mut bodies = Vec::with_capacity(bibites + pellets);
        let mut state = 0x5EED_u64;
        for index in 0..bibites {
            let mut body = PhysicsBody::new_dynamic(index as u64, 8, 1.0, 2.0);
            body.pos = Vec2::new(lcg(&mut state) - 0.5, lcg(&mut state) - 0.5) * spread;
            body.add_collider(Collider::solid(Shape::circle(5.0)));
            body.add_collider(Collider::sensor(Shape::box_from_size(Vec2::new(7.0, 2.72))));
            bodies.push(body);
        }
        for index in 0..pellets {
            let mut body = PhysicsBody::new_static((bibites + index) as u64, 9);
            body.pos = Vec2::new(lcg(&mut state) - 0.5, lcg(&mut state) - 0.5) * spread;
            body.add_collider(Collider::solid(Shape::circle(2.5)));
            bodies.push(body);
        }
        bodies
    }

    fn sensor_overlaps(a: &PhysicsBody, b: &PhysicsBody, config: &PhysicsConfig) -> usize {
        let mut count = 0;
        for collider_a in a.colliders() {
            let pose_a = collider_a.world_pose(a.pose());
            for collider_b in b.colliders() {
                if !(collider_a.is_sensor || collider_b.is_sensor) {
                    continue;
                }
                let pose_b = collider_b.world_pose(b.pose());
                if collider_a
                    .aabb(a.pose())
                    .overlaps(&collider_b.aabb(b.pose()))
                    && collide_with_skin(
                        &collider_a.shape,
                        pose_a,
                        &collider_b.shape,
                        pose_b,
                        config.contact_offset,
                    )
                    .is_some()
                {
                    count += 1;
                }
            }
        }
        count
    }

    #[test]
    fn trigger_pairs_cover_every_sensor_overlap_at_ecology_density() {
        // 36k Default is tens of bibites plus ~650 pellets over a 2000-unit
        // world; include scale-benchmark densities too, but not the pathological
        // all-overlapping cluster (which intentionally exercises the dense cap).
        for (bibites, pellets, spread) in [
            (20usize, 650usize, 2000.0f32),
            (50, 650, 2000.0),
            (500, 2000, 4000.0),
            (1500, 4000, 2000.0),
        ] {
            let mut bodies = build_world(bibites, pellets, spread);
            let before = bodies.clone();
            let config = PhysicsConfig::default();
            let mut scratch = PhysicsScratch::with_capacity(bodies.len(), bodies.len() * 4, 20_000);
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            let mut expected = 0usize;
            for i in 0..before.len() {
                for j in (i + 1)..before.len() {
                    if before[i].tag != before[j].tag
                        && collision_allowed(before[i].layer, before[j].layer)
                    {
                        expected += sensor_overlaps(&before[i], &before[j], &config);
                    }
                }
            }
            assert_eq!(
                scratch.triggers().len(),
                expected,
                "missed sensor overlap at bibites={bibites} pellets={pellets}"
            );
        }
    }

    /// What a step leaves, as bits: the bodies, the contacts and the triggers.
    fn outcome(bodies: &[PhysicsBody], scratch: &PhysicsScratch) -> String {
        let mut text = String::new();
        for body in bodies {
            text.push_str(&format!(
                "{:x} {:x} {:x} {:x} {:x} {:x}\n",
                body.pos.x.to_bits(),
                body.pos.y.to_bits(),
                body.rot.to_bits(),
                body.vel.x.to_bits(),
                body.vel.y.to_bits(),
                body.ang_vel.to_bits()
            ));
        }
        text.push_str(&format!(
            "{:?}\n{:?}\n",
            scratch.contacts(),
            scratch.triggers()
        ));
        text
    }

    /// Every stage the pool takes (mirror, boxes, x order and entries, sweep, poses, narrowphase cut into chunks of one pair
    /// each) gives the step the serial one gives, bit for bit, over several steps of a crowded world.
    #[test]
    fn a_pooled_step_equals_the_serial_step_whatever_the_chunks() {
        for (bibites, pellets, spread) in [(300usize, 400usize, 500.0f32), (1200, 3000, 1500.0)] {
            let config = PhysicsConfig::default();
            let mut serial_bodies = build_world(bibites, pellets, spread);
            // Let the dynamic bodies move: give them velocities (the pellets stay put).
            let mut state = 0xC0FFEE_u64;
            for body in serial_bodies.iter_mut().take(bibites) {
                body.vel = Vec2::new(lcg(&mut state) - 0.5, lcg(&mut state) - 0.5) * 40.0;
                body.ang_vel = lcg(&mut state) - 0.5;
            }
            let mut pooled_bodies = serial_bodies.clone();
            let mut serial = PhysicsScratch::new();
            let mut pooled = PhysicsScratch::new();
            pooled.threads = 4;
            pooled.min_bodies = 1;
            pooled.min_broadphase = 1;
            pooled.min_narrow_pairs = 1;
            let mut contacts = 0;
            for round in 0..6 {
                step(&mut serial_bodies, &config, 1.0 / 30.0, &mut serial);
                step(&mut pooled_bodies, &config, 1.0 / 30.0, &mut pooled);
                contacts += serial.contacts().len();
                assert!(
                    outcome(&serial_bodies, &serial) == outcome(&pooled_bodies, &pooled),
                    "round {round} of {bibites} bibites: the pooled step differs from the serial one"
                );
            }
            assert!(contacts > 0, "the world never produced a contact");
        }
    }

    /// SPEC-042, stage 4b: one island of a thousand bodies among many small ones, with welds inside the big one (some between bodies that touch,
    /// some between bodies that do not): the pool runs the heaviest islands first and puts their outputs back in the islands' order, and the
    /// welds' pairs are checked against the island's own through `KnownPairs`. Bit for bit the serial step, with one solver step per tick and ten.
    #[test]
    fn a_big_island_with_welds_on_the_pool_equals_the_serial_step() {
        fn scene() -> Vec<PhysicsBody> {
            let mut bodies = Vec::new();
            let mut state = 0xB16_u64;
            // The pile: 32 x 32 circles of radius 5 packed 9 apart (every one touches its neighbours).
            for row in 0..32 {
                for column in 0..32 {
                    let tag = bodies.len() as u64;
                    let mut body = PhysicsBody::new_dynamic(tag, LAYER_BIBITE, 1.0, 2.0);
                    body.pos = Vec2::new(column as f32 * 9.0, row as f32 * 9.0);
                    body.vel = Vec2::new(lcg(&mut state) - 0.5, lcg(&mut state) - 0.5) * 20.0;
                    body.add_collider(Collider::solid(Shape::circle(5.0)));
                    bodies.push(body);
                }
            }
            // Pairs far from the pile and from each other: small islands.
            for index in 0..60 {
                let base = Vec2::new(
                    1_000.0 + (index % 10) as f32 * 60.0,
                    (index / 10) as f32 * 60.0,
                );
                for offset in [Vec2::ZERO, Vec2::new(8.0, 0.0)] {
                    let tag = bodies.len() as u64;
                    let mut body = PhysicsBody::new_dynamic(tag, LAYER_BIBITE, 1.0, 2.0);
                    body.pos = base + offset;
                    body.vel = Vec2::new(lcg(&mut state) - 0.5, 0.0) * 10.0;
                    body.add_collider(Collider::solid(Shape::circle(5.0)));
                    bodies.push(body);
                }
            }
            bodies
        }
        // Holders in the pile: each holds its right neighbour (touching) and the body two rows up (not touching).
        let welds = |bodies: &[PhysicsBody]| -> Vec<WeldDef> {
            let mut welds = Vec::new();
            for holder in (0..32 * 30).step_by(37) {
                for held in [holder + 1, holder + 64] {
                    welds.push(WeldDef {
                        holder: holder as u32,
                        held: held as u32,
                        anchor: bodies[held].pos - bodies[holder].pos,
                        angle: 0.0,
                        break_force: 0.0,
                    });
                }
            }
            welds
        };
        for fine_steps in [1, 10] {
            let config = PhysicsConfig {
                fine_steps,
                ..PhysicsConfig::default()
            };
            let (mut serial_bodies, mut pooled_bodies) = (scene(), scene());
            let mut serial = PhysicsScratch::new();
            let mut pooled = PhysicsScratch::new();
            pooled.threads = 4;
            pooled.min_bodies = 1;
            pooled.min_broadphase = 1;
            pooled.min_narrow_pairs = 1;
            pooled.min_sort = 1;
            pooled.min_island_bodies = 1;
            pooled.min_island_constraints = 1;
            let mut biggest = 0;
            for round in 0..5 {
                for weld in welds(&serial_bodies) {
                    serial.add_weld(weld);
                }
                for weld in welds(&pooled_bodies) {
                    pooled.add_weld(weld);
                }
                step(&mut serial_bodies, &config, 1.0 / 30.0, &mut serial);
                step(&mut pooled_bodies, &config, 1.0 / 30.0, &mut pooled);
                biggest = biggest.max(serial.load.largest_island);
                assert!(
                    outcome(&serial_bodies, &serial) == outcome(&pooled_bodies, &pooled),
                    "fine steps {fine_steps}, round {round}: the pooled step differs from the serial one"
                );
            }
            assert!(
                biggest >= 500,
                "fine steps {fine_steps}: the pile made no big island ({biggest})"
            );
        }
    }

    /// SPEC-048 D3: the stages that split `solve` (setup, islands, merge) are timed when the islands run, and they add up to at most the
    /// whole stage.
    #[test]
    fn the_solve_stage_is_split_into_setup_islands_and_merge() {
        use crate::sim::Stage;
        for (threads, fine_steps) in [(1, 1), (1, 10), (4, 10)] {
            let mut bodies = build_world(600, 1200, 220.0);
            let config = PhysicsConfig {
                fine_steps,
                ..PhysicsConfig::default()
            };
            let mut scratch = PhysicsScratch::new();
            scratch.threads = threads;
            scratch.min_island_bodies = 1;
            scratch.min_island_constraints = 1;
            for _ in 0..4 {
                // (A weld puts the one-step solver in island mode too.)
                scratch.add_weld(WeldDef {
                    holder: 0,
                    held: 1,
                    anchor: bodies[1].pos - bodies[0].pos,
                    angle: 0.0,
                    break_force: 0.0,
                });
                step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            }
            let nanos = scratch.clock.nanos;
            let parts = [
                Stage::PhysSolveSetup,
                Stage::PhysSolveIslands,
                Stage::PhysSolveMerge,
            ];
            let mut total = 0u64;
            for part in parts {
                assert!(
                    nanos[part as usize] > 0,
                    "threads {threads}, fine steps {fine_steps}: {} was not timed",
                    part.name()
                );
                total += nanos[part as usize];
            }
            assert!(
                total <= nanos[Stage::PhysSolve as usize],
                "threads {threads}, fine steps {fine_steps}: the parts of solve add up to more than it"
            );
        }
    }

    #[test]
    fn dense_cluster_pair_count_is_bounded() {
        for (bibites, pellets, bound) in [(2000usize, 4000usize, 40_000usize), (4000, 8000, 60_000)]
        {
            let mut bodies = build_world(bibites, pellets, 800.0);
            let config = PhysicsConfig::default();
            let mut scratch = PhysicsScratch::with_capacity(bodies.len(), bodies.len() * 4, 20_000);
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            assert!(
                scratch.candidate_pair_count() <= bound,
                "dense cluster {bibites}: {} candidate pairs > {bound}",
                scratch.candidate_pair_count()
            );
        }
    }

    #[test]
    #[ignore = "extreme dense cluster intentionally exercises the per-body pair cap"]
    fn dense_cluster_sensor_pairs_are_prioritized() {
        for (bibites, pellets) in [(2000usize, 4000usize), (4000, 8000)] {
            let mut bodies = build_world(bibites, pellets, 800.0);
            let config = PhysicsConfig::default();
            let mut scratch = PhysicsScratch::with_capacity(bodies.len(), bodies.len() * 4, 20_000);
            let start = std::time::Instant::now();
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            eprintln!(
                "dense cluster {bibites}: elapsed_ms={:.2} candidates={} triggers={}",
                start.elapsed().as_secs_f64() * 1000.0,
                scratch.candidate_pair_count(),
                scratch.triggers().len()
            );
            assert!(!scratch.triggers().is_empty());
        }
    }

    /// SPEC-004: a weld between two bibites of different masses, the holder pushed by a constant force. The pair moves as one body (`a = F / (m_a + m_b)`), the held
    /// body keeps its place in the holder's frame, and the joint's reaction force is the share of `F` the held body needs (`F * m_b / (m_a + m_b)`).
    fn pushed_pair(
        break_force: f32,
        ticks: usize,
    ) -> (Vec<PhysicsBody>, PhysicsScratch, Option<usize>) {
        let config = PhysicsConfig::default();
        let dt = 1.0 / 30.0;
        let mut holder = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 1.7, 17.3);
        holder.pos = Vec2::ZERO;
        let _ = holder.add_collider(Collider::solid(Shape::circle(4.0)));
        let mut prey = PhysicsBody::new_dynamic(2, LAYER_BIBITE, 5.0, 60.0);
        prey.pos = Vec2::new(8.0, 0.0);
        let _ = prey.add_collider(Collider::solid(Shape::circle(4.0)));
        let mut bodies = vec![holder, prey];
        let mut scratch = PhysicsScratch::new();
        let mut broke_at = None;
        for tick in 0..ticks {
            if tick == 0 {
                scratch.add_weld(WeldDef {
                    held: 1,
                    holder: 0,
                    anchor: Vec2::new(8.0, 0.0),
                    angle: 0.0,
                    break_force,
                });
            } else if broke_at.is_none() {
                // The mouth makes the joint again every tick it is held (the bridge builds the weld list from `held_targets`).
                scratch.add_weld(WeldDef {
                    held: 1,
                    holder: 0,
                    anchor: bodies[1].pos - bodies[0].pos,
                    angle: 0.0,
                    break_force,
                });
            }
            // The holder is pulled away from the body it holds (so that the two do not push each other once the joint is gone).
            bodies[0].force = Vec2::new(-20.0, 0.0);
            step(&mut bodies, &config, dt, &mut scratch);
            if broke_at.is_none() && !scratch.broken_welds().is_empty() {
                broke_at = Some(tick);
            }
        }
        (bodies, scratch, broke_at)
    }

    #[test]
    fn two_welded_bibites_of_different_mass_move_as_one_body() {
        let (bodies, _, broke) = pushed_pair(0.0, 30);
        assert_eq!(broke, None, "a joint with no break force never gives way");
        let (a, b) = (&bodies[0], &bodies[1]);
        // The same force on ONE body of the pair's mass: the pair has to move like it.
        let mut single = PhysicsBody::new_dynamic(9, LAYER_BIBITE, 1.7 + 5.0, 17.3);
        let _ = single.add_collider(Collider::solid(Shape::circle(4.0)));
        let mut alone = vec![single];
        let mut scratch = PhysicsScratch::new();
        for _ in 0..30 {
            alone[0].force = Vec2::new(-20.0, 0.0);
            step(
                &mut alone,
                &PhysicsConfig::default(),
                1.0 / 30.0,
                &mut scratch,
            );
        }
        let expected = alone[0].vel.x;
        assert!(expected < -1.0, "{expected}");
        assert!(
            (a.vel.x - expected).abs() < expected.abs() * 0.1,
            "the pair accelerates as one: {} against {expected}",
            a.vel.x
        );
        assert!((b.vel - a.vel).length() < 0.2, "{:?} {:?}", a.vel, b.vel);
        let gap = (b.pos - a.pos).length();
        assert!(
            (gap - 8.0).abs() < 0.3,
            "the held body keeps its place: {gap}"
        );
        assert!(b.pos.y.abs() < 0.3, "{:?}", b.pos);
    }

    #[test]
    fn a_weld_gives_way_when_its_reaction_exceeds_the_break_force_and_not_before() {
        // The held body needs F * m_b / (m_a + m_b) = 14.9 to follow the holder.
        let (bodies, scratch, broke) = pushed_pair(14.0, 30);
        assert!(broke.is_some(), "14 < 14.9: the joint gives way");
        assert!(scratch.broken_welds().len() <= 1);
        assert!(
            bodies
                .iter()
                .all(|b| b.vel.x.is_finite() && b.vel.y.is_finite() && b.ang_vel.is_finite()),
            "no NaN after the break"
        );
        let (_, _, held) = pushed_pair(15.8, 30);
        assert_eq!(held, None, "15.8 > 14.9: the joint holds");
        // A weaker joint gives way no later than a stronger-but-still-too-weak one.
        let (_, _, early) = pushed_pair(5.0, 30);
        assert!(early.unwrap() <= broke.unwrap());
    }

    #[test]
    fn after_a_break_the_holder_recoils_free_and_the_held_body_keeps_its_speed() {
        let (bodies, _, broke) = pushed_pair(14.0, 60);
        let broke = broke.expect("it gave way");
        assert!(broke < 30);
        let (a, b) = (&bodies[0], &bodies[1]);
        // Free of the held body, the holder accelerates at F / m_a, far faster than the pair did, and the held body coasts at the speed it had.
        assert!(a.vel.x < b.vel.x * 2.0, "{:?} {:?}", a.vel, b.vel);
        assert!(b.vel.x < 0.0 && b.vel.x > -20.0 / 6.7 * 2.0, "{:?}", b.vel);
        assert!(
            a.pos.x < b.pos.x - 8.0,
            "the holder is further from the body it let go of: {:?} {:?}",
            a.pos,
            b.pos
        );
    }

    #[test]
    fn tiny_held_pellet_at_long_lever_stays_bounded_and_deterministic() {
        // SPEC-025 A: a tiny pellet (inv_mass ~ 280, inv_inertia ~ 12_000) welded at a long lever (~17 u)
        // with angular error used to suffer ~377 % determinant cancellation in f32 and launch the pair to 400 u/s.
        let run = |threads: usize| -> Vec<PhysicsBody> {
            let mut bodies = Vec::new();
            for pair in 0..8usize {
                let x = pair as f32 * 80.0;
                let mut holder =
                    PhysicsBody::new_dynamic((pair * 2 + 1) as u64, LAYER_BIBITE, 10.0, 200.0);
                holder.pos = Vec2::new(x, 0.0);
                holder.ang_vel = 0.5;
                let _ = holder.add_collider(Collider::solid(Shape::circle(3.0)));
                let mut pellet = PhysicsBody::new_dynamic(
                    (pair * 2 + 2) as u64,
                    LAYER_PELLETS,
                    1.0 / 280.0,
                    1.0 / 12_000.0,
                );
                pellet.pos = Vec2::new(x, 17.0);
                pellet.rot = 0.08;
                let _ = pellet.add_collider(Collider::solid(Shape::circle(0.1)));
                bodies.push(holder);
                bodies.push(pellet);
            }
            let config = PhysicsConfig::default();
            let mut scratch = PhysicsScratch {
                threads,
                min_island_bodies: 1,
                min_island_constraints: 1,
                ..Default::default()
            };
            for _ in 0..60 {
                for pair in 0..8usize {
                    scratch.add_weld(WeldDef {
                        holder: (pair * 2) as u32,
                        held: (pair * 2 + 1) as u32,
                        anchor: Vec2::new(0.0, 17.0),
                        angle: 0.0,
                        break_force: 0.0,
                    });
                }
                step(&mut bodies, &config, 1.0 / 40.0, &mut scratch);
            }
            bodies
        };

        let serial = run(1);
        let parallel = run(4);
        for (idx, (a, b)) in serial.iter().zip(parallel.iter()).enumerate() {
            assert!(
                a.vel.length() < 25.0 && a.ang_vel.abs() < 20.0,
                "body {idx} launched: vel={:?} (|v|={}), ang_vel={}",
                a.vel,
                a.vel.length(),
                a.ang_vel
            );
            assert_eq!(a.pos.x.to_bits(), b.pos.x.to_bits(), "body {idx} pos.x");
            assert_eq!(a.pos.y.to_bits(), b.pos.y.to_bits(), "body {idx} pos.y");
            assert_eq!(a.rot.to_bits(), b.rot.to_bits(), "body {idx} rot");
            assert_eq!(a.vel.x.to_bits(), b.vel.x.to_bits(), "body {idx} vel.x");
            assert_eq!(a.vel.y.to_bits(), b.vel.y.to_bits(), "body {idx} vel.y");
            assert_eq!(
                a.ang_vel.to_bits(),
                b.ang_vel.to_bits(),
                "body {idx} ang_vel"
            );
        }
    }

    /// SPEC-077 T6: what the whole world decides is never cut into regions. A pile grown until its pairs are capped, one body at a time around the
    /// limit, and slow motion: the regions work just below the limit, the whole-world path answers from it on, and both leave the same bodies.
    #[test]
    fn a_dense_pile_and_slow_motion_are_not_cut_into_regions() {
        let run = |count: usize, regions: usize, fine_steps: u32| {
            let mut bodies: Vec<PhysicsBody> = (0..count)
                .map(|i| {
                    let mut pellet =
                        PhysicsBody::new_dynamic(i as u64 + 1, LAYER_PELLETS, 1.0, 1.0);
                    pellet.pos = Vec2::new((i % 10) as f32 * 0.05, (i / 10) as f32 * 0.01);
                    let _ = pellet.add_collider(Collider::solid(Shape::circle(4.0)));
                    pellet
                })
                .collect();
            let config = PhysicsConfig {
                fine_steps,
                ..PhysicsConfig::default()
            };
            let mut scratch = PhysicsScratch {
                forced_regions: regions,
                ..Default::default()
            };
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            let capped = scratch.dense_cap_hit;
            (format!("{bodies:?}"), capped, scratch.work.region_bodies)
        };
        // The first size whose pairs are capped.
        let (mut below, mut above) = (2, 700);
        assert!(!run(below, 0, 1).1 && run(above, 0, 1).1);
        while above - below > 1 {
            let middle = (below + above) / 2;
            if run(middle, 0, 1).1 {
                above = middle;
            } else {
                below = middle;
            }
        }
        for count in [below - 1, below, above, above + 1] {
            let (whole, regions) = (run(count, 0, 1), run(count, 5, 1));
            assert_eq!(whole.0, regions.0, "{count} bodies");
            // (One group holds everybody.)
            let cut = if count < above { count as u64 } else { 0 };
            assert_eq!((whole.2, regions.2), (0, cut), "{count} bodies");
        }
        let (whole, regions) = (run(40, 0, 10), run(40, 5, 10));
        assert_eq!(whole.0, regions.0, "slow motion");
        assert_eq!(regions.2, 0, "slow motion");
    }

    #[test]
    fn dense_world_above_sweep_abort_preserves_all_bibite_pellet_contacts_and_determinism() {
        // SPEC-026 A: > 512 bodies and > 50_000 AABB overlaps force the grid broadphase.
        // A bibite surrounded by 48 overlapping pellets must still collide with all 48
        // (previously capped at 32 pairs per body), identically on 1 vs 4 threads.
        let run = |threads: usize| -> (usize, Vec<PhysicsBody>) {
            let mut bodies = Vec::with_capacity(600);
            // 1. A dense pile of 540 pellets at x = 200 to exceed SWEEP_ABORT_PAIRS (540*539/2 = 145_530 > 50_000).
            for i in 0..540usize {
                let mut pellet = PhysicsBody::new_dynamic((i + 1) as u64, LAYER_PELLETS, 1.0, 1.0);
                pellet.pos = Vec2::new(200.0 + (i % 10) as f32 * 0.05, (i / 10) as f32 * 0.01);
                let _ = pellet.add_collider(Collider::solid(Shape::circle(4.0)));
                bodies.push(pellet);
            }
            // 2. One bibite at the origin surrounded by 48 overlapping pellets.
            let bibite_idx = bodies.len();
            let bibite_tag = 10_000u64;
            let mut bibite = PhysicsBody::new_dynamic(bibite_tag, LAYER_BIBITE, 10.0, 100.0);
            bibite.pos = Vec2::ZERO;
            let _ = bibite.add_collider(Collider::solid(Shape::circle(5.0)));
            bodies.push(bibite);
            for i in 0..48usize {
                let angle = (i as f32) * (std::f32::consts::TAU / 48.0);
                let mut pellet =
                    PhysicsBody::new_dynamic(20_000 + i as u64, LAYER_PELLETS, 1.0, 1.0);
                pellet.pos = Vec2::new(angle.cos(), angle.sin()) * 4.5;
                let _ = pellet.add_collider(Collider::solid(Shape::circle(1.0)));
                bodies.push(pellet);
            }
            let config = PhysicsConfig::default();
            let mut scratch = PhysicsScratch {
                threads,
                min_broadphase: 1,
                min_island_bodies: 1,
                min_island_constraints: 1,
                ..Default::default()
            };
            step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
            assert!(
                scratch.dense_cap_hit,
                "fixture must exercise the dense grid fallback (> 50_000 AABB pairs)"
            );
            let bibite_contacts = scratch
                .contacts()
                .iter()
                .filter(|c| c.body_a == bibite_idx || c.body_b == bibite_idx)
                .count();
            (bibite_contacts, bodies)
        };

        let (contacts_1, bodies_1) = run(1);
        let (contacts_4, bodies_4) = run(4);
        assert_eq!(
            contacts_1, 48,
            "bibite surrounded by 48 overlapping pellets must keep all 48 contacts in a dense world"
        );
        assert_eq!(contacts_1, contacts_4);
        for (idx, (a, b)) in bodies_1.iter().zip(bodies_4.iter()).enumerate() {
            assert_eq!(a.pos.x.to_bits(), b.pos.x.to_bits(), "body {idx} pos.x");
            assert_eq!(a.pos.y.to_bits(), b.pos.y.to_bits(), "body {idx} pos.y");
            assert_eq!(a.vel.x.to_bits(), b.vel.x.to_bits(), "body {idx} vel.x");
            assert_eq!(a.vel.y.to_bits(), b.vel.y.to_bits(), "body {idx} vel.y");
        }
    }

    #[test]
    fn held_overlapping_pellet_in_pile_stays_bounded_with_welded_exclusion() {
        // SPEC-026 B / D2: a spinning holder with an overlapping welded pellet inside a
        // dense pile stays bounded (no > 400 u/s spikes) and bit-deterministic (1 vs 4 threads)
        // with `constraint.welded` excluded (divergence in PARITY_REMAINING.md §4 kept because
        // overlapping rigid weld + solid contact is mathematically infeasible even in f64).
        let run = |threads: usize| -> Vec<PhysicsBody> {
            let mut bodies = Vec::new();
            let mut holder = PhysicsBody::new_dynamic(1, LAYER_BIBITE, 10.0, 150.0);
            holder.pos = Vec2::ZERO;
            holder.ang_vel = 4.0;
            let _ = holder.add_collider(Collider::solid(Shape::circle(3.0)));
            bodies.push(holder);

            // Held pellet overlapping the holder's collider (|anchor| = 2.0 < 3.0 + 1.0).
            let mut held = PhysicsBody::new_dynamic(2, LAYER_PELLETS, 0.5, 0.5);
            held.pos = Vec2::new(0.0, 2.0);
            let _ = held.add_collider(Collider::solid(Shape::circle(1.0)));
            bodies.push(held);

            // Surrounding pile of 12 light pellets.
            for i in 0..12usize {
                let angle = (i as f32) * (std::f32::consts::TAU / 12.0);
                let mut p = PhysicsBody::new_dynamic(10 + i as u64, LAYER_PELLETS, 0.5, 0.5);
                p.pos = Vec2::new(angle.cos(), angle.sin()) * 4.2;
                let _ = p.add_collider(Collider::solid(Shape::circle(1.0)));
                bodies.push(p);
            }

            let config = PhysicsConfig::default();
            let mut scratch = PhysicsScratch {
                threads,
                min_island_bodies: 1,
                min_island_constraints: 1,
                ..Default::default()
            };
            for _ in 0..120 {
                scratch.add_weld(WeldDef {
                    holder: 0,
                    held: 1,
                    anchor: Vec2::new(0.0, 2.0),
                    angle: 0.0,
                    break_force: 0.0,
                });
                step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
                for (idx, body) in bodies.iter().enumerate() {
                    assert!(
                        body.vel.length() < 400.0 && body.vel.is_finite(),
                        "body {idx} spiked: vel={:?} (|v|={})",
                        body.vel,
                        body.vel.length()
                    );
                }
            }
            bodies
        };

        let serial = run(1);
        let parallel = run(4);
        for (idx, (a, b)) in serial.iter().zip(parallel.iter()).enumerate() {
            assert_eq!(a.pos.x.to_bits(), b.pos.x.to_bits(), "body {idx} pos.x");
            assert_eq!(a.pos.y.to_bits(), b.pos.y.to_bits(), "body {idx} pos.y");
            assert_eq!(a.vel.x.to_bits(), b.vel.x.to_bits(), "body {idx} vel.x");
            assert_eq!(a.vel.y.to_bits(), b.vel.y.to_bits(), "body {idx} vel.y");
        }
    }
}
