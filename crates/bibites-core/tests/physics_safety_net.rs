//! SPEC-077 T1 and T7: how the worlds of `physics_worlds` evolve, fixed on the engine as it was before the spec changed where the physics
//! keeps its data. A change that moves one of these numbers is wrong; the numbers are never pinned again to fit it.

mod physics_worlds;

use bibites_core::sim::{PhysicsWork, state_fingerprint};
use bibites_core::world::World;
use physics_worlds::{CASES, run, run_in_regions};

/// [`state_fingerprint`] of each world at its end.
const PINNED: [(&str, u64); CASES.len()] = [
    ("resting_and_moving_pellets", 1_962_984_634_384_665_055),
    ("eggs", 12_695_455_805_033_124_734),
    ("corpses", 7_235_388_963_025_440_023),
    ("grabs", 7_703_840_552_349_609_632),
    ("giant_pellets", 12_229_234_104_406_663_943),
    ("births_and_deaths", 13_541_963_946_268_126_349),
    ("pellet_merges", 9_298_878_732_378_197_883),
    ("world_wrapping", 66_374_263_610_943_020),
    ("everything", 6_150_098_803_046_298_197),
];

/// Most hand-offs to the pool of a step when every stage uses it, on average (11.2 in the busiest world, `everything`).
const HAND_OFFS_PER_STEP: u64 = 12;

/// Most physics bodies each world may ask for in its whole run: those that a candidate pair or a weld names, the resting corpses and the eggs.
const MADE_BODIES: [u64; CASES.len()] = [
    3_212, 8_459, 7_450, 12_953, 5_904, 10_899, 2_622, 1_823, 22_455,
];

/// Most searches for the neighbours of a body in each world's whole run (a search for every body in every step is what it was before).
const NEIGHBOUR_LISTS: [u64; CASES.len()] = [979, 594, 703, 856, 665, 795, 477, 416, 1_508];

/// The whole state, rotations, eggs, holds and random generator included, as bytes.
fn checkpoint(world: &World) -> Vec<u8> {
    world
        .capture_checkpoint_state()
        .expect("checkpoint")
        .encode()
        .expect("encoded checkpoint")
}

#[test]
fn the_worlds_of_the_safety_net_keep_their_fingerprints_serial_and_pooled() {
    let mut wrong = Vec::new();
    for (case, (name, pinned)) in CASES.iter().zip(PINNED) {
        assert_eq!(case.name, name);
        let serial = run(case, 1);
        let pooled = run(case, 4);
        assert!(
            checkpoint(&serial) == checkpoint(&pooled),
            "{name}: 4 threads differ from 1"
        );
        let found = state_fingerprint(&serial);
        if found != pinned {
            wrong.push((name, found));
        }
    }
    assert!(wrong.is_empty(), "moved fingerprints: {wrong:#?}");
}

/// T4: how the bodies are shared out among regions, and who works on them, changes nothing.
#[test]
fn the_worlds_are_the_same_however_many_regions_and_threads() {
    for case in &CASES {
        let whole = run(case, 1);
        assert_eq!(whole.physics_work().region_bodies, 0, "{}", case.name);
        let whole = checkpoint(&whole);
        for regions in [1, 2, 3, 7, 64] {
            for threads in [1, 4, 8] {
                let world = run_in_regions(case, threads, regions);
                let work = world.physics_work();
                assert!(work.region_bodies > 0, "{}: no regions", case.name);
                assert!(
                    checkpoint(&world) == whole,
                    "{}: {regions} regions on {threads} threads differ from the whole world",
                    case.name
                );
            }
        }
    }
}

/// T7: how much work a step may be, not how long it takes. The bounds are what the engine did before the spec; its stages lower them as
/// they remove copies and hand-offs, and nothing raises them.
#[test]
fn a_physics_step_copies_and_hands_off_no_more_than_before() {
    for ((case, most_made), most_lists) in CASES.iter().zip(MADE_BODIES).zip(NEIGHBOUR_LISTS) {
        let name = case.name;
        let serial = run(case, 1);
        let pooled = run(case, 4);
        let (work, shared) = (serial.physics_work(), pooled.physics_work());
        assert_eq!(work.steps, case.ticks, "{name}: one step per tick");
        assert!(work.bodies > 0, "{name}: {work:?}");
        assert_eq!(work.hand_offs, 0, "{name}: one thread uses no pool");
        assert_eq!(
            (work.bodies, work.bibites, work.free),
            (shared.bodies, shared.bibites, shared.free),
            "{name}: the threads change who works, not how much"
        );
        assert_eq!(
            (work.copies, work.neighbour_lists),
            (shared.copies, shared.neighbour_lists),
            "{name}: the threads change who works, not how much"
        );
        assert!(
            work.bodies - work.free <= most_made,
            "{name}: {} bodies made, {most_made} at most",
            work.bodies - work.free
        );
        assert!(
            work.neighbour_lists <= most_lists,
            "{name}: {work:?}, {most_lists} searches at most"
        );
        // Three copies on the way in and one on the way out for a pellet or an egg, one less for a bibite (its motion has one owner, D5),
        // three less for whatever touches nothing (it is not made, D6), and three more for the bodies in an island.
        let island_bodies = serial.load_stats().island_bodies;
        assert!(island_bodies > 0, "{name}: nothing touched anything");
        assert!(
            work.copies <= 4 * work.bodies - work.bibites - 3 * work.free + 3 * island_bodies,
            "{name}: {work:?}, {island_bodies} bodies in islands"
        );
        // Only what a pair or a weld names goes to a region, and only for the pool.
        assert_eq!(work.region_bodies, 0, "{name}: {work:?}");
        assert!(
            shared.region_bodies <= shared.bodies - shared.free,
            "{name}: {shared:?}"
        );
        assert!(shared.hand_offs > 0, "{name}: the pool was never used");
        assert!(
            shared.hand_offs <= HAND_OFFS_PER_STEP * shared.steps,
            "{name}: {shared:?}"
        );
    }
}

/// The counters start again with the phase timings, so that a benchmark reads its measured ticks only.
#[test]
fn the_physics_work_is_reset_with_the_phase_timings() {
    let mut world = run(&CASES[0], 1);
    assert_ne!(world.physics_work(), PhysicsWork::default());
    world.reset_phase_timings();
    assert_eq!(world.physics_work(), PhysicsWork::default());
    world.tick();
    assert_eq!(world.physics_work().steps, 1);
}
