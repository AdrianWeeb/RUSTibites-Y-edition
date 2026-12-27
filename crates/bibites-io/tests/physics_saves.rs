//! SPEC-077 T2: what the saves of the worlds of the safety net hold, fixed on the engine as it was before the spec changed where the
//! physics keeps its data. A change that moves one of these numbers changes what the original game reads; they are never pinned again to
//! fit it.
//!
//! SPEC-078 changed the saves on purpose, only in the files of the eggs, which gained their rigid body: the first number of each world is the
//! one from before it, without that section, and the second is of the whole save.

#[path = "../../bibites-core/tests/physics_worlds/mod.rs"]
mod physics_worlds;

use std::io::Read;
use std::path::Path;

use bibites_core::math::Vec2;
use bibites_core::world::{World, WorldContents};
use bibites_io::{load_world_contents, save_world_contents};
use physics_worlds::{CASES, run};

/// Two [`digest`]s of the save of each world at its end: with the rigid bodies of the eggs taken out ([`without_egg_bodies`]), which is the
/// number from before SPEC-078, and of the whole save.
const PINNED: [(&str, u64, u64); CASES.len()] = [
    (
        "resting_and_moving_pellets",
        1_114_240_543_529_785_519,
        1_114_240_543_529_785_519,
    ),
    (
        "eggs",
        14_719_596_369_308_933_228,
        13_305_263_841_571_191_031,
    ),
    (
        "corpses",
        1_663_571_829_807_377_209,
        1_663_571_829_807_377_209,
    ),
    (
        "grabs",
        13_498_743_340_955_389_965,
        13_498_743_340_955_389_965,
    ),
    (
        "giant_pellets",
        17_410_307_849_452_499_176,
        17_410_307_849_452_499_176,
    ),
    (
        "births_and_deaths",
        7_630_094_677_758_524_772,
        7_630_094_677_758_524_772,
    ),
    (
        "pellet_merges",
        11_926_949_045_088_820_838,
        11_926_949_045_088_820_838,
    ),
    (
        "world_wrapping",
        12_399_023_094_018_723_911,
        12_399_023_094_018_723_911,
    ),
    (
        "everything",
        5_093_261_923_655_374_045,
        5_093_261_923_655_374_045,
    ),
];

/// Every file of a save with its bytes unpacked, in the order of the archive (the compressed bytes may change with the library).
type Files = Vec<(String, Vec<u8>)>;

fn save(contents: &WorldContents, path: &Path) -> Files {
    save_world_contents(path, contents).expect("save");
    let mut archive =
        zip::ZipArchive::new(std::fs::File::open(path).expect("open")).expect("archive");
    (0..archive.len())
        .map(|index| {
            let mut file = archive.by_index(index).expect("entry");
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).expect("bytes");
            (file.name().to_owned(), bytes)
        })
        .collect()
}

/// FNV-1a over the names and the bytes of the files, in their order.
fn digest(files: &Files) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for (name, bytes) in files {
        let length = (bytes.len() as u64).to_le_bytes();
        for byte in name.bytes().chain(length).chain(bytes.iter().copied()) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// The files with `rb2d` taken out of the eggs' (SPEC-078, D7): what the saves held before eggs had it. An egg's file is parsed and written
/// again in the way of the saves, which changes nothing else in it.
fn without_egg_bodies(files: &Files) -> Files {
    files
        .iter()
        .map(|(name, bytes)| {
            if !name.starts_with("eggs/") {
                return (name.clone(), bytes.clone());
            }
            let json = bytes
                .strip_prefix(BOM)
                .expect("a save starts its files with a BOM");
            let mut egg: serde_json::Value = serde_json::from_slice(json).expect("egg");
            // `shift_remove`: plain `remove` moves the last section into the gap.
            egg.as_object_mut().expect("object").shift_remove("rb2d");
            let json = serde_json::to_vec(&egg).expect("written");
            (name.clone(), [BOM, json.as_slice()].concat())
        })
        .collect()
}

fn assert_same(name: &str, what: &str, first: &Files, second: &Files) {
    let names = |files: &Files| files.iter().map(|file| file.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(first), names(second), "{name}: {what}: the files");
    for ((file, a), (_, b)) in first.iter().zip(second) {
        if a != b {
            let at = a.iter().zip(b).take_while(|(a, b)| a == b).count();
            let near = |bytes: &[u8]| {
                String::from_utf8_lossy(&bytes[at.saturating_sub(80)..(at + 80).min(bytes.len())])
                    .into_owned()
            };
            panic!(
                "{name}: {what}: {file} differs at byte {at}:\n{}\n---\n{}",
                near(a),
                near(b)
            );
        }
    }
}

/// Where every body is and how it moves, as bits, in the order of the save.
fn motion(contents: &WorldContents) -> Vec<[u32; 6]> {
    let bits = |pos: Vec2, vel: Vec2, rot: f32, ang_vel: f32| {
        [pos.x, pos.y, vel.x, vel.y, rot, ang_vel].map(f32::to_bits)
    };
    let bibites = contents
        .bibites
        .iter()
        .map(|b| bits(b.pos, b.vel, b.rot, b.ang_vel));
    let eggs = contents
        .eggs
        .iter()
        .map(|e| bits(e.pos, e.vel, e.rot, e.ang_vel));
    let pellets = contents
        .pellets
        .iter()
        .map(|p| bits(p.pos, p.velocity, p.rotation, p.angular_velocity));
    bibites.chain(eggs).chain(pellets).collect()
}

#[test]
fn the_saves_of_the_safety_net_keep_their_contents_and_survive_a_round_trip() {
    let dir = std::env::temp_dir().join(format!("rustibites_physics_saves_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch directory");
    let mut wrong = Vec::new();
    for (case, (name, pinned, pinned_whole)) in CASES.iter().zip(PINNED) {
        assert_eq!(case.name, name);
        let world = run(case, 1);
        let path = dir.join(format!("{name}.zip"));
        let first = save(&world.to_contents(), &path);
        assert!(
            first.iter().any(|(file, _)| file.starts_with("bibites/")),
            "{name}: no bibite was saved"
        );
        // Read and written again; then through a world, which works the outputs of the brains out again (these worlds set them by hand), so
        // there the motion of every body is what must come back.
        let read = load_world_contents(&path, None).expect("load");
        let again = save(&read, &dir.join("again.zip"));
        assert_same(name, "read and written", &first, &again);
        // (Against what the file says: it keeps rotations in degrees and no turning speed of a bibite or an egg.)
        let loaded = World::from_contents(read.clone()).expect("world");
        assert!(
            motion(&loaded.to_contents()) == motion(&read),
            "{name}: a body moves differently in the loaded world"
        );
        let found = digest(&without_egg_bodies(&first));
        let whole = digest(&first);
        if (found, whole) != (pinned, pinned_whole) {
            wrong.push((name, found, whole));
        }
        // Only an egg's file has anything to take out.
        let eggs = first.iter().any(|(file, _)| file.starts_with("eggs/"));
        assert_eq!(found != whole, eggs, "{name}: the digests and the eggs");
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(wrong.is_empty(), "the saves changed: {wrong:#?}");
}
