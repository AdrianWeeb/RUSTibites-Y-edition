//! SPEC-002 tests 1 and 5: the `0.4.x` save floor and the migrations the game applies below `0.5`
//! (`SaveSystem.cs` `< 0.5a4` pelletSpawner -> zones, `SerializationHelper.cs` `< 0.5.0.6` plantGrowth -> pelletGrowth).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use bibites_io::version::{SaveCompat, save_compat};
use bibites_io::{Version, load_save_bundle};
use serde_json::{Value, json};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bundles/save_min.zip")
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rustibites_floor_{}_{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `save_min.zip` without entities, with its scene and settings replaced.
fn old_save(dir: &Path, name: &str, scene: &Value, settings: &Value) -> PathBuf {
    let mut source = zip::ZipArchive::new(std::fs::File::open(fixture()).unwrap()).unwrap();
    let path = dir.join(name);
    let mut out = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        let entry_name = entry.name().to_owned();
        if entry_name.starts_with("bibites/") || entry_name.starts_with("eggs/") {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        let bytes = match entry_name.as_str() {
            "scene.bb8scene" => serde_json::to_vec(scene).unwrap(),
            "settings.bb8settings" => serde_json::to_vec(settings).unwrap(),
            _ => bytes,
        };
        out.start_file(entry_name, options).unwrap();
        out.write_all(&bytes).unwrap();
    }
    out.finish().unwrap();
    path
}

fn base_settings() -> Value {
    let mut source = zip::ZipArchive::new(std::fs::File::open(fixture()).unwrap()).unwrap();
    let mut text = String::new();
    source
        .by_name("settings.bb8settings")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn scene(version: &str, spawner: Option<Value>) -> Value {
    let mut scene = json!({
        "version": version, "nPellets": 0, "nBibites": 0, "colorSelectors": [],
        "pheroTowers": [], "radTowers": [], "simulatedTime": 1.0
    });
    if let Some(spawner) = spawner {
        scene["pelletSpawner"] = spawner;
    }
    scene
}

#[test]
fn the_loader_floor_is_the_games() {
    let dir = scratch("floor");
    let spawner = json!({"spawnRadius": 500.0, "spawnCenters": [{"x": 200.0, "y": -400.0}]});
    for text in [
        "0.3.0.0", "0.3.9", "0.4.2.1", "0.4.0.0", "0.5a2", "0.5.0.4", "0.6.3.1",
    ] {
        let version = Version::parse(text).unwrap();
        let path = old_save(
            &dir,
            &format!("{text}.zip"),
            &scene(text, Some(spawner.clone())),
            &base_settings(),
        );
        let loaded = load_save_bundle(&path);
        if save_compat(version) == SaveCompat::Incompatible {
            let Err(error) = loaded else {
                panic!("{text} must be refused")
            };
            let error = error.to_string();
            assert!(error.contains("incompatible"), "{text}: {error}");
        } else {
            loaded.unwrap_or_else(|error| panic!("{text} must load: {error}"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pellet_spawner_becomes_zones_below_0_5a4() {
    let dir = scratch("zones");
    let size = 2000.0_f32;
    // One centre: one zone named `Zone 1`, positions relative to the simulation size.
    let one = json!({"spawnRadius": 500.0, "spawnCenters": [{"x": 200.0, "y": -400.0}]});
    let path = old_save(
        &dir,
        "one.zip",
        &scene("0.4.2.1", Some(one)),
        &base_settings(),
    );
    let bundle = load_save_bundle(&path).unwrap();
    let zones = &bundle.settings_file.zones;
    assert_eq!(zones.len(), 1);
    assert_eq!(zones[0].name, "Zone 1");
    assert_eq!(zones[0].radius_relative, 500.0 / size);
    assert_eq!(zones[0].pos_x, 200.0 / size);
    assert_eq!(zones[0].pos_y, -400.0 / size);
    // Several centres: a world-sized zone with negative fertility first, then one zone per centre.
    let two = json!({"spawnRadius": 250.0, "spawnCenters": [{"x": 0.0, "y": 0.0}, {"x": 1000.0, "y": 100.0}]});
    let path = old_save(
        &dir,
        "two.zip",
        &scene("0.5a3", Some(two)),
        &base_settings(),
    );
    let zones = load_save_bundle(&path).unwrap().settings_file.zones;
    assert_eq!(zones.len(), 3);
    assert_eq!(zones[0].radius_relative, 1.0);
    assert_eq!(zones[0].fertility, -1.5);
    assert_eq!(zones[1].name, "Zone 1");
    assert_eq!(zones[2].name, "Zone 2");
    assert_eq!(zones[2].pos_x, 1000.0 / size);
    // From 0.5a4 on the zones come from the settings file and the spawner is not read.
    let path = old_save(&dir, "new.zip", &scene("0.5a4", None), &base_settings());
    assert!(load_save_bundle(&path).is_ok());
    // A pre-0.5a4 scene without the spawner is not a save the game could have written.
    let path = old_save(&dir, "none.zip", &scene("0.4.2.1", None), &base_settings());
    assert!(load_save_bundle(&path).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn plant_growth_becomes_pellet_growth_below_0_5_0_6() {
    let dir = scratch("growth");
    let spawner = json!({"spawnRadius": 500.0, "spawnCenters": [{"x": 0.0, "y": 0.0}]});
    let mut settings = base_settings();
    // The game reads the legacy key from `independents` when the file has one (`settingsJSON["independents"] ?? settingsJSON`).
    let independents = settings["independents"].as_object_mut().unwrap();
    independents.remove("pelletGrowth");
    independents.insert("plantGrowth".into(), json!({"Value": 0.00003}));
    let old = old_save(
        &dir,
        "old.zip",
        &scene(
            "0.5.0.4",
            Some(json!({"spawnRadius": 1.0, "spawnCenters": [{"x": 0.0, "y": 0.0}]})),
        ),
        &settings,
    );
    let bundle = load_save_bundle(&old).unwrap();
    assert_eq!(bundle.settings.independents.pellet_growth, 0.00003_f32);
    // From 0.5.0.6 the legacy key is ignored.
    let new = old_save(&dir, "new.zip", &scene("0.5.0.6", None), &settings);
    let bundle = load_save_bundle(&new).unwrap();
    assert_ne!(bundle.settings.independents.pellet_growth, 0.00003_f32);
    let _ = spawner;
    let _ = std::fs::remove_dir_all(&dir);
}
