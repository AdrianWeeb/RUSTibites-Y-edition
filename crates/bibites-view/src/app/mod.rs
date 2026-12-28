//! Viewer application state: world loading, deterministic fixed-step playback,
//! input handling and the data shown in the HUD/selection panel.
//!
//! The app never touches the simulation's randomness: it only calls
//! [`World::tick`] at the world's own fixed timestep, so watching a world in the
//! viewer yields bit-identical results to running it headless with the same seed
//! and tick count (there is a regression test for exactly this).

pub mod autopanner;
pub mod importer;
pub mod machine_calibration;
pub mod pacing;
pub mod selection;
pub mod sim_thread;
pub mod tick_overlap;
pub mod tick_probe;
pub mod time_format;
pub mod time_keeper;
pub mod user_settings;
pub mod warnings;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bibites_core::body::{BibiteSpawn, SpawnVitals};
use bibites_core::brain::{ALL_OUTPUTS, Brain, N_OUTPUTS};
use bibites_core::genome::{Gene, Genome, GenomeMeta, N_GENES};
use bibites_core::ids::{BibiteId, SpeciesId};
use bibites_core::math::Vec2;
use bibites_core::settings::{GrowthAtSpawn, SimSettings, Tagging};
use bibites_core::world::{ScenarioData, SlowMotionMode, TemplateSource, World};
use bibites_io::storage::StoragePaths;

mod animator_actions;

use crate::assets::GameAssets;
use crate::render::{Camera, Scene, SceneOptions, build_scene, pigment_rgb, render_scene};
use crate::tail_mesh::TailState;
use crate::ui::{InspectorTab, OverlayKind, UiAction, UiInteraction};

/// Screen margin (logical px) kept around the world by camera fit.
pub const VIEW_MARGIN_PX: f32 = 24.0;
/// Minimum world-space extent of the default "fit bibites" view. A single
/// bibite is only ~13 world units long, so without a floor the camera would
/// zoom in absurdly far; 200 units frames a readable patch of world.
pub const MIN_VIEW_EXTENT_WORLD: f32 = 200.0;
/// The default view always shows at least this many body lengths of context.
pub const VIEW_BODY_LENGTH_FACTOR: f32 = 4.0;
/// Maximum world-space extent of the default view. Populations spread across a
/// huge scenario world (e.g. Ring's 100k-unit square) would otherwise produce a
/// whole-world fit where bibites are sub-pixel dots; beyond this extent the
/// default view anchors on a bibite instead.
pub const MAX_DEFAULT_VIEW_EXTENT_WORLD: f32 = 500.0;
/// Maximum species rows shown in the HUD legend.
pub const MAX_HUD_SPECIES: usize = 8;
/// Catch-up cap: at most this many simulation ticks per frame. When the viewer
/// cannot keep up (slow machine, huge population) it drops backlog instead of
/// spiralling; the simulation itself is unaffected.
pub const MAX_CATCHUP_TICKS: u32 = 32;

/// The most ticks a frame may run in a world whose ticks are cheap (see [`App::catchup_cap`]).
pub const MAX_CHEAP_CATCHUP_TICKS: u32 = 2_000;

/// `RUSTIBITES_FRAME_PAD_MS=N`: every frame of the window takes N milliseconds longer to be shown (a model of a big window on a slow graphics card, to look at the
/// frame pacing: the window sleeps before it presents). Unset or 0: nothing.
#[must_use]
pub fn frame_pad() -> Option<std::time::Duration> {
    static PAD: std::sync::OnceLock<Option<std::time::Duration>> = std::sync::OnceLock::new();
    *PAD.get_or_init(|| {
        std::env::var("RUSTIBITES_FRAME_PAD_MS")
            .ok()
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|ms| *ms > 0.0)
            .map(|ms| std::time::Duration::from_secs_f64(ms / 1000.0))
    })
}

/// `RUSTIBITES_LEGACY_PACING=1`: the frame pacing of the builds before 2026-11-23 (the ticks' room is a frame of the minimum FPS whatever the drawing takes, and the
/// minimum-FPS rule takes the time scale down whenever the frames are slow, even when they are slow for the drawing and not for the ticks), to compare with.
fn legacy_pacing() -> bool {
    static LEGACY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LEGACY
        .get_or_init(|| std::env::var("RUSTIBITES_LEGACY_PACING").is_ok_and(|value| value != "0"))
}
/// Time-speed range of `TimeController.targetTimeScale` (0.1..100); keys `1`..`8`
/// select presets inside it.
pub const MAX_SPEED: f32 = 100.0;
/// Lower bound of the time-speed slider.
pub const MIN_SPEED: f32 = 0.1;
/// Seconds between HUD population refreshes.
pub const HUD_REFRESH_SECS: f32 = 0.2;
/// Frames in a row that only watch before the world moves to the simulation thread (so that a click or a hotkey that follows
/// a moment of watching does not pay for the move and the move back).
pub const LIGHT_FRAMES_BEFORE_AWAY: u32 = 20;
/// The most auto-panner steps made at once when the world comes back from the simulation thread (the auto-panner moves with
/// every tick, and the ticks of the time away are made up for; a step costs about a hundred nanoseconds).
const AUTOPAN_CATCH_UP_LIMIT: u64 = 2_000_000;

// ---------------------------------------------------------------------------
// World loading
// ---------------------------------------------------------------------------

/// A world ready to be shown, plus a human-readable source label.
pub struct LoadedWorld {
    /// Simulation world.
    pub world: World,
    /// Source description shown in the HUD (scenario/save/genome name).
    pub label: String,
    /// Number of bibites spawned while preparing the world.
    pub spawned: usize,
}

impl LoadedWorld {
    /// Loads a world from a save/scenario `.zip` or a `.bb8`/`.bb8template`
    /// genome.
    ///
    /// * `input = None` builds a generated starter world with `fallback_bibites`
    ///   adult starter bibites (used for the "just run it" experience).
    /// * `.zip` files are tried as scenarios first, then as saves, mirroring the
    ///   CLI's `run` command.
    /// * `.bb8`/`.bb8template` files spawn a single bibite in a default world,
    ///   exactly like `rustibites run <genome>`.
    ///
    /// `threads` follows [`World::set_threads`] semantics (`0` = automatic).
    pub fn load(
        input: Option<&Path>,
        seed: u64,
        fallback_bibites: usize,
        threads: usize,
    ) -> Result<Self, String> {
        let mut loaded = match input {
            None => starter_world(seed, fallback_bibites)?,
            Some(path) => {
                let extension = path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                match extension.as_str() {
                    "zip" => load_zip(path, seed)?,
                    "bb8" | "bb8template" => load_genome_world(path, seed)?,
                    other => {
                        return Err(format!(
                            "unsupported file type `.{other}` for {}: expected a `.zip` \
                             world/save/scenario or a `.bb8`/`.bb8template` genome",
                            path.display()
                        ));
                    }
                }
            }
        };
        loaded.world.set_threads(threads);
        Ok(loaded)
    }
}

impl LoadedWorld {
    /// Builds the world of `ScenarioSelectorPanel.StartChallenge`: the scenario with the champion's row added (tagged `Champion`,
    /// `LoadForChampion`), plus the challenge's setup when it is started as a challenge. A scenario that is not a challenge, or a
    /// challenge started without a champion (its button stays disabled in the game), is an error.
    pub fn load_challenge_start(
        start: &crate::challenge_run::ChallengeStart,
        seed: u64,
        threads: usize,
    ) -> Result<(Self, Option<crate::challenge_run::ChallengeSetup>), String> {
        let bundle =
            bibites_io::load_scenario_bundle(&start.scenario).map_err(|error| error.to_string())?;
        let challenge = bundle.settings_file.challenge.clone();
        if start.as_challenge && challenge.is_none() {
            return Err(format!("{} is not a challenge", start.scenario.display()));
        }
        if start.as_challenge && start.champion.is_none() {
            return Err("a challenge needs a champion".to_owned());
        }
        // `BibiteSettings.LoadForChampion`: the champion is always tagged `Champion` (custom tagging).
        let mut parameters =
            challenge.unwrap_or_else(bibites_core::settings::ChallengeParameters::game_defaults);
        let extra = start.champion.as_ref().map(|champion| {
            let mut row = parameters.champion.clone();
            let file_name = champion
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            row.path = file_name;
            row.is_external = true;
            row.tagging = Tagging::CustomTagging;
            row.tag = "Champion".to_owned();
            row.total_spawned = 0;
            (row, champion.path.as_path())
        });
        if let Some((row, _)) = extra.as_ref() {
            parameters.champion = row.clone();
        }
        let mut loaded = load_scenario_with(&start.scenario, seed, extra)?;
        loaded.world.set_threads(threads);
        let setup = match (&start.champion, start.as_challenge) {
            (Some(champion), true) => Some(crate::challenge_run::ChallengeSetup {
                scenario: start.scenario.clone(),
                name: bundle.info.name.clone(),
                description: bundle.info.description.clone(),
                stars: [0, 1, 2].map(|index| bundle.info.stars[index].clone().unwrap_or_default()),
                parameters,
                champion: champion.clone(),
            }),
            _ => None,
        };
        Ok((loaded, setup))
    }
}

/// Builds a default world seeded with `count` starter adult bibites.
fn starter_world(seed: u64, count: usize) -> Result<LoadedWorld, String> {
    let settings = SimSettings::game_defaults();
    let scenario = ScenarioData::with_default_zone_group();
    let mut world = World::new(settings, scenario, seed)
        .map_err(|error| format!("could not build starter world: {error}"))?;
    let _ = world.seed_scenario_world();
    let count = count.max(1);
    for index in 0..count {
        spawn_one(
            &mut world,
            &Genome::starter(),
            &GenomeMeta::default(),
            &Brain::starter(),
            SpawnVitals::Adult,
            index as u64,
        )?;
    }
    Ok(LoadedWorld {
        world,
        label: format!("generated starter world ({count} bibites)"),
        spawned: count,
    })
}

/// Loads a `.zip` as a scenario, falling back to the save format.
fn load_zip(path: &Path, seed: u64) -> Result<LoadedWorld, String> {
    match load_scenario(path, seed) {
        Ok(loaded) => Ok(loaded),
        Err(scenario_error) => load_save(path, seed).map_err(|save_error| {
            format!(
                "{} is neither a scenario ({scenario_error}) nor a save ({save_error})",
                path.display()
            )
        }),
    }
}

/// Builds a fresh world from a scenario bundle and spawns its starting rows.
///
/// This mirrors `bibites-cli`'s `run <scenario.zip>` path (the viewer must not
/// edit the CLI, so the wiring is repeated here deliberately).
fn load_scenario(path: &Path, seed: u64) -> Result<LoadedWorld, String> {
    load_scenario_with(path, seed, None)
}

/// [`load_scenario`] with one more spawn row and its template file, added to the scenario's own rows before the world is built
/// (a challenge's champion: `ScenarioSelectorPanel.StartChallenge` adds `championSettings` to `ScenarioSettings.bibites`, so the
/// spawner's first pass already spawns it).
fn load_scenario_with(
    path: &Path,
    seed: u64,
    extra: Option<(bibites_core::settings::BibiteSpawn, &Path)>,
) -> Result<LoadedWorld, String> {
    let mut bundle = bibites_io::load_scenario_bundle(path).map_err(|error| error.to_string())?;
    let label = format!(
        "scenario {} ({})",
        bundle.info.name, bundle.info.version_text
    );
    let mut templates = bundle.templates;
    if let Some(dir) = default_templates_dir() {
        let external = load_template_dir(&dir)?;
        if !external.is_empty() {
            eprintln!(
                "loaded {} template(s) from {}",
                external.len(),
                dir.display()
            );
        }
        templates.extend(external);
    }
    if let Some((row, template_file)) = extra {
        // The champion's file is registered under its own file name when the Library folder did not already bring it
        // (a template of the Saved tab, or one from another folder).
        let file_name = template_file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !templates.iter().any(|(name, _)| *name == file_name) {
            let loaded = bibites_io::load_template(template_file)
                .or_else(|_| bibites_io::load_genome(template_file))
                .map_err(|error| format!("champion {}: {error}", template_file.display()))?;
            templates.push((file_name, loaded));
        }
        bundle.scenario.bibite_spawns.push(row);
    }
    let mut world = World::new(bundle.settings, bundle.scenario, seed)
        .map_err(|error| format!("could not build scenario world: {error}"))?;
    let _ = world.seed_scenario_world();
    // Same fresh-scenario spawner as `rustibites run <scenario.zip>`: one bibite
    // immediately, then `virginSpawnRate` (default 1 Hz) until each spawn row's
    // minimum is met. (The old up-front mass spawn made the viewer start with the
    // full population, unlike the game and the CLI.)
    let template_sources: Vec<TemplateSource> = templates
        .iter()
        .map(|(name, loaded)| {
            TemplateSource::new(
                name.clone(),
                loaded.genome.clone(),
                loaded.meta.clone(),
                loaded.brain.clone(),
            )
            .with_species_name(Some(loaded.game_species_name(name)))
        })
        .collect();
    world.set_templates(template_sources);
    let spawned = world.start_fresh_scenario_spawner();
    Ok(LoadedWorld {
        world,
        label,
        spawned,
    })
}

/// `SaveSystem.LoadWorld` -> `SimulationManager.ResumeSpawners` -> `BibiteSpawner.StartSpawner`: a loaded world runs its default-bibite spawner like a new one (a save whose
/// scenario has a default bibite below its minimum spawns more of it). The templates the rows name are read from the player's folders (a save's own are put there on load).
fn resume_spawner_of_loaded_world(world: &mut World, storage: &bibites_io::storage::StoragePaths) {
    if world.bibite_spawns.is_empty() {
        return;
    }
    let mut sources: Vec<TemplateSource> = world.templates.clone();
    for row in world.bibite_spawns.clone() {
        let file_name = row
            .path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&row.path)
            .to_owned();
        if file_name.is_empty()
            || sources
                .iter()
                .any(|source| source.name == file_name || source.name == row.path)
        {
            continue;
        }
        let candidates = [
            PathBuf::from(&row.path),
            storage.templates_dir().join(&file_name),
            storage.bibites_dir().join(&file_name),
        ];
        let Some(path) = candidates.iter().find(|path| path.is_file()) else {
            continue;
        };
        if let Ok(loaded) =
            bibites_io::load_template(path).or_else(|_| bibites_io::load_genome(path))
        {
            let species_name = loaded.game_species_name(&file_name);
            sources.push(
                TemplateSource::new(file_name, loaded.genome, loaded.meta, loaded.brain)
                    .with_species_name(Some(species_name)),
            );
        }
    }
    world.set_templates(sources);
    let _ = world.resume_spawner_after_load();
}

/// Builds a world from a save `.zip`.
fn load_save(path: &Path, seed: u64) -> Result<LoadedWorld, String> {
    let mut contents =
        bibites_io::load_world_contents(path, None).map_err(|error| error.to_string())?;
    contents
        .corpses_to_meat()
        .map_err(|error| error.to_string())?;
    contents.seed = seed;
    let label = format!("save {} ({})", contents.scene.name, contents.scene.version);
    let spawned = contents.bibites.len();
    let mut world = World::from_contents(contents)
        .map_err(|error| format!("could not build world from save: {error}"))?;
    resume_spawner_of_loaded_world(
        &mut world,
        &bibites_io::storage::StoragePaths::default_content(),
    );
    Ok(LoadedWorld {
        world,
        label,
        spawned,
    })
}

/// Builds a default world with a single bibite loaded from a genome file.
fn load_genome_world(path: &Path, seed: u64) -> Result<LoadedWorld, String> {
    let is_template = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("bb8template"));
    let loaded = if is_template {
        bibites_io::load_template(path)
    } else {
        bibites_io::load_genome(path)
    }
    .map_err(|error| error.to_string())?;

    let mut world = World::new(
        SimSettings::game_defaults(),
        ScenarioData::with_default_zone_group(),
        seed,
    )
    .map_err(|error| format!("could not build world: {error}"))?;
    let _ = world.seed_scenario_world();
    spawn_one(
        &mut world,
        &loaded.genome,
        &loaded.meta,
        &loaded.brain,
        SpawnVitals::Adult,
        0,
    )?;
    Ok(LoadedWorld {
        world,
        label: format!("genome {}", path.display()),
        spawned: 1,
    })
}

/// Spawns one bibite at a deterministic random position inside the world bounds.
///
/// `spawn_index` gives each spawn its own RNG stream: `Rng::fork` is
/// position-independent, so re-forking the same tag would stack every bibite at
/// the same spot.
fn spawn_one(
    world: &mut World,
    genome: &Genome,
    meta: &GenomeMeta,
    brain: &Brain,
    vitals: SpawnVitals,
    spawn_index: u64,
) -> Result<(), String> {
    let mut rng = world
        .rng
        .fork(0xB1B1_7E50 ^ spawn_index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let min = world.bounds.min();
    let max = world.bounds.max();
    let margin = (max - min).length() * 0.05;
    let low = min + Vec2::splat(margin);
    let high = max - Vec2::splat(margin);
    let pos = Vec2::new(rng.f32_range(low.x, high.x), rng.f32_range(low.y, high.y));
    let spawn = BibiteSpawn {
        pos,
        rot: rng.f32_range(0.0, std::f32::consts::TAU),
        vel: Vec2::ZERO,
        ang_vel: 0.0,
        genome: genome.clone(),
        meta: meta.clone(),
        // `CopyBrain` + `FinalizeEditing`: a spawned bibite's nodes start fresh, whatever values the template's brain was saved with.
        brain: {
            let mut fresh = brain.clone();
            fresh.reset_runtime_state(world.settings.brain_period());
            fresh
        },
        vitals,
        energy: None,
        health: None,
    };
    let id = world
        .bibites
        .spawn(spawn)
        .map_err(|error| format!("could not spawn bibite: {error}"))?;
    world.register_bibite(id);
    Ok(())
}

/// The installed game's user template folder, when present.
fn default_templates_dir() -> Option<PathBuf> {
    let user_profile = std::env::var_os("USERPROFILE")?;
    let dir = PathBuf::from(user_profile)
        .join("AppData")
        .join("LocalLow")
        .join("The Bibites")
        .join("The Bibites")
        .join("Bibites")
        .join("Templates");
    dir.is_dir().then_some(dir)
}

/// Loads every `.bb8template` in a directory (sorted by file name).
fn load_template_dir(dir: &Path) -> Result<Vec<(String, bibites_io::LoadedGenome)>, String> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|error| {
            format!(
                "could not read template directory {}: {error}",
                dir.display()
            )
        })?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("bb8template"))
        })
        .collect();
    paths.sort();
    let mut templates = Vec::with_capacity(paths.len());
    for path in paths {
        match bibites_io::load_template(&path) {
            Ok(loaded) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                templates.push((name, loaded));
            }
            // User template folders can contain broken files; one bad file must
            // not stop the viewer from opening a world.
            Err(error) => eprintln!(
                "warning: skipping unreadable template {}: {error}",
                path.display()
            ),
        }
    }
    Ok(templates)
}

// ---------------------------------------------------------------------------
// Overlay data
// ---------------------------------------------------------------------------

/// One active species row in the HUD legend.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeciesLegendEntry {
    /// Persistent species id.
    pub id: u32,
    /// Display name (`genus + epithet`).
    pub name: String,
    /// Living members + incubating eggs (game `Species.count`).
    pub count: u32,
    /// Swatch colour derived from the founder's skin-pigment genes.
    pub color: [u8; 3],
}

/// Aggregated world statistics shown in the HUD.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudInfo {
    /// Living bibites (corpses excluded).
    pub population: u32,
    /// Corpse bodies still in the body store.
    pub corpses: u32,
    /// Eggs incubating.
    pub eggs: u32,
    /// Active species count (game `activeSpeciesList`).
    pub species: u32,
    /// Mean generation of living bibites.
    pub generation_mean: f32,
    /// Mean age of living bibites, in simulated hours.
    pub age_mean_hours: f32,
    /// Live plant pellets.
    pub plant_pellets: u32,
    /// Live meat pellets.
    pub meat_pellets: u32,
    /// Plant pellet energy (E).
    pub plant_biomass: f32,
    /// Meat pellet energy (E).
    pub meat_biomass: f32,
    /// Active species legend (largest species first, capped at
    /// [`MAX_HUD_SPECIES`]).
    pub species_legend: Vec<SpeciesLegendEntry>,
}

impl HudInfo {
    /// Reads population aggregates in constant time; the capped legend visits active species.
    #[must_use]
    pub fn collect(world: &mut World) -> Self {
        let mut info = Self {
            eggs: world.eggs.len() as u32,
            species: world.species.active_species_count() as u32,
            ..Self::default()
        };
        let (population, corpses, generation_mean, age_mean_hours) = world.hud_population_stats();
        info.population = population;
        info.corpses = corpses;
        info.generation_mean = generation_mean;
        info.age_mean_hours = age_mean_hours;
        let counts = world.pellets.counts();
        info.plant_pellets = counts.plant_count;
        info.meat_pellets = counts.meat_count;
        info.plant_biomass = counts.plant_biomass as f32;
        info.meat_biomass = counts.meat_biomass as f32;

        // Species legend: the game's template snapshot carries the founder's
        // genome, so its ColorR/G/B genes are the best available species swatch.
        let mut legend: Vec<SpeciesLegendEntry> = world
            .species
            .active_species()
            .iter()
            .filter_map(|species_id| {
                let record = world.species.get(*species_id)?;
                // `GenesToColor` of the founder's pigment genes: the colour its lineage mesh uses.
                let color = pigment_rgb([
                    record.template.genome.gene(Gene::ColorR),
                    record.template.genome.gene(Gene::ColorG),
                    record.template.genome.gene(Gene::ColorB),
                ]);
                Some(SpeciesLegendEntry {
                    id: species_id.value(),
                    name: record.name(),
                    count: record.stats.count,
                    color,
                })
            })
            .collect();
        legend.sort_by(|a, b| b.count.cmp(&a.count).then(a.id.cmp(&b.id)));
        legend.truncate(MAX_HUD_SPECIES);
        info.species_legend = legend;
        info
    }
}

/// What the inspector panels are about: the game's `GUIManager.target` of type `Bibite` (a living bibite or its
/// corpse) or `Egg`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionTarget {
    /// A bibite (`BibiteBody`).
    Bibite(BibiteId),
    /// An incubating egg (`EggHatching`).
    Egg(bibites_core::ids::EggId),
}

impl std::fmt::Display for SelectionTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bibite(id) => write!(f, "{id}"),
            Self::Egg(id) => write!(f, "egg {id}"),
        }
    }
}

/// Snapshot of the selected bibite or egg for the inspector panels.
///
/// For an egg the species, generation, genes, brain and colour are the egg's own (`BibiteGenes` and `NEATBrain` sit on the
/// egg object too, which is what the Genes and Brain panels read), [`SelectionPanel::egg`] holds what its Stats panel
/// shows, and the fields that only a living bibite has (organs, energy, health, age, travelled distance...) are zero.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionPanel {
    /// The bibite or egg this is a snapshot of, for display.
    pub target: SelectionTarget,
    /// The egg section of the Stats panel (`BibiteStatsPanel.UpdateEggStats`); `None` for a bibite.
    pub egg: Option<bibites_core::body::EggStatsView>,
    /// Assigned species id, when the world has one.
    pub species_id: Option<u32>,
    /// Species display name (`genus + epithet`), when assigned.
    pub species_name: String,
    /// Generation number.
    pub generation: u32,
    /// Age in simulated seconds.
    pub age_seconds: f32,
    /// Active energy (E).
    pub energy: f32,
    /// Maximum energy (E).
    pub max_energy: f32,
    /// Health (HP).
    pub health: f32,
    /// Maximum health (HP).
    pub max_health: f32,
    /// Body 1-D size.
    pub size: f32,
    /// Diet gene (0 herbivore .. 1 carnivore).
    pub diet: f32,
    /// Brain node count.
    pub brain_nodes: u32,
    /// Brain synapse count.
    pub brain_synapses: u32,
    /// Stomach content (u²).
    pub stomach: f32,
    /// Stomach capacity (u²).
    pub stomach_capacity: f32,
    /// Stored fat (u²).
    pub fat: f32,
    /// Maximum stored fat (u²).
    pub fat_max: f32,
    /// Fat inflation factor (0..=1).
    pub fat_inflate: f32,
    /// Egg-organ progress (integers are completed eggs).
    pub egg_progress: f32,
    /// Egg capacity (`floor(area / egg_size)`).
    pub egg_capacity: u32,
    /// `SizeRatio` gene (body size).
    pub size_gene: f32,
    /// `SpeedRatio` gene (metabolism speed).
    pub speed_gene: f32,
    /// The 15 brain outputs in enum order.
    pub brain_outputs: [f32; N_OUTPUTS],
    /// Corpse flag.
    pub is_corpse: bool,
    /// Speciation outlier flag.
    pub is_mutant: bool,
    /// Skin colour (0..=1): `GenesToColor` of the pigment genes, what the game's materials get.
    pub color: [f32; 3],
    /// Body mass (g, body + organs).
    pub mass: f32,
    /// Brain energy upkeep (E/s).
    pub brain_upkeep: f32,
    /// Base metabolism (E/s).
    pub metabolism: f32,
    /// Body area (u²).
    pub body_area: f32,
    /// Armor shell thickness (u).
    pub armor_thickness: f32,
    /// Armor shell strength.
    pub armor_strength: f32,
    /// All 35 gene values (genes tab).
    pub genes: [f32; N_GENES],
    /// Body length (`bodyLength`, u).
    pub body_length: f32,
    /// Real body area incl. inflation (`realBodyArea`, u2).
    pub real_body_area: f32,
    /// Signed forward velocity (`SignedVelocity`).
    pub signed_velocity: f32,
    /// Total distance travelled (`totalTravel`).
    pub travelled: f32,
    /// Eggs laid (`nEggsLaid`).
    pub eggs_laid: u32,
    /// Bibites bitten (`bibitesBitten`).
    pub bibites_bitten: u32,
    /// Total damage dealt by bites (`totalDamageDealt`).
    pub damage_dealt: f32,
    /// Species tag (`BibiteGenes.speciesTag`), if any.
    pub species_tag: Option<String>,
    /// Gene values of the bibite's species template (for the Genes panel's
    /// difference column).
    pub species_genes: Option<[f32; N_GENES]>,
    /// Gene / brain distance to the species template divided by the used species
    /// span (`GenesPanel.cs:66`, `BrainPanel.cs:38`), as fractions.
    pub gene_distance: Option<f32>,
    /// See [`SelectionPanel::gene_distance`].
    pub brain_distance: Option<f32>,
    /// Living children and unhatched eggs of this bibite (`eggLayer.children.Count`).
    pub alive_children: u32,
    /// Times attacked (`timesAttacked`).
    pub times_attacked: u32,
    /// Total damage suffered (`totalDamageSuffered`).
    pub damage_received: f32,
    /// Biology tab rows (`BiologyPanel`): label and formatted value.
    pub biology: Vec<(&'static str, String)>,
    /// What the Internals picture of the Biology tab is drawn from (a bibite only).
    pub internals: Option<crate::internals::Params>,
    /// Whether the bibite is dead (`BiologyPanel.CheckAndSetAliveOrDead`).
    pub dead: bool,
    /// `BibiteGrowth.maturity`, the Biology panel's Growth bar.
    pub maturity: f32,
    /// `BibiteBody.age` (hours), the Age bar.
    pub age_hours: f32,
    /// `BibiteBody.agingThreshold` (hours), the Age bar's marker.
    pub aging_threshold: f32,
    /// `BibiteBody.EnergyFlowRate` (E/s): the Biology panel's Flow bar.
    pub energy_flow: f32,
    /// What the Biology panel's organ pop-ups show (a bibite only).
    pub organs: Option<crate::biology_popups::OrganInfo>,
    /// The stomach as the Biology panel shows it (a bibite only).
    pub stomach_info: Option<crate::internals::StomachInfo>,
    /// Brain tab rows: network size, every output then every input with its live value.
    pub brain_rows: Vec<(&'static str, String)>,
}

impl SelectionPanel {
    /// Looks up a bibite and snapshots its vitals.
    #[must_use]
    pub fn collect(world: &World, id: BibiteId) -> Option<Self> {
        let (record, motion) = world.bibites.get_with_motion(id)?;
        let species_id = record.meta.species;
        let species_name = species_name_of(world, species_id);
        let mut brain_outputs = [0.0; N_OUTPUTS];
        for output in ALL_OUTPUTS {
            brain_outputs[output.index()] = record.brain.output_value(output);
        }
        Some(Self {
            target: SelectionTarget::Bibite(id),
            egg: None,
            species_id: species_id.map(SpeciesId::value),
            species_name,
            generation: record.meta.generation,
            age_seconds: record.clock.time_alive,
            energy: record.body.energy.amount,
            max_energy: record.body.energy.max_amount,
            health: record.body.health.amount,
            max_health: record.body.health.max_amount,
            size: record.body.geometry.d1_size,
            diet: record.genome.gene(Gene::Diet),
            brain_nodes: record.brain.node_count() as u32,
            brain_synapses: record.brain.synapse_count() as u32,
            stomach: record.stomach.total_content,
            stomach_capacity: record.stomach.area,
            fat: record.fat.amount,
            fat_max: record.fat.max_amount,
            fat_inflate: record.fat.inflate_factor,
            egg_progress: record.egg_layer.progress,
            egg_capacity: record.egg_layer.capacity,
            size_gene: record.genome.gene(Gene::SizeRatio),
            speed_gene: record.genome.gene(Gene::SpeedRatio),
            brain_outputs,
            is_corpse: record.is_corpse,
            is_mutant: record.meta.is_mutant,
            color: crate::assets::genes_to_color(record.color[0], record.color[1], record.color[2]),
            mass: motion.mass,
            brain_upkeep: record.derived.brain_upkeep,
            metabolism: record.body.metabolism,
            body_area: record.body.geometry.base_body_area,
            armor_thickness: record.armor.thickness,
            armor_strength: record.armor.strength,
            genes: *record.genome.values(),
            body_length: record.body.geometry.body_length,
            real_body_area: record.body.geometry.real_body_area,
            signed_velocity: record.propulsion.signed_velocity,
            travelled: record.propulsion.total_travel,
            eggs_laid: record.egg_layer.n_laid,
            bibites_bitten: record.mouth.bibites_bitten,
            damage_dealt: record.mouth.total_damage_dealt,
            species_tag: record
                .meta
                .species_tag
                .clone()
                .filter(|tag| !tag.is_empty()),
            species_genes: species_id
                .and_then(|species| world.species.get(species))
                .map(|species| *species.template.genome.values()),
            gene_distance: species_distance(world, species_id, |template| {
                template.gene_distance(&record.genome)
            }),
            brain_distance: species_distance(world, species_id, |template| {
                template.brain_distance(&record.brain, &world.settings)
            }),
            alive_children: alive_children(world, id),
            times_attacked: record.body.times_attacked,
            damage_received: record.body.total_damage_suffered,
            biology: biology_rows(record, motion),
            internals: Some(crate::internals::params_of(record)),
            // With the world's clock: the picture digests by the simulated time that passed, as the game's does.
            stomach_info: Some(crate::internals::StomachInfo {
                sim_time: world.clock.time_secs(),
                ..crate::internals::stomach_info_of(record, &world.settings)
            }),
            organs: Some(crate::biology_popups::organ_info_of(
                record,
                motion,
                &world.settings,
            )),
            energy_flow: record.energy_flow_rate(&world.settings),
            dead: record.body.dead,
            maturity: record.growth.maturity(&record.growth_genes),
            age_hours: record.clock.time_alive / 3600.0,
            aging_threshold: world.settings.scenario.ageing_threshold
                / record.body.params.metabolic_rate,
            brain_rows: brain_rows(record),
        })
    }

    /// Looks up an egg and snapshots what the inspector panels show for it (`BibiteStatsPanel.FillPanel` with an
    /// `EggHatching` target). `BibiteGenes` and `NEATBrain` are components of the egg, so the Genes and Brain panels work
    /// on the egg's own genes and brain; the Biology panel does not exist for an egg.
    #[must_use]
    pub fn collect_egg(world: &World, id: bibites_core::ids::EggId) -> Option<Self> {
        let record = world.eggs.get(id)?;
        let species_id = record.meta.species;
        let genes = *record.genome.values();
        Some(Self {
            target: SelectionTarget::Egg(id),
            egg: Some(record.stats_view(&world.settings)),
            species_id: species_id.map(SpeciesId::value),
            species_name: species_name_of(world, species_id),
            generation: record.meta.generation,
            age_seconds: 0.0,
            energy: record.hatch.energy,
            max_energy: record.hatch.energy,
            health: 0.0,
            max_health: 0.0,
            size: record.size_gene,
            diet: record.genome.gene(Gene::Diet),
            brain_nodes: record.brain.node_count() as u32,
            brain_synapses: record.brain.synapse_count() as u32,
            stomach: 0.0,
            stomach_capacity: 0.0,
            fat: 0.0,
            fat_max: 0.0,
            fat_inflate: 0.0,
            egg_progress: 0.0,
            egg_capacity: 0,
            size_gene: record.genome.gene(Gene::SizeRatio),
            speed_gene: record.genome.gene(Gene::SpeedRatio),
            brain_outputs: [0.0; N_OUTPUTS],
            is_corpse: false,
            is_mutant: record.meta.is_mutant,
            color: crate::assets::genes_to_color(genes[5], genes[6], genes[7]),
            mass: 0.0,
            brain_upkeep: 0.0,
            metabolism: 0.0,
            body_area: 0.0,
            armor_thickness: 0.0,
            armor_strength: 0.0,
            genes,
            body_length: 0.0,
            real_body_area: 0.0,
            signed_velocity: 0.0,
            travelled: 0.0,
            eggs_laid: 0,
            bibites_bitten: 0,
            damage_dealt: 0.0,
            species_tag: record
                .meta
                .species_tag
                .clone()
                .filter(|tag| !tag.is_empty()),
            species_genes: species_id
                .and_then(|species| world.species.get(species))
                .map(|species| *species.template.genome.values()),
            gene_distance: species_distance(world, species_id, |template| {
                template.gene_distance(&record.genome)
            }),
            brain_distance: species_distance(world, species_id, |template| {
                template.brain_distance(&record.brain, &world.settings)
            }),
            alive_children: 0,
            times_attacked: 0,
            damage_received: 0.0,
            biology: Vec::new(),
            internals: None,
            stomach_info: None,
            organs: None,
            energy_flow: 0.0,
            dead: false,
            maturity: 0.0,
            age_hours: 0.0,
            aging_threshold: 1.0,
            brain_rows: Vec::new(),
        })
    }
}

/// A species' display name; "unassigned" for a bibite that belongs to none.
fn species_name_of(world: &World, species: Option<SpeciesId>) -> String {
    species
        .and_then(|species| world.species.get(species))
        .map(|species| species.name())
        .unwrap_or_else(|| "unassigned".to_owned())
}

/// Brain tab rows: node/synapse counts, the 15 outputs and the 30 inputs with
/// their live values, labelled with the game's node names.
fn brain_rows(record: &bibites_core::body::BibiteRecord) -> Vec<(&'static str, String)> {
    use bibites_core::brain::{ALL_INPUTS, ALL_OUTPUTS};
    let mut rows = vec![(
        "network",
        format!(
            "{} nodes / {} synapses",
            record.brain.node_count(),
            record.brain.synapse_count()
        ),
    )];
    for output in ALL_OUTPUTS {
        rows.push((
            output.name(),
            format!("{:+.3}", record.brain.output_value(output)),
        ));
    }
    for input in ALL_INPUTS {
        rows.push((
            input.name(),
            format!("{:+.3}", record.brain.input_value(input)),
        ));
    }
    rows
}

/// One edit of the selected editor connection.
#[derive(Clone, Copy)]
enum SynapseEdit {
    /// Add to the weight.
    Weight(f32),
    /// Flip `enabled`.
    Toggle,
    /// Delete the connection.
    Remove,
}

/// `distance(template) / usedSpeciesSpan` for the bibite's species.
fn species_distance(
    world: &World,
    species: Option<SpeciesId>,
    distance: impl Fn(&bibites_core::species::TemplateSnapshot) -> f32,
) -> Option<f32> {
    let record = world.species.get(species?)?;
    // `GlobalLineageManager.usedSpeciesSpan` as the registry holds it: the game's panels read that static, which is refreshed when a species is
    // created, not each time a species dies out (a recount of the active list here showed a ratio the simulation was not judging by).
    let span = world.species.current_used_span(&world.settings);
    (span > 0.0).then(|| distance(&record.template) / span)
}

/// Living bibites and incubating eggs whose first parent is `id`.
fn alive_children(world: &World, id: BibiteId) -> u32 {
    let bibites = world
        .bibites
        .iter()
        .filter(|(_, record)| !record.body.dead && record.meta.parent1 == Some(id))
        .count();
    let eggs = world
        .eggs
        .ids()
        .filter_map(|egg| world.eggs.get(egg))
        .filter(|egg| egg.meta.parent1 == Some(id))
        .count();
    (bibites + eggs) as u32
}

/// Game version stamped into saves (`Application.version`, as shown on the title screen).
pub const GAME_VERSION: &str = "0.6.3.1";

/// UTC calendar fields `(year, month, day, hour, minute, second)` from the system clock.
fn utc_now_parts() -> (i64, i64, i64, i64, i64, i64) {
    calendar_parts(unix_now())
}

/// Seconds since the Unix epoch.
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs()) as i64
}

/// Calendar fields `(year, month, day, hour, minute, second)` of `secs` since the Unix epoch.
fn calendar_parts(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day, rem / 3_600, (rem % 3_600) / 60, rem % 60)
}

/// `yyyyMMddHHmmss` of the machine's local time (`DateTime.Now` in the game's
/// `autosave_<stamp>.zip` names, so the files sort with the game's own autosaves). Falls back to
/// UTC when the local offset is unknown (no PowerShell reader).
fn autosave_timestamp() -> String {
    let offset = bibites_io::prefs::GamePrefs::global()
        .utc_offset_minutes()
        .unwrap_or(0);
    autosave_timestamp_at(unix_now(), offset)
}

/// [`autosave_timestamp`] for `secs` since the epoch at `offset_minutes` from UTC.
fn autosave_timestamp_at(secs: i64, offset_minutes: i64) -> String {
    let (year, month, day, hour, minute, second) = calendar_parts(secs + offset_minutes * 60);
    format!("{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}")
}

/// ISO-8601 UTC time (`DateTime.ToString("O")` in the game's score records).
fn utc_iso8601() -> String {
    let (year, month, day, hour, minute, second) = utc_now_parts();
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Organ and energy readout for the Biology tab. The game's `BiologyPanel`
/// (cs:637-1078) shows ~90 live fields; these are the ones the core records
/// carry, formatted with the game's `ScientificFormat`.
fn biology_rows(
    record: &bibites_core::body::BibiteRecord,
    motion: &bibites_core::body::BodyMotion,
) -> Vec<(&'static str, String)> {
    use bibites_core::format::FloatValueFormat;
    let fmt = |units: &'static str| FloatValueFormat {
        units,
        precision: 3,
        precision_is_si: true,
        ..FloatValueFormat::default()
    };
    let geometry = &record.body.geometry;
    vec![
        (
            "health",
            format!(
                "{} / {}",
                fmt("HP").format(record.body.health.amount),
                fmt("HP").format(record.body.health.max_amount)
            ),
        ),
        (
            "energy",
            format!(
                "{} / {}",
                fmt("E").format(record.body.energy.amount),
                fmt("E").format(record.body.energy.max_amount)
            ),
        ),
        ("metabolism", fmt("E/s").format(record.body.metabolism)),
        (
            "brain upkeep",
            fmt("E/s").format(record.derived.brain_upkeep),
        ),
        ("d1 size", fmt("u").format(geometry.d1_size)),
        ("d2 size", fmt("u").format(geometry.d2_size)),
        ("body length", fmt("u").format(geometry.body_length)),
        ("body area", fmt("u2").format(geometry.real_body_area)),
        ("mass", fmt("g").format(motion.mass)),
        (
            "stomach",
            format!(
                "{} / {}",
                fmt("u2").format(record.stomach.total_content),
                fmt("u2").format(record.stomach.area)
            ),
        ),
        (
            "fat",
            format!(
                "{} / {}",
                fmt("u2").format(record.fat.amount),
                fmt("u2").format(record.fat.max_amount)
            ),
        ),
        ("fat inflate", fmt("").format(record.fat.inflate_factor)),
        (
            "womb",
            format!(
                "{:.2} / {} eggs",
                record.egg_layer.progress, record.egg_layer.capacity
            ),
        ),
        ("egg energy", fmt("E").format(record.egg_layer.egg_energy)),
        (
            "jaw strength",
            fmt("").format(record.mouth_derived.jaw_strength),
        ),
        (
            "bite period",
            fmt("s").format(record.mouth_derived.bite_period),
        ),
        ("bite progress", fmt("s").format(record.mouth.bite_progress)),
        (
            "throat width",
            fmt("u").format(record.mouth_derived.throat_width),
        ),
        (
            "move strength",
            fmt("").format(record.propulsion_derived.muscle_move_strength),
        ),
        (
            "turn strength",
            fmt("").format(record.propulsion_derived.muscle_turn_strength),
        ),
        ("armor thickness", fmt("u").format(record.armor.thickness)),
        ("armor strength", fmt("").format(record.armor.strength)),
        (
            "brain",
            format!(
                "{} nodes, {} synapses",
                record.brain.node_count(),
                record.brain.synapse_count()
            ),
        ),
    ]
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

/// One frame of user input, produced by the window loop (or by tests).
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameInput {
    /// Cursor position in logical screen pixels.
    pub cursor: Vec2,
    /// Primary (left) mouse button currently held.
    pub primary_down: bool,
    /// Primary button pressed this frame.
    pub primary_pressed: bool,
    /// Primary button released this frame.
    pub primary_released: bool,
    /// Wheel notches (positive = zoom in).
    pub wheel: f32,
    /// Space pressed: toggle pause.
    pub toggle_pause: bool,
    /// Right arrow pressed: advance exactly one tick (and pause).
    pub step: bool,
    /// `F` pressed: fit the whole world.
    pub fit: bool,
    /// `B` pressed: fit the bibite bounding box (the default view).
    pub fit_bibites: bool,
    /// `R` pressed: reset the camera to the default bibite view.
    pub reset_view: bool,
    /// Digit key 1-4 pressed (`GUIManager.Update`: opens the inspector panels).
    pub digit: Option<u32>,
    /// Digit key 1 is held (`BibiteBrainEditor.UpdatePanel`: the brain simulator steps by its period while it is).
    pub digit1_down: bool,
    /// `G` pressed: toggle the background grid.
    pub toggle_grid: bool,
    /// `Z` pressed: toggle zone overlays.
    pub toggle_zones: bool,
    /// `P` pressed: toggle pellets.
    pub toggle_pellets: bool,
    /// `O` pressed: toggle pheromone spots.
    pub toggle_pheromones: bool,
    /// `H` pressed: toggle the HUD.
    pub toggle_hud: bool,
    /// Escape pressed: pop a panel, deselect, or open the pause menu.
    pub quit: bool,
    /// `R`: select a random bibite (`UserControl.SelectRandomBibite`).
    pub select_random_bibite: bool,
    /// `G`: select the highest-generation bibite.
    pub select_high_generation: bool,
    /// `O`: select the oldest bibite.
    pub select_oldest: bool,
    /// `E`: select a random egg.
    pub select_random_egg: bool,
    /// `Z`: select a random zone (`UserControl.Update`; Ctrl does not matter, so Ctrl + Z also
    /// undoes).
    pub select_random_zone: bool,
    /// `K`: make the auto-panner the target (`UserControl.Update`).
    pub select_autopanner: bool,
    /// `F5`: quick save.
    pub quick_save: bool,
    /// F1, F3 and F4 went down this frame (`BrainPanelCommon.UpdatePanel`: sort the brain diagram once, 6 and 8
    /// times).
    pub brain_sort_keys: [bool; 3],
    /// F2 is held (`SortHiddenOnce` every frame).
    pub brain_hidden_down: bool,
    /// The right Control key is held (`Input.GetKey(305)`: the hidden sort's scalar becomes 0).
    pub right_ctrl_down: bool,
    /// `Insert`: lay an egg with the selected bibite.
    pub lay_egg: bool,
    /// `Delete`: kill / explode the selected bibite.
    pub kill_target: bool,
    /// `Home`: deselect and reset the camera to the origin.
    pub camera_home: bool,
    /// `=` / `-` / numpad: keyboard zoom ratio (`+0.25` / `-0.2`), else 0.
    pub zoom_key: f32,
    /// Right mouse button held (`CameraManager` pans on right-drag).
    pub secondary_down: bool,
    /// Ctrl held (right button + Ctrl slides the camera instead of dragging).
    pub ctrl_down: bool,
    /// Shift held (the lineage tree scrolls sideways with the wheel).
    pub shift_down: bool,
    /// Middle mouse button held / pressed this frame (drag-zoom).
    pub middle_down: bool,
    /// Middle mouse button pressed this frame.
    pub middle_pressed: bool,
    /// `GetAxisRaw("Horizontal"/"Vertical")`: arrow keys + WASD, each -1..1.
    pub move_axis: Vec2,
    /// PageUp (+1) / PageDown or Keypad1 (-1): camera speed scale step.
    pub speed_scale_step: i8,
    /// Ctrl + Z (`UINavigationManager.RevertOneAction`).
    pub undo: bool,
    /// Ctrl + Shift + Z (`UINavigationManager.RedoOneAction`).
    pub redo: bool,
    /// Ctrl + C (`GUIManager.CopyTagOfTarget`).
    pub copy_tag: bool,
    /// Ctrl + V (`GUIManager.TagTarget`, `SelectionPanel.TagTargets`, or pasting into the tag field).
    pub paste_tag: bool,
    /// Backspace (edits the species tag field).
    pub backspace: bool,
    /// Left / Right / Home / End / Delete (the caret of a text field).
    pub key_left: bool,
    /// See `key_left`.
    pub key_right: bool,
    /// See `key_left`.
    pub key_home: bool,
    /// See `key_left`.
    pub key_end: bool,
    /// See `key_left`.
    pub key_delete: bool,
    /// Ctrl + A (select all in a text field).
    pub select_all_key: bool,
    /// Enter (confirms the species tag field).
    pub enter: bool,
    /// Real frame time in seconds (`Time.unscaledDeltaTime`).
    pub dt: f32,
}

/// Current camera behaviour (drives automatic re-fit on window resize).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewMode {
    /// Frame the living bibite population (default, `B`/`R`).
    #[default]
    Bibites,
    /// Fit the whole simulation square (`F`).
    World,
    /// Explicit centre/zoom (`--center`/`--zoom` or manual panning has no effect;
    /// resize keeps the user's framing).
    Manual,
}

/// `OnHoverShow` of a bottom-left toolbar button: the panel opens once the pointer has rested on the
/// button for [`Self::OPEN_DELAY`] and closes [`Self::CLOSE_DELAY`] after it left the button and
/// the panel; pressing the button opens it at once (`ShowElement`). Both delays are the prefab's
/// 0.5 s, in real time (`Time.unscaledDeltaTime`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HoverPanel {
    /// The panel shows.
    pub open: bool,
    hover: bool,
    pending: bool,
    timer: f32,
}

impl HoverPanel {
    /// `OnHoverShow.openDelay` of the toolbar buttons.
    pub const OPEN_DELAY: f32 = 0.5;
    /// `OnHoverShow.closeDelay` of the toolbar buttons.
    pub const CLOSE_DELAY: f32 = 0.5;

    /// One frame: `over` says whether the pointer is on the button or its panel.
    pub fn update(&mut self, over: bool, dt: f32) {
        if over != self.hover {
            // `OnPointerEnter` / `OnPointerExit` start the delay.
            self.hover = over;
            self.pending = true;
            self.timer = 0.0;
        }
        if self.pending {
            self.timer += dt.max(0.0);
            let delay = if self.hover {
                Self::OPEN_DELAY
            } else {
                Self::CLOSE_DELAY
            };
            if self.timer >= delay {
                self.pending = false;
                self.open = self.hover;
            }
        }
    }

    /// `OnHoverShow.ShowElement` (the button's click).
    pub fn show(&mut self) {
        self.open = true;
    }
}

/// What `UserControl.toRepeatOnDeath` repeats once the selected target is gone (Ctrl + R / G / O).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reselect {
    /// `SelectRandomBibite`.
    Random,
    /// `SelectHighGenBibite`.
    HighestGeneration,
    /// `SelectOldestBibite`.
    Oldest,
    /// `SelectRandomBibiteOfSpecies` (a Ctrl click on a species row of the Information panel).
    Species(SpeciesId),
    /// `SelectRandomBibiteOfTag` (a Ctrl click on a tag row), the tag in `App::reselect_tag`.
    Tag,
}

/// A body the left button grabbed (`DraggableObject`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// A bibite or a corpse.
    Bibite(BibiteId),
    /// An egg.
    Egg(bibites_core::ids::EggId),
    /// A free pellet.
    Pellet(bibites_core::ids::PelletId),
    /// A placed tower or colour killer (by save id).
    Tool(u64),
}

/// `DraggableObject.speed`: a dragged body heads for the cursor at `speed * distance` (per
/// time-scaled second); the same number scales the Ctrl + drag turning.
const DRAG_SPEED: f32 = 10.0;

/// The left-button gesture on the world: a click or a drag rectangle
/// (`UserControl.EnableMultiSelect`).
#[derive(Clone, Copy, Debug)]
pub struct DragState {
    /// Cursor position at the press (screen pixels).
    pub start: Vec2,
    /// Latest cursor position.
    pub cursor: Vec2,
    /// Seconds the button has been held (unscaled time).
    pub held: f32,
    /// A bibite or egg body was pressed: its own click handling applies (a quick release selects
    /// it) and no rectangle can start from it.
    pub on_entity: Option<crate::selection::Entity>,
    /// A tower or colour killer (save id) was pressed with no body above it: its own click
    /// handler (`TargetObjectOnClick`) selects it, and no rectangle can start from it either.
    pub on_tool: Option<u64>,
    /// The body under the press, which a held button drags around.
    pub grab: Option<Grab>,
}

impl DragState {
    /// Whether the press has become a selection rectangle (held past the click time).
    #[must_use]
    pub fn is_rectangle(&self) -> bool {
        self.on_entity.is_none()
            && self.on_tool.is_none()
            && self.held >= crate::selection::CLICK_MAX_SECONDS
    }
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

/// What a template picked in the Library overlay is for
/// (`BibiteTemplateSelectorPanel.OpenWithCallBacks` hands it to the caller's callback).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateUse {
    /// A new default bibite of the world (`DefaultBibitesPanel.AddBibiteButtonPressed`).
    DefaultBibite,
    /// The template `BibitePlacer` places (`ButtonFromTemplatePressed`).
    PlaceBibite,
}

/// `BibitePlacer` while it is in placement mode: bibites are placed from this template.
#[derive(Clone, Debug)]
pub struct BibitePlacer {
    /// The template placed.
    pub template: TemplateSource,
}

/// Interactive tool property values (pellet placer).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolSettings {
    /// Placer pellet material (`PelletPlacer.material`: Plant or Meat).
    pub material: bibites_core::pellet::MaterialKind,
    /// Placer pellets per placement (1..=10).
    pub pellet_count: usize,
    /// Pellet size factor (`PelletPlacer.pelletSize`, 0.1..=1000); the pellet
    /// energy is `scenario.pelletEnergy * pellet_energy`.
    pub pellet_energy: f32,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            material: bibites_core::pellet::MaterialKind::Plant,
            pellet_count: 1,
            pellet_energy: 1.0,
        }
    }
}

/// Open captured dropdown with its option labels and origin rect.
#[derive(Clone, Debug, PartialEq)]
pub struct DropdownState {
    /// Visible option labels.
    pub options: Vec<String>,
    /// Origin control rect `[x, y, w, h]` in logical pixels.
    pub rect: [f32; 4],
    /// Captured session.
    pub session: String,
    /// Captured node path.
    pub path: String,
    /// Visible control label.
    pub label: String,
}

/// One step of the Ctrl + Z history.
#[derive(Clone)]
enum UndoAction {
    /// The world settings the dynamic panel's rows edit: before and after.
    Settings(Box<(SimSettings, SimSettings)>),
    /// One zone's settings (a control of the Zones tab), found again by its persistent id.
    Zone {
        id: Option<u32>,
        before: Box<bibites_core::settings::ZoneSettings>,
        after: Box<bibites_core::settings::ZoneSettings>,
    },
}

/// `UINavigationManager`'s revertable-action stack: each edit of the dynamic settings panel (the
/// scenario settings, the materials, a zone item's controls) keeps what it changed before and after
/// (a slider drag counts once). Ctrl + Z steps back, Ctrl + Shift + Z forward; a new edit drops what
/// could still be redone; 60 edits are kept.
#[derive(Clone, Default)]
pub struct UndoStack {
    actions: Vec<UndoAction>,
    /// Index of the last applied action, `-1` before the first (`revertableStackIndex`).
    index: i32,
}

impl UndoStack {
    /// `UINavigationManager.revertableActionStack` capacity.
    const DEPTH: i32 = 60;

    fn new() -> Self {
        Self {
            actions: Vec::new(),
            index: -1,
        }
    }

    /// `AddRevertableToStack`.
    fn push(&mut self, action: UndoAction) {
        let count = self.actions.len() as i32;
        if self.index < count - 1 {
            self.actions.truncate((self.index + 1) as usize);
        }
        self.actions.push(action);
        if self.index >= Self::DEPTH - 1 {
            self.actions.remove(0);
        } else {
            self.index += 1;
        }
    }

    /// `RevertOneAction`: the step to take back.
    fn revert(&mut self) -> Option<UndoAction> {
        if self.index < 0 {
            return None;
        }
        let action = self.actions[self.index as usize].clone();
        self.index -= 1;
        Some(action)
    }

    /// `RedoOneAction`: the step to do again.
    fn redo(&mut self) -> Option<UndoAction> {
        if self.index >= self.actions.len() as i32 - 1 {
            return None;
        }
        self.index += 1;
        Some(self.actions[self.index as usize].clone())
    }

    /// Drops the steps that edited zones: deleting a zone renumbers the others, so the persistent
    /// ids those steps hold no longer say which zone they meant. The other steps stay in order.
    fn drop_zone_steps(&mut self) {
        let applied = (self.index + 1).max(0) as usize;
        let mut kept = Vec::new();
        let mut kept_applied = 0;
        for (position, action) in self.actions.drain(..).enumerate() {
            if matches!(action, UndoAction::Zone { .. }) {
                continue;
            }
            if position < applied {
                kept_applied += 1;
            }
            kept.push(action);
        }
        self.actions = kept;
        self.index = kept_applied - 1;
    }

    /// `ClearRevertable` (a new scene).
    fn clear(&mut self) {
        self.actions.clear();
        self.index = -1;
    }

    /// How many edits can still be undone.
    #[allow(dead_code)]
    #[must_use]
    pub fn undoable(&self) -> usize {
        (self.index + 1).max(0) as usize
    }
}

/// The species tag is cut to this many characters when pasted (`systemCopyBuffer.Substring(0, 100)`).
const TAG_MAX_CHARS: usize = crate::text_field::TAG_MAX_CHARS;

/// The rows of the fallback Load browser whose zip metadata (version, population, time) is read; the others only have their file's facts.
const SAVE_BROWSER_ROWS: usize = 12;

/// Pending confirmation dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmKind {
    /// Kill the selected bibite.
    KillSelected,
    /// Kill half of the living population.
    KillHalf,
    /// Remove half of all pellets (`UserActions.RemoveHalfPelletsPressed`).
    RemoveHalfPellets,
    /// Delete every default bibite (`DefaultBibitesPanel.DeleteAllBibites`).
    ClearDefaultBibites,
    /// Delete zone `.0` of the world (`ZoneSettingsHandle.DeleteZone`).
    DeleteZone(usize),
    /// Delete every zone of the world (`ZonesEditorPanel.DeleteAllZones`).
    ClearZones,
    /// Delete settings animator `.0` (`SettingsChangerHandle.DeleteChanger`).
    DeleteAnimator(usize),
    /// Delete every settings animator (`SettingsChangersEditor.DeleteAllChangers`).
    ClearAnimators,
    /// Overwrite an existing save name.
    OverwriteSave(String),
    /// Overwrite an existing scenario (the scenario saver's name is taken).
    OverwriteScenario(String),
    /// Delete a save file.
    DeleteSave(PathBuf),
    /// Restart the running challenge (`ChallengeTrackerPanel` Retry).
    RestartChallenge,
    /// Prune species `.0` from the lineage tree (`SpeciesInfoPanel.PruneSpecies`).
    PruneSpecies(bibites_core::ids::SpeciesId),
}

impl ConfirmKind {
    /// The action warning behind the dialog (`PopupManager.DisplayActionWarning`): its popup has
    /// the "do not show again" checkbox, and is skipped once that was ticked. The other dialogs
    /// are plain choice dialogs (`DisplayChoiceDialog`).
    #[must_use]
    pub fn warning(&self) -> Option<crate::warnings::ActionWarning> {
        match self {
            Self::DeleteSave(_) => Some(crate::warnings::ActionWarning::DeleteSaveFile),
            Self::PruneSpecies(_) => Some(crate::warnings::ActionWarning::PruneSpecies),
            _ => None,
        }
    }
}

/// Viewer state: the world, camera, playback controls and overlay data.
pub struct App {
    /// Simulation world (the single source of truth).
    pub world: World,
    /// Active camera.
    pub camera: Camera,
    /// Reused per-frame display list.
    pub scene: Scene,
    /// Human-readable world source label.
    pub label: String,
    /// RNG seed the world was built with (shown in the HUD).
    pub seed: u64,
    /// Paused flag (space toggles).
    pub paused: bool,
    /// Time-speed multiplier the slider asks for (`targetTimeScale`, 0.1..=100).
    pub speed: f32,
    /// Which fraction of [`App::speed`] the simulation runs at (`engineTimeScale / targetTimeScale`, 1 unless the minimum-FPS
    /// governor slowed it down; see [`crate::time_keeper::min_fps_scale`]).
    pub engine_fraction: f32,
    /// What a tick does below 1x (SPEC-035): the Simulation page's "Vanilla Slow Motion" check box, or `--slow-motion`. Handed to the
    /// world with the engine speed before every frame's ticks.
    pub slow_motion: SlowMotionMode,
    /// `--slow-motion`: the mode the command line named, which the check box does not change for the rest of the launch.
    pub slow_motion_cli: Option<SlowMotionMode>,
    /// Seconds the ticks of the last [`App::advance`] took (the frame pacing's measure of what the rest of a frame costs).
    last_tick_secs: f64,
    /// What a tick costs, averaged over the recent ones (the pacing's expectation of the next).
    tick_cost: f64,
    /// Tests: every tick costs this many seconds (a model machine), instead of the time it took.
    #[cfg(test)]
    model_tick_secs: Option<f64>,
    /// The window runs each frame's ticks on a helper thread while it draws and presents the frame (see [`crate::tick_overlap`]).
    /// Off for tests and the headless runs (their `advance` runs its ticks before it returns).
    pub overlap_ticks: bool,
    /// The helper thread of the overlapped ticks (started by the first frame that needs it).
    tick_worker: Option<crate::tick_overlap::TickWorker>,
    /// The real world is on the tick helper for the frame's ticks; `world` holds a husk (nothing may read it until
    /// [`App::join_overlapped_ticks`]).
    ticks_in_flight: bool,
    /// The empty world that stands in for the real one while it is on the helper (kept, so that no frame builds one).
    world_husk: Option<World>,
    /// `advance` left this frame's ticks owed for [`App::dispatch_overlapped_ticks`] (they stay in the accumulator).
    ticks_deferred: bool,
    /// When the window began the frame: what the frame did before the ticks started is what the ticks' room is short of.
    frame_started: Option<std::time::Instant>,
    /// Ticks the last join brought in (the frame's challenge and autosave clocks count them).
    joined_ticks: u32,
    /// When the last batch of ticks was handed to the helper: the drawing and the wait for the display have run beside it since.
    overlap_dispatched: Option<std::time::Instant>,
    /// How long the drawing and the wait for the display take beside the ticks (an average over the recent frames, seconds): the ticks may run that long
    /// without holding the frame up. A big window on a modest graphics card makes it long, and the ticks' room must not stay a frame of the minimum FPS.
    overlap_hidden: f64,
    /// Frames in a row whose drawing time was left out of `overlap_hidden` as a stall (SPEC-044).
    overlap_stalled_run: u32,
    /// The real time (`wall_time` scale) at which the batch of ticks now on the helper began, to count each of its ticks when it ran (SPEC-044).
    overlap_started_wall: f64,
    /// What the recent frames took: the debt a frame may leave is bounded by it (SPEC-044).
    frame_pace: pacing::FramePace,
    /// `wall_time` of the last count of the simulation thread's ticks: they are spread over the time since.
    worker_counted_at: f64,
    /// Seconds the frames of the current measurement of the frame rate waited for ticks that outlasted the drawing, and the batches of ticks of the window.
    overlap_wait_secs: f64,
    overlap_batches: u32,
    /// `wall_time` at which the current measurement of the frame rate began.
    govern_since: f64,
    /// Seconds the batches of ticks of the current measurement of the frame rate spent running (SPEC-042 etapa 4): the minimum-FPS rule cuts the time scale
    /// only when they, and not the rest of the frame, kept the frames under the minimum; see [`App::frame_rate_for_governor`].
    overlap_tick_secs: f64,
    /// Seconds of this frame's UI work done before its ticks were handed to the helper (the ticks' room does not lose them).
    ui_before_dispatch: f64,
    /// Tests: the drawing and the display of every frame take this many seconds beside the ticks (a model machine, with `model_tick_secs`).
    #[cfg(test)]
    model_beside_secs: Option<f64>,
    /// The simulation thread, when `--sim-thread` asked for one (see [`crate::sim_thread`]).
    pub sim: Option<crate::sim_thread::SimThread>,
    /// The real world is on the simulation thread; `world` holds a husk with its settings.
    world_away: bool,
    /// Frames in a row that only watched (could have gone on without the world).
    light_streak: u32,
    /// The newest snapshot of the world that is away.
    snapshot: Option<std::sync::Arc<crate::sim_thread::Snapshot>>,
    /// Ticks of the simulation thread that have been counted.
    sim_ticks_seen: u64,
    /// Steps (`FixedUpdate`s) of the simulation thread that the time panel has counted (more than the ticks in the game's slow motion).
    sim_steps_seen: u64,
    /// Ticks the world ran on the simulation thread that the auto-panner has not made its steps for yet.
    autopan_owed: u64,
    /// The next frame needs the world (an autosave is due).
    world_wanted: bool,
    /// Simulation ticks advanced by the viewer (for the HUD).
    pub sim_ticks: u64,
    /// Currently selected bibite.
    pub selected: Option<BibiteId>,
    /// Cached population statistics.
    pub hud: HudInfo,
    /// Selected bibite panel snapshot (`None` when nothing is selected).
    pub selection: Option<SelectionPanel>,
    /// Window FPS as the game's time panel measures it (0 until the first half second has passed).
    pub fps: i32,
    /// `TimeKeeper`: the measured frames and ticks per second of the time panel.
    pub time_keeper: crate::time_keeper::TimeKeeper,
    /// Real seconds since the viewer started (`Time.realtimeSinceStartup`): the sum of the frame times given to
    /// [`App::advance`], stalls included.
    wall_time: f64,
    /// Current camera behaviour (automatic re-fit on resize when not manual).
    pub view_mode: ViewMode,
    /// Optional scene layers (grid/zones/pellets/pheromones).
    pub scene_options: SceneOptions,
    /// Whether the HUD overlay is drawn.
    pub show_hud: bool,
    /// The inspector panel last chosen (`GUIManager.curMenu`); it shows while `inspector_open`.
    pub inspector_tab: InspectorTab,
    /// Edits of the dynamic settings panel that Ctrl + Z can take back.
    pub undo: UndoStack,
    /// The edit a slider drag is making: what it started from and what it has now.
    undo_drag: Option<UndoAction>,
    /// The species tag being typed in the Stats panel (`BibiteStatsPanel.tagInputField`); the
    /// keyboard hotkeys are blocked meanwhile (`SetKeyboardBlockFromSource("SpeciesTagEdit")`).
    pub tag_edit: Option<String>,
    /// Characters typed this frame (filled by the window loop).
    pub typed: String,
    /// The OS clipboard text, supplied by the window loop on the frame Ctrl + V is pressed.
    pub clipboard_in: Option<String>,
    /// Text for the OS clipboard (Ctrl + C), taken by the window loop.
    pub clipboard_out: Option<String>,
    /// A web address for the window loop to open in the browser (`Application.OpenURL`).
    pub pending_url: Option<String>,
    /// The Library overlay is open to pick a template for this purpose.
    pub template_pick: Option<TemplateUse>,
    /// `BibitePlacer`: set while bibites are placed with the left button.
    pub placer: Option<BibitePlacer>,
    /// The placer's choices (`BibitePlacer.settings` is static: they stay between uses). Only
    /// the tagging, randomize genes, growth at spawn and custom tag fields are used.
    pub placer_options: bibites_core::settings::BibiteSpawn,
    /// The pause the template selector holds (`TogglePauseGame("bibitePlacer")`): the state the
    /// game returns to when it closes.
    placer_pause: Option<bool>,
    /// The tag field being typed into is the placer's custom tag, not the selected bibite's.
    tag_edit_is_placer: bool,
    /// The Save Bibite dialog while it is open (`SaveBibiteDialogHandle`).
    pub save_dialog: Option<crate::save_dialog::SaveDialog>,
    /// The scenario saver while it is open (`ScenarioSaver`, opened by the settings panel's Save button).
    pub scenario_saver: Option<crate::scenario_saver::ScenarioSaver>,
    /// `UserSettings.SaveBibiteAsTemplate`: the dialog's checkbox starts from it.
    pub save_as_template: bool,
    /// `UserSettings.FormatBibiteJSON`: the dialog's checkbox starts from it.
    pub format_bibite_json: bool,
    /// The data folders that are listed but never saved to (SPEC-066 D3): the game's or the port's own, when it is not the one of `storage`. Empty in
    /// tests and headless runs.
    pub other_data_roots: Vec<PathBuf>,
    /// Where the dialog writes its two checkboxes back to (the viewer's user settings file); `None`
    /// keeps them in memory (tests, headless runs).
    pub user_settings_path: Option<PathBuf>,
    /// `(file name, display name)` of the player's templates, read once for the list's names.
    template_names: std::cell::OnceCell<Vec<(String, String)>>,
    /// `UserControl.toRepeatOnDeath`: selects the next bibite when the target is gone.
    pub reselect: Option<Reselect>,
    /// The tag [`Reselect::Tag`] repeats.
    reselect_tag: Option<String>,
    /// Ctrl was held at the last click on a control (`Input.GetKey(LeftControl)`).
    pub ctrl_held: bool,
    /// Shift is held (a text field's selection grows with it).
    pub shift_held: bool,
    /// The Information panel: the section shown, the numbers of the last refresh, the tags list's scroll.
    pub information: crate::information_panel::InfoState,
    /// Seconds (of game time, `WaitForSeconds`) until the repeat fires.
    reselect_timer: Option<f32>,
    /// The target was picked by `SelectBibiteTarget` (R / G / O): its death ends the selection.
    corpse_listener: bool,
    /// `UserSettings.ReselectOnCorpses`.
    pub reselect_on_corpses: bool,
    /// `UserSettings.ReselectionDelay` (seconds).
    pub reselection_delay: f32,
    /// `UserSettings.allowArrowKeyCameraControl`.
    pub allow_arrow_keys: bool,
    /// Whether a bibite panel is chosen (`curMenu != None`). It starts closed: selecting a bibite
    /// shows only the tab buttons until one is pressed. It survives deselecting, so the next
    /// selection reopens the same panel.
    pub inspector_open: bool,
    /// The Expanded Brain View (`ExpandedBrainPanel`) while it is open.
    pub expanded_brain: Option<crate::expanded_brain_ui::ExpandedSession>,
    /// `ExpandedBrainPanel.graphType`: it stays when the view closes.
    pub expanded_graph: crate::expanded_brain::GraphType,
    /// `BrainHolder.anchoredPosition`: it stays when the view closes (the next brain opens on the same canvas place).
    pub expanded_pan: [f32; 2],
    /// The settings panel was open when the view closed: it is a child of the view with a flag of its own, so it is there again.
    pub expanded_settings_open: bool,
    /// The achievements: what is unlocked, the popup, and the counters the triggers use.
    pub achievements: crate::achievements::Achievements,
    /// Pointer interaction state (UI-first input routing).
    #[allow(dead_code)] // window-loop wiring lands next
    pub interaction: UiInteraction,
    /// Open panels/modals/view stack for the functional UI.
    pub panels: crate::menu::PanelState,
    /// Active world-editing tool (`Placer`/tower/killer/inspect).
    pub tool: crate::ui::ToolKind,
    /// The placed tower or colour killer the player selected (`UserControl.target` when it is
    /// one), by save id.
    pub selected_tool: Option<u64>,
    /// The zone the Z key selected (`UserControl.target` when it is one), by index in the world's
    /// zone list; the Zones tab shows its item open. Indices shift when zones are deleted.
    pub selected_zone: Option<usize>,
    /// `UserSettings.OpenZoneEditorOnSelect` (default on): selecting a zone opens the Zones tab.
    pub open_zone_editor_on_select: bool,
    /// The zone whose name line is being typed into and the text so far (`TextLineHandle`).
    pub zone_name_edit: Option<(usize, String)>,
    /// The default-bibite row whose custom tag field has the focus (`StringFieldHandle`: each
    /// keystroke writes the row's tag).
    pub spawn_tag_edit: Option<u16>,
    /// The settings animator editor's state: the creator panel (`SettingsChangerCreator`), the picked and dragged points, the graphs' frames.
    pub animator: crate::animator_session::Session,
    /// The edit field a slider row opened (`SettingSlider.OpenEditPanel`); the keyboard hotkeys are
    /// blocked meanwhile (`SetKeyboardBlockFromSource("SliderEdit")`).
    pub value_edit: Option<crate::value_edit::ValueEdit>,
    /// The caret of the tag / zone-name text field being typed into (which of them: `edit_caret_owner`).
    pub edit_caret: crate::text_field::Caret,
    pub(crate) edit_caret_owner: u8,
    /// A typed value is being applied: it joins no history (`SubmitEditValue` is not revertable
    /// unless the slider is a `LogSettingSlider`).
    suppress_history: bool,
    /// The scene's auto-panner (`Utility.AutoPanner`), which drifts between zone positions.
    pub autopan: crate::autopanner::AutoPanner,
    /// Random numbers of the auto-panner (its own stream, so the UI picks stay as they were).
    autopan_rng: u64,
    /// Whether the auto-panner is the target (`UserControl.SelectTarget(autoPanner)`, the K key).
    pub selected_autopan: bool,
    /// Whether the Zones tab's Preview panel is shown (`TogglePreview`; hidden at first).
    pub zone_preview_open: bool,
    /// Whether the selected tool's panel is open: Escape closes the panel first, a second Escape
    /// deselects (a colour killer deselects at once, `ColorKillerPanel.Escape`).
    pub tool_panel_open: bool,
    /// A tower panel slider being dragged: field and track x range (reference px).
    pub tool_drag: Option<(u8, u16, u16)>,
    /// A pellet placer slider being dragged: field and track x range (reference px).
    pub pellet_drag: Option<(u8, u16, u16)>,
    /// The hover timer of the tooltips (`TooltipTrigger`, `PelletTooltipTrigger`).
    pub tooltip: crate::tooltip::State,
    /// Cursor of the latest frame (logical pixels): the placement ghost follows it.
    pub cursor: Vec2,
    /// The bottom-left toolbar panels (0 placer, 1 user actions, 2 view).
    pub toolbar: [HoverPanel; 3],
    /// "Not enough data collected" dialog of the species (lineage) panel.
    pub lineage_gate_popup: bool,
    /// Local save/scenario storage roots (fmt-dev `bibites_io::storage`).
    pub storage: StoragePaths,
    /// Last UI command status (shown in tests/logs).
    pub last_action: String,
    /// Tool property values used by viewport placement.
    pub tool_settings: ToolSettings,
    /// Pending confirmation dialog (`KILL`/`KillHalf`).
    pub confirm_dialog: Option<ConfirmKind>,
    /// The error popups waiting in the world (`PopupManager.DisplayError`: source, text), the first one showing.
    pub error_popups: Vec<(String, String)>,
    /// The Biology panel's bar pop-ups with their 0.3 s open / close delays (`OnHoverShow`).
    pub bar_hover: crate::biology_popups::BarHover,
    /// The "do not show again" checkbox of the pending action warning is ticked
    /// (`WarningHandle.doNotShowAgain.isOn`; every popup starts unticked).
    pub confirm_do_not_show: bool,
    /// The action warnings switched off in this run when there is no user settings file to keep
    /// them in (`user_settings_path`).
    warnings_off: std::collections::BTreeSet<crate::warnings::ActionWarning>,
    /// Selected bibite's editable species tag (TAG control).
    pub tag_draft: String,
    /// Selected egg (TAG/SAVE inspector target).
    pub selected_egg: Option<bibites_core::ids::EggId>,
    /// Egg tag draft.
    pub egg_tag_draft: String,
    /// Cached load/save browser rows.
    pub save_entries: Vec<bibites_io::storage::SaveListEntry>,
    /// The open Save Game panel (`SaveGamePanel`), while `PanelKind::SaveGame` is on the stack.
    pub save_panel: Option<crate::save_panel::SavePanel>,
    /// The primary button is held (the buttons of the panels darken while pressed).
    pub pointer_down: bool,
    /// Selected dynamic save row.
    pub save_selected: usize,
    /// Currently open dropdown (captured runtime UI).
    pub dropdown: Option<DropdownState>,
    /// The open dropdown list of a dropdown control (`TMP_Dropdown.Show`).
    pub dropdown_open: Option<crate::dropdown::Open>,
    /// The control the last click landed on (reference px: `x, y, w, h`), where a dropdown opened by
    /// that click hangs its list.
    pub click_rect: [f32; 4],
    /// Scenario editor working copy of settings.
    pub editor_settings: Option<SimSettings>,
    /// Scenario editor dirty flag.
    pub editor_dirty: bool,
    /// Source scenario path (enables Save in the editor).
    pub source_scenario: Option<PathBuf>,
    /// Genome editor working copy.
    pub editor_genome: Option<Genome>,
    /// Selected genome row index.
    pub editor_gene: usize,
    /// Genome editor page (14 rows per page).
    pub editor_gene_page: usize,
    /// Brain editor working copy.
    pub editor_brain: Option<Brain>,
    /// Selected brain node index.
    pub editor_node: usize,
    /// Node selected before `editor_node` (source of the next synapse).
    pub editor_prev_node: usize,
    /// Brain editor validation message.
    pub editor_validation: String,
    /// Brain editor node anchors keyed by innovation.
    pub editor_anchors: std::collections::BTreeMap<i64, (f32, f32)>,
    /// Running local challenge session.
    pub challenge: Option<bibites_core::world::ChallengeSession>,
    /// What the running challenge was made from (kept for "Retry").
    pub challenge_setup: Option<crate::challenge_run::ChallengeSetup>,
    /// The pause state before the challenge's end paused the game (`TogglePauseGame("ChallengeEnd")`).
    pub challenge_end_pause: Option<bool>,
    /// Challenge parameters embedded in the loaded scenario (fallback: defaults).
    pub challenge_params: Option<bibites_core::settings::ChallengeParameters>,
    /// Draft parameters edited in the challenge parameters panel.
    pub challenge_draft: Option<bibites_core::settings::ChallengeParameters>,
    /// Selected timer preset index.
    pub challenge_timer_index: usize,
    /// Selected star threshold preset indices (1/2/3 stars).
    pub challenge_star_indices: [usize; 3],
    /// Local Workshop entries `(name, path, kind)`.
    pub workshop: Vec<(String, PathBuf, String)>,
    /// Challenge scenario candidates `(name, path)`.
    pub challenge_scenarios: Vec<(String, PathBuf)>,
    /// Champion template candidates `(name, path)`.
    pub champion_templates: Vec<(String, PathBuf)>,
    /// Selected challenge scenario/champion indices.
    pub challenge_scenario_selected: usize,
    pub champion_selected: usize,
    /// Selected Workshop row.
    pub workshop_selected: usize,
    /// Generic list scroll offset for native ScrollRect controls.
    pub list_scroll: i32,
    /// Local Workshop rename draft.
    pub workshop_name_draft: String,
    /// Hotkey action awaiting the next key press.
    pub hotkey_listening: Option<usize>,
    /// High score of the last finished challenge.
    pub challenge_high: Option<bibites_core::world::ChallengeScoreInfo>,
    /// Outcome of recording the finished challenge against the stored best
    /// (`ChallengesProgress.TrySetHighScoreOfChallenge`).
    pub challenge_record: Option<bibites_io::storage::ChallengeRecordOutcome>,
    /// Whether the end popup is shown.
    pub challenge_end_shown: bool,
    /// Viewer/gameplay preferences bound to the Settings pages.
    pub prefs: bibites_io::storage::UserPreferences,
    /// Active Settings page (0 graphics, 1 gameplay, 2 hotkeys).
    pub settings_page: u8,
    /// Cached lineage tree while the graph panel is open.
    pub lineage: Option<bibites_core::species::LineageTree>,
    /// Selected lineage node index.
    pub lineage_selected: Option<usize>,
    /// The lineage tree's window: the laid out tree, the zoom, the position (`LineageWindow`).
    pub lineage_view: crate::lineage_view::View,
    /// The right button was down last frame (a drag of the tree starts on the press).
    pub lineage_right_was_down: bool,
    /// The frame's pointer state as the window read it, before the loop took the wheel and the buttons away over the UI: the Lineage panel is
    /// a full-screen panel (its backdrop is a widget everywhere), so without this its wheel zoom / scroll and its scroll bars never saw a thing.
    /// Set by `route_ui_frame` while the panel is open, used (once) by `lineage_input`.
    pub lineage_raw: Option<FrameInput>,
    /// The Lineage panel's Settings panel is open (`LineagePanelSettingsManager`).
    pub lineage_settings_open: bool,
    /// How far its column is scrolled up.
    pub lineage_settings_scroll: f32,
    /// Its scroll bar's handle is held: where in the handle it was grabbed (0..1).
    pub lineage_settings_grab: Option<f32>,
    /// The tree's options pinned by a headless run or a test (else they are the user settings).
    pub lineage_options: Option<crate::lineage_tree::TreeSettings>,
    /// Species list for the lineage species panel.
    pub lineage_species: Vec<bibites_core::species::SpeciesListEntry>,
    /// Selected species list index.
    pub species_selected: usize,
    /// Species panel tab (0 info, 1 genes, 2 brain, 3 position: `SpeciesTabManager`).
    pub lineage_tab: u8,
    /// The species whose panels show in the lineage panel (`SpeciesTabManager.targetSpecies`).
    pub species_info: Option<bibites_core::ids::SpeciesId>,
    /// The species panel's text fields and Prune button.
    pub species_ui: crate::species_panel::State,
    /// The species the Genes (and Brain) tab compares the shown one with: its parent, or itself
    /// (`SpeciesTabManager.SelectToCompareSpecies`).
    pub species_compared: Option<bibites_core::ids::SpeciesId>,
    /// The Position tab's time slider value (`SpeciesDistributionPanel.timeSlider`), kept from species to species.
    pub position_value: i32,
    /// What the Position tab was filled with when the species was selected or the slider moved.
    pub position: Option<crate::species_panel::position::State>,
    /// The Position tab's slider is held.
    pub position_drag: Option<crate::species_panel::position::Drag>,
    /// The Brain tab's layout of the shown species' brain (`SpeciesBrainPanel.FillPanel`).
    pub brain: Option<crate::species_panel::brain::State>,
    /// The width the Brain tab's holder has (`holderRT.rect.width`): it only ever grows.
    pub brain_holder_width: f32,
    /// The positions the Save pos. button kept (`template.nodeAnchors`), by species.
    pub brain_anchors: crate::species_panel::brain::Anchors,
    /// A neuron of the Brain tab is held.
    pub brain_drag: Option<crate::species_panel::brain::Drag>,
    /// `UserSettings.showBrainDifferences` (the "Highlight differences" toggle; off by default).
    pub show_brain_differences: bool,
    /// `UserSettings.SortBiologyPanelEnergyDetails`: the Flow details pop-up lists its rows by value (off by default).
    pub sort_energy_details: bool,
    /// How many times a diagram was sorted: every sort draws other random numbers.
    pub brain_sorts: u64,
    /// The inspector's Brain tab's layout of the target's brain (`BrainPanel.FillPanel`).
    pub inspector_brain: Option<crate::inspector_brain::State>,
    /// The width that tab's holder has: it only ever grows.
    pub inspector_holder_width: f32,
    /// A neuron of that tab is held.
    pub inspector_brain_drag: Option<crate::inspector_brain::Drag>,
    /// Graphs panel: index into `DataLogger::groups`.
    pub graphs_stream: usize,
    /// Graphs panel: history scale (0 = finest).
    pub graphs_scale: usize,
    /// Graphs panel: which curves of each group show (the `state` of the group's
    /// `DataStreamDescription`s, all on to begin with), indexed like `DataLogger::groups`.
    pub graphs_curves: Vec<Vec<bool>>,
    /// Graphs panel: the legend shows while the pointer rests on its "?" button or on the legend
    /// (`OnHoverShow`, `OnHoverKeep`).
    pub graphs_legend_open: bool,
    /// The Bibite Editor, while it is open.
    pub bibite_editor: Option<crate::template_editor_ui::EditorSession>,
    /// The editor closed and the Library under it must fill its lists again (`AfterEditorClose`: `Some(None)`; `AfterEditorSubmit`:
    /// `Some(Some(name))`, the template to select). The window loop hands it to the Library and clears it.
    pub library_refill: Option<Option<String>>,
    /// Graphs panel: the Gene Analysis page shows instead of the data graphs (`GraphsPanel.activeGraph == 1`).
    pub graphs_genes: bool,
    /// Gene Analysis page: the gene whose distribution shows (`BarGraph.dataSelected`; the dropdown starts on the 17th, Diet).
    pub graphs_gene: usize,
    /// Gene Analysis page: the time slider's value (`-1` is now, the others count back through the genes stream).
    pub graphs_gene_time: i32,
    /// Gene Analysis page: the slider is held.
    pub graphs_gene_drag: Option<crate::species_panel::position::Drag>,
    /// `UserSettings.ShowRuler` (default on).
    pub show_ruler: bool,
    /// `UserSettings.ShowStatusBars` (default off): the health / energy bars of a selected bibite.
    pub show_status_bars: bool,
    /// `UserSettings.AllowEasterEggs` (default off) and `EasterEggsProbability` (default 500 000): the world's children may be born
    /// radioactive, rainbow, producer or reaper bibites. They are the player's, so they are handed to whichever world is running.
    pub allow_easter_eggs: bool,
    /// See [`App::allow_easter_eggs`].
    pub easter_eggs_period: u32,
    /// `StatusBarsReference.targetScale`: the scale of the target when it was selected (`transform.localScale.x`: a bibite's
    /// `d1Size`, an egg's size gene), which the bars' size follows.
    pub status_bar_scale: f32,
    /// `UserSettings.ShowBibiteTargets` (default off): the target weights of a selected bibite.
    pub show_targets: bool,
    /// Current ruler length in world units (`RulerHandle.targetSize`).
    pub ruler_target: f32,
    /// Ruler step size (`RulerHandle.scale`).
    ruler_scale: f32,
    /// First visible gene row in the inspector's Genes tab.
    pub genes_scroll: usize,
    /// Pause state to restore when the Escape panel closes
    /// (`EscapePanel.SetRestrictions`).
    escape_pause: Option<bool>,
    /// Last pellet-placer position (hold-to-paint spacing).
    pellet_last_placement: Option<Vec2>,
    /// xorshift state for the random-selection hotkeys (UI only; never touches
    /// the simulation RNG).
    ui_rng: u64,
    /// Pause state to restore when the Graphs / Lineage panel closes
    /// (`TogglePauseGame("GraphsPanel" | "SpeciesPanel")`).
    panel_pause: Option<bool>,
    /// Seconds accumulated towards the next autosave.
    autosave_progress: f32,
    /// SPEC-036 (`RUSTIBITES_LOG_FRAMES`): seconds the last autosave spent on the window thread in `to_contents` and in `save_picture`,
    /// until the frame log takes them.
    autosave_timing: Option<(f64, f64)>,
    /// The write of the autosave in progress (it runs on its own thread): sends the message to show when it is done.
    autosave_result: Option<std::sync::mpsc::Receiver<String>>,
    /// Previous cursor position while the right button pans the camera.
    pan_last: Option<Vec2>,
    /// `CameraManager.gradualInput`: smoothed arrow/WASD input.
    gradual_input: Vec2,
    /// `CameraManager.speedScale` (PageUp x1.25 / PageDown /1.25).
    camera_speed_scale: f32,
    /// Cursor height where the middle-drag zoom began.
    scroll_drag_start_y: f32,
    /// Whether autosaves are listed in the browser.
    pub include_autosaves: bool,
    /// Optional extracted game assets (game-faithful sprite mode).
    pub assets: Option<GameAssets>,
    /// The procedural bibite pictures made so far (the species panels, `preview.rs`).
    pub previews: crate::preview::PreviewCache,
    /// `UserSettings.ProceduralSize`: the size the previews pick their sprites by.
    pub procedural_size: crate::preview::ProceduralSize,
    /// Per-bibite procedural tail state (render-only; stepped once per tick).
    pub tail_states: HashMap<BibiteId, TailState>,
    /// Smoothed-zoom target (pixels per world unit); `None` when idle.
    pub zoom_target: Option<f32>,
    /// Screen anchor for wheel zoom (kept fixed while smoothing).
    pub zoom_anchor: Vec2,
    /// Set by Escape; the window loop exits when true.
    pub quit: bool,
    /// Set by the Escape panel's "Back to Menu"; the window loop returns to the title menu.
    pub return_to_menu: bool,
    /// Dynamic settings panel state (tab, scroll, open sub-panels, slider drag).
    pub dyn_panel: crate::dyn_panel::DynState,
    /// Time-speed slider being dragged: track x range (reference px).
    pub speed_drag: Option<(u16, u16)>,
    /// How far from the handle's middle (reference px) the press that holds the time-speed slider or a settings row's slider took it: the
    /// handle stays where the pointer found it (`Slider.OnPointerDown` keeps the offset of a press on the handle), 0 for a press on the track,
    /// which moves the handle under the pointer. Set by every such press ([`App::speed_slider_grab`], [`App::dyn_slider_grab`]).
    pub slider_grab: f32,
    /// Where the pointer was (screen px) when a press took a slider by its handle: the slider changes nothing until the pointer leaves that
    /// place (`Slider.OnPointerDown` only notes the offset), so a press on the handle that does not move leaves the value as it was.
    slider_press_x: Option<f32>,
    /// The player's TPS defaults (default pointers of the TPS sliders).
    pub tps_defaults: [i32; 5],
    pub(crate) accumulator: f64,
    hud_timer: f32,
    /// The left-button press on the world, while it is held.
    pub drag: Option<DragState>,
    /// The entities picked by a drag rectangle; the selection panel is open while this is `Some`
    /// (`UserControl.multiSelection`).
    pub multi: Option<crate::selection::MultiSelection>,
    /// `UserSettings.SelectionRadius`: click radius as a fraction of the half screen height.
    pub selection_radius: f32,
    /// `CameraManager.LateUpdate`: the camera tracks the selected target until
    /// the user pans away.
    follow_selected: bool,
}

/// Straight-behind initial tail state for every live bibite at load time.
fn initial_tail_states(world: &World) -> HashMap<BibiteId, TailState> {
    world
        .bibites
        .iter_with_motion()
        .map(|(id, record, motion)| {
            let up = Vec2::Y.rotate(motion.rot);
            let d1 = record.body.geometry.d1_size;
            (id, TailState::new(motion.pos, up, d1))
        })
        .collect()
}

/// World-space bounding box of living bibites plus the longest body length.
///
/// Returns `None` when the world has no living (non-corpse) bibite, in which
/// case callers fall back to a whole-world fit.
fn bibite_bounds(world: &World) -> Option<(Vec2, Vec2, f32)> {
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    let mut longest_body = 0.0_f32;
    let mut found = false;
    for (_, record, motion) in world.bibites.iter_with_motion() {
        if record.is_corpse || !motion.pos.is_finite() {
            continue;
        }
        min = min.min(motion.pos);
        max = max.max(motion.pos);
        longest_body = longest_body.max(record.body.geometry.body_length);
        found = true;
    }
    found.then_some((min, max, longest_body))
}

/// The default camera: frame the bibite population, never closer than
/// [`MIN_VIEW_EXTENT_WORLD`] world units and never further than
/// [`MAX_DEFAULT_VIEW_EXTENT_WORLD`]. When the population is spread wider than
/// the maximum, the view anchors on the bibite nearest the population centre so
/// the frame always contains at least one body.
fn bibite_view_camera(world: &World, screen: Vec2) -> Camera {
    let Some((min_corner, max_corner, longest_body)) = bibite_bounds(world) else {
        return Camera::fit(
            world.bounds.min(),
            world.bounds.max(),
            screen,
            VIEW_MARGIN_PX,
        );
    };
    let bbox_center = (min_corner + max_corner) * 0.5;
    let bbox_extent = max_corner - min_corner;
    let (center, extent) = if bbox_extent.x.max(bbox_extent.y) > MAX_DEFAULT_VIEW_EXTENT_WORLD {
        (
            densest_bibite(world),
            Vec2::splat(MAX_DEFAULT_VIEW_EXTENT_WORLD),
        )
    } else {
        let minimum = MIN_VIEW_EXTENT_WORLD.max(longest_body * VIEW_BODY_LENGTH_FACTOR);
        (bbox_center, bbox_extent.max(Vec2::splat(minimum)))
    };
    let half = extent * 0.5;
    Camera::fit(center - half, center + half, screen, VIEW_MARGIN_PX)
}

/// Position of the living bibite with the most neighbours within 300 world
/// units (a deterministic "densest cluster" anchor used when the population is
/// spread wider than the default view cap). Ties break on store order.
fn densest_bibite(world: &World) -> Vec2 {
    let positions: Vec<Vec2> = world
        .bibites
        .iter_with_motion()
        .filter(|(_, record, motion)| !record.is_corpse && motion.pos.is_finite())
        .map(|(_, _, motion)| motion.pos)
        .collect();
    if positions.is_empty() {
        return Vec2::ZERO;
    }
    let mut best = positions[0];
    let mut best_count = 0_usize;
    for &candidate in &positions {
        let count = positions
            .iter()
            .filter(|&&other| candidate.distance_sq(other) < 300.0 * 300.0)
            .count();
        if count > best_count {
            best_count = count;
            best = candidate;
        }
    }
    best
}

mod core;
#[cfg_attr(test, allow(unused_imports))]
#[cfg(test)]
pub(crate) use core::OPENED_FOLDERS;
#[cfg(test)]
pub(crate) use core::inspector_wheel_zone;
pub(crate) use core::open_folder_in_os;
mod sim_editors;
mod slider_hold;
mod tools_hud;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod corpse_save_tests;
#[cfg(test)]
pub(crate) mod slider_hold_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod sprite_renderer_tests;

#[cfg(test)]
mod simulation_thread_tests;

#[cfg(test)]
mod tick_probe_tests;
