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
use crate::body::CorpseSleepStats;
use crate::body::{BibiteSpawn, SpawnVitals};
use crate::brain::Brain;
use crate::genome::{Genome, GenomeMeta};
use crate::math::Vec2;
use crate::pellet::MaterialKind;
use crate::pellet_sleep::SleepStats;
use crate::settings::{
    IndependentSettings, ScenarioSettings, SettingBase, SettingKind, SettingMeta, SettingValue,
    SettingsChanger, SimSettings, SplinePoint,
};
use crate::sim::ParallelGates;

/// Living bibites of the resting world.
const BIBITES: usize = 15;
/// Corpses of the resting world (they count among the bodies of the step).
const CORPSES: usize = 200;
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
    /// Resting corpses that fell asleep again (the resting-corpse layer; SPEC-054 D10).
    corpses_slept: u64,
    /// Resting corpses woken by a change of their pose or record (the key of the layer changed).
    corpses_changed: u64,
    /// Resting corpses woken by the box of a body of the step or by a joint.
    corpses_touched: u64,
    /// Corpses asleep at the end of the window.
    corpses_asleep: usize,
}

impl Work {
    fn between(
        before: SleepStats,
        after: SleepStats,
        pellets: usize,
        corpses: (CorpseSleepStats, CorpseSleepStats),
    ) -> Self {
        let (corpses_before, corpses_after) = corpses;
        Self {
            corpses_slept: corpses_after.slept - corpses_before.slept,
            corpses_changed: corpses_after.changed - corpses_before.changed,
            corpses_touched: corpses_after.touched - corpses_before.touched,
            corpses_asleep: corpses_after.asleep,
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
        let corpse_slack = (CORPSES as f64 * SLACK_SHARE).ceil() as u64;
        for (name, mine, theirs) in [
            (
                "put to sleep again",
                self.corpses_slept,
                plain.corpses_slept,
            ),
            (
                "woken by a change",
                self.corpses_changed,
                plain.corpses_changed,
            ),
            (
                "woken by a body",
                self.corpses_touched,
                plain.corpses_touched,
            ),
        ] {
            if mine > theirs + corpse_slack {
                complaints.push(format!(
                    "{mine} resting corpses {name} (plain {theirs}, bound plain + {corpse_slack})"
                ));
            }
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
///
/// `constant` holds one setting at the base the animator will multiply, so the plain world the comparison is made against has the same
/// value as the animated one starts from (a setting whose default is 0 would otherwise be animated from a value the plain world lacks).
fn resting_world(zones: bool, constant: Option<&Case>) -> World {
    let scenario = if zones {
        ScenarioData::with_default_zone_group()
    } else {
        ScenarioData::default()
    };
    let mut settings = SimSettings::game_defaults();
    if let Some(case) = constant.filter(|case| !case.is_zone_field()) {
        let value = match case.kind {
            SettingKind::Float => SettingValue::Float(case.base),
            SettingKind::Int => SettingValue::Int(case.base as i32),
            SettingKind::Bool => SettingValue::Bool(case.base != 0.0),
        };
        if ScenarioSettings::meta(&case.key).is_some() {
            settings.scenario.set_raw(&case.key, value);
        } else {
            settings.independents.set_raw(&case.key, value);
        }
    }
    let mut world = World::new(settings, scenario, 54).expect("world");
    world.seed_scenario_world();
    if let Some(case) = constant.filter(|case| case.is_zone_field()) {
        world.apply_animated_setting(&case.key, case.base);
    }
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

/// One thing to animate: a setting or a zone field, the base the animator multiplies and what the plain world holds.
#[derive(Clone, Debug)]
struct Case {
    /// The animator's key (`dragCoefficient`, `Zone(0).fertility`).
    key: String,
    kind: SettingKind,
    /// The value the world has by default (0 for several).
    default: f32,
    /// The value the animator multiplies and the plain world holds: the default unless that is 0.
    base: f32,
}

impl Case {
    fn is_zone_field(&self) -> bool {
        self.key.starts_with("Zone(")
    }

    /// Whether the plain world has to hold a base other than the default.
    fn has_own_base(&self) -> bool {
        self.base.to_bits() != self.default.to_bits()
    }
}

/// A non-zero base for a setting whose default is 0: its table minimum when that is above 0, else half its maximum, else 1. The
/// animator multiplies by up to 1.01 (twice for integers), so a base of 0 would never move.
fn base_for(meta: &SettingMeta, default: f32) -> f32 {
    if default != 0.0 {
        return default;
    }
    match (meta.min, meta.max) {
        (Some(min), _) if min > 0.0 => min as f32,
        (_, Some(max)) if max > 0.0 => (max / 2.0) as f32,
        _ => 1.0,
    }
}

/// A non-zero base for a zone field that is 0 (the table of settings does not cover zones).
fn zone_base(field: &str, current: f32) -> f32 {
    if current != 0.0 {
        current
    } else if field.ends_with("Absolute") {
        100.0
    } else {
        0.1
    }
}

/// The animator of the guard: `key` × a ramp. Floats and zone fields go from 1 to 1.01 over 1,000 simulated seconds: the factor moves
/// about 1e-6 at every 0.1 s evaluation, so the stored `f32` takes a new value at every one. An integer is truncated, so it goes from
/// 1 to 2 over 6 seconds (a new integer about every evaluation).
fn ramp_animator(case: &Case) -> SettingsChanger {
    let (seconds, rise) = match case.kind {
        SettingKind::Int => (6.0, 1.0),
        _ => (RAMP_SECONDS, RAMP_RISE),
    };
    SettingsChanger {
        name: format!("guard {}", case.key),
        settings_bases: vec![SettingBase {
            key: case.key.clone(),
            base: case.base,
        }],
        points: vec![
            SplinePoint::new(0.0, 1.0),
            SplinePoint::new(seconds, 1.0 + rise),
        ],
        repeat: true,
        start: 0.0,
    }
}

/// The stored value of the animated key, as bits: what a setting really holds (a zone field in its zone's config).
fn stored_bits(world: &World, key: &str) -> u32 {
    if let Some((id, field)) = super::parse_zone_setting_key(key) {
        let zone = world
            .zones
            .zones
            .iter()
            .find(|zone| zone.config.runtime_zone_id() == id)
            .expect("the zone of the key");
        return zone_field(&zone.config, field).to_bits();
    }
    let value = world
        .settings
        .scenario
        .get_by_key(key)
        .or_else(|| world.settings.independents.get_by_key(key))
        .expect("a known setting");
    match value {
        SettingValue::Float(value) => value.to_bits(),
        SettingValue::Int(value) => value as u32,
        SettingValue::Bool(value) => u32::from(value),
    }
}

/// What a measured window gave: the work, and whether the stored value of the animated key took another value during it.
struct Measured {
    work: Work,
    moved: bool,
}

/// Runs `world` through the warm-up and the measured window and returns what the layer did in the window, and whether `key` moved.
fn measure(mut world: World, key: &str) -> Measured {
    world.run(WARM_UP_TICKS);
    let before = world.pellet_sleep_stats();
    let corpses_before = world.corpse_sleep_stats();
    let bits = stored_bits(&world, key);
    world.run(MEASURED_TICKS);
    Measured {
        work: Work::between(
            before,
            world.pellet_sleep_stats(),
            world.pellets.len(),
            (corpses_before, world.corpse_sleep_stats()),
        ),
        moved: stored_bits(&world, key) != bits,
    }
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

/// Every setting an animator may move (scenario, then independent), from the tables, each with a non-zero base.
fn animatable_cases() -> Vec<Case> {
    let settings = SimSettings::game_defaults();
    let scenario = ScenarioSettings::SETTINGS
        .iter()
        .map(|meta| (meta, settings.scenario.get_by_key(meta.key)));
    let independent = IndependentSettings::SETTINGS
        .iter()
        .map(|meta| (meta, settings.independents.get_by_key(meta.key)));
    scenario
        .chain(independent)
        .filter(|(meta, _)| meta.animatable)
        .filter_map(|(meta, value)| {
            let default = base_of(value?);
            Some(Case {
                key: meta.key.to_owned(),
                kind: meta.kind,
                default,
                base: if meta.kind == SettingKind::Bool {
                    default
                } else {
                    base_for(meta, default)
                },
            })
        })
        .collect()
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
        let plain = measure(resting_world(zones, None), "dragCoefficient").work;
        assert!(
            plain.asleep * 10 >= plain.pellets * 9,
            "zones {zones}: only {} of {} pellets asleep: {plain:?}",
            plain.asleep,
            plain.pellets
        );
        assert!(plain.pellets >= PELLETS, "{plain:?}");
        // Corpses rest too: a guard over corpses needs corpses that sleep (SPEC-054 D10).
        assert!(
            plain.corpses_asleep * 10 >= CORPSES * 9,
            "zones {zones}: only {} of {CORPSES} corpses asleep: {plain:?}",
            plain.corpses_asleep
        );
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
        corpses_slept: 2,
        corpses_changed: 1,
        corpses_touched: 0,
        corpses_asleep: 199,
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
    // Corpses: 20 changes of a key that wake every one of 200 are a storm; a few more than the plain world are noise.
    let corpse_noise = Work {
        corpses_changed: 15,
        corpses_slept: 17,
        ..plain
    };
    assert_eq!(corpse_noise.excess_over(plain), None);
    let corpse_storm = Work {
        corpses_changed: 20 * 200,
        corpses_slept: 20 * 200,
        corpses_asleep: 0,
        ..plain
    };
    let complaint = corpse_storm
        .excess_over(plain)
        .expect("a corpse storm is flagged");
    assert!(
        complaint.contains("4000 resting corpses woken by a change"),
        "{complaint}"
    );
    assert!(
        complaint.contains("4000 resting corpses put to sleep again"),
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
    let settings = animatable_cases();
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
            .any(|case| case.key == "dragCoefficient" && case.base == 5.0)
    );
    assert!(settings.iter().any(|case| case.key == "biomassDensity"));
    // Settings that are 0 by default get a base that is not 0 and lies inside their table range (the plain world holds it too).
    for key in ["redDeathFill", "fatSustain"] {
        let case = settings.iter().find(|case| case.key == key).expect(key);
        let meta = ScenarioSettings::meta(key).unwrap();
        assert_eq!(case.default, 0.0, "{key}");
        assert!(case.has_own_base() && case.base != 0.0, "{key}: {case:?}");
        let (min, max) = (meta.min.unwrap(), meta.max.unwrap());
        assert!(
            (min..=max).contains(&f64::from(case.base * 1.01)),
            "{key}: {case:?}"
        );
    }
    // Floats and integers all have a base that moves; only booleans keep their value (a boolean has no factor to multiply).
    assert!(
        settings
            .iter()
            .all(|case| case.kind == SettingKind::Bool || case.base != 0.0)
    );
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

/// The guard over the settings tables: no animated setting makes the resting world do more than the plain one by more than the bound, and
/// every float and integer setting really takes other values while it is animated (a guard that animates nothing passes anything).
///
/// Booleans are run too (the animator marks the settings dirty and the world propagates them at every evaluation) but cannot be moved:
/// the animator writes a float and `set_raw` refuses a float for a boolean. They are listed in the output as propagated only.
///
/// SPEC-053 is the fix for `dragCoefficient`, which fails here until it lands (the resting-pellet layer wakes every sleeper when the
/// bits of the drag change). The test lists every setting that fails, not just the first.
#[test]
fn animating_any_setting_leaves_a_resting_world_resting() {
    let plain_default = measure(resting_world(false, None), "dragCoefficient").work;
    assert!(
        plain_default.asleep * 10 >= plain_default.pellets * 9,
        "{plain_default:?}"
    );
    let cases = animatable_cases();
    let (mut failures, mut moved, mut propagated_only) = (Vec::new(), Vec::new(), Vec::new());
    for case in &cases {
        // A setting animated from a base other than its default is compared with a world that holds that base.
        let plain = if case.has_own_base() {
            measure(resting_world(false, Some(case)), &case.key).work
        } else {
            plain_default
        };
        let result = measure(
            animated(resting_world(false, Some(case)), ramp_animator(case)),
            &case.key,
        );
        if let Some(complaint) = result.work.excess_over(plain) {
            failures.push(format!("  {}: {complaint}", case.key));
        }
        match (result.moved, case.kind) {
            (true, _) => moved.push(case.key.as_str()),
            (false, SettingKind::Bool) => propagated_only.push(case.key.as_str()),
            (false, _) => failures.push(format!(
                "  {}: the animator moved nothing (base {}, a {:?} setting): the guard did not test it",
                case.key, case.base, case.kind
            )),
        }
    }
    eprintln!(
        "settings animated: {} moved a stored value ({}); {} only propagated, booleans an animator cannot move: {}",
        moved.len(),
        moved.join(", "),
        propagated_only.len(),
        propagated_only.join(", ")
    );
    assert!(
        failures.is_empty(),
        "animating these settings made the resting world do work or was not tested ({} problems in {} settings):\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

/// The same for the fields of a zone, in a world whose zones grow pellets, each from a base that is not 0.
#[test]
fn animating_any_zone_field_leaves_a_resting_world_resting() {
    let template = resting_world(true, None);
    let zone = template.zones.zones.first().expect("a zone");
    let id = zone.config.runtime_zone_id();
    let cases: Vec<Case> = ZONE_FIELDS
        .iter()
        .map(|field| {
            let current = zone_field(&zone.config, field);
            Case {
                key: format!("Zone({id}).{field}"),
                kind: SettingKind::Float,
                default: current,
                base: zone_base(field, current),
            }
        })
        .collect();
    let plain_default = measure(template, &cases[0].key).work;
    let mut failures = Vec::new();
    for case in &cases {
        let plain = if case.has_own_base() {
            measure(resting_world(true, Some(case)), &case.key).work
        } else {
            plain_default
        };
        let result = measure(
            animated(resting_world(true, Some(case)), ramp_animator(case)),
            &case.key,
        );
        if let Some(complaint) = result.work.excess_over(plain) {
            failures.push(format!("  {}: {complaint}", case.key));
        }
        if !result.moved {
            failures.push(format!(
                "  {}: the animator moved nothing (base {}): the guard did not test it",
                case.key, case.base
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "animating these zone fields made the resting world do work or was not tested ({} problems in {} fields):\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}
