//! The synthetic worlds of SPEC-077's safety net (T1, T2 and T7), built with the public API only. `bibites-core` pins how they evolve and
//! `bibites-io` pins what their saves hold, so both suites include this file.
//!
//! Every world says in [`Seen`] what it is for, and [`run`] fails when that did not happen: a pinned number of a world where nothing
//! touches anything would guard nothing.

use bibites_core::body::{BibiteSpawn, bibite_id_from_tag, pellet_id_from_tag};
use bibites_core::brain::{ALL_OUTPUTS, Brain, Output};
use bibites_core::genome::{Genome, GenomeMeta};
use bibites_core::ids::BibiteId;
use bibites_core::math::Vec2;
use bibites_core::pellet::{MaterialKind, PelletSpawn};
use bibites_core::settings::SimSettings;
use bibites_core::sim::ParallelGates;
use bibites_core::world::{ScenarioData, World};

/// What happened in a world while it ran (the most of it seen after any tick, or the total).
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    pub pellets_asleep: usize,
    pub pellets_moving: usize,
    /// Resting pellets that a body of the step reached.
    pub pellets_promoted: u64,
    pub eggs: usize,
    /// Most eggs in motion after a tick.
    pub eggs_moving: usize,
    pub corpses: usize,
    pub corpses_left_out: u64,
    pub pellets_held: usize,
    pub bibites_held: usize,
    pub births: u64,
    pub deaths: u64,
    /// Contacts of bibites with pellets.
    pub pellet_contacts: usize,
    /// Pellets of [`GIANT`] or more.
    pub giants: usize,
    /// Pellets gone (a merge is the only way in the world that asks for it).
    pub pellets_gone: usize,
    /// Bibites that came out at the other side of the world.
    pub wraps: usize,
}

/// One world of the safety net.
#[derive(Clone, Copy)]
pub struct Case {
    pub name: &'static str,
    pub ticks: u64,
    build: fn() -> World,
    /// Called before every tick with its number.
    drive: fn(&mut World, u64),
    /// Whether the run had what the world is for.
    holds: fn(&Seen) -> bool,
}

pub const CASES: [Case; 9] = [
    Case {
        name: "resting_and_moving_pellets",
        ticks: 90,
        build: resting_and_moving_pellets,
        drive: |_, _| {},
        holds: |seen| {
            seen.pellets_asleep > 100 && seen.pellets_moving > 20 && seen.pellets_promoted > 0
        },
    },
    Case {
        name: "eggs",
        ticks: 60,
        build: eggs,
        drive: |_, _| {},
        holds: |seen| seen.eggs > 20 && seen.eggs_moving > 5,
    },
    Case {
        name: "corpses",
        ticks: 90,
        build: corpses,
        drive: lay_to_rest,
        holds: |seen| seen.corpses > 30 && seen.corpses_left_out > 0,
    },
    Case {
        name: "grabs",
        ticks: 60,
        build: grabs,
        drive: let_go,
        holds: |seen| seen.pellets_held > 5 && seen.bibites_held > 5,
    },
    Case {
        name: "giant_pellets",
        ticks: 60,
        build: giant_pellets,
        drive: |_, _| {},
        holds: |seen| seen.giants >= 3 && seen.pellet_contacts > 5,
    },
    Case {
        name: "births_and_deaths",
        ticks: 90,
        build: births_and_deaths,
        drive: hatch_and_kill,
        holds: |seen| seen.births > 10 && seen.deaths > 10,
    },
    Case {
        name: "pellet_merges",
        ticks: 60,
        build: pellet_merges,
        drive: |_, _| {},
        holds: |seen| seen.pellets_gone > 20,
    },
    Case {
        name: "world_wrapping",
        ticks: 60,
        build: world_wrapping,
        drive: |_, _| {},
        holds: |seen| seen.wraps > 5,
    },
    Case {
        name: "everything",
        ticks: 90,
        build: everything,
        drive: |world, tick| {
            let_go(world, tick);
            lay_to_rest(world, tick);
            hatch_and_kill(world, tick);
        },
        holds: |seen| {
            seen.pellets_asleep > 0
                && seen.eggs > 0
                && seen.corpses_left_out > 0
                && seen.pellets_held > 0
                && seen.bibites_held > 0
                && seen.births > 0
                && seen.deaths > 0
                && seen.giants > 0
                && seen.pellets_gone > 0
                && seen.wraps > 0
        },
    },
];

/// The world of `case` before its first tick. With more than one thread every stage that can use the pool does.
/// Its physics is cut into `regions` regions (0: as the threads and the work ask).
fn build_in_regions(case: &Case, threads: usize, regions: usize) -> World {
    let mut world = (case.build)();
    world.set_parallel_gates(ParallelGates {
        regions,
        ..ParallelGates::EAGER
    });
    world.set_threads(threads);
    world
}

/// Runs `case` to its end and checks that what it is for happened.
pub fn run(case: &Case, threads: usize) -> World {
    run_in_regions(case, threads, 0)
}

/// [`run`], its physics cut into `regions` regions.
pub fn run_in_regions(case: &Case, threads: usize, regions: usize) -> World {
    let mut world = build_in_regions(case, threads, regions);
    let mut seen = Seen::default();
    for tick in 0..case.ticks {
        (case.drive)(&mut world, tick);
        let pellets = world.pellets.len();
        let before: Vec<(BibiteId, Vec2)> = world
            .bibites
            .iter_with_motion()
            .map(|(id, _, motion)| (id, motion.pos))
            .collect();
        world.tick();
        look(&world, pellets, &before, &mut seen);
    }
    seen.pellets_promoted = world.pellet_sleep_stats().promoted;
    seen.corpses_left_out = world.corpse_bridge_stats().skipped;
    seen.births = world.stats().births_total;
    seen.deaths = world.stats().deaths_total;
    assert!(
        (case.holds)(&seen),
        "{}: the world does not do what it is for: {seen:?}",
        case.name
    );
    world
}

fn look(world: &World, pellets_before: usize, before: &[(BibiteId, Vec2)], seen: &mut Seen) {
    let moves = |speed: Vec2| speed.length() > 0.01;
    seen.pellets_asleep = seen.pellets_asleep.max(world.pellet_sleep_stats().asleep);
    let (mut moving, mut giants) = (0, 0);
    for id in world.pellets.ids() {
        moving += usize::from(world.pellets.velocity(id).is_some_and(moves));
        giants += usize::from(
            world
                .pellets
                .get(id)
                .is_some_and(|view| view.amount >= GIANT),
        );
    }
    seen.pellets_moving = seen.pellets_moving.max(moving);
    seen.giants = seen.giants.max(giants);
    seen.pellets_gone += pellets_before.saturating_sub(world.pellets.len());
    seen.eggs = seen.eggs.max(world.eggs.len());
    let eggs_moving = world
        .eggs
        .ids()
        .filter(|id| world.eggs.get(*id).is_some_and(|egg| moves(egg.vel)))
        .count();
    seen.eggs_moving = seen.eggs_moving.max(eggs_moving);
    let (mut corpses, mut pellets_held, mut bibites_held, mut contacts) = (0, 0, 0, 0);
    for (_, record) in world.bibites.iter() {
        corpses += usize::from(record.is_corpse);
        contacts += usize::from(record.last_contact_pellet);
        for &tag in &record.held_targets[..usize::from(record.n_held_targets)] {
            pellets_held += usize::from(pellet_id_from_tag(tag).is_some());
            bibites_held += usize::from(bibite_id_from_tag(tag).is_some());
        }
    }
    seen.corpses = seen.corpses.max(corpses);
    seen.pellets_held = seen.pellets_held.max(pellets_held);
    seen.bibites_held = seen.bibites_held.max(bibites_held);
    seen.pellet_contacts = seen.pellet_contacts.max(contacts);
    seen.wraps += before
        .iter()
        .filter(|(id, from)| {
            world
                .bibites
                .motion(*id)
                .is_some_and(|motion| (motion.pos - *from).length() > 500.0)
        })
        .count();
}

// ---- Building blocks.

/// Amount of a giant pellet: some 280 units across, dozens of bibites wide.
const GIANT: f32 = 50_000.0;

/// A number in `0..1` that depends on `index` and `salt` only (the worlds do not share the simulation's generator).
fn spread(index: usize, salt: u64) -> f32 {
    let hash = (index as u64 + 1)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(salt.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    let hash = (hash ^ (hash >> 31)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((hash >> 40) as f32) / ((1u64 << 24) as f32)
}

/// A place in a square of side `side` around `center`.
fn place(index: usize, salt: u64, center: Vec2, side: f32) -> Vec2 {
    center
        + Vec2::new(
            (spread(index, salt) - 0.5) * side,
            (spread(index, salt + 1) - 0.5) * side,
        )
}

/// Game defaults without the spawner. `brains` off leaves the outputs as the world sets them by hand.
fn settings(brains: bool) -> SimSettings {
    let mut settings = SimSettings::game_defaults();
    settings.independents.virgin_spawn_rate = 0.0;
    settings.independents.limit_bibite_birth = false;
    if !brains {
        settings.independents.brain_tps = 1_000_000;
        settings.sync_rates_from_independents();
    }
    settings
}

fn empty(settings: SimSettings, seed: u64) -> World {
    World::new(settings, ScenarioData::empty(), seed).expect("world")
}

fn add_bibites(
    world: &mut World,
    count: usize,
    salt: u64,
    center: Vec2,
    side: f32,
) -> Vec<BibiteId> {
    (0..count)
        .map(|index| {
            let mut spawn =
                BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
            spawn.vitals = bibites_core::body::SpawnVitals::Adult;
            spawn.pos = place(index, salt, center, side);
            spawn.rot = spread(index, salt + 2) * std::f32::consts::TAU;
            spawn.vel = Vec2::new(
                (spread(index, salt + 3) - 0.5) * 20.0,
                (spread(index, salt + 4) - 0.5) * 20.0,
            );
            let id = world.bibites.spawn(spawn).expect("bibite");
            world.register_bibite(id);
            id
        })
        .collect()
}

/// Plant and meat pellets; one in three moves and turns.
fn add_pellets(world: &mut World, count: usize, salt: u64, center: Vec2, side: f32) {
    for index in 0..count {
        let kind = if index % 5 == 0 {
            MaterialKind::Meat
        } else {
            MaterialKind::Plant
        };
        let mut spawn = PelletSpawn::new(
            kind,
            6.0 + 24.0 * spread(index, salt + 2),
            place(index, salt, center, side),
        );
        if index % 3 == 0 {
            spawn.velocity = Vec2::new(
                (spread(index, salt + 3) - 0.5) * 60.0,
                (spread(index, salt + 4) - 0.5) * 60.0,
            );
            spawn.angular_velocity = (spread(index, salt + 5) - 0.5) * 4.0;
        }
        world.spawn_pellet(spawn).expect("pellet");
    }
}

fn add_giants(world: &mut World, count: usize, center: Vec2) {
    for index in 0..count {
        let mut spawn = PelletSpawn::new(
            MaterialKind::Plant,
            GIANT * (1.0 + index as f32 * 0.5),
            center + Vec2::new(index as f32 * 330.0, 0.0),
        );
        spawn.velocity = Vec2::new(-6.0, 2.0);
        spawn.angular_velocity = 0.2;
        world.spawn_pellet(spawn).expect("giant pellet");
    }
}

/// Sets the brain outputs of `id`: the ones named, and zero for the rest.
fn set_outputs(world: &mut World, id: BibiteId, wanted: &[(Output, f32)]) {
    let record = world.bibites.get_mut(id).expect("record");
    for output in ALL_OUTPUTS {
        let value = wanted
            .iter()
            .find(|(named, _)| *named == output)
            .map_or(0.0, |(_, value)| *value);
        record.brain.set_output_value(output, value);
    }
}

fn set_to_lay(world: &mut World, id: BibiteId) {
    set_outputs(
        world,
        id,
        &[(Output::Want2Lay, 1.0), (Output::EggProduction, 1.0)],
    );
    let record = world.bibites.get_mut(id).expect("record");
    record.egg_layer.is_mature = true;
    record.egg_layer.capacity = record.egg_layer.capacity.max(2);
    record.egg_layer.progress = record.egg_layer.progress.max(1.5);
}

fn set_to_grab(world: &mut World, ids: &[BibiteId]) {
    for (index, &id) in ids.iter().enumerate() {
        set_outputs(
            world,
            id,
            &[
                (Output::Grab, if index % 4 == 3 { 0.0 } else { 1.0 }),
                (Output::Accelerate, if index % 2 == 0 { 0.6 } else { 0.0 }),
                (Output::Rotate, spread(index, 90) - 0.5),
            ],
        );
    }
}

// ---- The worlds.

fn resting_and_moving_pellets() -> World {
    let mut world = empty(settings(true), 0x77_01);
    add_pellets(&mut world, 500, 10, Vec2::ZERO, 900.0);
    add_bibites(&mut world, 60, 20, Vec2::ZERO, 700.0);
    world
}

fn eggs() -> World {
    let mut world = empty(settings(false), 0x77_02);
    for (index, id) in add_bibites(&mut world, 90, 30, Vec2::ZERO, 220.0)
        .into_iter()
        .enumerate()
    {
        if index % 2 == 0 {
            set_to_lay(&mut world, id);
        } else {
            set_outputs(&mut world, id, &[(Output::Accelerate, 1.0)]);
        }
    }
    add_pellets(&mut world, 40, 40, Vec2::ZERO, 220.0);
    world
}

fn corpses() -> World {
    let mut world = empty(settings(true), 0x77_03);
    let ids = add_bibites(&mut world, 150, 50, Vec2::ZERO, 600.0);
    add_pellets(&mut world, 80, 60, Vec2::ZERO, 600.0);
    for id in ids.into_iter().step_by(2) {
        assert!(world.kill_bibite(id));
    }
    world
}

fn grabs() -> World {
    let mut world = empty(settings(false), 0x77_04);
    let ids = add_bibites(&mut world, 120, 70, Vec2::ZERO, 260.0);
    add_pellets(&mut world, 160, 80, Vec2::ZERO, 260.0);
    set_to_grab(&mut world, &ids);
    world
}

fn giant_pellets() -> World {
    let mut world = empty(settings(true), 0x77_05);
    add_giants(&mut world, 3, Vec2::new(-330.0, 0.0));
    add_bibites(&mut world, 100, 100, Vec2::ZERO, 900.0);
    add_pellets(&mut world, 120, 110, Vec2::ZERO, 900.0);
    world
}

fn births_and_deaths() -> World {
    let mut world = empty(settings(false), 0x77_06);
    let ids = add_bibites(&mut world, 100, 120, Vec2::ZERO, 400.0);
    for id in ids.into_iter().step_by(2) {
        set_to_lay(&mut world, id);
    }
    add_pellets(&mut world, 60, 130, Vec2::ZERO, 400.0);
    world
}

fn pellet_merges() -> World {
    let mut settings = settings(true);
    settings.scenario.pellet_merge = true;
    let mut world = empty(settings, 0x77_07);
    add_pellets(&mut world, 300, 140, Vec2::ZERO, 260.0);
    add_bibites(&mut world, 20, 150, Vec2::new(600.0, 0.0), 200.0);
    world
}

/// Distance from the centre at which a body of a world of half-size `HALF` comes out at the other side.
const HALF: f32 = 400.0;
const WRAP_AT: f32 = HALF * 1.5 + 1000.0;

/// Twenty bibites on a ring just inside the limit, on their way out.
fn add_leavers(world: &mut World) {
    let ids = add_bibites(world, 20, 160, Vec2::ZERO, 10.0);
    for (index, id) in ids.into_iter().enumerate() {
        let angle = index as f32 * std::f32::consts::TAU / 20.0;
        let out = Vec2::new(angle.cos(), angle.sin());
        let motion = world.bibites.motion_mut(id).expect("record");
        motion.pos = out * (WRAP_AT - 5.0 + index as f32);
        motion.vel = out * 120.0;
        world.register_bibite(id);
    }
}

fn world_wrapping() -> World {
    let mut settings = settings(true);
    settings.independents.simulation_size = HALF;
    let mut world = empty(settings, 0x77_08);
    add_leavers(&mut world);
    // Where some of them come out.
    add_pellets(&mut world, 100, 170, Vec2::new(-WRAP_AT, 0.0), 200.0);
    add_bibites(&mut world, 40, 180, Vec2::ZERO, 300.0);
    world
}

fn everything() -> World {
    let mut settings = settings(false);
    settings.independents.simulation_size = HALF;
    settings.scenario.pellet_merge = true;
    let mut world = empty(settings, 0x77_09);
    add_giants(&mut world, 2, Vec2::new(-150.0, 260.0));
    let layers = add_bibites(&mut world, 60, 190, Vec2::new(0.0, -60.0), 260.0);
    for id in layers {
        set_to_lay(&mut world, id);
    }
    let grabbers = add_bibites(&mut world, 90, 200, Vec2::new(200.0, -60.0), 220.0);
    set_to_grab(&mut world, &grabbers);
    add_leavers(&mut world);
    add_pellets(&mut world, 260, 210, Vec2::new(80.0, -40.0), 520.0);
    world
}

// ---- What is done to some worlds as they run.

/// Every twenty ticks a third of the holders lets go, and grabs again five ticks later.
fn let_go(world: &mut World, tick: u64) {
    let grab = match tick % 20 {
        10 => 0.0,
        15 => 1.0,
        _ => return,
    };
    let ids: Vec<BibiteId> = world.bibites.ids().collect();
    for id in ids.into_iter().skip(1).step_by(3) {
        let record = world.bibites.get_mut(id).expect("record");
        if record.is_corpse || record.egg_layer.is_mature {
            continue;
        }
        record.brain.set_output_value(Output::Grab, grab);
    }
}

/// Two corpses in three stop every thirty ticks (one that slides takes a thousand ticks to rest by itself); the others slide on.
fn lay_to_rest(world: &mut World, tick: u64) {
    if tick % 30 != 12 {
        return;
    }
    let ids: Vec<BibiteId> = world.bibites.ids().collect();
    for (index, id) in ids.into_iter().enumerate() {
        let (record, motion) = world.bibites.get_with_motion_mut(id).expect("record");
        if record.is_corpse && index % 3 != 0 {
            motion.vel = Vec2::ZERO;
            motion.ang_vel = 0.0;
        }
    }
}

/// Every ten ticks half of the eggs reach the end of their incubation, and some bibites die.
fn hatch_and_kill(world: &mut World, tick: u64) {
    if tick % 10 != 9 {
        return;
    }
    let eggs: Vec<_> = world.eggs.ids().collect();
    for id in eggs.into_iter().step_by(2) {
        let egg = world.eggs.get_mut(id).expect("egg");
        egg.hatch.hatch_progress = egg.hatch.hatch_time;
        egg.hatch.energy = egg.hatch.energy.max(egg.hatch.total_required_energy * 2.0);
    }
    let ids: Vec<BibiteId> = world
        .bibites
        .iter_with_motion()
        .filter(|(_, record, motion)| !record.is_corpse && motion.pos.length() < HALF * 2.0)
        .map(|(id, ..)| id)
        .collect();
    for id in ids.into_iter().step_by(17) {
        let _ = world.kill_bibite(id);
    }
}
