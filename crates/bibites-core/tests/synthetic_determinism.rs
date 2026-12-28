//! Deterministic golden-fingerprint and checkpoint/resume regression tests
//! for `bibites-core` in CI (zero external files or `testdata/` required).

use bibites_core::body::{BibiteSpawn, SpawnVitals};
use bibites_core::brain::Brain;
use bibites_core::genome::Genome;
use bibites_core::math::Vec2;
use bibites_core::pellet::{MaterialKind, PelletSpawn};
use bibites_core::settings::SimSettings;
use bibites_core::sim::{SimSnapshot, state_fingerprint};
use bibites_core::world::{ScenarioData, SlowMotionMode, World};

const GOLDEN_SEED: u64 = 0x51A7_C100_2026_u64;
const GOLDEN_TICKS: u64 = 120;
const EXPECTED_GOLDEN_FP: u64 = 13_596_153_303_087_941_477;

fn build_golden_world(threads: usize) -> World {
    let mut settings = SimSettings::game_defaults();
    settings.independents.virgin_spawn_rate = 0.0;
    let mut world = World::new(settings, ScenarioData::empty(), GOLDEN_SEED)
        .expect("create golden synthetic world");
    world.set_threads(threads);

    let starter = Genome::starter();
    let starter_brain = Brain::starter();
    for i in 0..16_u32 {
        let angle = (i as f32) * std::f32::consts::TAU / 16.0;
        let radius = 18.0 + (i % 4) as f32 * 4.0;
        let pos = Vec2::new(angle.cos() * radius, angle.sin() * radius);
        let spawn = BibiteSpawn {
            pos,
            rot: angle + std::f32::consts::FRAC_PI_2,
            vel: Vec2::new(-angle.sin() * 1.5, angle.cos() * 1.5),
            ang_vel: 0.0,
            genome: starter.clone(),
            meta: Default::default(),
            brain: starter_brain.clone(),
            vitals: SpawnVitals::Adult,
            energy: None,
            health: None,
        };
        let id = world.bibites.spawn(spawn).expect("spawn bibite");
        world.register_bibite(id);
    }

    for i in 0..48_u32 {
        let angle = (i as f32) * std::f32::consts::TAU / 48.0;
        let radius = 12.0 + (i % 6) as f32 * 5.0;
        let kind = if i % 5 == 0 {
            MaterialKind::Meat
        } else {
            MaterialKind::Plant
        };
        let _ = world.spawn_pellet(PelletSpawn::new(
            kind,
            15.0 + (i % 3) as f32 * 5.0,
            Vec2::new(angle.cos() * radius, angle.sin() * radius),
        ));
    }

    world
}

#[test]
fn golden_synthetic_world_is_bit_deterministic_across_threads_and_checkpoints() {
    let mut serial = build_golden_world(1);
    for _ in 0..GOLDEN_TICKS {
        serial.tick();
    }
    let serial_fp = state_fingerprint(&serial);
    assert_eq!(
        serial_fp, EXPECTED_GOLDEN_FP,
        "golden synthetic world fingerprint drifted (expected {EXPECTED_GOLDEN_FP}, got {serial_fp})"
    );

    let mut parallel = build_golden_world(4);
    for _ in 0..GOLDEN_TICKS {
        parallel.tick();
    }
    let parallel_fp = state_fingerprint(&parallel);
    assert_eq!(
        serial_fp, parallel_fp,
        "1-thread and 4-thread runs must produce identical fingerprints"
    );

    // 3 x 40-tick in-memory checkpoint/resume (SimSnapshot encode -> decode).
    // Warm-start contact impulses (`carried`) are intentionally transient across
    // checkpoints (see `World::forget_contact_impulses`), so the continuous
    // reference drops them at the same chunk boundaries.
    let mut reference = build_golden_world(1);
    let mut chunked = build_golden_world(1);
    for chunk in 0..3 {
        for _ in 0..40 {
            reference.tick();
            chunked.tick();
        }
        if chunk < 2 {
            reference.forget_contact_impulses();
            let snap_bytes = chunked
                .capture_checkpoint_state()
                .expect("capture")
                .encode()
                .expect("encode");
            let decoded = SimSnapshot::decode(&snap_bytes).expect("decode");
            let mut resumed = build_golden_world(1);
            resumed.restore_checkpoint_state(&decoded).expect("restore");
            chunked = resumed;
        }
    }
    let reference_fp = state_fingerprint(&reference);
    let chunked_fp = state_fingerprint(&chunked);
    assert_eq!(
        chunked_fp, reference_fp,
        "3x40 chunked SimSnapshot checkpoint/resume must match reference run bit-for-bit"
    );
}

#[test]
fn empty_world_ticks_cleanly_without_panics_or_nan() {
    let mut settings = SimSettings::game_defaults();
    settings.independents.virgin_spawn_rate = 0.0;
    let mut world = World::new(settings, ScenarioData::empty(), 42).expect("empty world");
    for _ in 0..120 {
        world.tick();
    }
    assert_eq!(world.bibites.len(), 0);
    assert!(world.simulated_time.is_finite());
    assert!(world.simulated_time > 0.0);
}

// ---- SPEC-001: slow motion (`speed < 1`) ----

fn empty_world() -> World {
    let mut settings = SimSettings::game_defaults();
    settings.independents.virgin_spawn_rate = 0.0;
    World::new(settings, ScenarioData::empty(), 7).expect("empty world")
}

/// `world` in the game's slow motion (SPEC-001; SPEC-035 made it opt-in).
fn vanilla(mut world: World) -> World {
    world.set_slow_motion(SlowMotionMode::Vanilla);
    world
}

#[test]
fn speed_defaults_to_one_and_rejects_values_outside_the_games_range() {
    let mut world = empty_world();
    assert_eq!(world.speed(), 1.0);
    for bad in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.0,
        -1.0,
        0.099,
        100.5,
    ] {
        assert!(world.set_speed(bad).is_err(), "{bad} must be rejected");
        assert_eq!(world.speed(), 1.0, "a rejected speed leaves the old one");
    }
    for good in [0.1, 0.25, 0.5, 1.0, 2.0, 100.0] {
        world
            .set_speed(good)
            .expect("speed inside the game's range");
        assert_eq!(world.speed(), good);
    }
}

#[test]
fn a_slow_tick_runs_the_steps_that_add_up_to_one_tick() {
    for (speed, pattern) in [
        (100.0_f32, &[1_u32, 1, 1][..]),
        (1.0, &[1, 1, 1]),
        (0.75, &[1, 1, 2, 1, 1, 2]),
        (0.5, &[2, 2, 2]),
        (0.3, &[3, 3, 4, 3, 3, 4]),
        (0.25, &[4, 4, 4]),
        (0.1, &[10, 10, 10]),
    ] {
        let mut world = vanilla(empty_world());
        world.set_speed(speed).expect("valid speed");
        let steps: Vec<u32> = pattern
            .iter()
            .map(|_| {
                world.tick();
                world.steps_last_tick()
            })
            .collect();
        assert_eq!(steps, pattern, "speed {speed}");
    }
}

#[test]
fn each_slow_step_is_speed_times_the_tick_and_the_clock_counts_logical_ticks() {
    let base = 1.0 / 30.0_f32;
    for speed in [0.5_f32, 0.25, 0.1, 0.3] {
        let mut world = vanilla(empty_world());
        world.set_speed(speed).expect("valid speed");
        let mut expected = 0.0_f64;
        for _ in 0..30 {
            world.tick();
            for _ in 0..world.steps_last_tick() {
                expected += f64::from(base * speed);
            }
            assert_eq!(world.simulated_time().to_bits(), expected.to_bits());
        }
        assert_eq!(world.clock.tick(), 30, "speed {speed}: logical ticks");
        assert!(
            (world.simulated_time() - 1.0).abs() < 1e-5,
            "speed {speed}: 30 ticks at 30 TPS are one second, got {}",
            world.simulated_time()
        );
    }
}

#[test]
fn a_new_speed_starts_its_cycle_afresh() {
    let mut world = vanilla(empty_world());
    world.set_speed(0.3).expect("valid speed");
    world.tick(); // 3 steps, a tenth of a step left over
    world.set_speed(0.3).expect("same speed");
    world.tick();
    assert_eq!(
        world.steps_last_tick(),
        3,
        "setting the same speed keeps the cycle"
    );
    world.set_speed(0.5).expect("valid speed");
    world.set_speed(0.3).expect("valid speed");
    world.tick();
    assert_eq!(
        world.steps_last_tick(),
        3,
        "a changed speed restarts the cycle"
    );
}

#[test]
fn speed_one_keeps_the_golden_fingerprint_after_a_round_trip_through_slow_motion() {
    let mut world = vanilla(build_golden_world(1));
    world.set_speed(0.5).expect("valid speed");
    world.set_speed(1.0).expect("valid speed");
    for _ in 0..GOLDEN_TICKS {
        world.tick();
    }
    assert_eq!(state_fingerprint(&world), EXPECTED_GOLDEN_FP);
}

#[test]
fn slow_motion_is_bit_identical_serial_and_multithreaded() {
    let run = |threads: usize| {
        let mut world = vanilla(build_golden_world(threads));
        world.set_speed(0.5).expect("valid speed");
        for _ in 0..40 {
            world.tick();
        }
        state_fingerprint(&world)
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn checkpoints_at_one_x_keep_their_bytes_and_slow_ones_carry_the_cycle() {
    let fresh = build_golden_world(1);
    let mut toggled = vanilla(build_golden_world(1));
    toggled.set_speed(0.25).expect("valid speed");
    toggled.set_speed(1.0).expect("valid speed");
    let bytes = |world: &World| {
        world
            .capture_checkpoint_state()
            .expect("capture")
            .encode()
            .expect("encode")
    };
    assert_eq!(
        bytes(&fresh),
        bytes(&toggled),
        "1x checkpoints are unchanged"
    );
    let mut slow = vanilla(build_golden_world(1));
    slow.set_speed(0.25).expect("valid speed");
    assert_eq!(
        slow.capture_checkpoint_state()
            .expect("capture")
            .extensions
            .len(),
        fresh
            .capture_checkpoint_state()
            .expect("capture")
            .extensions
            .len()
            + 1,
        "a slow world adds its slow-motion section"
    );
}

#[test]
fn slow_motion_resumes_bit_exactly_from_a_checkpoint_in_the_middle_of_its_cycle() {
    let mut reference = vanilla(build_golden_world(1));
    reference.set_speed(0.3).expect("valid speed");
    let mut chunked = vanilla(build_golden_world(1));
    chunked.set_speed(0.3).expect("valid speed");
    reference.tick();
    chunked.tick();
    // Warm-start contact impulses are transient across checkpoints (see the golden test).
    reference.forget_contact_impulses();
    let bytes = chunked
        .capture_checkpoint_state()
        .expect("capture")
        .encode()
        .expect("encode");
    let mut resumed = build_golden_world(1);
    resumed
        .restore_checkpoint_state(&SimSnapshot::decode(&bytes).expect("decode"))
        .expect("restore");
    assert_eq!(resumed.speed(), 0.3);
    assert_eq!(
        resumed.slow_motion(),
        SlowMotionMode::Vanilla,
        "the section brings the mode back"
    );
    let mut steps = Vec::new();
    for _ in 0..2 {
        reference.tick();
        resumed.tick();
        steps.push(resumed.steps_last_tick());
    }
    assert_eq!(steps, [3, 4], "the cycle goes on where it was");
    assert_eq!(state_fingerprint(&resumed), state_fingerprint(&reference));
    assert_eq!(
        resumed.simulated_time().to_bits(),
        reference.simulated_time().to_bits()
    );
}

#[test]
fn a_speed_within_1e_3_of_an_inverse_runs_that_many_steps_every_tick() {
    let mut world = vanilla(empty_world());
    world.set_speed(0.3333).expect("valid speed");
    for tick in 0..12 {
        world.tick();
        assert_eq!(world.steps_last_tick(), 3, "tick {tick}");
    }
    assert_eq!(world.speed(), 0.3333, "speed() keeps the value as set");
    // 0.3 is 0.033 away from 1/3: it keeps the game's 3, 3, 4 pattern.
    let mut world = vanilla(empty_world());
    world.set_speed(0.3).expect("valid speed");
    let steps: Vec<u32> = (0..3)
        .map(|_| {
            world.tick();
            world.steps_last_tick()
        })
        .collect();
    assert_eq!(steps, [3, 3, 4]);
}

/// One adult bibite alone in an empty world (no pellets, no spawner). Its brain never gets a turn (`brain_tps` far above the ticks
/// run), so it only spends what the per-step terms charge: the metabolism and the brain upkeep, `(metabolism + upkeep) * dt`.
fn lone_idle_bibite_world() -> World {
    let mut settings = SimSettings::game_defaults();
    settings.independents.virgin_spawn_rate = 0.0;
    settings.independents.brain_tps = 1_000_000;
    settings.sync_rates_from_independents();
    let mut world = World::new(settings, ScenarioData::empty(), 7).expect("empty world");
    let spawn = BibiteSpawn {
        pos: Vec2::new(0.0, 0.0),
        rot: 0.0,
        vel: Vec2::new(0.0, 0.0),
        ang_vel: 0.0,
        genome: Genome::starter(),
        meta: Default::default(),
        brain: Brain::starter(),
        vitals: SpawnVitals::Adult,
        energy: None,
        health: None,
    };
    let id = world.bibites.spawn(spawn).expect("spawn bibite");
    world.register_bibite(id);
    world
}

/// Energy, position and velocity of the lone bibite, as bits.
fn idle_bibite_state(world: &World) -> [u32; 4] {
    let (_, record, motion) = world
        .bibites
        .iter_with_motion()
        .next()
        .expect("the bibite lives");
    [
        record.body.energy.energy().to_bits(),
        motion.pos.x.to_bits(),
        motion.pos.y.to_bits(),
        motion.vel.y.to_bits(),
    ]
}

#[test]
fn slow_motion_steps_charge_the_bodies_and_the_physics_the_step_length() {
    // One tick at 30 TPS and speed 0.5 is two steps of 1/60 s, exactly what two ticks at 60 TPS and speed 1 are: the bodies' per-step
    // terms (energy, health, bites) and the physics step must see the same `dt`, so the bibite ends up bit for bit the same.
    // (Before SPEC-001 stage 3 they used `1 / sim_tps` whatever the step, so the slow run spent and moved twice as much.)
    for ticks in [1_u32, 5, 20] {
        let mut slow = vanilla(lone_idle_bibite_world());
        slow.set_speed(0.5).expect("valid speed");
        for _ in 0..ticks {
            slow.tick();
            assert_eq!(slow.steps_last_tick(), 2);
        }
        let mut fast = lone_idle_bibite_world();
        fast.set_sim_tps(60).expect("valid tps");
        for _ in 0..2 * ticks {
            fast.tick();
        }
        assert_eq!(
            idle_bibite_state(&slow),
            idle_bibite_state(&fast),
            "{ticks} ticks at 0.5x must equal {} ticks at 60 TPS",
            2 * ticks
        );
        assert_eq!(
            slow.settings.step_scale, 1.0,
            "the scale is a per-tick loan"
        );
    }
}

#[test]
fn slow_motion_defaults_to_constant_and_runs_one_full_step_at_any_speed() {
    let mut reference = empty_world();
    assert_eq!(reference.slow_motion(), SlowMotionMode::Constant);
    for _ in 0..30 {
        reference.tick();
    }
    for speed in [0.75_f32, 0.5, 0.3, 0.25, 0.1] {
        let mut world = empty_world();
        world.set_speed(speed).expect("valid speed");
        for tick in 0..30 {
            world.tick();
            assert_eq!(world.steps_last_tick(), 1, "speed {speed}, tick {tick}");
            assert_eq!(world.settings.step_scale, 1.0, "speed {speed}");
        }
        assert_eq!(world.clock.tick(), 30, "speed {speed}");
        assert_eq!(
            world.simulated_time().to_bits(),
            reference.simulated_time().to_bits(),
            "speed {speed}: every tick is one step of 1 / sim_tps"
        );
    }
}

#[test]
fn constant_slow_motion_keeps_the_golden_fingerprint_serial_and_multithreaded() {
    for threads in [1, 4] {
        let mut world = build_golden_world(threads);
        world.set_speed(0.3).expect("valid speed");
        for _ in 0..GOLDEN_TICKS {
            world.tick();
        }
        assert_eq!(
            state_fingerprint(&world),
            EXPECTED_GOLDEN_FP,
            "{threads} threads: the speed does not change what a tick does"
        );
    }
}

#[test]
fn a_new_mode_restarts_the_cycle_and_switching_is_repeatable() {
    let mut world = vanilla(empty_world());
    world.set_speed(0.3).expect("valid speed");
    world.tick(); // 3 steps, a tenth of a step left over
    world.set_slow_motion(SlowMotionMode::Vanilla);
    world.tick();
    assert_eq!(world.steps_last_tick(), 3, "the same mode keeps the cycle");
    world.set_slow_motion(SlowMotionMode::Constant);
    world.tick();
    assert_eq!(world.steps_last_tick(), 1, "constant runs one step");
    world.set_slow_motion(SlowMotionMode::Vanilla);
    let steps: Vec<u32> = (0..3)
        .map(|_| {
            world.tick();
            world.steps_last_tick()
        })
        .collect();
    assert_eq!(steps, [3, 3, 4], "a changed mode restarts the cycle");
    let run = || {
        let mut world = build_golden_world(1);
        world.set_speed(0.5).expect("valid speed");
        for (ticks, mode) in [
            (10, SlowMotionMode::Vanilla),
            (10, SlowMotionMode::Constant),
            (10, SlowMotionMode::Vanilla),
        ] {
            world.set_slow_motion(mode);
            for _ in 0..ticks {
                world.tick();
            }
        }
        state_fingerprint(&world)
    };
    assert_eq!(run(), run());
}

#[test]
fn constant_checkpoints_keep_their_bytes_and_vanilla_ones_bring_the_mode_back() {
    let bytes = |world: &World| {
        world
            .capture_checkpoint_state()
            .expect("capture")
            .encode()
            .expect("encode")
    };
    let fresh = build_golden_world(1);
    let mut constant = build_golden_world(1);
    constant.set_speed(0.25).expect("valid speed");
    assert_eq!(
        bytes(&fresh),
        bytes(&constant),
        "a constant world writes no slow-motion section, at any speed"
    );
    let mut slow = vanilla(build_golden_world(1));
    slow.set_speed(0.25).expect("valid speed");
    let mut resumed = build_golden_world(1);
    resumed
        .restore_checkpoint_state(&SimSnapshot::decode(&bytes(&slow)).expect("decode"))
        .expect("restore");
    assert_eq!(resumed.slow_motion(), SlowMotionMode::Vanilla);
    assert_eq!(resumed.speed(), 0.25);
    resumed.tick();
    assert_eq!(resumed.steps_last_tick(), 4);
}

#[test]
fn pellet_rotation_off_is_bit_identical_serial_and_multithreaded_with_pellets_created_during_the_run()
 {
    let run = |threads: usize| {
        let mut world = build_golden_world(threads);
        let mut settings = world.settings.clone();
        settings.scenario.pellet_rotation = false;
        world.apply_settings(settings).expect("valid settings");
        for tick in 0..60_u32 {
            if tick % 6 == 0 {
                let angle = tick as f32;
                let mut spawn = PelletSpawn::new(
                    MaterialKind::Plant,
                    18.0,
                    Vec2::new(angle.cos() * 30.0, angle.sin() * 30.0),
                );
                spawn.angular_velocity = 2.0;
                let _ = world.spawn_pellet(spawn);
            }
            world.tick();
        }
        state_fingerprint(&world)
    };
    assert_eq!(run(1), run(4));
}
