//! SPEC-078: the rigid body of an egg (`rb2d`) in the saves, written and read as `SaveSystem.SerializeEgg` and `LoadEgg` do, so that an egg
//! that moves when the world is saved still moves when it is loaded.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use bibites_core::math::Vec2;
use bibites_core::world::World;
use bibites_io::{
    load_world_contents, save_egg_entity, save_egg_entity_described, save_world_contents,
};
use serde_json::{Value, json};

const EGG: &str = "eggs/egg_0.bb8";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bundles/save_min.zip")
}

fn scratch_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("rustibites_egg_body_{}_{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch directory");
    dir
}

/// Every file of a save, unpacked.
fn files(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut archive =
        zip::ZipArchive::new(std::fs::File::open(path).expect("open")).expect("archive");
    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index(index).expect("entry");
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("bytes");
            (entry.name().to_owned(), bytes)
        })
        .collect()
}

fn parsed(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).expect("JSON")
}

fn egg_of(path: &Path) -> Value {
    let files = files(path);
    let (_, bytes) = files.iter().find(|(name, _)| name == EGG).expect("an egg");
    parsed(bytes)
}

/// `save_min.zip` with the `rb2d` of its egg replaced, or taken out, at `path`.
fn with_egg_body(path: &Path, body: Option<Value>) {
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path).expect("create"));
    for (name, mut bytes) in files(&fixture()) {
        if name == EGG {
            let mut egg = parsed(&bytes);
            let sections = egg.as_object_mut().expect("object");
            assert!(sections.contains_key("rb2d"), "the fixture's egg has one");
            match &body {
                Some(body) => sections["rb2d"] = body.clone(),
                None => drop(sections.shift_remove("rb2d")),
            }
            bytes = serde_json::to_vec(&egg).expect("written");
        }
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .expect("entry");
        writer.write_all(&bytes).expect("bytes");
    }
    writer.finish().expect("finish");
}

/// T1 (D1, D2).
#[test]
fn an_egg_is_written_with_its_rigid_body() {
    let dir = scratch_dir("written");
    let mut contents = load_world_contents(fixture(), None).expect("load");
    let egg = &mut contents.eggs[0];
    egg.pos = Vec2::new(12.5, -7.25);
    egg.vel = Vec2::new(3.5, -1.75);
    egg.rot = 40.5;
    let expected = json!({"px": 12.5, "py": -7.25, "vx": 3.5, "vy": -1.75, "r": 40.5});

    let world = dir.join("world.zip");
    save_world_contents(&world, &contents).expect("save");
    let export = dir.join("egg.bb8");
    save_egg_entity(&export, &contents.eggs[0]).expect("export");
    let described = dir.join("described.bb8");
    save_egg_entity_described(&described, &contents.eggs[0], "0.6.3.1", "an egg", true)
        .expect("export");
    for (what, written) in [
        ("world", egg_of(&world)),
        ("export", parsed(&std::fs::read(&export).expect("read"))),
        (
            "described",
            parsed(&std::fs::read(&described).expect("read")),
        ),
    ] {
        assert_eq!(written["rb2d"], expected, "{what}");
        let sections: Vec<_> = written.as_object().expect("object").keys().collect();
        assert_eq!(sections[..2], ["transform", "rb2d"], "{what}: the order");
    }

    // An egg at rest has one too: the original casts every field without a check.
    contents.eggs[0].vel = Vec2::ZERO;
    save_world_contents(&world, &contents).expect("save");
    assert_eq!(
        egg_of(&world)["rb2d"],
        json!({"px": 12.5, "py": -7.25, "vx": 0.0, "vy": 0.0, "r": 40.5})
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2 (D3): the file is as the original writes it, with a rotation that `transform` keeps within 0..360 and `rb2d` does not.
#[test]
fn an_egg_that_moves_in_the_file_moves_in_the_loaded_world() {
    let dir = scratch_dir("read");
    let path = dir.join("moving.zip");
    with_egg_body(
        &path,
        Some(json!({"px": 5.0, "py": 6.0, "vx": 4.3, "vy": -2.1, "r": 720.0})),
    );
    let contents = load_world_contents(&path, None).expect("load");
    let egg = &contents.eggs[0];
    assert_eq!(egg.vel, Vec2::new(4.3, -2.1));
    assert_eq!((egg.pos, egg.rot), (Vec2::new(5.0, 6.0), 0.0));

    let mut world = World::from_contents(contents).expect("world");
    world.tick();
    let id = world.eggs.ids().next().expect("the egg is still there");
    let moved = world.eggs.get(id).expect("egg").pos - Vec2::new(5.0, 6.0);
    assert!(moved.x > 0.0 && moved.y < 0.0, "it moved by {moved:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3 (D2, D3): 4.3 and 0.1 are not exact in binary, so a rounding on the way would show.
#[test]
fn a_moving_egg_survives_saving_and_loading() {
    let dir = scratch_dir("round_trip");
    let (first, second) = (dir.join("first.zip"), dir.join("second.zip"));
    let mut contents = load_world_contents(fixture(), None).expect("load");
    contents.eggs[0].vel = Vec2::new(4.3, -0.1);
    save_world_contents(&first, &contents).expect("save");
    let loaded = load_world_contents(&first, None).expect("load");
    let bits = |vel: Vec2| [vel.x.to_bits(), vel.y.to_bits()];
    assert_eq!(bits(loaded.eggs[0].vel), bits(contents.eggs[0].vel));
    save_world_contents(&second, &loaded).expect("save");
    let eggs = |path| {
        let mut files = files(path);
        files.retain(|(name, _)| name.starts_with("eggs/"));
        files
    };
    assert_eq!(eggs(&first), eggs(&second));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T4 (D4): the saves of earlier builds have no `rb2d` in their eggs.
#[test]
fn an_egg_without_a_whole_rigid_body_still_loads() {
    let dir = scratch_dir("old");
    let path = dir.join("old.zip");
    with_egg_body(&path, None);
    let contents = load_world_contents(&path, None).expect("load");
    let egg = &contents.eggs[0];
    assert_eq!((egg.pos, egg.vel), (Vec2::new(5.0, 6.0), Vec2::ZERO));

    with_egg_body(
        &path,
        Some(json!({"px": 5.0, "py": 6.0, "vx": 4.0, "r": 0.0})),
    );
    let contents = load_world_contents(&path, None).expect("load");
    assert_eq!(contents.eggs[0].vel, Vec2::new(4.0, 0.0));
    let _ = std::fs::remove_dir_all(&dir);
}
