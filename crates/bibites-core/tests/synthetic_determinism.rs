//! Deterministic golden-fingerprint and checkpoint/resume regression tests
//! for `bibites-core` in CI (zero external files or `testdata/` required).

use bibites_core::body::{BibiteSpawn, SpawnVitals};
use bibites_core::brain::Brain;
use bibites_core::genome::Genome;
use bibites_core::math::Vec2;
use bibites_core::pellet::{MaterialKind, PelletSpawn};
use bibites_core::settings::SimSettings;
use bibites_core::sim::{SimSnapshot, state_fingerprint};
use bibites_core::world::{ScenarioData, World};

const GOLDEN_SEED: u64 = 0x51A7_C100_2026_u64;
const GOLDEN_TICKS: u64 = 120;
const EXPECTED_GOLDEN_FP: u64 = 16_669_489_463_609_345_664;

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
