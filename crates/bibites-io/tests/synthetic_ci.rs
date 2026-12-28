//! Redistributable synthetic CI regression suite (Fase 5).
//!
//! Covers schema migrations (`.bb8` / `.bb8template` / `.bb8settings` / `.zip`),
//! historical edge cases (negative health, eggs, animated zones), and multi-chunk
//! disk checkpoint/resume (`.zip` + `.bb8state` v2 sidecar) without depending on
//! the non-redistributable `testdata/` directory.

use std::path::{Path, PathBuf};

use bibites_core::settings::{SettingBase, SettingsChanger, SplinePoint};
use bibites_core::sim::state_fingerprint;
use bibites_core::world::World;
use bibites_io::{
    load_genome, load_scenario_bundle, load_settings_file, load_template, load_world_contents,
    read_checkpoint_state_v2, save_world_contents, write_checkpoint_state_v2,
};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn scratch_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("rustibites_synth_ci_{}_{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

#[test]
fn schema_migrations_templates_settings_and_bundles_round_trip() {
    let fx = fixtures_dir();

    // 1. Legacy & current templates + living .bb8 migrate cleanly to 35-gene genomes.
    for name in [
        "template_0.5.bb8template",
        "template_0.6a6.bb8template",
        "template_current.bb8template",
        "template_short_genes_0.5.bb8template",
    ] {
        let loaded =
            load_template(fx.join(name)).unwrap_or_else(|e| panic!("failed to load {name}: {e}"));
        assert_eq!(loaded.genome.genes.len(), 35, "{name} gene count");
        assert!(
            loaded.genome.genes.iter().all(|g| g.is_finite()),
            "{name} non-finite gene"
        );
    }

    let living = load_genome(fx.join("living.bb8")).expect("load living.bb8");
    assert_eq!(living.genome.genes.len(), 35);

    // 2. Settings migrations (legacy flat, save-shaped, scenario-shaped).
    for name in [
        "settings/legacy_flat.bb8settings",
        "settings/save_settings.bb8settings",
        "settings/scenario_settings.bb8settings",
    ] {
        let parsed = load_settings_file(fx.join(name))
            .unwrap_or_else(|e| panic!("failed to load {name}: {e}"));
        assert!(parsed.sim_tps > 0, "{name} sim_tps");
    }

    // 3. Scenario & save .zip bundles load and round-trip cleanly.
    let scenario =
        load_scenario_bundle(fx.join("bundles/scenario_min.zip")).expect("load scenario_min.zip");
    assert!(!scenario.info.name.is_empty());

    let save =
        load_world_contents(fx.join("bundles/save_min.zip"), None).expect("load save_min.zip");
    assert_eq!(save.bibites.len(), 1);
    assert_eq!(save.eggs.len(), 1);

    let dir = scratch_dir("migrations_rt");
    let out = dir.join("roundtrip.zip");
    save_world_contents(&out, &save).expect("save roundtrip.zip");
    let reloaded = load_world_contents(&out, None).expect("reload roundtrip.zip");
    assert_eq!(reloaded.bibites.len(), save.bibites.len());
    assert_eq!(reloaded.eggs.len(), save.eggs.len());
    assert_eq!(reloaded.zones.len(), save.zones.len());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn negative_health_bibite_in_synthetic_save_ticks_without_nan_or_zombies() {
    let mut contents = load_world_contents(fixtures_dir().join("bundles/save_min.zip"), None)
        .expect("load save_min.zip");
    assert!(!contents.bibites.is_empty());
    contents.bibites[0].health = -15.0;
    contents.seed = 0xDEAD_BEEF;

    let dir = scratch_dir("neg_health");
    let save_path = dir.join("neg_health.zip");
    save_world_contents(&save_path, &contents).expect("write neg_health.zip");

    let mut reloaded = load_world_contents(&save_path, None).expect("reload neg_health.zip");
    reloaded.seed = 0xDEAD_BEEF;
    let mut world = World::from_contents(reloaded).expect("build world");

    for _ in 0..60 {
        world.tick();
        for (_, rec, motion) in world.bibites.iter_with_motion() {
            assert!(
                motion.pos.x.is_finite() && motion.pos.y.is_finite(),
                "NaN pos"
            );
            assert!(rec.body.health.amount.is_finite(), "NaN health");
            assert!(rec.body.energy.amount.is_finite(), "NaN energy");
        }
    }

    // After ticking, no living bibite may linger at negative health.
    let zombies = world
        .bibites
        .iter()
        .filter(|(_, r)| !r.body.dead && r.body.health.amount < 0.0)
        .count();
    assert_eq!(zombies, 0, "living bibites must not linger with health < 0");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn eggs_and_animated_zones_round_trip_and_tick_deterministically() {
    let mut contents = load_world_contents(fixtures_dir().join("bundles/save_min.zip"), None)
        .expect("load save_min.zip");
    assert!(!contents.eggs.is_empty(), "fixture should contain an egg");
    assert!(!contents.zones.is_empty(), "fixture should contain a zone");

    let base_fertility = contents.zones[0].fertility.max(0.5);
    contents.zones[0].fertility = base_fertility;
    contents.settings_changers.push(SettingsChanger {
        name: "ci_fertility_ramp".to_owned(),
        settings_bases: vec![SettingBase {
            key: "Zone(0).fertility".to_owned(),
            base: base_fertility,
        }],
        points: vec![SplinePoint::new(0.0, 1.0), SplinePoint::new(2.0, 2.5)],
        repeat: false,
        start: 0.0,
    });

    let dir = scratch_dir("animated_zones");
    let save_path = dir.join("animated.zip");
    save_world_contents(&save_path, &contents).expect("write animated.zip");

    let run_once = || {
        let mut reloaded = load_world_contents(&save_path, None).expect("reload animated.zip");
        assert_eq!(reloaded.eggs.len(), 1, "egg must survive save round-trip");
        assert_eq!(
            reloaded.settings_changers.len(),
            1,
            "settings animator must survive save round-trip"
        );
        reloaded.seed = 0x5011_2026;
        let mut world = World::from_contents(reloaded).expect("build world");
        let initial_fertility = world.zones.zones[0].config.fertility;
        for _ in 0..60 {
            world.tick();
        }
        let final_fertility = world.zones.zones[0].config.fertility;
        assert!(
            final_fertility > initial_fertility * 1.5,
            "animated zone fertility should ramp up: initial={initial_fertility}, final={final_fertility}"
        );
        state_fingerprint(&world)
    };

    let fp1 = run_once();
    let fp2 = run_once();
    assert_eq!(
        fp1, fp2,
        "animated zone + egg run must be bit-deterministic"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn multi_chunk_checkpoint_resume_via_disk_save_and_v2_sidecar_is_bit_exact() {
    let seed = 0xC4EC_4901_u64;
    let build_initial = || {
        let mut contents = load_world_contents(fixtures_dir().join("bundles/save_min.zip"), None)
            .expect("load save_min.zip");
        contents.seed = seed;
        contents.settings.independents.virgin_spawn_rate = 0.0;
        World::from_contents(contents).expect("build initial world")
    };

    // Continuous 60-tick reference run.
    let mut reference = build_initial();
    for _ in 0..60 {
        reference.tick();
    }
    let expected_fp = state_fingerprint(&reference);

    // 3 x 20-tick chunked run with full .zip + .bb8state v2 sidecar round-trip on disk.
    let dir = scratch_dir("multi_chunk");
    let mut chunked = build_initial();
    for chunk in 0..3 {
        for _ in 0..20 {
            chunked.tick();
        }
        if chunk < 2 {
            let zip_path = dir.join(format!("chunk_{chunk}.zip"));
            let contents = chunked.to_contents();
            save_world_contents(&zip_path, &contents).expect("save chunk zip");
            let snap = chunked
                .capture_checkpoint_state()
                .expect("capture checkpoint");
            write_checkpoint_state_v2(&zip_path, &snap, seed).expect("write v2 sidecar");

            let mut reloaded = load_world_contents(&zip_path, None).expect("reload chunk zip");
            reloaded.seed = seed;
            let mut resumed = World::from_contents(reloaded).expect("build resumed world");
            let loaded_snap = read_checkpoint_state_v2(&zip_path, Some(seed))
                .expect("read v2 sidecar")
                .expect("sidecar present");
            resumed
                .restore_checkpoint_state(&loaded_snap)
                .expect("restore checkpoint");
            chunked = resumed;
        }
    }

    let chunked_fp = state_fingerprint(&chunked);
    assert_eq!(
        chunked_fp, expected_fp,
        "3x20 chunked checkpoint/resume via .zip + .bb8state v2 must match continuous 60-tick run bit-for-bit"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// SPEC-002 test 2: the challenge definition (exit, scoring, stars, champion) survives load -> world -> export -> reload.
#[test]
fn challenge_parameters_survive_world_export_round_trip() {
    use bibites_io::{load_save_bundle, parse_settings_json, write_save_bundle};

    let fx = fixtures_dir();
    let text = std::fs::read_to_string(fx.join("settings/save_settings.bb8settings"))
        .expect("read settings fixture");
    let challenge = parse_settings_json(&text)
        .expect("parse settings fixture")
        .challenge
        .expect("fixture has a challenge");

    let dir = scratch_dir("challenge");
    let mut bundle = load_save_bundle(fx.join("bundles/save_min.zip")).expect("load save_min");
    bundle.settings_file.challenge = Some(challenge.clone());
    let source = dir.join("challenge_source.zip");
    write_save_bundle(&bundle, &source).expect("write challenge save");

    let reloaded = load_save_bundle(&source).expect("reload challenge save");
    assert_eq!(
        reloaded.settings_file.challenge.as_ref(),
        Some(&challenge),
        "bundle write/read keeps the challenge"
    );

    // A world loaded from the save and exported again (the path of `save_world_contents`).
    let contents = load_world_contents(&source, None).expect("world contents");
    let world = World::from_contents(contents).expect("build world");
    let exported = dir.join("challenge_exported.zip");
    save_world_contents(&exported, &world.to_contents()).expect("export world");
    let again = load_save_bundle(&exported).expect("load exported save");
    assert_eq!(
        again.settings_file.challenge.as_ref(),
        Some(&challenge),
        "exported world keeps the challenge"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_world_contents_excludes_corpses_from_scene_n_bibites() {
    use bibites_io::storage::read_save_card;

    let mut contents = load_world_contents(fixtures_dir().join("bundles/save_min.zip"), None)
        .expect("load save_min.zip");
    let template_bibite = contents.bibites[0].clone();
    let template_egg = contents.eggs[0].clone();

    // 3 live bibites + 4 corpses + 2 eggs => nBibites must be 3 + 2 = 5,
    // while all 7 bibite files remain serialized in the archive.
    contents.bibites.clear();
    for _ in 0..3 {
        let mut live = template_bibite.clone();
        live.dead = false;
        contents.bibites.push(live);
    }
    for _ in 0..4 {
        let mut corpse = template_bibite.clone();
        corpse.dead = true;
        corpse.energy = 0.0;
        contents.bibites.push(corpse);
    }
    contents.eggs = vec![template_egg.clone(), template_egg];

    let dir = scratch_dir("nbibites_corpses");
    let out = dir.join("corpses_save.zip");
    save_world_contents(&out, &contents).expect("write corpses_save.zip");

    let card = read_save_card(&out);
    assert_eq!(
        card.n_bibites,
        Some(5),
        "scene.nBibites must count live bibites + eggs and exclude corpses"
    );

    let reloaded = load_world_contents(&out, None).expect("reload corpses_save.zip");
    assert_eq!(
        reloaded.bibites.len(),
        7,
        "all live bibites and corpses must still be serialized in bibites/*.bb8"
    );
    assert_eq!(reloaded.bibites.iter().filter(|b| !b.dead).count(), 3);
    assert_eq!(reloaded.bibites.iter().filter(|b| b.dead).count(), 4);
    assert_eq!(reloaded.eggs.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SPEC-055: a world whose scene version is old but whose brains are current (it came from a scenario or an older file) must
/// be saved with the present version, or the brains are migrated a second time on reload (outputs shift by one node).
#[test]
fn save_world_contents_stamps_present_version_so_brains_reload_unchanged() {
    let mut contents = load_world_contents(fixtures_dir().join("bundles/save_min.zip"), None)
        .expect("load save_min.zip");
    contents.scene.version = "0.6".to_owned();
    let expected: Vec<_> = contents
        .bibites
        .iter()
        .map(|b| (b.brain.to_node_records(), b.brain.to_synapse_records()))
        .collect();
    assert!(!expected.is_empty());

    let dir = scratch_dir("present_version");
    let out = dir.join("old_version.zip");
    save_world_contents(&out, &contents).expect("save");
    let scene = bibites_io::load_save_bundle(&out).expect("bundle").scene;
    assert_eq!(scene["version"], bibites_io::version::PRESENT);

    let back = load_world_contents(&out, None).expect("reload without sidecar");
    let actual: Vec<_> = back
        .bibites
        .iter()
        .map(|b| (b.brain.to_node_records(), b.brain.to_synapse_records()))
        .collect();
    assert_eq!(actual, expected, "brains must survive the round trip");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Test D of SPEC-067 (D4): the Load card counts the living bibites and the eggs of the save's own entries, whatever `nBibites` says (builds
/// before SPEC-030 stored the corpses in it).
#[test]
fn the_load_card_counts_the_living_and_the_eggs_and_not_the_stored_number() {
    use bibites_io::storage::read_save_card;

    let mut contents = load_world_contents(fixtures_dir().join("bundles/save_min.zip"), None)
        .expect("load save_min.zip");
    let bibite = contents.bibites[0].clone();
    contents.bibites = (0..122)
        .map(|index| {
            let mut bibite = bibite.clone();
            bibite.dead = index % 5 == 0 && index < 115;
            bibite
        })
        .collect();
    let egg = contents.eggs[0].clone();
    let dir = scratch_dir("load_card_count");
    for eggs in [0, 2] {
        contents.eggs = vec![egg.clone(); eggs];
        let mut bundle = bibites_io::save_bundle_from_contents(&contents, None).expect("bundle");
        bundle.scene["nBibites"] = 122.into();
        let path = dir.join(format!("old_{eggs}.zip"));
        bibites_io::write_save_bundle(&bundle, &path).expect("write");
        assert_eq!(read_save_card(&path).n_bibites, Some(99 + eggs as u64));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
