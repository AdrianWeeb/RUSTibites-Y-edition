//! SPEC-054 D8: an animated setting must not make a resting world do work.
//!
//! A long game rests: a few living bibites, some corpses and thousands of pellets that sleep in the resting-pellet layer. A
//! scenario animator moves a setting every 0.1 s of simulated time, and the world must go on resting. SPEC-053 found the case
//! that did not: the layer woke every sleeper whenever the bits of `dragCoefficient` changed, which an animator does at every
//! evaluation, and a save with 15 bibites and 6,059 pellets fell from about 5,500 to about 300 ticks/s. The layer's tests compared
//! results (which were right) and counted the work only from below, so nothing saw it.
//!
//! This guard counts work, never time: for every setting an animator can move (read from the `SETTINGS` tables, so a new
//! setting is covered with no edit here) and for every zone field, a resting world with that setting animated is run next to the
//! same world without the animator, and the pellets that woke, fell asleep or were put into the step must stay close to
//! what the plain world did. The animator is a ramp of 1 % over 1,000 simulated seconds, so the world stays equivalent and only
//! the bits of the value move.

use super::{ScenarioData, World};
use crate::body::{BibiteSpawn, SpawnVitals};
use crate::brain::Brain;
use crate::genome::{Genome, GenomeMeta};
use crate::math::Vec2;
use crate::pellet::MaterialKind;
use crate::pellet_sleep::SleepStats;
use crate::settings::{
    IndependentSettings, ScenarioSettings, SettingBase, SettingValue, SettingsChanger, SimSettings,
    SplinePoint,
};
use crate::sim::ParallelGates;

/// Living bibites of the resting world.
const BIBITES: usize = 15;
/// Corpses of the resting world (they count among the bodies of the step).
const CORPSES: usize = 5;
/// Resting pellets of the resting world.
const PELLETS: usize = 2_000;
/// Ticks before the measurement: the pellets settle and fall asleep (the animator runs during them).
const WARM_UP_TICKS: u64 = 60;
/// Ticks measured: 20 evaluations of the animator at 30 ticks/s.
const MEASURED_TICKS: u64 = 60;
/// Seconds of the ramp of the animators.
const RAMP_SECONDS: f32 = 1_000.0;
/// What the ramp adds to the factor by its end.
const RAMP_RISE: f32 = 0.01;
/// How many pellets, as a share of those in the world, an animated world may wake, put to sleep or promote above the plain one.
const SLACK_SHARE: f64 = 0.10;

/// The pellet counters of a measured window (what the layer did, summed over its ticks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Work {
    /// Sleepers that woke up.
    woken: u64,
    /// Pellets that fell asleep.
    slept: u64,
    /// Sleepers put into the step because a body's box overlapped theirs.
    promoted: u64,
    /// Pellets asleep at the end of the window.
    asleep: usize,
    /// Pellets in the world at the end of the window.
    pellets: usize,
}

impl Work {
    fn between(before: SleepStats, after: SleepStats, pellets: usize) -> Self {
        Self {
            woken: after.woken - before.woken,
            slept: after.slept - before.slept,
            promoted: after.promoted - before.promoted,
            asleep: after.asleep,
            pellets,
        }
    }

    /// What `self` (an animated world) did beyond `plain`, as a complaint, or `None` when it stayed within the bound: each counter
    /// may exceed the plain world's by [`SLACK_SHARE`] of the pellets (and the bodies put in the step by twice the plain ones plus
    /// that).
    fn excess_over(self, plain: Self) -> Option<String> {
        let slack = (self.pellets as f64 * SLACK_SHARE).ceil() as u64;
        let mut complaints = Vec::new();
        if self.woken > plain.woken + slack {
            complaints.push(format!(
                "woke {} sleepers (plain {})",
                self.woken, plain.woken
            ));
        }
        if self.slept > plain.slept + slack {
            complaints.push(format!(
                "put {} pellets to sleep (plain {})",
                self.slept, plain.slept
            ));
        }
        if self.promoted > 2 * plain.promoted + slack {
            complaints.push(format!(
                "put {} sleepers into the step (plain {})",
                self.promoted, plain.promoted
            ));
        }
        (!complaints.is_empty()).then(|| {
            format!(
                "{} (bound: plain + {slack}; {} of {} pellets asleep at the end, plain {})",
                complaints.join(", "),
                self.asleep,
                self.pellets,
                plain.asleep
            )
        })
    }
}

/// A resting world: a few bibites (some dead), thousands of pellets lying still, the layer in use, one thread. With `zones` the
/// default zone group grows pellets as in a game (the zone fields need a zone to animate).
fn resting_world(zones: bool) -> World {
    let scenario = if zones {
        ScenarioData::with_default_zone_group()
    } else {
        ScenarioData::default()
    };
    let mut world = World::new(SimSettings::game_defaults(), scenario, 54).expect("world");
    world.seed_scenario_world();
    world.set_parallel_gates(ParallelGates::FIXED);
    world.set_threads(1);
    let min = world.bounds.min();
    let max = world.bounds.max();
    let margin = (max - min).length() * 0.05;
    for index in 0..BIBITES + CORPSES {
        let mut rng = world
            .rng
            .fork(0xB1B1_7E50 ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut spawn =
            BibiteSpawn::new(Genome::starter(), GenomeMeta::default(), Brain::starter());
        spawn.vitals = SpawnVitals::Adult;
        spawn.pos = Vec2::new(
            rng.f32_range(min.x + margin, max.x - margin),
            rng.f32_range(min.y + margin, max.y - margin),
        );
        spawn.rot = rng.f32_range(0.0, std::f32::consts::TAU);
        let id = world.bibites.spawn(spawn).expect("bibite");
        world.register_bibite(id);
    }
    for index in 0..PELLETS {
        let mut rng = world
            .rng
            .fork(0x09E1_1E75 ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let pos = Vec2::new(rng.f32_range(min.x, max.x), rng.f32_range(min.y, max.y));
        world
            .spawn_pellet_with_amount(MaterialKind::Plant, pos, 20.0)
            .expect("pellet");
    }
    let ids: Vec<_> = world.bibites.ids().take(CORPSES).collect();
    for id in ids {
        assert!(world.kill_bibite(id));
    }
    world.step_death_resolution();
    world
}

/// The animator of the guard: `key` × a ramp from 1 to 1.01 over 1,000 simulated seconds. The factor moves about 1e-6 at every
/// 0.1 s evaluation, so a stored `f32` setting of any size takes a new value at every one.
fn ramp_animator(key: &str, base: f32) -> SettingsChanger {
    SettingsChanger {
        name: format!("guard {key}"),
        settings_bases: vec![SettingBase {
            key: key.to_owned(),
            base,
        }],
        points: vec![
            SplinePoint::new(0.0, 1.0),
            SplinePoint::new(RAMP_SECONDS, 1.0 + RAMP_RISE),
        ],
        repeat: true,
        start: 0.0,
    }
}

/// Runs `world` through the warm-up and the measured window and returns what the layer did in the window.
fn measure(mut world: World) -> Work {
    world.run(WARM_UP_TICKS);
    let before = world.pellet_sleep_stats();
    world.run(MEASURED_TICKS);
    Work::between(before, world.pellet_sleep_stats(), world.pellets.len())
}

/// `world` with the animator added.
fn animated(mut world: World, changer: SettingsChanger) -> World {
    world.add_settings_changer(changer).expect("animator");
    world
}

/// The value an animator on `value` multiplies, as the game reads it for its base.
fn base_of(value: SettingValue) -> f32 {
    match value {
        SettingValue::Float(value) => value,
        SettingValue::Int(value) => value as f32,
        SettingValue::Bool(value) => f32::from(u8::from(value)),
    }
}

/// Every key an animator may move among the settings of the world (scenario, then independent), with the value it has now.
fn animatable_settings() -> Vec<(&'static str, f32)> {
    let settings = SimSettings::game_defaults();
    let scenario = ScenarioSettings::SETTINGS
        .iter()
        .filter(|meta| meta.animatable)
        .filter_map(|meta| Some((meta.key, base_of(settings.scenario.get_by_key(meta.key)?))));
    let independent = IndependentSettings::SETTINGS
        .iter()
        .filter(|meta| meta.animatable)
        .filter_map(|meta| {
            Some((
                meta.key,
                base_of(settings.independents.get_by_key(meta.key)?),
            ))
        });
    scenario.chain(independent).collect()
}

/// The fields of a zone that an animator can write (`apply_zone_setting`), with the value the zone has now. There is no table of
/// them in the settings: [`every_zone_field_the_world_writes_is_in_the_guard`] checks the list against the function that writes them.
const ZONE_FIELDS: &[&str] = &[
    "fertility",
    "biomassDensity",
    "pelletSize",
    "speed",
    "posX",
    "posY",
    "radiusRelative",
    "radiusAbsolute",
    "widthRelative",
    "widthAbsolute",
    "heightRelative",
    "heightAbsolute",
    "insideRadius",
];

/// The current value of a zone field, read the way `apply_zone_setting` writes it.
fn zone_field(config: &crate::zone::ZoneConfig, field: &str) -> f32 {
    match field {
        "fertility" => config.fertility,
        "biomassDensity" => config.biomass_density,
        "pelletSize" => config.pellet_size,
        "speed" => config.speed,
        "posX" => config.pos_x,
        "posY" => config.pos_y,
        "radiusRelative" => config.radius_relative,
        "radiusAbsolute" => config.radius_absolute,
        "widthRelative" => config.width_relative,
        "widthAbsolute" => config.width_absolute,
        "heightRelative" => config.height_relative,
        "heightAbsolute" => config.height_absolute,
        "insideRadius" => config.inside_radius,
        other => panic!("unknown zone field {other}"),
    }
}

/// The world is resting before anything is animated: otherwise every comparison below would be between two worlds that do nothing.
#[test]
fn the_plain_resting_world_rests() {
    for zones in [false, true] {
        let plain = measure(resting_world(zones));
        assert!(
            plain.asleep * 10 >= plain.pellets * 9,
            "zones {zones}: only {} of {} pellets asleep: {plain:?}",
            plain.asleep,
            plain.pellets
        );
        assert!(plain.pellets >= PELLETS, "{plain:?}");
        // A bibite that walks over a sleeper wakes it now and then; a world that rests wakes a few, not a share of them.
        assert!(
            plain.woken * 50 <= plain.pellets as u64,
            "zones {zones}: the plain world woke {} of {} pellets: {plain:?}",
            plain.woken,
            plain.pellets
        );
    }
}

/// The bound itself: what it lets through and what it flags, with numbers.
#[test]
fn the_bound_lets_noise_through_and_flags_a_storm() {
    let plain = Work {
        woken: 3,
        slept: 5,
        promoted: 40,
        asleep: 1_990,
        pellets: 2_000,
    };
    assert_eq!(plain.excess_over(plain), None);
    // 100 more wakes is noise on 2,000 pellets (the slack is 200); 20 evaluations that wake every sleeper are not.
    let noise = Work {
        woken: 103,
        slept: 105,
        promoted: 90,
        ..plain
    };
    assert_eq!(noise.excess_over(plain), None);
    let storm = Work {
        woken: 20 * 2_000,
        slept: 20 * 2_000,
        promoted: 40,
        asleep: 1_000,
        ..plain
    };
    let complaint = storm.excess_over(plain).expect("a storm is flagged");
    assert!(complaint.contains("woke 40000 sleepers"), "{complaint}");
    assert!(
        complaint.contains("put 40000 pellets to sleep"),
        "{complaint}"
    );
    // Promotions are bounded too.
    let crowd = Work {
        promoted: 2 * 40 + 201,
        ..plain
    };
    assert!(
        crowd
            .excess_over(plain)
            .is_some_and(|text| text.contains("into the step"))
    );
}

/// The tables are read, not copied: the setting the bug is about is among them, and so is every animatable one.
#[test]
fn the_guard_enumerates_the_settings_tables() {
    let settings = animatable_settings();
    let animatable = ScenarioSettings::SETTINGS
        .iter()
        .chain(IndependentSettings::SETTINGS.iter())
        .filter(|meta| meta.animatable)
        .count();
    assert_eq!(settings.len(), animatable);
    assert!(settings.len() > 60, "{} settings", settings.len());
    assert!(
        settings
            .iter()
            .any(|(key, base)| *key == "dragCoefficient" && *base == 5.0)
    );
    assert!(settings.iter().any(|(key, _)| *key == "biomassDensity"));
}

/// Every field that `apply_zone_setting` accepts is in [`ZONE_FIELDS`], and a name it does not accept is refused: a field added to
/// the function without a line in the list is found by trying the names the game's zone editor has (it cannot be enumerated).
#[test]
fn every_zone_field_the_world_writes_is_in_the_guard() {
    let mut config = crate::zone::ZoneConfig::default_zone();
    for field in ZONE_FIELDS {
        let value = zone_field(&config, field);
        assert!(
            super::apply_zone_setting(&mut config, field, value),
            "{field} is in the guard but the world does not write it"
        );
    }
    assert!(!super::apply_zone_setting(&mut config, "noSuchField", 1.0));
    // The fields the world's zone settings have as numbers that an animator might be given by a scenario file.
    for candidate in [
        "radiusRelative",
        "radiusAbsolute",
        "widthRelative",
        "widthAbsolute",
        "heightRelative",
        "heightAbsolute",
        "insideRadius",
        "fertility",
        "biomassDensity",
        "pelletSize",
        "speed",
        "posX",
        "posY",
    ] {
        assert!(ZONE_FIELDS.contains(&candidate), "{candidate}");
    }
}

/// The guard over the settings tables: no animated setting makes the resting world do more than the plain one by more than the bound.
///
/// SPEC-053 is the fix for `dragCoefficient`, which fails here until it lands (the resting-pellet layer wakes every sleeper when the
/// bits of the drag change). The test lists every setting that fails, not just the first.
#[test]
fn animating_any_setting_leaves_a_resting_world_resting() {
    let plain = measure(resting_world(false));
    assert!(plain.asleep * 10 >= plain.pellets * 9, "{plain:?}");
    let mut failures = Vec::new();
    for (key, base) in animatable_settings() {
        let work = measure(animated(resting_world(false), ramp_animator(key, base)));
        if let Some(complaint) = work.excess_over(plain) {
            failures.push(format!("  {key}: {complaint}"));
        }
    }
    assert!(
        failures.is_empty(),
        "animating these settings made the resting world do work ({} of {}):\n{}",
        failures.len(),
        animatable_settings().len(),
        failures.join("\n")
    );
}

/// The same for the fields of a zone, in a world whose zones grow pellets.
#[test]
fn animating_any_zone_field_leaves_a_resting_world_resting() {
    let template = resting_world(true);
    let zone = template.zones.zones.first().expect("a zone");
    let id = zone.config.runtime_zone_id();
    let bases: Vec<(&str, f32)> = ZONE_FIELDS
        .iter()
        .map(|field| (*field, zone_field(&zone.config, field)))
        .collect();
    let plain = measure(template);
    let mut failures = Vec::new();
    for (field, base) in bases {
        let key = format!("Zone({id}).{field}");
        let work = measure(animated(resting_world(true), ramp_animator(&key, base)));
        if let Some(complaint) = work.excess_over(plain) {
            failures.push(format!("  {key}: {complaint}"));
        }
    }
    assert!(
        failures.is_empty(),
        "animating these zone fields made the resting world do work ({} of {}):\n{}",
        failures.len(),
        ZONE_FIELDS.len(),
        failures.join("\n")
    );
}
