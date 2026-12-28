//! SPEC-067: the viewer's saves and loads hold no corpse, only the meat each one was going to leave (deviation D34).

use super::*;
use bibites_core::body::{EggSpawn, bibite_tag};
use bibites_core::organs::StomachMaterial;
use bibites_core::pellet::MaterialKind;
use bibites_core::sim::state_fingerprint;
use bibites_core::world::PelletRecord;
use bibites_io::storage::{SaveBrowser, StoragePaths};
use bibites_io::{load_world_contents, save_world_contents};

const LIVING: usize = 2;
const CORPSES: usize = 3;

/// A viewer over 2 living bibites, 1 egg and 3 corpses: the first corpse has plant and meat in its stomach and some fat, the second is plain and the
/// third has too little energy left for a pellet. The first living bibite holds the first corpse and is a child of the second one, whose parent is a
/// corpse; the egg is a child of the first one.
fn app_with_corpses(tag: &str) -> (App, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "rustibites-corpse-saves-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let loaded = LoadedWorld::load(None, 9_067, LIVING + CORPSES, 1).expect("starter world");
    let mut app = App::new(loaded, Vec2::new(800.0, 600.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.user_settings_path = Some(dir.join("settings.json"));
    app.world.settings.scenario.corpses_enabled = true;
    let ids: Vec<_> = app.world.bibites.iter().map(|(id, _)| id).collect();
    let parent = app.world.bibites.get(ids[0]).expect("parent").clone();
    let mut egg_meta = parent.meta.clone();
    egg_meta.parent1 = Some(ids[CORPSES]);
    app.world.eggs.spawn(EggSpawn {
        pos: Vec2::new(5.0, 6.0),
        vel: Vec2::ZERO,
        rot: 0.0,
        ang_vel: 0.0,
        genome: parent.genome.clone(),
        meta: egg_meta,
        brain: parent.brain.clone(),
        energy: 50.0,
        hatch_time: 100.0,
        total_required_energy: 100.0,
        birth_orientation: Vec2::Y,
    });
    // The corpses come first in the store, so that the positions of the living move when they go.
    for id in &ids[..CORPSES] {
        assert!(app.world.kill_bibite(*id));
    }
    app.world.step_death_resolution();
    let full = app.world.bibites.get_mut(ids[0]).expect("corpse");
    full.stomach.restore_contents(&[
        (StomachMaterial::Plant, 9.0, 2.0),
        (StomachMaterial::Meat, 7.0, 3.0),
    ]);
    full.fat.amount = 2.0;
    let small = app.world.bibites.get_mut(ids[2]).expect("corpse");
    small.stomach.restore_contents(&[]);
    small.fat.amount = 0.0;
    small.body.corpse_energy_offset += small.body.total_energy(0.0) - 0.01;
    let holder = app.world.bibites.get_mut(ids[CORPSES]).expect("living");
    holder.held_targets[0] = bibite_tag(ids[0]);
    holder.n_held_targets = 1;
    holder.meta.parent1 = Some(ids[CORPSES + 1]);
    let other = app.world.bibites.get_mut(ids[CORPSES + 1]).expect("living");
    other.meta.parent1 = Some(ids[1]);
    (app, dir)
}

fn corpse_ids(app: &App) -> Vec<BibiteId> {
    app.world
        .bibites
        .iter()
        .filter(|(_, record)| record.body.dead)
        .map(|(id, _)| id)
        .collect()
}

/// The pellets the corpses of the world leave when they burst, by the engine's own burst.
fn burst_pellets(app: &mut App) -> Vec<PelletRecord> {
    let before = app.world.to_contents().pellets.len();
    let settings = app.world.settings.clone();
    let mut rng = bibites_core::rng::Rng::from_seed(1);
    for id in corpse_ids(app) {
        assert!(
            app.world
                .bibites
                .explode_corpse(id, &mut app.world.pellets, &mut rng, &settings)
        );
    }
    app.world.to_contents().pellets.split_off(before)
}

fn assert_same_amounts(actual: &[PelletRecord], expected: &[PelletRecord]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?}\n{expected:?}");
    for (a, b) in actual.iter().zip(expected) {
        assert_eq!(a.material, b.material);
        assert!(
            (a.amount - b.amount).abs() <= b.amount * 1e-4,
            "{} instead of {}",
            a.amount,
            b.amount
        );
    }
}

/// Test A (D1) and C (D3): the file holds the living, the egg and the meat of the corpses; the world in memory does not change.
#[test]
fn a_save_holds_the_meat_of_the_corpses_and_the_running_world_keeps_them() {
    let (mut app, dir) = app_with_corpses("save");
    let pellets_before = app.world.to_contents().pellets;
    let fingerprint = state_fingerprint(&app.world);
    let corpse_places: Vec<Vec2> = corpse_ids(&app)
        .iter()
        .map(|id| app.world.bibites.motion(*id).expect("corpse").pos)
        .collect();

    app.save_as_to("named");
    app.save_world(true);
    let contents = app.world.to_contents();
    let schedule = bibites_io::storage::AutosaveSchedule::from_preferences(&app.prefs);
    let auto = SaveBrowser::new(app.storage.clone())
        .autosave_file("20261226120000", &contents, schedule)
        .expect("autosave");

    assert_eq!(state_fingerprint(&app.world), fingerprint);
    assert_eq!(
        corpse_ids(&app).len(),
        CORPSES,
        "the world keeps its corpses"
    );
    let expected = burst_pellets(&mut app);
    // Meat, plant and meat of the first corpse, meat of the second, nothing of the third.
    assert_eq!(expected.len(), 4, "{expected:?}");

    let saves = app.storage.saves_dir();
    for path in [saves.join("named.zip"), saves.join("quick.zip"), auto] {
        let file = load_world_contents(&path, None).expect("saved file");
        assert_eq!(file.bibites.len(), LIVING, "{}", path.display());
        assert!(file.bibites.iter().all(|bibite| !bibite.dead));
        assert_eq!(file.eggs.len(), 1);
        // The parents are places in the list without the corpses, and a corpse is no parent.
        assert_eq!(file.bibite_parents, [[Some(1), None], [None, None]]);
        assert_eq!(file.egg_parents, [[Some(0), None]]);
        let meat = &file.pellets[pellets_before.len()..];
        assert_same_amounts(meat, &expected);
        // At the corpse's place, without jitter.
        for (pellet, place) in meat.iter().zip([
            corpse_places[0],
            corpse_places[0],
            corpse_places[0],
            corpse_places[1],
        ]) {
            assert!((pellet.pos - place).length() < 1e-3, "{pellet:?} {place:?}");
            assert!(!pellet.held);
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Test B (D2) and F: a file with corpses opens without them, whatever way it is opened, and the living are untouched.
#[test]
fn a_file_with_corpses_opens_without_them() {
    let (mut app, dir) = app_with_corpses("load");
    let contents = app.world.to_contents();
    let living: Vec<_> = contents
        .bibites
        .iter()
        .filter(|bibite| !bibite.dead)
        .map(|bibite| (bibite.pos, bibite.energy, bibite.health))
        .collect();
    let saves = app.storage.saves_dir();
    std::fs::create_dir_all(&saves).expect("folder");
    // The raw writer keeps the corpses, as the original game and older builds do.
    let path = saves.join("quick.zip");
    save_world_contents(&path, &contents).expect("save with corpses");
    let file = std::fs::read(&path).expect("file");
    let expected = burst_pellets(&mut app);

    let check = |world: &World| {
        assert_eq!(world.bibites.len(), LIVING);
        let mut found = Vec::new();
        for (_, record, motion) in world.bibites.iter_with_motion() {
            assert!(!record.body.dead && !record.is_corpse);
            assert_eq!(record.n_held_targets, 0, "the link to the corpse is gone");
            found.push((
                motion.pos,
                record.body.energy.amount,
                record.body.health.amount,
            ));
        }
        assert_eq!(found, living);
        assert_eq!(world.eggs.len(), 1);
        assert_same_amounts(
            &world.to_contents().pellets[contents.pellets.len()..],
            &expected,
        );
    };
    app.selected = app.world.bibites.ids().next();
    assert!(app.load_save_path(&path), "{}", app.last_action);
    check(&app.world);
    assert!(app.selected.is_none());
    app.load_quick_save();
    check(&app.world);
    check(&LoadedWorld::load(Some(&path), 3, 0, 1).expect("load").world);
    assert_eq!(
        std::fs::read(&path).expect("file"),
        file,
        "an existing file is never rewritten"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// Test C (D3): nothing but what is under the minimum pellet size is lost.
#[test]
fn the_conversion_keeps_the_energy_of_the_corpses() {
    let (mut app, dir) = app_with_corpses("energy");
    let settings = app.world.settings.clone();
    let (plant, meat) = (
        settings.materials.plant.energy_density,
        settings.materials.meat.energy_density,
    );
    let ids = corpse_ids(&app);
    let energy_of = |id: BibiteId| {
        let record = app.world.bibites.get(id).expect("corpse");
        let body = record.body.total_energy(
            record.egg_layer.progress * record.egg_layer.egg_energy
                + record.fat.amount * settings.materials.fat.energy_density,
        );
        let stomach: f32 = record
            .stomach
            .contents()
            .map(|content| {
                content.amount
                    * match content.material {
                        StomachMaterial::Plant => plant,
                        StomachMaterial::Meat => meat,
                    }
            })
            .sum();
        body + stomach
    };
    let expected = energy_of(ids[0]) + energy_of(ids[1]);
    let lost = energy_of(ids[2]);
    assert!(lost > 0.0 && lost < meat * settings.scenario.min_pellet_size);
    let before = app.world.to_contents().pellets.len();
    app.save_as_to("energy");
    let file = load_world_contents(app.storage.saves_dir().join("energy.zip"), None).expect("file");
    let kept: f32 = file.pellets[before..]
        .iter()
        .map(|pellet| {
            pellet.amount
                * if pellet.material == MaterialKind::Plant {
                    plant
                } else {
                    meat
                }
        })
        .sum();
    assert!(
        (kept - expected).abs() <= expected * 1e-4,
        "{kept} {expected}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// Test E: saving, loading and saving again gives the same bibites and pellets.
#[test]
fn saving_a_loaded_save_gives_the_same_bibites_and_pellets() {
    let (mut app, dir) = app_with_corpses("again");
    app.save_as_to("first");
    let first = app.storage.saves_dir().join("first.zip");
    assert!(app.load_save_path(&first), "{}", app.last_action);
    app.save_as_to("second");
    let one = load_world_contents(&first, None).expect("first");
    let two =
        load_world_contents(app.storage.saves_dir().join("second.zip"), None).expect("second");
    assert_eq!(one.bibites.len(), LIVING);
    assert_eq!(one.bibites, two.bibites);
    assert_eq!(one.bibite_parents, two.bibite_parents);
    assert_eq!(one.pellets, two.pellets);
    let _ = std::fs::remove_dir_all(dir);
}

/// Test G (guard): the path of the command line and of the checkpoints (`to_contents`, `save_world_contents`, `load_world_contents`) keeps the corpses.
#[test]
fn the_raw_path_keeps_the_corpses() {
    let (app, dir) = app_with_corpses("raw");
    std::fs::create_dir_all(&dir).expect("folder");
    let path = dir.join("raw.zip");
    save_world_contents(&path, &app.world.to_contents()).expect("save");
    let contents = load_world_contents(&path, None).expect("load");
    assert_eq!(
        contents.bibites.iter().filter(|bibite| bibite.dead).count(),
        CORPSES
    );
    let world = World::from_contents(contents).expect("world");
    assert_eq!(world.bibites.len(), LIVING + CORPSES);
    let _ = std::fs::remove_dir_all(dir);
}
