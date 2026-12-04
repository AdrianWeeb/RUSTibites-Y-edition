//! Viewer application state: world loading, deterministic fixed-step playback,
//! input handling and the data shown in the HUD/selection panel.
//!
//! The app never touches the simulation's randomness: it only calls
//! [`World::tick`] at the world's own fixed timestep, so watching a world in the
//! viewer yields bit-identical results to running it headless with the same seed
//! and tick count (there is a regression test for exactly this).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bibites_core::body::{BibiteSpawn, SpawnVitals};
use bibites_core::brain::{ALL_OUTPUTS, Brain, N_OUTPUTS};
use bibites_core::genome::{Gene, Genome, GenomeMeta, N_GENES};
use bibites_core::ids::{BibiteId, SpeciesId};
use bibites_core::math::Vec2;
use bibites_core::settings::{GrowthAtSpawn, SimSettings, Tagging};
use bibites_core::world::{ScenarioData, TemplateSource, World};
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
        let record = world.bibites.get(id)?;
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
            mass: record.derived.mass,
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
            biology: biology_rows(record),
            internals: Some(crate::internals::params_of(record)),
            // With the world's clock: the picture digests by the simulated time that passed, as the game's does.
            stomach_info: Some(crate::internals::StomachInfo {
                sim_time: world.clock.time_secs(),
                ..crate::internals::stomach_info_of(record)
            }),
            organs: Some(crate::biology_popups::organ_info_of(
                record,
                &world.settings,
            )),
            energy_flow: record.energy_flow_rate(),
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
fn biology_rows(record: &bibites_core::body::BibiteRecord) -> Vec<(&'static str, String)> {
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
        ("mass", fmt("g").format(record.derived.mass)),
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
const TAG_MAX_CHARS: usize = 100;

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
    /// Seconds the frames of the current measurement of the frame rate waited for ticks that outlasted the drawing, and the batches of ticks of the window.
    overlap_wait_secs: f64,
    overlap_batches: u32,
    /// `wall_time` at which the current measurement of the frame rate began.
    govern_since: f64,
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
        .iter()
        .map(|(id, record)| {
            let up = Vec2::Y.rotate(record.rot);
            let d1 = record.body.geometry.d1_size;
            (id, TailState::new(record.pos, up, d1))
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
    for (_, record) in world.bibites.iter() {
        if record.is_corpse || !record.pos.is_finite() {
            continue;
        }
        min = min.min(record.pos);
        max = max.max(record.pos);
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
        .iter()
        .filter(|(_, record)| !record.is_corpse && record.pos.is_finite())
        .map(|(_, record)| record.pos)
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

impl App {
    /// Creates the app for `loaded` (logical-pixel `viewport`).
    ///
    /// The default camera frames the bibite population (see
    /// [`App::fit_bibites`]) rather than the whole world: real scenarios can be
    /// tens of thousands of units wide, where a full-world fit makes bibites
    /// sub-pixel dots.
    #[must_use]
    pub fn new(loaded: LoadedWorld, viewport: Vec2, assets: Option<GameAssets>) -> Self {
        let viewport = Vec2::new(viewport.x.max(1.0), viewport.y.max(1.0));
        let seed = loaded.world.seed;
        let camera = bibite_view_camera(&loaded.world, viewport);
        let mut loaded = loaded;
        let hud = HudInfo::collect(&mut loaded.world);
        let tail_states = initial_tail_states(&loaded.world);
        let graphs_curves = loaded
            .world
            .data_logger
            .groups
            .iter()
            .map(|group| vec![true; group.streams.len()])
            .collect();
        // The real game starts with its grid disabled (`UserSettings.ShowGrid`
        // default = false); keep the viewer's grid off in game-asset mode so
        // reference comparisons are 1:1.
        let scene_options = SceneOptions {
            grid: false,
            ..SceneOptions::default()
        };
        Self {
            world: loaded.world,
            camera,
            scene: Scene::new(),
            label: loaded.label,
            seed,
            paused: false,
            speed: 1.0,
            engine_fraction: 1.0,
            last_tick_secs: 0.0,
            tick_cost: 0.0,
            #[cfg(test)]
            model_tick_secs: None,
            overlap_ticks: false,
            tick_worker: None,
            ticks_in_flight: false,
            world_husk: None,
            ticks_deferred: false,
            frame_started: None,
            joined_ticks: 0,
            overlap_dispatched: None,
            overlap_hidden: 0.0,
            overlap_wait_secs: 0.0,
            overlap_batches: 0,
            govern_since: 0.0,
            #[cfg(test)]
            model_beside_secs: None,
            sim: None,
            world_away: false,
            light_streak: 0,
            snapshot: None,
            sim_ticks_seen: 0,
            autopan_owed: 0,
            world_wanted: false,
            sim_ticks: 0,
            selected: None,
            hud,
            selection: None,
            fps: 0,
            time_keeper: crate::time_keeper::TimeKeeper::new(0.0),
            wall_time: 0.0,
            view_mode: ViewMode::Bibites,
            scene_options,
            show_hud: true,
            inspector_tab: InspectorTab::Stats,
            inspector_open: false,
            expanded_brain: None,
            expanded_graph: crate::expanded_brain::GraphType::Linear,
            expanded_pan: [0.0, 0.0],
            expanded_settings_open: false,
            achievements: crate::achievements::Achievements::default(),
            undo: UndoStack::new(),
            undo_drag: None,
            tag_edit: None,
            typed: String::new(),
            clipboard_in: None,
            clipboard_out: None,
            pending_url: None,
            template_pick: None,
            placer: None,
            placer_options: bibites_core::settings::BibiteSpawn::game_defaults(),
            placer_pause: None,
            tag_edit_is_placer: false,
            save_dialog: None,
            scenario_saver: None,
            save_as_template: false,
            format_bibite_json: false,
            user_settings_path: None,
            template_names: std::cell::OnceCell::new(),
            reselect: None,
            reselect_tag: None,
            ctrl_held: false,
            shift_held: false,
            information: crate::information_panel::InfoState::default(),
            reselect_timer: None,
            corpse_listener: false,
            reselect_on_corpses: true,
            reselection_delay: 5.0,
            allow_arrow_keys: true,
            interaction: UiInteraction::default(),
            panels: crate::menu::PanelState::default(),
            tool: crate::ui::ToolKind::Inspect,
            selected_tool: None,
            selected_zone: None,
            open_zone_editor_on_select: true,
            zone_name_edit: None,
            animator: crate::animator_session::Session::default(),
            value_edit: None,
            edit_caret: crate::text_field::Caret::default(),
            edit_caret_owner: 0,
            suppress_history: false,
            autopan: crate::autopanner::AutoPanner::new(crate::autopanner::MIN_WAIT),
            autopan_rng: 0x9E37_79B9_7F4A_7C15,
            selected_autopan: false,
            zone_preview_open: false,
            tool_panel_open: false,
            tool_drag: None,
            pellet_drag: None,
            tooltip: crate::tooltip::State::default(),
            cursor: Vec2::ZERO,
            toolbar: [HoverPanel::default(); 3],
            lineage_gate_popup: false,
            storage: StoragePaths::default_local(),
            last_action: String::new(),
            tool_settings: ToolSettings::default(),
            confirm_dialog: None,
            error_popups: Vec::new(),
            bar_hover: crate::biology_popups::BarHover::default(),
            confirm_do_not_show: false,
            warnings_off: std::collections::BTreeSet::new(),
            tag_draft: String::new(),
            selected_egg: None,
            egg_tag_draft: String::new(),
            save_entries: Vec::new(),
            save_panel: None,
            pointer_down: false,
            save_selected: 0,
            dropdown: None,
            dropdown_open: None,
            click_rect: [0.0; 4],
            editor_settings: None,
            editor_dirty: false,
            source_scenario: None,
            editor_genome: None,
            editor_gene: 0,
            editor_gene_page: 0,
            editor_brain: None,
            editor_node: 0,
            editor_prev_node: 0,
            editor_validation: String::new(),
            editor_anchors: std::collections::BTreeMap::new(),
            challenge: None,
            challenge_setup: None,
            challenge_end_pause: None,
            challenge_params: None,
            challenge_draft: None,
            challenge_timer_index: 4,
            challenge_star_indices: [2, 2, 2],
            workshop: Vec::new(),
            challenge_scenarios: Vec::new(),
            champion_templates: Vec::new(),
            challenge_scenario_selected: 0,
            champion_selected: 0,
            workshop_selected: 0,
            list_scroll: 0,
            workshop_name_draft: String::new(),
            hotkey_listening: None,
            challenge_high: None,
            challenge_record: None,
            challenge_end_shown: false,
            prefs: bibites_io::storage::load_user_preferences(&StoragePaths::default_local())
                .unwrap_or_default(),
            settings_page: 0,
            lineage: None,
            lineage_selected: None,
            lineage_view: crate::lineage_view::View::default(),
            lineage_right_was_down: false,
            lineage_raw: None,
            lineage_settings_open: false,
            lineage_settings_scroll: 0.0,
            lineage_settings_grab: None,
            lineage_options: None,
            lineage_species: Vec::new(),
            species_selected: 0,
            lineage_tab: 0,
            species_info: None,
            species_ui: crate::species_panel::State::default(),
            species_compared: None,
            position_value: 0,
            position: None,
            position_drag: None,
            brain: None,
            brain_holder_width: crate::brain_layout::START_HOLDER_WIDTH,
            brain_anchors: crate::species_panel::brain::Anchors::new(),
            brain_drag: None,
            show_brain_differences: false,
            sort_energy_details: false,
            brain_sorts: 0,
            inspector_brain: None,
            inspector_holder_width: crate::inspector_brain::START_HOLDER_WIDTH,
            inspector_brain_drag: None,
            graphs_stream: 0,
            graphs_curves,
            graphs_legend_open: false,
            bibite_editor: None,
            library_refill: None,
            graphs_genes: false,
            graphs_gene: crate::gene_analysis::DEFAULT_GENE,
            graphs_gene_time: -1,
            graphs_gene_drag: None,
            graphs_scale: 0,
            escape_pause: None,
            genes_scroll: 0,
            show_ruler: true,
            show_status_bars: false,
            status_bar_scale: 1.0,
            allow_easter_eggs: false,
            easter_eggs_period: 500_000,
            show_targets: false,
            ruler_target: 100.0,
            ruler_scale: 100.0,
            pellet_last_placement: None,
            ui_rng: 0x9E37_79B9_7F4A_7C15,
            pan_last: None,
            gradual_input: Vec2::ZERO,
            camera_speed_scale: 1.0,
            scroll_drag_start_y: 0.0,
            autosave_progress: 0.0,
            autosave_result: None,
            panel_pause: None,
            include_autosaves: false,
            assets,
            previews: crate::preview::PreviewCache::default(),
            procedural_size: crate::preview::ProceduralSize::Both,
            tail_states,
            zoom_target: None,
            zoom_anchor: Vec2::ZERO,
            quit: false,
            return_to_menu: false,
            dyn_panel: crate::dyn_panel::DynState::default(),
            speed_drag: None,
            slider_grab: 0.0,
            slider_press_x: None,
            tps_defaults: [40, 2, 2, 10, 5],
            accumulator: 0.0,
            hud_timer: 0.0,
            drag: None,
            multi: None,
            selection_radius: crate::selection::DEFAULT_SELECTION_RADIUS,
            follow_selected: false,
        }
    }

    /// Updates the viewport size (window resize / DPI change).
    ///
    /// When the camera is in an automatic fit mode (the default) it is re-fitted
    /// for the new aspect ratio; a manual centre/zoom is preserved.
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        let screen = Vec2::new(width.max(1.0), height.max(1.0));
        if (self.camera.screen - screen).length_sq() < 1e-6 {
            return;
        }
        if self.view_mode != ViewMode::Manual {
            // Fitting the view to the bibites or the world reads the world.
            self.ensure_world_home();
        }
        // The game's camera is orthographic: `orthographicSize` (half the window's height, in world units) stays when the window changes size, so a
        // taller window (fullscreen, a resize) shows the same part of the world bigger. The zoom here is pixels per unit: it follows the height.
        let previous_height = self.camera.screen.y;
        self.camera.set_screen(screen);
        match self.view_mode {
            ViewMode::Bibites => self.fit_bibites(),
            ViewMode::World => self.fit_world(),
            ViewMode::Manual => {
                if previous_height > 0.0 {
                    let ratio = screen.y / previous_height;
                    self.camera.zoom =
                        (self.camera.zoom * ratio).clamp(Camera::MIN_ZOOM, Camera::MAX_ZOOM);
                    self.zoom_target = self
                        .zoom_target
                        .map(|target| (target * ratio).clamp(Camera::MIN_ZOOM, Camera::MAX_ZOOM));
                }
            }
        }
    }

    /// Fits the whole world into the current viewport (`F`).
    pub fn fit_world(&mut self) {
        self.camera = Camera::fit(
            self.world.bounds.min(),
            self.world.bounds.max(),
            self.camera.screen,
            VIEW_MARGIN_PX,
        );
        self.view_mode = ViewMode::World;
    }

    /// Frames the living bibites with a readable margin (`B`, `R`, and the
    /// default view). Falls back to a world fit when the population is empty.
    pub fn fit_bibites(&mut self) {
        self.camera = bibite_view_camera(&self.world, self.camera.screen);
        self.view_mode = ViewMode::Bibites;
    }

    /// Sets the camera to an exact Unity orthographic size (--ortho-size).
    ///
    /// Unity's Camera.orthographicSize is half the visible world height, so
    /// zoom = viewport_height / (2 * ortho_size) maps world units to pixels
    /// exactly like the game camera at that size (used for reference-frame
    /// comparison screenshots).
    pub fn set_ortho_size(&mut self, ortho_size: f32, viewport_height: f32) {
        self.zoom_target = None;
        if !(ortho_size.is_finite() && ortho_size > 0.0) {
            return;
        }
        let screen_height = viewport_height.max(1.0);
        self.camera.zoom =
            (screen_height / (2.0 * ortho_size)).clamp(Camera::MIN_ZOOM, Camera::MAX_ZOOM);
        self.view_mode = ViewMode::Manual;
    }

    /// Overrides the camera centre and/or zoom (CLI `--center`/`--zoom`).
    ///
    /// Both are optional so a demo can set only the zoom (keeping the default
    /// bibite centre) or only the centre. Either option switches the camera to
    /// [`ViewMode::Manual`] so window resizes do not throw the framing away.
    pub fn set_view(&mut self, center: Option<Vec2>, zoom: Option<f32>) {
        if let Some(center) = center {
            self.camera.center = center;
        }
        if let Some(zoom) = zoom {
            self.camera.zoom = zoom.clamp(Camera::MIN_ZOOM, Camera::MAX_ZOOM);
        }
        if center.is_some() || zoom.is_some() {
            self.view_mode = ViewMode::Manual;
        }
    }

    /// Handles one frame of input. Never advances the simulation (see
    /// [`App::advance`]), so it is deterministic and testable.
    pub fn handle_input(&mut self, input: &FrameInput) {
        // The world must be home (the window joins the helper's ticks right after the frame is presented).
        self.join_overlapped_ticks();
        self.cursor = input.cursor;
        self.pointer_down = input.primary_down;
        self.lineage_input(input);
        self.graphs_legend_open = self.panels.is_open(crate::ui::PanelKind::Graphs)
            && !self.graphs_genes
            && crate::hud::graphs_legend_hovered(
                self,
                input.cursor,
                self.graphs_legend_open,
                self.camera.screen.x,
            );
        self.sync_escape_stack();
        self.sync_save_panel();
        if input.quit {
            self.escape_pressed();
        }
        if self.dyn_panel.drag.is_none()
            && self.dyn_panel.material_drag.is_none()
            && self.dyn_panel.zone_drag.is_none()
        {
            self.flush_undo_drag();
        }
        if (input.undo || input.redo) && self.value_edit.is_none() {
            self.undo_or_redo(input.redo);
        }
        // Space is a keyboard control: ignored while the pause menu / a dialog is
        // open or a hotkey is being rebound (`EscapePanel` blocks the keyboard).
        if input.toggle_pause
            && self.hotkey_listening.is_none()
            && self.confirm_dialog.is_none()
            && self.value_edit.is_none()
            && self.bibite_editor.is_none()
            && self.expanded_brain.is_none()
            && self.scenario_saver.is_none()
            // `UserControl.SetKeyboardBlockFromSource("Challenge", true)` when the challenge ends.
            && !self.challenge_end_shown
            && !self.panels.is_open(crate::ui::PanelKind::Escape)
            // `SaveGamePanel.OpenPanel`: `AllowControl = false`.
            && !self.panels.is_open(crate::ui::PanelKind::SaveGame)
        {
            self.paused = !self.paused;
            self.accumulator = 0.0;
        }
        // `UserControl.Update` / `CameraManager.Update` hotkeys. They are ignored while
        // a key is being rebound or a dialog / the pause menu is open, and Insert,
        // Delete and F5 are disabled during challenges (`UserControl.cs:114-180`).
        let hotkeys_live = self.hotkey_listening.is_none()
            && self.confirm_dialog.is_none()
            && self.dropdown_open.is_none()
            && self.save_dialog.is_none()
            && self.scenario_saver.is_none()
            && self.tag_edit.is_none()
            && self.zone_name_edit.is_none()
            && self.value_edit.is_none()
            && !self.species_ui.typing()
            && self.bibite_editor.is_none()
            && self.expanded_brain.is_none()
            && !self.challenge_end_shown
            && !self.panels.is_open(crate::ui::PanelKind::Escape)
            && !self.panels.is_open(crate::ui::PanelKind::SaveGame);
        // `UserControl.Update` returns early without `AllowSelection` (the placer turns it off):
        // the random selections, Insert, Delete and F5 stop with it; the camera keys do not.
        let selection_live =
            hotkeys_live && self.placer.is_none() && self.tool != crate::ui::ToolKind::Pellet;
        let edit_keys_live = selection_live && self.challenge.is_none();
        let raw_input = *input;
        let input = &FrameInput {
            select_random_bibite: input.select_random_bibite && selection_live,
            select_high_generation: input.select_high_generation && selection_live,
            select_oldest: input.select_oldest && selection_live,
            select_random_egg: input.select_random_egg && selection_live,
            select_random_zone: input.select_random_zone && selection_live,
            select_autopanner: input.select_autopanner && selection_live,
            camera_home: input.camera_home && hotkeys_live,
            zoom_key: if hotkeys_live { input.zoom_key } else { 0.0 },
            move_axis: if hotkeys_live {
                input.move_axis
            } else {
                Vec2::ZERO
            },
            speed_scale_step: if hotkeys_live {
                input.speed_scale_step
            } else {
                0
            },
            digit: if hotkeys_live { input.digit } else { None },
            toggle_pause: input.toggle_pause && hotkeys_live,
            toggle_hud: input.toggle_hud && hotkeys_live,
            copy_tag: input.copy_tag && hotkeys_live,
            paste_tag: input.paste_tag && hotkeys_live,
            step: input.step && hotkeys_live,
            quick_save: input.quick_save && edit_keys_live,
            lay_egg: input.lay_egg && edit_keys_live,
            kill_target: input.kill_target && edit_keys_live,
            ..*input
        };
        // `UserControl.Update`: with Ctrl held the pick repeats whenever the target is gone.
        // The dialog's fields take the typed characters first (the tag field drops them when it is
        // not being edited).
        self.edit_save_dialog(&raw_input);
        self.edit_scenario_saver(&raw_input);
        self.edit_save_name(&raw_input);
        self.edit_editor_text(&raw_input);
        // The Expanded Brain View's force simulation runs with the real frame time.
        self.expanded_brain_frame(raw_input.dt);
        self.edit_zone_name(&raw_input);
        self.edit_value(&raw_input);
        self.species_edit_typing(&raw_input);
        self.edit_species_tag(&raw_input);
        if self.tag_edit.is_none()
            && self.zone_name_edit.is_none()
            && !self.species_ui.typing()
            && self.bibite_editor.as_ref().is_none_or(|session| {
                session.view.focus.is_none()
                    && !session.view.brain.label_focus
                    && !session.view.brain.filter_focus
            })
        {
            self.edit_caret_owner = 0;
        }
        crate::text_field::set_display_caret(if self.edit_caret_owner == 0 {
            crate::text_field::Caret {
                pos: usize::MAX,
                anchor: None,
            }
        } else {
            self.edit_caret
        });
        if input.copy_tag && self.target_is_bibite_or_egg() {
            // `GUIManager.CopyTagOfTarget`.
            self.clipboard_out = Some(self.target_tag().unwrap_or_default());
        }
        if input.paste_tag {
            self.paste_tag();
        }
        if input.select_random_bibite {
            if input.ctrl_down {
                self.reselect = Some(Reselect::Random);
            }
            self.select_random_bibite();
        }
        if input.select_high_generation {
            if input.ctrl_down {
                self.reselect = Some(Reselect::HighestGeneration);
            }
            self.select_highest_generation();
        }
        if input.select_oldest {
            if input.ctrl_down {
                self.reselect = Some(Reselect::Oldest);
            }
            self.select_oldest();
        }
        if input.select_random_egg {
            self.select_random_egg();
        }
        if input.select_random_zone {
            self.select_random_zone();
        }
        if input.select_autopanner {
            self.select_autopanner();
        }
        if input.quick_save {
            self.save_world(true);
        }
        // `BrainPanelCommon.UpdatePanel`: the sort keys of the open Brain tab.
        if self.panels.is_open(crate::ui::PanelKind::Lineage)
            && self.species_info.is_some()
            && self.lineage_tab == 2
            && !self.species_ui.typing()
        {
            for (key, times) in input.brain_sort_keys.iter().zip([1, 6, 8]) {
                if *key {
                    self.brain_sort_n(times);
                }
            }
            if input.brain_hidden_down {
                self.brain_sort_hidden(input.dt, if input.right_ctrl_down { 0.0 } else { 1.0 });
            }
        }
        // The same keys sort the inspector's Brain tab while it is open (each `BrainPanelCommon.UpdatePanel` reads them).
        if self.inspector_visible()
            && self.inspector_tab == InspectorTab::Brain
            && self.tag_edit.is_none()
        {
            for (key, times) in input.brain_sort_keys.iter().zip([1, 6, 8]) {
                if *key {
                    self.inspector_brain_sort_n(times);
                }
            }
            if input.brain_hidden_down {
                self.inspector_brain_sort_hidden(
                    input.dt,
                    if input.right_ctrl_down { 0.0 } else { 1.0 },
                );
            }
        }
        if input.lay_egg {
            self.invoke_command(crate::ui::ControlCommand::LayEggs);
        }
        if input.kill_target {
            if self.multi.is_some() {
                // `UserControl.Update`: Delete acts on the multi-selection when there is one.
                self.kill_multi_selection();
            } else {
                self.kill_selected();
            }
        }
        if input.camera_home {
            self.clear_target();
            self.camera.center = Vec2::ZERO;
            self.gradual_input = Vec2::ZERO;
            self.view_mode = ViewMode::Manual;
        }
        // `CameraManager.Update`/`LateUpdate`: PageUp/PageDown rescale the camera
        // speed; arrows/WASD move it with a smoothed input; Ctrl+right-drag
        // slides towards the cursor; middle-drag zooms.
        if input.speed_scale_step > 0 {
            self.camera_speed_scale *= 1.25;
        } else if input.speed_scale_step < 0 {
            self.camera_speed_scale /= 1.25;
        }
        let ortho = crate::render::zoom_to_ortho(self.camera.zoom, self.camera.screen.y.max(1.0));
        let cam_speed = ortho * self.camera_speed_scale;
        let dt = input.dt.clamp(0.0, 0.25);
        // `CameraManager.LateUpdate`: `ArrowsMove` only runs with the setting on.
        let move_axis = if self.allow_arrow_keys {
            input.move_axis
        } else {
            Vec2::ZERO
        };
        if move_axis == Vec2::ZERO {
            self.gradual_input = Vec2::ZERO;
        } else {
            self.gradual_input += 2.0 * (move_axis - self.gradual_input) * dt;
            self.camera.center += self.gradual_input * cam_speed * dt;
            self.view_mode = ViewMode::Manual;
            self.follow_selected = false;
        }
        // `EffectTower.Update`: the right button cancels a tower that is still being placed.
        if input.secondary_down
            && matches!(
                self.tool,
                crate::ui::ToolKind::Tower
                    | crate::ui::ToolKind::PheroTower
                    | crate::ui::ToolKind::Killer
            )
        {
            self.tool = crate::ui::ToolKind::Inspect;
        }
        // `CameraManager.MouseDrag` / `MouseSlide`: holding the right button deselects the target.
        if input.secondary_down && self.has_target() {
            self.clear_target();
        }
        if input.secondary_down && input.ctrl_down {
            self.pan_last = None;
            self.follow_selected = false;
            let screen = self.camera.screen;
            let offset = 2.0 * (input.cursor - screen * 0.5) / screen.y.max(1.0);
            let slide = offset * offset.length() * cam_speed * dt;
            // Screen y grows downwards, world y upwards.
            self.camera.center += Vec2::new(slide.x, -slide.y);
            self.view_mode = ViewMode::Manual;
        }
        if input.middle_down {
            if input.middle_pressed {
                self.scroll_drag_start_y = input.cursor.y;
            }
            // `MouseDragScroll`: screen y grows downwards while Unity's grows up.
            let amount = (self.scroll_drag_start_y - input.cursor.y)
                / self.camera.screen.y.max(1.0)
                * self.camera_speed_scale
                * dt;
            if amount != 0.0 {
                let height = self.camera.screen.y.max(1.0);
                let target = crate::render::clamp_ortho_size(
                    ortho * (1.0 - amount),
                    self.world.settings.independents.simulation_size,
                );
                self.camera.zoom = crate::render::ortho_to_zoom(target, height);
                self.zoom_target = None;
                self.view_mode = ViewMode::Manual;
            }
        }
        // Right-drag pans the camera and drops the follow target.
        if input.secondary_down && !input.ctrl_down {
            if let Some(last) = self.pan_last {
                let delta = input.cursor - last;
                if delta.length_sq() > 0.0 {
                    self.camera.pan_screen(delta);
                    self.view_mode = ViewMode::Manual;
                    self.follow_selected = false;
                }
            }
            self.pan_last = Some(input.cursor);
        } else {
            self.pan_last = None;
        }
        if input.zoom_key != 0.0 {
            // `CameraManager.CameraZoom(ratio)`: camSize -= camSize * ratio.
            let height = self.camera.screen.y.max(1.0);
            let ortho = crate::render::zoom_to_ortho(self.camera.zoom, height);
            let target = crate::render::clamp_ortho_size(
                ortho * (1.0 - input.zoom_key),
                self.world.settings.independents.simulation_size,
            );
            self.camera.zoom = crate::render::ortho_to_zoom(target, height);
            self.zoom_target = None;
            self.view_mode = ViewMode::Manual;
        }
        if let Some(key) = input.digit
            && self.target_is_bibite_or_egg()
        {
            // `GUIManager.Update` (cs:180-195): with a bibite or egg selected the digits 1-4 open
            // the Stats / Genes / Biology / Brain panels (an egg has no Biology panel: its 3 is
            // the Brain and 4 does nothing). Without a target the digits do nothing.
            let egg = self.selected.is_none();
            let tab = match (key, egg) {
                (1, _) => Some(InspectorTab::Stats),
                (2, _) => Some(InspectorTab::Genes),
                (3, false) => Some(InspectorTab::Biology),
                (3, true) | (4, false) => Some(InspectorTab::Brain),
                _ => None,
            };
            if let Some(tab) = tab {
                self.open_bibite_panel(tab, true);
            }
        }
        if input.step {
            self.paused = true;
            self.world.tick();
            self.step_tails();
            self.sim_ticks += 1;
            self.accumulator = 0.0;
            self.refresh_overlay(0.0);
        }
        if input.fit {
            self.fit_world();
        }
        if input.fit_bibites || input.reset_view {
            self.fit_bibites();
        }
        if input.toggle_grid {
            self.scene_options.grid = !self.scene_options.grid;
        }
        if input.toggle_zones {
            self.scene_options.zones = !self.scene_options.zones;
        }
        if input.toggle_pellets {
            self.scene_options.pellets = !self.scene_options.pellets;
        }
        if input.toggle_pheromones {
            self.scene_options.pheromones = !self.scene_options.pheromones;
        }
        if input.toggle_hud {
            self.show_hud = !self.show_hud;
        }
        // The mouse wheel scrolls the inspector's gene list when the cursor is
        // over the selection panel (the game ignores scroll over UI for zoom).
        let over_inspector = self.inspector_visible()
            && matches!(
                self.inspector_tab,
                InspectorTab::Genes | InspectorTab::Biology | InspectorTab::Brain
            )
            && input.cursor.x
                > self.camera.screen.x - 450.0 * (self.camera.screen.y / 1080.0).max(0.5)
            && input.cursor.y < 460.0 * (self.camera.screen.y / 1080.0).max(0.5);
        if input.wheel.abs() > 0.0 && over_inspector {
            let rows = match (self.inspector_tab, self.selection.as_ref()) {
                (InspectorTab::Biology, Some(panel)) => panel.biology.len(),
                (InspectorTab::Brain, Some(panel)) => panel.brain_rows.len(),
                _ => 35,
            };
            let max_start = rows.saturating_sub(12);
            if input.wheel > 0.0 {
                self.genes_scroll = self.genes_scroll.saturating_sub(2);
            } else {
                self.genes_scroll = (self.genes_scroll + 2).min(max_start);
            }
        } else if input.wheel.abs() > 0.0 {
            // Game `CameraManager.CameraZoom`: camSize -= camSize*ratio with
            // ratio = delta/10 * scrollSpeed, clamped to [5, max(250, 2*size)]. It sets the
            // orthographic size at once, so the zoom is about the screen centre (the camera
            // does not move) and there is no easing.
            // Live value + formula: assets/game/reference/camera/live_camera_controls.json
            // (CameraManager.scrollSpeed = 1.0, speedScale = 1.0, camSize = 400).
            const SCROLL_SPEED: f32 = 1.0;
            let height = self.camera.screen.y.max(1.0);
            let current_ortho = crate::render::zoom_to_ortho(self.camera.zoom, height);
            let ratio = crate::render::wheel_zoom_ratio(input.wheel, SCROLL_SPEED);
            let target_ortho = crate::render::clamp_ortho_size(
                current_ortho * (1.0 - ratio),
                self.world.settings.independents.simulation_size,
            );
            self.camera.zoom = crate::render::ortho_to_zoom(target_ortho, height);
            self.zoom_target = None;
            self.view_mode = ViewMode::Manual;
        }
        if self.placer.is_some() {
            // `BibitePlacer.UpdatePanel`: every left press off the UI places a bibite; clicks
            // select nothing meanwhile (`AllowSelection` is off).
            if input.primary_pressed {
                // A press on the world takes the focus off the custom tag field first.
                if self.tag_edit.is_some() {
                    self.commit_species_tag();
                }
                let world = self.camera.screen_to_world(input.cursor);
                self.place_bibite(world);
            }
        } else if input.primary_pressed && self.tool != crate::ui::ToolKind::Inspect {
            let world = self.camera.screen_to_world(input.cursor);
            self.apply_tool(world);
        } else if input.primary_down && self.tool == crate::ui::ToolKind::Pellet {
            // `PelletPlacer.UpdatePanel`: holding the button keeps placing a
            // pile every 1.5 pile radii of cursor travel.
            let world = self.camera.screen_to_world(input.cursor);
            let pile = self.world.pellet_placer_pile_radius(
                self.tool_settings.material,
                self.tool_settings.pellet_count,
                self.tool_settings.pellet_energy,
            );
            if self
                .pellet_last_placement
                .is_none_or(|last| last.distance(world) > 1.5 * pile)
            {
                self.apply_tool(world);
            }
        } else {
            // A press on the world takes the focus off the tag field, which confirms it
            // (`TMP_InputField.onEndEdit`), before the click can change the target; a zone's
            // name field just closes (`onDeselect`).
            if input.primary_pressed && self.tag_edit.is_some() {
                self.commit_species_tag();
            }
            if input.primary_pressed {
                self.zone_name_edit = None;
                self.value_edit = None;
            }
            self.handle_drag(input);
        }
    }

    /// The left button on the world (`UserControl.EnableMultiSelect`): a press shorter than
    /// [`crate::selection::CLICK_MAX_SECONDS`] is a click, a longer one draws a selection
    /// rectangle (the left button never pans: the camera pans with the right button).
    fn handle_drag(&mut self, input: &FrameInput) {
        if input.primary_pressed {
            let world = self.camera.screen_to_world(input.cursor);
            let on_entity = crate::selection::entity_at(&self.world, world);
            let on_pellet = if on_entity.is_none() {
                crate::selection::pellet_at(&self.world, world)
            } else {
                None
            };
            // The towers are drawn below the bibites, eggs and pellets: they take the press only
            // where none of those is.
            let on_tool = if on_entity.is_none() && on_pellet.is_none() {
                crate::selection::tool_at(&self.world, world)
            } else {
                None
            };
            let grab = match on_entity {
                Some(crate::selection::Entity::Bibite(id)) => Some(Grab::Bibite(id)),
                Some(crate::selection::Entity::Egg(id)) => Some(Grab::Egg(id)),
                None => on_pellet
                    .map(Grab::Pellet)
                    .or_else(|| on_tool.map(Grab::Tool)),
            };
            self.drag = Some(DragState {
                start: input.cursor,
                cursor: input.cursor,
                held: 0.0,
                on_entity,
                on_tool,
                grab,
            });
        }
        if !input.primary_down && !input.primary_released {
            // The release was missed (focus lost mid-drag): drop the gesture.
            self.drag = None;
        }
        if input.primary_down
            && let Some(drag) = &mut self.drag
        {
            drag.cursor = input.cursor;
            drag.held += input.dt.max(0.0);
        }
        if input.primary_down
            && let Some(drag) = self.drag
            && let Some(grab) = drag.grab
        {
            self.drag_body(grab, drag.held, input);
        }
        if input.primary_released
            && let Some(drag) = self.drag.take()
        {
            if drag.held < crate::selection::CLICK_MAX_SECONDS {
                self.click_select(drag.on_entity, drag.on_tool, input.cursor);
            } else if drag.on_entity.is_none() && drag.on_tool.is_none() {
                self.rectangle_select(drag.start, input.cursor);
            }
        }
    }

    /// `DraggableObject.OnMouseDrag`: a body held by the button follows the cursor. Bibites and eggs
    /// (targetable) only after the click time and never while selected; pellets at once. Ctrl turns
    /// the body towards the cursor instead. Nothing moves in a challenge or while the pause menu
    /// has the controls.
    fn drag_body(&mut self, grab: Grab, held: f32, input: &FrameInput) {
        if self.challenge_is_running() || self.panels.is_open(crate::ui::PanelKind::Escape) {
            return;
        }
        let targetable = !matches!(grab, Grab::Pellet(_));
        if targetable && held < crate::selection::CLICK_MAX_SECONDS {
            return;
        }
        let mouse = self.camera.screen_to_world(input.cursor);
        let paused = self.paused;
        let speed = self.engine_speed().max(MIN_SPEED);
        let (pos, rot) = match grab {
            Grab::Bibite(id) => match self.world.bibites.get(id) {
                Some(record) => (record.pos, Some(record.rot)),
                None => return,
            },
            Grab::Egg(id) => match self.world.eggs.get(id) {
                Some(egg) => (egg.pos, Some(egg.rot)),
                None => return,
            },
            Grab::Pellet(id) => match self.world.pellets.pos(id) {
                Some(pos) => (pos, None),
                None => return,
            },
            // A tower or colour killer has no rigid body: it jumps to the cursor. The selected one
            // stays put and one that follows a zone is put back every tick (`set_tool_position`).
            Grab::Tool(save_id) => {
                if self.selected_tool == Some(save_id) {
                    return;
                }
                if let Some(id) = self.tool_id_of(save_id)
                    && self.world.set_tool_position(id, mouse)
                {
                    self.refresh_overlay(1.0);
                }
                return;
            }
        };
        let offset = mouse - pos;
        if input.ctrl_down {
            // Turn: `up += (1 - |mouse from centre|) * speed / 2 * dir * dt`; paused, snap to the cursor.
            let Some(rot) = rot else {
                return;
            };
            let up = Vec2::Y.rotate(rot);
            let direction = offset.normalize_or(Vec2::ZERO);
            let new_up = if paused {
                direction
            } else {
                let screen = self.camera.screen;
                let from_centre =
                    (input.cursor - screen * 0.5) / screen.x.max(screen.y).max(1.0) * 2.0;
                let steer = (1.0 - from_centre.length()) * DRAG_SPEED / 2.0;
                (up + direction * steer * input.dt.max(0.0)).normalize_or(Vec2::ZERO)
            };
            if new_up != Vec2::ZERO {
                let new_rot = (-new_up.x).atan2(new_up.y);
                match grab {
                    Grab::Bibite(id) => {
                        if let Some(record) = self.world.bibites.get_mut(id) {
                            record.rot = new_rot;
                        }
                    }
                    Grab::Egg(id) => {
                        if let Some(egg) = self.world.eggs.get_mut(id) {
                            egg.rot = new_rot;
                        }
                    }
                    Grab::Pellet(_) | Grab::Tool(_) => {}
                }
            }
            return;
        }
        // The selected body is not dragged (`controller.CompareTarget`).
        let is_target = match grab {
            Grab::Bibite(id) => self.selected == Some(id),
            Grab::Egg(id) => self.selected_egg == Some(id),
            Grab::Pellet(_) | Grab::Tool(_) => false,
        };
        if is_target {
            return;
        }
        // Running: velocity `speed * offset / timeScale`; paused: jump to the cursor.
        let velocity = if paused {
            Vec2::ZERO
        } else {
            offset * (DRAG_SPEED / speed)
        };
        match grab {
            Grab::Bibite(id) => {
                if let Some(record) = self.world.bibites.get_mut(id) {
                    record.vel = velocity;
                    if paused {
                        record.pos = mouse;
                    }
                }
            }
            Grab::Egg(id) => {
                if let Some(egg) = self.world.eggs.get_mut(id) {
                    egg.vel = velocity;
                    if paused {
                        egg.pos = mouse;
                    }
                }
            }
            Grab::Pellet(id) => {
                if paused {
                    self.world.move_pellet(id, mouse);
                } else {
                    self.world.pellets.set_velocity(id, velocity);
                }
            }
            Grab::Tool(_) => {}
        }
    }

    /// Drops the multi-selection and the single target (`UserControl.SelectTarget(null)`), which
    /// also cancels a pending Ctrl-repeat.
    fn clear_target(&mut self) {
        self.reselect = None;
        self.reselect_tag = None;
        self.reselect_timer = None;
        self.corpse_listener = false;
        self.multi = None;
        self.selected = None;
        self.selected_egg = None;
        self.selection = None;
        self.follow_selected = false;
        self.selected_tool = None;
        self.selected_zone = None;
        self.selected_autopan = false;
        self.tool_panel_open = false;
        self.tool_drag = None;
    }

    /// Whether the tag field being typed into is the placer's custom tag.
    #[must_use]
    pub fn tag_edit_is_placer(&self) -> bool {
        self.tag_edit_is_placer
    }

    /// `BibitePlacer.ButtonFromTemplatePressed`: the custom tag resets, the template selector
    /// opens and the game pauses while it is open.
    fn begin_bibite_placer(&mut self) {
        self.placer_options.tag.clear();
        self.template_pick = Some(TemplateUse::PlaceBibite);
        if self.placer_pause.is_none() {
            self.placer_pause = Some(self.paused);
            self.paused = true;
            self.accumulator = 0.0;
        }
        self.panels.open(crate::ui::PanelKind::Library);
    }

    /// The template selector closed without a choice (`onCancelAction`), or was left for any other
    /// reason: the pick ends and the game goes back to its previous pause.
    pub fn cancel_template_pick(&mut self) {
        self.template_pick = None;
        self.restore_placer_pause();
    }

    /// `BibitePlacer.RemoveSelectorListeners`: `TogglePauseGame("bibitePlacer", isUnpause: true)`.
    fn restore_placer_pause(&mut self) {
        if let Some(previous) = self.placer_pause.take() {
            self.paused = previous;
            self.accumulator = 0.0;
        }
    }

    /// `BibitePlacer.PlaceBibitesFromTemplate`: the picked template becomes the one placed. The
    /// selector's pause ends, the target is dropped, selection is disabled (`AllowSelection`) and
    /// the options panel opens.
    pub fn start_bibite_placer(&mut self, path: &Path) {
        self.template_pick = None;
        self.restore_placer_pause();
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        match bibites_io::load_template(path) {
            Ok(loaded) => {
                let template = TemplateSource::new(
                    file_name.to_owned(),
                    loaded.genome,
                    loaded.meta,
                    loaded.brain,
                );
                self.clear_target();
                self.placer = Some(BibitePlacer { template });
                self.last_action = format!("placing {file_name}");
            }
            Err(error) => self.last_action = format!("could not read {file_name}: {error}"),
        }
    }

    /// `BibitePlacer.ClosePanel`: placement mode ends and selection works again.
    fn close_placer(&mut self) {
        self.placer = None;
        if self.tag_edit_is_placer {
            self.tag_edit = None;
            self.tag_edit_is_placer = false;
        }
    }

    /// `BibitePlacer.UpdatePanel`: a left press on the world spawns the template there with the
    /// panel's choices (`WorldObjectsSpawner.SpawnBibiteFromTemplate`); an egg takes the randomize-genes
    /// choice as well (`SpawnEggFromTemplate`).
    fn place_bibite(&mut self, pos: Vec2) {
        let Some(placer) = &self.placer else {
            return;
        };
        let options = &self.placer_options;
        let tag = options.tag.clone();
        let result = if options.growth_at_spawn == GrowthAtSpawn::Egg {
            self.world
                .spawn_template_at_randomized(
                    &placer.template,
                    pos,
                    None,
                    GrowthAtSpawn::Egg,
                    options.tagging,
                    &tag,
                    options.randomize_genes,
                )
                .map(|_| ())
        } else {
            self.world
                .spawn_bibite_from_template(
                    &placer.template,
                    options.growth_at_spawn,
                    options.tagging,
                    &tag,
                    pos,
                    options.randomize_genes,
                )
                .map(|_| ())
        };
        match result {
            Ok(()) => {
                self.last_action = format!("placed {}", placer.template.name);
                self.refresh_overlay(1.0);
            }
            Err(error) => self.last_action = format!("placing failed: {error}"),
        }
    }

    /// The tower or colour killer with this save id, in the tool table.
    fn tool_id_of(&self, save_id: u64) -> Option<bibites_core::ids::ToolId> {
        self.world
            .tools
            .tools()
            .iter()
            .position(|tool| tool.save_id() == save_id)
            .and_then(bibites_core::tools::ToolStore::tool_id_at)
    }

    /// The selected tower or colour killer, in the tool table.
    #[must_use]
    pub fn selected_tool_id(&self) -> Option<bibites_core::ids::ToolId> {
        self.selected_tool
            .and_then(|save_id| self.tool_id_of(save_id))
    }

    /// `UserControl.target != null`: a bibite, an egg, a tower or a colour killer is selected.
    fn has_target(&self) -> bool {
        self.target_is_bibite_or_egg()
            || self.selected_tool.is_some()
            || self.selected_zone.is_some()
            || self.selected_autopan
    }

    /// `UserControl.SelectTarget(tower)` and `GUIManager.OnTargetChanged`: the previous target and
    /// the multi-selection go, the bibite panels close and the tower's panel opens. Selecting the
    /// tower that is already the target does nothing.
    fn select_tool(&mut self, save_id: u64) {
        if self.selected_tool == Some(save_id) || self.tool_id_of(save_id).is_none() {
            return;
        }
        self.clear_target();
        self.selected_tool = Some(save_id);
        self.tool_panel_open = true;
        // The camera follows the target, whatever it is (`CameraManager.SetFollowTarget`).
        self.follow_selected = true;
    }

    /// `EffectTower.Place`: a placed tower selects itself.
    fn select_placed_tool(&mut self, id: bibites_core::ids::ToolId) {
        if let Some(save_id) = self
            .world
            .tools
            .get(id)
            .map(bibites_core::tools::Tool::save_id)
        {
            self.select_tool(save_id);
        }
    }

    /// The tower panel's Remove button and the Delete key on a colour killer
    /// (`PheroTowerPanel.DestroyTarget`, `GUIManager.TryKillTarget`): the tool is destroyed and
    /// the target cleared.
    fn remove_selected_tool(&mut self) {
        let Some(id) = self.selected_tool_id() else {
            return;
        };
        if self.world.remove_tool(id) {
            self.last_action = "removed tower".to_owned();
        }
        self.clear_target();
        self.refresh_overlay(1.0);
    }

    /// A tower panel slider follows the cursor (`SettingSlider.SetValueFromSlider`).
    pub fn tool_slide(&mut self, field: u8, track: (f32, f32), cursor_x: f32) {
        let Some(id) = self.selected_tool_id() else {
            return;
        };
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        crate::tower_panel::slide(
            &mut self.world,
            id,
            field,
            (cursor_x / scale - track.0) / span,
        );
    }

    /// What the scene draws for the towers: the placement ghost following the cursor and the
    /// selected tool.
    fn tool_view(&self) -> crate::render::ToolView {
        use crate::render::GhostKind;
        let ghost = match self.tool {
            crate::ui::ToolKind::Tower => Some(GhostKind::Rad),
            crate::ui::ToolKind::PheroTower => Some(GhostKind::Phero),
            crate::ui::ToolKind::Killer => Some(GhostKind::Killer),
            _ => None,
        };
        crate::render::ToolView {
            ghost: ghost.map(|kind| (kind, self.camera.screen_to_world(self.cursor))),
            selected: self.selected_tool,
        }
    }

    /// A short click (`SelectClosestBibiteAroundCursor` or the pressed body's own click handler).
    /// Clearing the multi-selection happens on every click; clicking empty space leaves the
    /// current target selected.
    fn click_select(
        &mut self,
        hit: Option<crate::selection::Entity>,
        tool: Option<u64>,
        cursor: Vec2,
    ) {
        self.multi = None;
        match hit {
            Some(crate::selection::Entity::Bibite(id)) => {
                self.select_bibite(id);
                return;
            }
            Some(crate::selection::Entity::Egg(id)) => {
                self.select_egg(id);
                return;
            }
            None => {}
        }
        // `TargetObjectOnClick` selects the tower first; `SelectClosestBibiteAroundCursor`, which
        // runs after it in the same frame, then replaces it when a bibite is within reach.
        if let Some(save_id) = tool {
            self.select_tool(save_id);
        }
        let height = self.camera.screen.y.max(1.0);
        let radius = crate::render::zoom_to_ortho(self.camera.zoom, height) * self.selection_radius;
        let center = self.camera.screen_to_world(cursor);
        let camera = &self.camera;
        let screen = camera.screen;
        let on_screen = |point: Vec2| {
            let at = camera.world_to_screen(point);
            at.x >= 0.0 && at.x <= screen.x && at.y >= 0.0 && at.y <= screen.y
        };
        if let Some(id) =
            crate::selection::closest_bibite_in_circle(&self.world, center, radius, on_screen)
        {
            self.select_bibite(id);
        }
    }

    /// A released drag (`UserControl.SelectObjectsInRectangle`).
    fn rectangle_select(&mut self, start: Vec2, end: Vec2) {
        let camera = &self.camera;
        let picked = crate::selection::select_in_rectangle(
            &self.world,
            |point| camera.world_to_screen(point),
            camera.screen,
            start,
            end,
        );
        let has_target = self.selected.is_some() || self.selected_egg.is_some();
        if picked.is_empty() {
            // Nothing inside: the panel closes and the current target is dropped.
            self.clear_target();
        } else if picked.len() == 1 && picked.bibites.len() == 1 {
            // A lone bibite becomes the ordinary selection (no panel).
            let id = picked.bibites[0];
            self.multi = None;
            self.select_bibite(id);
        } else if picked.len() == 1 {
            // A lone egg or pellet opens the panel; the target stays.
            self.multi = Some(picked);
        } else {
            // The game opens the panel, then deselects the target, and that deselection closes
            // the panel again: with something selected a drag only clears the target.
            self.multi = Some(picked);
            if has_target {
                self.clear_target();
            }
        }
    }

    /// `SelectionPanel.KillSelection` (Delete key and the panel's button); closes the panel.
    fn kill_multi_selection(&mut self) {
        let Some(multi) = self.multi.take() else {
            return;
        };
        let affected = multi.kill(&mut self.world);
        self.last_action = format!("deleted {affected} entities");
        self.refresh_overlay(1.0);
    }

    /// Applies actions emitted by the themed HUD (UI-first input routing).
    pub fn apply_ui_actions(&mut self, actions: &[UiAction]) {
        for action in actions {
            // Pressing anything but one of the Brain tab's own text fields takes the keyboard off them (the event system deselects
            // the field on any other press; its text stays, as `OnDeselect` is not Escape).
            if !matches!(
                action,
                UiAction::Editor(crate::template_editor_ui::EditorAction::Brain(
                    crate::brain_editor_ui::BrainAction::FocusLabel
                        | crate::brain_editor_ui::BrainAction::FocusFilter
                ))
            ) && let Some(session) = self.bibite_editor.as_mut()
            {
                session.view.brain.label_focus = false;
                session.view.brain.filter_focus = false;
            }
            // Pressing any other control takes the focus off a species text field, which ends the
            // edit (`TMP_InputField.onEndEdit`) before the control acts.
            if self.species_ui.typing()
                && !matches!(
                    action,
                    UiAction::SpeciesNameEdit | UiAction::SpeciesNotes | UiAction::Consume
                )
            {
                self.species_commit_edit();
            }
            // Pressing anything but the edit field takes the focus off it (`onDeselect`): the field
            // closes without applying its text.
            if self.value_edit.is_some()
                && !matches!(
                    action,
                    UiAction::ValueEditInside | UiAction::DynEditValue(_)
                )
            {
                self.value_edit = None;
            }
            match *action {
                UiAction::TogglePause => {
                    self.paused = !self.paused;
                    self.accumulator = 0.0;
                }
                UiAction::Step => {
                    self.paused = true;
                    self.world.tick();
                    self.step_tails();
                    self.sim_ticks += 1;
                    self.accumulator = 0.0;
                    self.refresh_overlay(0.0);
                }
                UiAction::SetSpeed(speed) => self.set_target_speed(speed),
                UiAction::ToggleOverlay(kind) => match kind {
                    OverlayKind::Grid => self.scene_options.grid = !self.scene_options.grid,
                    OverlayKind::Ruler => self.show_ruler = !self.show_ruler,
                    OverlayKind::Zones => self.scene_options.zones = !self.scene_options.zones,
                    OverlayKind::Pellets => {
                        self.scene_options.pellets = !self.scene_options.pellets
                    }
                    OverlayKind::Pheromones => {
                        self.scene_options.pheromones = !self.scene_options.pheromones;
                    }
                    OverlayKind::Hud => self.show_hud = !self.show_hud,
                    OverlayKind::StatusBars => self.show_status_bars = !self.show_status_bars,
                    OverlayKind::FieldOfView => {
                        self.scene_options.fov = !self.scene_options.fov;
                    }
                    OverlayKind::Targets => self.show_targets = !self.show_targets,
                },
                UiAction::Consume => {}
                // The tab buttons: `GUIManager.OpenBibitePanel(panel)` (pressing the open one closes it).
                UiAction::SetTab(tab) => self.open_bibite_panel(tab, true),
                UiAction::CloseInspector => {
                    self.selected = None;
                    self.selected_egg = None;
                    self.selection = None;
                }
                UiAction::DismissPopup => self.lineage_gate_popup = false,
                // Title-menu commands are handled by the menu loop, not the world.
                UiAction::Menu(_) => {}
                UiAction::ToggleScenarioSetting(index) => {
                    self.toggle_scenario_setting(usize::from(index))
                }
                // Handled continuously while the button is held (`speed_slide`).
                UiAction::SpeedSlide(..) => {}
                UiAction::DynTab(tab) => {
                    self.dyn_panel.tab = tab.min(4);
                    self.dyn_panel.scroll = 0.0;
                }
                UiAction::DynToggle(index) => self.dyn_toggle(usize::from(index)),
                // Handled continuously while the button is held (`dyn_drag`).
                UiAction::DynSlide(..) => {}
                // The Position tab's slider follows the cursor while it is held (`position_slide`).
                UiAction::PositionSlide(..) | UiAction::PositionSlideHandle(..) => {}
                // A held neuron of the Brain tab follows the cursor (`brain_drag_to`).
                UiAction::BrainNode(_) | UiAction::InspectorBrainNode(_) => {}
                UiAction::BrainSort => self.brain_sort(),
                UiAction::InspectorBrainSort => self.inspector_brain_sort_n(1),
                UiAction::BrainSavePositions => self.brain_save_positions(),
                UiAction::BrainResetPositions => self.brain_reset_positions(),
                UiAction::BrainToggleDifferences => self.brain_toggle_differences(),
                UiAction::ToggleEnergySort => self.sort_energy_details = !self.sort_energy_details,
                UiAction::DynEditValue(field) => self.open_value_edit(field),
                UiAction::ValueEditInside => {}
                UiAction::DynReset(index) => self.dyn_reset(&[usize::from(index)]),
                UiAction::DynSub(group) => self.dyn_panel.toggle_sub(group),
                UiAction::DynResetGroup(group) => {
                    let keys = crate::dyn_panel::sub_group_keys(self.dyn_panel.tab, group);
                    let indices: Vec<usize> = keys
                        .iter()
                        .filter_map(|key| crate::dyn_panel::ui_of(key).map(|(index, _)| index))
                        .collect();
                    self.dyn_reset(&indices);
                }
                // Scenario-editor controls: only the title-menu editor handles them.
                // A tower panel slider drag is followed by the window loop (`tool_slide`).
                UiAction::ToolSlide(..) => {}
                UiAction::SaveDialogFocus(which) => {
                    if let Some(dialog) = self.save_dialog.as_mut() {
                        dialog.focus_field(if which == 0 {
                            crate::save_dialog::Field::Name
                        } else {
                            crate::save_dialog::Field::Description
                        });
                    }
                }
                UiAction::SaveDialogToggle(which) => self.toggle_save_dialog_option(which),
                UiAction::ScenarioSaver(code) => self.scenario_saver_action(code),
                // A dropdown control was clicked: its list opens under it (`TMP_Dropdown.Show`).
                UiAction::DropdownOpen(target) => {
                    let anchor = self.click_rect;
                    self.open_dropdown_list(target, anchor);
                }
                UiAction::DropdownPick(index) => self.pick_dropdown_list(usize::from(index)),
                UiAction::DropdownClose => {
                    self.dropdown_open = None;
                    self.dropdown = None;
                }
                // `BibitePlacer`'s dropdowns (`SettingDropdown`: the next choice).
                UiAction::PlacerCycle(field) => {
                    crate::bibite_editor::cycle(&mut self.placer_options, field, &[]);
                }
                UiAction::ToolZone => {
                    if let Some(id) = self.selected_tool_id() {
                        crate::tower_panel::cycle_zone(&mut self.world, id);
                        self.refresh_overlay(1.0);
                    }
                }
                UiAction::ToolSwitch(field) => {
                    if let Some(id) = self.selected_tool_id() {
                        crate::tower_panel::flip_switch(&mut self.world, id, field);
                    }
                }
                // The world's default bibites: a slider drag is followed by the window loop.
                UiAction::BibiteSlide(..) => {}
                UiAction::BibiteCycle(index, field) => {
                    let zones: Vec<_> = self
                        .world
                        .zones
                        .zones
                        .iter()
                        .map(|zone| zone.config.0.clone())
                        .collect();
                    if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(index)) {
                        crate::bibite_editor::cycle(row, field, &zones);
                    }
                }
                UiAction::BibiteReset(index, field) => {
                    if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(index)) {
                        crate::bibite_editor::reset_value(row, field);
                    }
                }
                // `DefaultBibitesPanel.ItemClicked`: one item is open at a time; a click selects its item, and the open one is never closed by a click
                // (`BibiteSettingsHandle.OnPointerClick` only reacts while the edit section is closed).
                UiAction::ZoneOpen(2, index) => {
                    self.dyn_panel.open_items.retain(|open| open.0 != 2);
                    self.dyn_panel.open_items.push((2, index));
                }
                // The world's zones (`ZoneSettingsHandle`): a slider drag is followed by the
                // window loop, the other controls change the live zone at once.
                UiAction::ZoneSlide(..) => {}
                UiAction::ZoneToggle(index, field) => {
                    if let crate::zone_editor::ZoneRef::Animator(changer) =
                        crate::zone_editor::zone_ref(index)
                    {
                        if field == crate::zone_editor::ANIM_REPEAT {
                            self.animator_toggle_repeat(changer);
                        }
                    } else if let crate::zone_editor::ZoneRef::Group(group) =
                        crate::zone_editor::zone_ref(index)
                    {
                        if field == crate::zone_editor::GROUP_SCALE {
                            self.edit_group(group, |group| {
                                group.scale_with_sim = !group.scale_with_sim
                            });
                        }
                    } else {
                        let size = self.world.settings.independents.simulation_size;
                        self.edit_zone(usize::from(index), |zone, _| {
                            crate::zone_editor::toggle(zone, field);
                            crate::zone_editor::cap_position(zone, size);
                        });
                    }
                }
                UiAction::ZoneCycle(index, field) => {
                    let size = self.world.settings.independents.simulation_size;
                    self.edit_zone(usize::from(index), |zone, zones| {
                        crate::zone_editor::cycle(zone, field, zones, usize::from(index));
                        crate::zone_editor::cap_position(zone, size);
                    });
                }
                UiAction::ZoneReset(index, field) => {
                    if matches!(
                        crate::zone_editor::zone_ref(index),
                        crate::zone_editor::ZoneRef::Animator(_)
                    ) {
                        // The Start Time slider's reset button.
                        if let Some((info, _)) = self.animator_slider(index, field) {
                            self.animator_set_value(index, field, info.default, true);
                        }
                    } else {
                        let size = self.world.settings.independents.simulation_size;
                        self.edit_zone(usize::from(index), |zone, _| {
                            crate::zone_editor::reset(zone, field, size);
                        });
                    }
                }
                // `TextLineHandle.OpenEditSection`: the name becomes a text field.
                UiAction::ZoneNameEdit(index) => {
                    if let crate::zone_editor::ZoneRef::Animator(changer) =
                        crate::zone_editor::zone_ref(index)
                    {
                        if let Some(changer) = self.world.settings_changers.get(changer) {
                            self.zone_name_edit = Some((usize::from(index), changer.name.clone()));
                        }
                    } else if let crate::zone_editor::ZoneRef::Group(group) =
                        crate::zone_editor::zone_ref(index)
                    {
                        if let Some(group) = self.world.zone_groups.get(group) {
                            self.zone_name_edit = Some((usize::from(index), group.name.clone()));
                        }
                    } else if let Some(zone) = self.world.zones.zones.get(usize::from(index)) {
                        self.zone_name_edit =
                            Some((usize::from(index), zone.config.0.name.clone()));
                    }
                }
                // `ZoneSettingsHandle`: an item opens and closes on its own (the bar closes it, a
                // click on a closed item opens it); several can be open.
                // A zone group's card (`ZoneGroupHandle.ToggleBody`) opens and closes on its own bar as well.
                UiAction::ZoneOpen(list @ (0 | 1 | 3), index) => {
                    let item = (list, index);
                    if let Some(at) = self.dyn_panel.open_items.iter().position(|o| *o == item) {
                        self.dyn_panel.open_items.remove(at);
                    } else {
                        self.dyn_panel.open_items.push(item);
                    }
                }
                UiAction::ZoneOpen(..) => {}
                // `ReorderableItem`: the card swaps places with its neighbour in the list as it is shown (the data keeps its order).
                UiAction::ListMove(list, index, up) => {
                    let len = match list {
                        0 => self.world.zones.explicit_count(),
                        1 => self.world.zone_groups.len(),
                        _ => self.world.settings_changers.len(),
                    };
                    self.dyn_panel.move_card(list, len, usize::from(index), up);
                }
                // The curve's graph: the window loop follows the press (a drag).
                UiAction::AnimGraph(..) => {}
                // The Energy tab's material blocks (`MatterMaterialSettingsHandle`): a slider drag
                // is followed by the window loop, the other controls act at once.
                UiAction::MaterialSlide(..) => {}
                UiAction::MaterialToggle(kind) => {
                    self.edit_material(kind, |slot, _| slot.decay = !slot.decay);
                }
                UiAction::MaterialReset(kind, field) => {
                    self.edit_material(kind, |slot, material| {
                        crate::zone_editor::reset_material_field(slot, material, field);
                    });
                }
                UiAction::MaterialResetAll(kind) => {
                    self.edit_material(kind, |slot, material| {
                        *slot = *bibites_core::settings::MaterialSettings::game_defaults()
                            .get(material);
                    });
                }
                // `DynamicSettingsPanel.OpenScenarioSaver`.
                UiAction::DynSaveScenario => self.open_scenario_saver(),
                UiAction::ShowToolbar(which) => {
                    if let Some(panel) = self.toolbar.get_mut(usize::from(which)) {
                        panel.show();
                    }
                }
                // `scaleButtons[k].interactable = stream.DepthHasData(k)`: a scale the stream has
                // no data for cannot be picked.
                UiAction::SetGraphsScale(index) => {
                    if self.graphs_depth_has_data(index) {
                        self.graphs_scale = index;
                    }
                }
                // `GraphsPanel.OpenGeneAnalysis` / `OpenHistoricalGraph`.
                UiAction::GraphsPage(genes) => self.graphs_genes = genes,
                UiAction::Editor(action) => self.apply_editor_action(action),
                UiAction::ExpandedBrain(action) => self.apply_expanded_action(action),
                UiAction::SavePanel(action) => self.save_panel_action(action),
                // The Gene Analysis slider follows the cursor while it is held (`graphs_gene_slide`).
                UiAction::GenesTimeSlide(..) | UiAction::GenesTimeSlideHandle(..) => {}
                // Any positive target time scale forces play (`TimeController.SetTarget`).
                UiAction::SetSpeedSlider(speed) => {
                    self.set_target_speed(speed);
                    self.paused = false;
                    self.accumulator = 0.0;
                }
                // The lineage panel has the species-log gate and needs a data refresh.
                UiAction::OpenPanel(crate::ui::PanelKind::Lineage) => {
                    self.invoke_command(crate::ui::ControlCommand::OpenLineage);
                }
                UiAction::OpenPanel(panel) => self.panels.open(panel),
                UiAction::ClosePanel => {
                    self.panels.close_top();
                }
                UiAction::TogglePanel(panel) => self.panels.toggle(panel),
                UiAction::SetValue(_value) => {
                    // Bound by the owning panel state machine (settings/inspector).
                }
                UiAction::Invoke(command) => self.invoke_command(command),
                UiAction::MenuRow(_row) => {
                    // In-game menu rows are handled by the menu state machine.
                }
                UiAction::ActivateControl(_id) => {
                    // Unmapped audited runtime control: registry binding lands with
                    // bench's control registry follow-up.
                }
                UiAction::Quit => self.quit = true,
                UiAction::ToggleHelp => self.panels.toggle(crate::ui::PanelKind::Help),
                UiAction::SelectSaveRow(row) => {
                    self.save_selected = row as usize;
                    self.refresh_save_entries();
                }
                UiAction::ToggleAutosaves => {
                    self.include_autosaves = !self.include_autosaves;
                    // The checkbox is the user setting `IncludeAutoSavesInLoadPanel`.
                    if let Some(path) = self.user_settings_path.clone() {
                        let mut settings = crate::user_settings::UserSettings::load(Some(path));
                        if settings.flag("Include autosaves") != self.include_autosaves
                            && let Some(index) = crate::user_settings::index_of("Include autosaves")
                        {
                            settings.toggle(index);
                        }
                    }
                    self.refresh_save_entries();
                }
                // `PelletPlacer.ChangeMaterial`: Plant and Meat are the two physical materials.
                UiAction::PelletMaterial => {
                    self.tool_settings.material = match self.tool_settings.material {
                        bibites_core::pellet::MaterialKind::Plant => {
                            bibites_core::pellet::MaterialKind::Meat
                        }
                        _ => bibites_core::pellet::MaterialKind::Plant,
                    };
                }
                // A pellet placer slider drag is followed by the window loop (`pellet_slide`).
                UiAction::PelletSlide(..) => {}
                // The tags list's scroll bar is followed by the window loop (`InfoState::drag_bar`).
                UiAction::InformationScroll(..) => {}
                UiAction::PickDropdownChoice(index) => self.pick_dropdown_choice(index),
                UiAction::SelectGene(index) => {
                    self.editor_gene = index as usize;
                }
                UiAction::AdjustGene(delta) => self.adjust_editor_gene(delta),
                UiAction::ScrollGene(delta) => {
                    let page = self.editor_gene_page as i32 + delta;
                    self.editor_gene_page = page.max(0) as usize;
                    self.editor_gene = self.editor_gene_page * 14;
                }
                UiAction::SelectBrainNode(index) => {
                    self.editor_prev_node = self.editor_node;
                    self.editor_node = index as usize;
                }
                UiAction::SelectSpecies(index) => self.select_species(index as usize),
                UiAction::SetLineageTab(tab) => self.lineage_tab = tab.min(3) as u8,
                // `SpeciesInfoPanel.EditSpeciesName`: the name becomes a text field.
                UiAction::SpeciesNameEdit => {
                    if let Some(name) = self.species_info_entry().map(|entry| entry.name.clone()) {
                        self.species_commit_edit();
                        self.species_ui.name = Some(name);
                    }
                }
                // A click into the notes field.
                UiAction::SpeciesNotes => {
                    if self.species_ui.notes.is_none()
                        && let Some(text) = self
                            .species_info_entry()
                            .map(|entry| entry.description.clone())
                    {
                        self.species_commit_edit();
                        self.species_ui.notes = Some(text);
                    }
                }
                UiAction::SpeciesParent => self.species_select_parent(),
                UiAction::SpeciesRoot => self.species_select_root(),
                UiAction::SpeciesSave => self.species_save(),
                UiAction::SpeciesPlace => self.species_place(),
                UiAction::SpeciesPrune => self.species_prune(),
                // `SpeciesPanel.EditBibite` opens the Library's Bibite Editor on the species' template.
                UiAction::SpeciesEdit => self.species_edit(),
                UiAction::SpeciesClose => self.select_species_info(None),
                UiAction::RebindHotkey(index) => {
                    self.hotkey_listening = Some(index as usize);
                    self.last_action = "press a key to bind".to_owned();
                }
                UiAction::ResetHotkeys => self.reset_hotkeys(),
                UiAction::AdjustChallengeParam(index, delta) => {
                    self.adjust_challenge_param(index as usize, delta);
                }
                UiAction::SetSettingsPage(page) => self.settings_page = page.min(2) as u8,
                UiAction::SelectWorkshopRow(row) => {
                    self.workshop_selected = row as usize;
                }
                UiAction::SelectChallengeRow(row) => {
                    self.challenge_scenario_selected = row as usize;
                }
                UiAction::SelectChampionRow(row) => {
                    self.champion_selected = row as usize;
                }
                UiAction::ToggleLineageSettings => {
                    self.lineage_settings_open = !self.lineage_settings_open;
                    self.lineage_settings_grab = None;
                }
                UiAction::LineageOption(index) => {
                    if let Some(option) = crate::lineage_settings::LineageOption::from_index(index)
                    {
                        self.lineage_toggle_option(option);
                    }
                }
                // `SpeciesPanel.SelectPanel(tree)`: the Mesh and Tree buttons of the top bar.
                UiAction::SelectLineagePanel(tree) => self.lineage_select_panel(tree),
                // `LineageSpeciesNode.OnPointerClick`: the species of the node is selected.
                UiAction::SelectLineageNode(species) => {
                    let id = self
                        .lineage_species
                        .iter()
                        .find(|entry| entry.id.value() == species)
                        .map(|entry| entry.id);
                    if let Some(id) = id {
                        self.select_species_info(Some(id));
                        self.last_action = format!("lineage species {species}");
                    }
                }
            }
        }
        // The Information panel shows the numbers of the moment it opens (an `OpenPanel` of any route).
        self.information.frame(
            self.panels.is_open(crate::ui::PanelKind::Information),
            &self.world,
            0.0,
        );
    }

    /// Starts the bibite placer with `template` (`BibitePlacer.PlaceBibitesFromTemplate`).
    pub fn start_bibite_placer_with(&mut self, template: TemplateSource) {
        self.template_pick = None;
        self.restore_placer_pause();
        self.clear_target();
        self.last_action = format!("placing {}", template.name);
        self.placer = Some(BibitePlacer { template });
    }

    /// Applies a named UI command.
    pub(crate) fn invoke_command(&mut self, command: crate::ui::ControlCommand) {
        use crate::ui::ControlCommand;
        match command {
            ControlCommand::TogglePause => {
                self.paused = !self.paused;
                self.accumulator = 0.0;
            }
            ControlCommand::Step => {
                self.paused = true;
                self.world.tick();
                self.sim_ticks += 1;
                self.accumulator = 0.0;
            }
            // The pause menu stays open under Settings / Save / Load / the Library: `UserSettingsManager.OpenPanel`,
            // `SaveGamePanel.OpenPanel`, `LoadGamePanel.OpenPanel` and `BibiteTemplateSelectorPanel.OpenPanel` (its `panelToHide`
            // is not set in either scene) leave `EscapePanel` active under them, and closing them shows it again.
            ControlCommand::OpenSettings => self.panels.open(crate::ui::PanelKind::Settings),
            ControlCommand::OpenMenu => self.open_escape_menu(),
            ControlCommand::ReturnToMenu => {
                self.close_pause_menu_for_good();
                self.return_to_menu = true;
            }
            ControlCommand::OpenWiki => {
                let url = "https://the-bibites.fandom.com/wiki/";
                let _ = if cfg!(windows) {
                    std::process::Command::new("cmd")
                        .args(["/C", "start", "", url])
                        .spawn()
                } else {
                    std::process::Command::new("xdg-open").arg(url).spawn()
                };
            }
            ControlCommand::OpenLibrary => self.panels.open(crate::ui::PanelKind::Library),
            ControlCommand::OpenAchievements => {
                self.panels.open(crate::ui::PanelKind::Achievements);
            }
            ControlCommand::OpenTools => self.panels.open(crate::ui::PanelKind::Tools),
            ControlCommand::OpenCredits => self.panels.open(crate::ui::PanelKind::Credits),
            ControlCommand::OpenLineage => {
                // `SpeciesPanel.OpenPanel` (cs:63): needs at least 5 species-log records.
                if self.world.species.n_records() < 5 {
                    self.last_action =
                        "Not enough data collected, try again in a few minutes".to_owned();
                    self.lineage_gate_popup = true;
                    return;
                }
                // `SpeciesPanel.OpenPanel` starts with `lineageSettingsPanel.ClosePanel()`.
                self.lineage_settings_open = false;
                // ... and calls `GlobalLineageManager.UpdateEffectiveSpeciesSpan()` (cs:74): the used span takes the species that are active now,
                // and the births after the panel closes are judged by it.
                self.world.species.refresh_span();
                self.refresh_lineage();
                // `SpeciesPanel.OpenPanel`: a tree or a mesh with nothing to draw (every species left out) says the
                // same and closes again.
                if !self.lineage_view.built() {
                    self.last_action =
                        "Not enough data collected, try again in a few minutes".to_owned();
                    self.lineage_gate_popup = true;
                    return;
                }
                // `speciesTabManager.SelectSpecies(null)`.
                self.select_species_info(None);
                self.panels.open(crate::ui::PanelKind::Lineage);
            }
            ControlCommand::OpenGraphs => self.panels.open(crate::ui::PanelKind::Graphs),
            ControlCommand::OpenInformation => {
                self.panels.open(crate::ui::PanelKind::Information);
            }
            ControlCommand::SelectParent(first) => {
                // `BibiteStatsPanel.SelectParent`: `UserControl.SelectTarget(genes.parent1 / parent2)`; a parent that is gone does nothing.
                let parents =
                    if let Some(record) = self.selected.and_then(|id| self.world.bibites.get(id)) {
                        Some((record.meta.parent1, record.meta.parent2))
                    } else {
                        self.selected_egg
                            .and_then(|id| self.world.eggs.get(id))
                            .map(|egg| (egg.meta.parent1, egg.meta.parent2))
                    };
                let parent = parents.and_then(|(one, two)| if first { one } else { two });
                if let Some(parent) = parent
                    && self.world.bibites.get(parent).is_some()
                {
                    self.select_bibite(parent);
                }
            }
            ControlCommand::InformationClose => {
                self.panels.close(crate::ui::PanelKind::Information);
            }
            ControlCommand::InformationToggleMode => self.information.toggle_mode(),
            ControlCommand::InformationSelectSpecies(row) => {
                let species = self
                    .information
                    .snapshot()
                    .and_then(|snapshot| snapshot.species.get(usize::from(row)))
                    .map(|row| row.id);
                if let Some(species) = species {
                    self.select_random_of_species(species);
                    if self.ctrl_held {
                        self.reselect = Some(Reselect::Species(species));
                    }
                }
            }
            ControlCommand::InformationSelectTag(index) => {
                let tag = self
                    .information
                    .snapshot()
                    .and_then(|snapshot| snapshot.tags.get(index as usize))
                    .map(|row| row.name.clone());
                if let Some(tag) = tag {
                    self.select_random_of_tag(&tag);
                    if self.ctrl_held {
                        self.reselect = Some(Reselect::Tag);
                        self.reselect_tag = Some(tag);
                    }
                }
            }
            ControlCommand::GraphsScaleDown => {
                self.graphs_scale = self.graphs_scale.saturating_sub(1);
            }
            ControlCommand::GraphsScaleUp => {
                self.graphs_scale = (self.graphs_scale + 1).min(self.deepest_graphs_scale());
            }
            ControlCommand::OpenSpecies => self.panels.open(crate::ui::PanelKind::Species),
            ControlCommand::OpenSavePanel => self.open_save_panel(),
            ControlCommand::OpenLoadPanel => {
                self.refresh_save_entries();
                self.panels.open(crate::ui::PanelKind::LoadGame);
            }
            ControlCommand::OpenScenarioPicker => {
                self.panels.open(crate::ui::PanelKind::ScenarioPicker);
            }
            ControlCommand::OpenScenarioEditor => self.open_scenario_editor(),
            ControlCommand::EditorApply => self.apply_editor_settings(),
            ControlCommand::EditorSave => self.save_editor_scenario(),
            ControlCommand::EditorCancel => {
                self.editor_settings = None;
                self.editor_dirty = false;
                self.panels.close(crate::ui::PanelKind::ScenarioEditor);
            }
            ControlCommand::EditorAddZone => self.editor_add_zone(),
            ControlCommand::EditorRemoveZone => self.editor_remove_zone(),
            ControlCommand::OpenGeneEditor => self.open_gene_editor(),
            ControlCommand::OpenBrainEditor => self.open_brain_editor(),
            ControlCommand::EditorRandomize => self.editor_randomize_genome(),
            ControlCommand::EditorMutate => self.editor_mutate_gene(),
            ControlCommand::EditorAddNode => self.editor_add_node(),
            ControlCommand::EditorRemoveNode => self.editor_remove_node(),
            ControlCommand::EditorAddSynapse => self.editor_add_synapse(),
            ControlCommand::SpeciesToggleFavorite => self.species_toggle_favorite(),
            ControlCommand::SpeciesSelectRandomMember => self.species_select_random_member(),
            ControlCommand::EditorCycleNodeType => self.editor_cycle_node_type(),
            ControlCommand::EditorWeightUp => self.editor_edit_synapse(SynapseEdit::Weight(0.1)),
            ControlCommand::EditorWeightDown => self.editor_edit_synapse(SynapseEdit::Weight(-0.1)),
            ControlCommand::EditorToggleSynapse => self.editor_edit_synapse(SynapseEdit::Toggle),
            ControlCommand::EditorRemoveSynapse => self.editor_edit_synapse(SynapseEdit::Remove),
            ControlCommand::EditorBiasUp => self.editor_adjust_bias(1.0),
            ControlCommand::EditorBiasDown => self.editor_adjust_bias(-1.0),
            ControlCommand::EditorValidate => self.editor_validate_brain(),
            ControlCommand::EditorSaveTemplate => self.editor_save_template(),
            ControlCommand::EditorLoadTemplate => self.editor_load_template(),
            ControlCommand::EditorAnchorNode => self.editor_anchor_node(),
            ControlCommand::EditorClearAnchors => self.editor_anchors.clear(),
            // `ChallengeTrackerPanel.Retry` (cs:91-100) asks before throwing away a
            // running challenge's progress.
            ControlCommand::ChallengeRestart
                if self.challenge.as_ref().is_some_and(|session| {
                    session.state != bibites_core::world::ChallengeState::Ended
                }) =>
            {
                self.confirm_dialog = Some(ConfirmKind::RestartChallenge);
                self.last_action = "confirm: restart challenge?".to_owned();
            }
            ControlCommand::ChallengeRestart if self.challenge_setup.is_some() => {
                self.restart_challenge();
            }
            ControlCommand::StartChallenge | ControlCommand::ChallengeRestart => {
                if self.challenge_scenarios.is_empty() && self.champion_templates.is_empty() {
                    self.open_challenge_picker();
                } else {
                    self.start_local_challenge();
                }
            }
            ControlCommand::OpenChallengePicker => self.open_challenge_picker(),
            ControlCommand::OpenWorkshop => {
                self.refresh_workshop();
                self.panels.open(crate::ui::PanelKind::Workshop);
            }
            ControlCommand::WorkshopRefresh => self.refresh_workshop(),
            ControlCommand::WorkshopOnline => {
                self.last_action =
                    "Steam/online Workshop is not available in this build".to_owned();
            }
            ControlCommand::WorkshopRename => self.rename_workshop_selected(),
            ControlCommand::WorkshopExport => self.export_workshop_selected(),
            ControlCommand::WorkshopDelete => self.delete_workshop_selected(),
            ControlCommand::ChallengeSaveParams => self.save_challenge_params(),
            ControlCommand::UnsupportedControl => {
                self.last_action = "control is not available in this build".to_owned();
            }
            ControlCommand::OpenFolder => {
                let path = self.storage.scenarios_dir();
                #[cfg(not(test))]
                {
                    let _ = std::process::Command::new("explorer").arg(&path).spawn();
                }
                self.last_action = format!("opened {}", path.display());
            }
            ControlCommand::ScrollList => {
                self.list_scroll = self.list_scroll.wrapping_add(1);
                self.last_action = format!("list scroll {}", self.list_scroll);
            }
            ControlCommand::ChallengeTrackerClose => {
                self.panels.close(crate::ui::PanelKind::ChallengeTracker);
            }
            ControlCommand::ChallengeContinue => self.continue_as_scenario(),
            ControlCommand::ChallengeReturnToMenu => self.challenge_return_to_menu(),
            ControlCommand::SaveWorld => self.save_world(false),
            ControlCommand::QuickSave => self.save_world(true),
            ControlCommand::QuickLoad => self.load_quick_save(),
            ControlCommand::SpawnBibite => self.spawn_bibite_at_cursor(),
            // `BibiteStatsPanel.KillCurrentBibite` does nothing in a challenge.
            ControlCommand::KillSelected if self.challenge_is_running() => {}
            ControlCommand::KillSelected => self.kill_selected(),
            ControlCommand::RequestKill => self.request_kill(ConfirmKind::KillSelected),
            ControlCommand::RequestKillHalf => self.request_kill(ConfirmKind::KillHalf),
            ControlCommand::SelectRandomChild => self.select_random_child(),
            ControlCommand::AddDefaultBibite => {
                // `DefaultBibitesPanel.AddBibiteButtonPressed`: the template selector opens; the
                // window loop turns the Library overlay into a picker and hands the file back.
                self.template_pick = Some(TemplateUse::DefaultBibite);
                self.panels.open(crate::ui::PanelKind::Library);
            }
            ControlCommand::LoadBibite => self.begin_bibite_placer(),
            ControlCommand::ClosePlacer => self.close_placer(),
            ControlCommand::EditPlacerTag => {
                if self.placer.is_some() && self.placer_options.tagging == Tagging::CustomTagging {
                    self.tag_edit = Some(self.placer_options.tag.clone());
                    self.tag_edit_is_placer = true;
                }
            }
            ControlCommand::RequestClearDefaultBibites => {
                // The button is disabled while the list is empty.
                if !self.world.bibite_spawns.is_empty() {
                    self.confirm_dialog = Some(ConfirmKind::ClearDefaultBibites);
                }
            }
            ControlCommand::DeleteDefaultBibite(index) => {
                self.delete_default_bibite(usize::from(index));
            }
            ControlCommand::ToggleZonePreview => self.zone_preview_open = !self.zone_preview_open,
            ControlCommand::AddZone => self.add_zone(),
            ControlCommand::RequestClearZones => {
                // The button is disabled while the list is empty.
                if self.world.zones.explicit_count() > 0 {
                    self.confirm_dialog = Some(ConfirmKind::ClearZones);
                }
            }
            ControlCommand::DeleteZone(index) => {
                if usize::from(index) < self.world.zones.explicit_count() {
                    self.confirm_dialog = Some(ConfirmKind::DeleteZone(usize::from(index)));
                }
            }
            ControlCommand::AddZoneGroup => self.add_zone_group(),
            // The game wires this button to `ZonesEditorPanel.DeleteAllZoneGroups`, a method that does not exist: nothing happens there either.
            ControlCommand::ClearZoneGroups => {
                self.last_action =
                    "Remove All of the Zone Groups list does nothing in the game".to_owned();
            }
            ControlCommand::DeleteZoneGroup(index) => self.delete_zone_group(usize::from(index)),
            ControlCommand::RerollZoneGroup(index) => self.reroll_zone_group(usize::from(index)),
            ControlCommand::OpenAnimatorCreator => self.open_animator_creator(),
            ControlCommand::SubmitAnimatorCreator => self.submit_animator_creator(),
            ControlCommand::CloseAnimatorCreator => self.close_animator_creator(),
            ControlCommand::RequestClearAnimators => {
                // The button is disabled while the list is empty.
                if !self.world.settings_changers.is_empty() {
                    self.confirm_dialog = Some(ConfirmKind::ClearAnimators);
                }
            }
            ControlCommand::DeleteAnimator(index) => {
                if usize::from(index) < self.world.settings_changers.len() {
                    self.confirm_dialog = Some(ConfirmKind::DeleteAnimator(usize::from(index)));
                }
            }
            ControlCommand::RemoveAnimatorBase(changer, base) => {
                self.remove_animator_base(usize::from(changer), usize::from(base));
            }
            ControlCommand::RemoveAnimatorPoint(changer, point) => {
                self.animator_remove_point(usize::from(changer), usize::from(point));
            }
            ControlCommand::RemoveTool => self.remove_selected_tool(),
            // `GUIManager.OpenBibitePanel(ExpendedBrainPanel)`.
            ControlCommand::OpenExpandedBrain => self.open_expanded_brain(),
            ControlCommand::OpenBrainHelp => {
                // `GameManager.brainHelp`.
                self.pending_url = Some(
                    "https://drive.google.com/open?id=1-6AyPj3MMdWPcam4Uq-2ofupDO9vKrZP".to_owned(),
                );
            }
            ControlCommand::OpenLineageOfSelected => {
                // `SpeciesPanel.OpenAndSelectSpecies`: opens the species panel (with its
                // "not enough data" gate) and picks the selected bibite's species.
                let species = self.selection.as_ref().and_then(|panel| panel.species_id);
                self.invoke_command(ControlCommand::OpenLineage);
                if self.panels.is_open(crate::ui::PanelKind::Lineage)
                    && let Some(species) = species
                    && let Some(index) = self
                        .lineage_species
                        .iter()
                        .position(|entry| entry.id.value() == species)
                {
                    self.select_species(index);
                }
            }
            ControlCommand::EditSpeciesTag => {
                // `BibiteStatsPanel.EditSpeciesTag` (not in a challenge).
                if !self.challenge_is_running() && self.target_is_bibite_or_egg() {
                    self.tag_edit = Some(self.target_tag().unwrap_or_default());
                }
            }
            ControlCommand::OpenEscapeMenu => {
                if !self.panels.is_open(crate::ui::PanelKind::Escape) {
                    self.open_escape_menu();
                }
            }
            ControlCommand::RequestRemoveHalfPellets => {
                self.confirm_dialog = Some(ConfirmKind::RemoveHalfPellets);
                self.last_action = "confirm: remove half of the pellets?".to_owned();
            }
            ControlCommand::Confirm => self.confirm_pending(),
            // `WarningHandle.Cancel`: nothing is remembered, whatever the checkbox said.
            ControlCommand::Cancel => {
                self.confirm_dialog = None;
                self.confirm_do_not_show = false;
            }
            ControlCommand::DismissError => {
                if !self.error_popups.is_empty() {
                    self.error_popups.remove(0);
                }
            }
            ControlCommand::ToggleDoNotShowAgain => {
                if self
                    .confirm_dialog
                    .as_ref()
                    .is_some_and(|kind| kind.warning().is_some())
                {
                    self.confirm_do_not_show = !self.confirm_do_not_show;
                }
            }
            ControlCommand::ResetWarnings => self.reset_warnings(),
            // An egg saves through the same dialog (`SaveBibiteOrEgg`).
            ControlCommand::SaveEggs => self.open_save_dialog(),
            ControlCommand::AbortEggs => {
                let ids: Vec<_> = self.world.eggs.ids().collect();
                let mut aborted = 0;
                for id in ids {
                    if self.world.abort_egg(id) {
                        aborted += 1;
                    }
                }
                self.last_action = format!("aborted {aborted} egg(s)");
                self.refresh_overlay(1.0);
            }
            ControlCommand::SetTag => {
                let tag = self.tag_draft.clone();
                self.set_selected_tag(&tag);
            }
            ControlCommand::ClearTag => {
                self.tag_draft.clear();
                self.egg_tag_draft.clear();
                self.set_selected_tag("");
            }
            ControlCommand::SaveAs => self.save_panel_save(),
            ControlCommand::LoadSelectedSave => self.load_selected_save(),
            ControlCommand::DeleteSave => self.delete_selected_save(),
            ControlCommand::SelectTool(tool) => {
                // `PelletPlacer.OpenPanel`: the target is dropped and selection stops while it is
                // open.
                if tool == crate::ui::ToolKind::Pellet {
                    self.clear_target();
                }
                self.tool = tool;
                self.last_action = format!("tool: {tool:?}");
            }
            ControlCommand::ClosePellets => self.tool = crate::ui::ToolKind::Inspect,
            ControlCommand::ApplySettings => {
                self.apply_user_preferences();
                self.persist_settings(false);
            }
            ControlCommand::ResetSettings => {
                self.prefs = bibites_io::storage::UserPreferences::default();
                self.apply_user_preferences();
                self.persist_settings(true);
            }
            ControlCommand::SelectionClose => self.multi = None,
            ControlCommand::SelectionKill => self.kill_multi_selection(),
            ControlCommand::SelectionLay => {
                if let Some(multi) = self.multi.as_ref() {
                    let laid = multi.lay_eggs(&mut self.world);
                    self.last_action = format!("laid {laid} egg(s)");
                    self.refresh_overlay(1.0);
                }
            }
            ControlCommand::SelectionRemoveKind(index) => {
                if let (Some(multi), Some(kind)) = (
                    self.multi.as_mut(),
                    crate::selection::Kind::from_index(index),
                ) {
                    multi.remove_kind(kind, &self.world);
                }
            }
            ControlCommand::SelectionRemoveSpecies(raw) => {
                if let Some(multi) = self.multi.as_mut() {
                    multi.remove_species(SpeciesId::new(raw), &self.world);
                }
            }
            // `LayEggFromCurrentBibite` / `ReviveCorpse` are disabled in a challenge.
            ControlCommand::LayEggs | ControlCommand::ReviveSelected
                if self.challenge_is_running() => {}
            ControlCommand::LayEggs => {
                if self.multi.is_some() {
                    // `UserControl.Update`: Insert lays on the multi-selection when there is one.
                    self.invoke_command(ControlCommand::SelectionLay);
                } else if let Some(id) = self.selected
                    && self.world.bibites.get(id).is_some_and(|r| !r.body.dead)
                {
                    // `GUIManager.LayEggIfBibite`: a living bibite only.
                    let laid = self.world.lay_egg_once(id);
                    self.last_action = format!("laid {laid} egg(s)");
                    self.refresh_overlay(1.0);
                }
            }
            ControlCommand::ReviveSelected => {
                if let Some(id) = self.selected {
                    let revived = self.world.revive_bibite(id);
                    self.last_action = format!("revive {revived}");
                    self.refresh_overlay(1.0);
                }
            }
            ControlCommand::SaveSelected => self.open_save_dialog(),
            ControlCommand::SaveDialogConfirm => self.confirm_save_dialog(),
            ControlCommand::SaveDialogCancel => self.close_save_dialog(),
            // `BibiteStatsPanel` EDIT opens the bibite editor on the selection (it
            // does not save a template; SAVE does that).
            ControlCommand::EditSelected => {
                if self.selected.is_some() {
                    self.open_template_editor_for_selection();
                } else {
                    self.last_action = "edit: no selection".to_owned();
                }
            }
            ControlCommand::Quit => self.quit = true,
        }
    }

    /// World units per screen pixel at the current zoom.
    fn world_units_per_pixel(&self) -> f32 {
        let height = self.camera.screen.y.max(1.0);
        crate::render::zoom_to_ortho(self.camera.zoom, height) / (height / 2.0)
    }

    /// `RulerHandle.UpdateSize` (cs:68-90): keeps the bar between 100 and 200
    /// pixels by stepping its world length one decade-aware step per update.
    fn update_ruler(&mut self) {
        let per_pixel = self.world_units_per_pixel();
        if !per_pixel.is_finite() || per_pixel <= 0.0 {
            return;
        }
        let width_px = self.ruler_target / per_pixel;
        let leading = (f64::from(self.ruler_target)
            / 10.0_f64.powi(f64::from(self.ruler_target).log10().floor() as i32))
            as i32;
        if width_px > 200.0 {
            if leading <= 1 {
                self.ruler_scale /= 10.0;
            }
            self.ruler_target -= self.ruler_scale;
        } else if width_px < 100.0 {
            self.ruler_target += self.ruler_scale;
            if leading >= 9 {
                self.ruler_scale *= 10.0;
            }
        }
        self.ruler_target = self.ruler_target.max(1e-6);
    }

    /// Ruler bar length in screen pixels.
    #[must_use]
    pub fn ruler_pixels(&self) -> f32 {
        let per_pixel = self.world_units_per_pixel();
        if per_pixel > 0.0 && per_pixel.is_finite() {
            (self.ruler_target / per_pixel).clamp(0.0, 4_000.0)
        } else {
            0.0
        }
    }

    fn next_ui_random(&mut self) -> u64 {
        let mut x = self.ui_rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.ui_rng = x;
        x
    }

    /// `UserControl.SelectRandomBibite`.
    fn select_random_bibite(&mut self) {
        let ids = self.world.live_bibite_ids();
        if ids.is_empty() {
            return;
        }
        let pick = ids[(self.next_ui_random() % ids.len() as u64) as usize];
        self.select_bibite_target(pick);
    }

    /// `UserControl.SelectRandomBibiteOfSpecies`: a random living member of the species, an egg of it when
    /// it has none.
    fn select_random_of_species(&mut self, species: SpeciesId) {
        let members: Vec<BibiteId> = self
            .world
            .bibites
            .iter()
            .filter(|(_, record)| !record.body.dead && record.meta.species == Some(species))
            .map(|(id, _)| id)
            .collect();
        if !members.is_empty() {
            let pick = members[(self.next_ui_random() % members.len() as u64) as usize];
            self.select_bibite_target(pick);
            return;
        }
        let eggs: Vec<bibites_core::ids::EggId> = self
            .world
            .eggs
            .ids()
            .filter(|id| {
                self.world
                    .eggs
                    .get(*id)
                    .is_some_and(|egg| egg.meta.species == Some(species))
            })
            .collect();
        if !eggs.is_empty() {
            let pick = eggs[(self.next_ui_random() % eggs.len() as u64) as usize];
            self.select_egg(pick);
        }
    }

    /// `UserControl.SelectRandomBibiteOfTag`: a random living bibite or egg carrying the tag (`"Untagged"`
    /// meaning none).
    fn select_random_of_tag(&mut self, tag: &str) {
        let wanted = if tag == crate::information_panel::UNTAGGED {
            ""
        } else {
            tag
        };
        let bibites: Vec<BibiteId> = self
            .world
            .bibites
            .iter()
            .filter(|(_, record)| {
                !record.body.dead && record.meta.species_tag.as_deref().unwrap_or("") == wanted
            })
            .map(|(id, _)| id)
            .collect();
        let eggs: Vec<bibites_core::ids::EggId> = self
            .world
            .eggs
            .ids()
            .filter(|id| {
                self.world
                    .eggs
                    .get(*id)
                    .is_some_and(|egg| egg.meta.species_tag.as_deref().unwrap_or("") == wanted)
            })
            .collect();
        let total = bibites.len() + eggs.len();
        if total == 0 {
            return;
        }
        let pick = (self.next_ui_random() % total as u64) as usize;
        if let Some(id) = bibites.get(pick) {
            self.select_bibite_target(*id);
        } else {
            self.select_egg(eggs[pick - bibites.len()]);
        }
    }

    /// `UserControl.SelectHighGenBibite` (needs a living bibite).
    fn select_highest_generation(&mut self) {
        if !self.world.live_bibite_ids().is_empty() {
            self.select_by_key(|record| record.meta.generation as f32);
        }
    }

    /// `UserControl.SelectOldestBibite`.
    fn select_oldest(&mut self) {
        self.select_by_key(|record| record.clock.time_alive);
    }

    /// Selects the live bibite with the largest `key` (`SelectHighGenBibite`,
    /// `SelectOldestBibite`).
    fn select_by_key(&mut self, key: impl Fn(&bibites_core::body::BibiteRecord) -> f32) {
        let mut best: Option<(f32, BibiteId)> = None;
        for (id, record) in self.world.bibites.iter() {
            if record.body.dead {
                continue;
            }
            let value = key(record);
            if best.is_none_or(|(top, _)| value > top) {
                best = Some((value, id));
            }
        }
        if let Some((_, id)) = best {
            self.select_bibite_target(id);
        }
    }

    /// `UserControl.SelectRandomEgg`.
    fn select_random_egg(&mut self) {
        let ids: Vec<_> = self
            .world
            .eggs
            .ids()
            .filter(|id| {
                self.world
                    .eggs
                    .get(*id)
                    .is_some_and(|egg| !egg.hatch.aborting)
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        let pick = ids[(self.next_ui_random() % ids.len() as u64) as usize];
        self.select_egg(pick);
    }

    /// `UserControl.Update` (K): `SelectTarget(autoPanner)`: the camera follows the auto-panner (and
    /// Escape deselects it). Selecting it again does nothing.
    fn select_autopanner(&mut self) {
        if self.selected_autopan {
            return;
        }
        self.clear_target();
        self.selected_autopan = true;
        self.follow_selected = true;
        self.last_action = "auto-panner selected".to_owned();
    }

    /// A number of the auto-panner's own random stream in `[0, 1)` (`UnityEngine.Random.value`).
    fn autopan_roll(&mut self) -> f32 {
        let mut x = self.autopan_rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.autopan_rng = x;
        ((x >> 40) as f32) / ((1_u64 << 24) as f32)
    }

    /// `ZoneManager.GetRandomPositionInZone`: a random zone's spawn location (the origin without
    /// zones). The location is drawn on a copy of the zone with a stream of its own, so the
    /// simulation's random numbers are not touched.
    fn random_zone_position(&mut self) -> Vec2 {
        let count = self.world.zones.zones().len();
        if count == 0 {
            return Vec2::ZERO;
        }
        let index = ((self.autopan_roll() * count as f32) as usize).min(count - 1);
        let seed = (u64::from((self.autopan_roll() * 16_777_216.0) as u32) << 32)
            | u64::from((self.autopan_roll() * 16_777_216.0) as u32);
        let zone = &self.world.zones.zones()[index];
        let mut probe = bibites_core::zone::ZoneData::new(
            zone.config.clone(),
            index,
            0,
            &self.world.bounds,
            &self.world.zones.globals,
            seed,
        );
        probe.pos = zone.pos;
        probe.spawn_location()
    }

    /// One physics step of the auto-panner (`AutoPanner.FixedUpdate` and its coroutine): it only
    /// moves while the simulation runs.
    fn step_autopan(&mut self, dt: f32) {
        let needs = self.autopan.step(dt);
        if needs.destination {
            self.autopan.dest = self.random_zone_position();
        }
        if needs.wait {
            let span = crate::autopanner::MAX_WAIT - crate::autopanner::MIN_WAIT;
            self.autopan.wait = crate::autopanner::MIN_WAIT + span * self.autopan_roll();
        }
    }

    /// `UserControl.Update` (Z): `SelectTarget(ZoneManager.instance.zones.RandomElement())`.
    fn select_random_zone(&mut self) {
        let count = self.world.zones.zones.len();
        if count == 0 {
            return;
        }
        let pick = (self.next_ui_random() % count as u64) as usize;
        self.select_zone(pick);
    }

    /// `UserControl.SelectTarget(zone)` and `GUIManager.OnTargetChanged`: the zone becomes the
    /// target (the previous one goes; Escape deselects it) and, with `OpenZoneEditorOnSelect`, the
    /// panels close and the right-hand Dynamic panel opens on its Zones tab with this zone's item
    /// open (`ZonesEditorPanel.SelectItemOfZone`, which opens the item and leaves the others).
    /// Selecting the zone that already is the target does nothing.
    pub fn select_zone(&mut self, index: usize) {
        if self.selected_zone == Some(index) || index >= self.world.zones.zones.len() {
            return;
        }
        self.clear_target();
        self.selected_zone = Some(index);
        self.follow_selected = true;
        // The target's Escape entry goes under the panel's (`SelectTarget` pushes its action before
        // `onTargetChange` opens the panel).
        self.sync_escape_stack();
        if self.open_zone_editor_on_select {
            self.inspector_open = false;
            // (The Zones list holds the explicit zones: a zone a group generated has no item to open.)
            let item = (0, index as u16);
            if index < self.world.zones.explicit_count()
                && !self.dyn_panel.open_items.contains(&item)
            {
                self.dyn_panel.open_items.push(item);
            }
            if self.dyn_panel.tab != 1 {
                self.dyn_panel.tab = 1;
                self.dyn_panel.scroll = 0.0;
            }
            self.panels.open(crate::ui::PanelKind::WorldDynamics);
        }
        self.last_action = format!("zone {index} selected");
    }

    /// A different world replaced the old one: the Zones tab starts again (the game refills the
    /// panel with every item closed) and no zone is the target.
    fn forget_zone_editor(&mut self) {
        self.selected_zone = None;
        self.selected_autopan = false;
        self.dyn_panel.open_items.clear();
        self.dyn_panel.zone_drag = None;
        self.dyn_panel.bibite_drag = None;
        self.dyn_panel.material_drag = None;
        self.zone_name_edit = None;
        self.animator.creator.open = false;
        self.animator.point = None;
        self.animator.drag = None;
        self.value_edit = None;
    }

    /// The live zones' settings, in list order (what the Zones tab lists and edits).
    fn zone_settings_list(&self) -> Vec<bibites_core::settings::ZoneSettings> {
        self.world
            .zones
            .zones
            .iter()
            .map(|zone| zone.config.0.clone())
            .collect()
    }

    /// A control of zone `index` in the Zones tab changed a setting: `edit` changes a copy of the
    /// zone's settings (it also gets every zone's settings, for the target names) and the zone
    /// takes the result at once, as the game's `ZoneSettings` do through their change events.
    fn edit_zone(
        &mut self,
        index: usize,
        edit: impl FnOnce(
            &mut bibites_core::settings::ZoneSettings,
            &[bibites_core::settings::ZoneSettings],
        ),
    ) {
        // The template of a zone group edits the group (its zones follow, `ApplyChangesToAllZones`).
        if let Ok(reference) = u16::try_from(index) {
            match crate::zone_editor::zone_ref(reference) {
                crate::zone_editor::ZoneRef::Template(group) => {
                    let zones = self.zone_settings_list();
                    self.edit_group(group, |group| edit(&mut group.template, &zones));
                    return;
                }
                crate::zone_editor::ZoneRef::Group(_)
                | crate::zone_editor::ZoneRef::Animator(_)
                | crate::zone_editor::ZoneRef::Creator => return,
                crate::zone_editor::ZoneRef::Zone(_) => {}
            }
        }
        let Some(id) = self.world.zones.zone_id_at(index) else {
            return;
        };
        let zones = self.zone_settings_list();
        let before = zones[index].clone();
        let mut item = before.clone();
        edit(&mut item, &zones);
        match self.world.apply_zone_settings(id, item) {
            Ok(()) => {
                self.refresh_overlay(0.0);
                // What the world kept (a position or a target it capped) is what the history holds.
                if let Some(after) = self.zone_settings_list().get(index).cloned() {
                    self.record_zone_edit(before, after);
                }
            }
            Err(error) => self.last_action = format!("zone setting rejected: {error}"),
        }
    }

    /// The settings a zone index of an action addresses: a zone of the world, or a zone group's template.
    fn zone_like(&self, index: u16) -> Option<bibites_core::settings::ZoneSettings> {
        match crate::zone_editor::zone_ref(index) {
            crate::zone_editor::ZoneRef::Zone(zone) => self
                .world
                .zones
                .zones
                .get(zone)
                .map(|zone| zone.config.0.clone()),
            crate::zone_editor::ZoneRef::Template(group) => self
                .world
                .zone_groups
                .get(group)
                .map(|group| group.template.clone()),
            crate::zone_editor::ZoneRef::Group(_)
            | crate::zone_editor::ZoneRef::Animator(_)
            | crate::zone_editor::ZoneRef::Creator => None,
        }
    }

    /// Something about zone group `group` changed: the world follows as the game's group handle makes it (the zones are renamed, generated
    /// again when their number changed, or take the template's new settings).
    fn edit_group(
        &mut self,
        group: usize,
        edit: impl FnOnce(&mut bibites_core::settings::ZoneGroupSettings),
    ) {
        match self.world.edit_zone_group(group, edit) {
            Ok(Some(mapping)) => self.remap_zone_state(&mapping),
            Ok(None) => {}
            Err(error) => self.last_action = format!("zone group setting rejected: {error}"),
        }
        self.refresh_overlay(0.0);
    }

    /// The list of zones changed: `mapping` says where each zone of the old list is now. The selected zone follows (the target ends when its zone
    /// went) and what was typed or recorded about zones by their place is dropped.
    fn remap_zone_state(&mut self, mapping: &[Option<usize>]) {
        self.drop_zone_history();
        if self
            .zone_name_edit
            .as_ref()
            .is_some_and(|(index, _)| *index < usize::from(crate::zone_editor::TEMPLATE_BASE))
        {
            self.zone_name_edit = None;
        }
        if let Some(selected) = self.selected_zone {
            match mapping.get(selected).copied().flatten() {
                Some(now) => self.selected_zone = Some(now),
                None => self.clear_target(),
            }
        }
    }

    /// `ZonesEditorPanel.AddZoneGroup`: a group "Pockets<n>" (n: the groups there are) with the game's defaults generates its zones and its card
    /// opens.
    fn add_zone_group(&mut self) {
        let mut group = bibites_core::settings::ZoneGroupSettings::game_defaults();
        group.name = format!("Pockets{}", self.world.zone_groups.len());
        match self.world.add_zone_group(group) {
            Ok(index) => {
                self.dyn_panel.open_items.push((1, index as u16));
                self.last_action = format!("added zone group {index}");
                self.refresh_overlay(0.0);
            }
            Err(error) => self.last_action = format!("zone group not added: {error}"),
        }
    }

    /// `ZonesEditorPanel.GroupDeleted`: the group and its zones go at once (no question is asked).
    fn delete_zone_group(&mut self, index: usize) {
        match self.world.remove_zone_group(index) {
            Ok(mapping) => {
                let at = index as u16;
                self.dyn_panel.open_items.retain(|item| *item != (1, at));
                for item in &mut self.dyn_panel.open_items {
                    if item.0 == 1 && item.1 > at {
                        item.1 -= 1;
                    }
                }
                self.dyn_panel.card_removed(1, index);
                self.remap_zone_state(&mapping);
                self.last_action = format!("deleted zone group {index}");
                self.refresh_overlay(0.0);
            }
            Err(error) => self.last_action = format!("zone group not deleted: {error}"),
        }
    }

    /// `ZoneGroupHandle.GenerateZones` (the reroll button): the group's zones are generated again.
    fn reroll_zone_group(&mut self, index: usize) {
        match self.world.generate_zone_group(index) {
            Ok(mapping) => {
                self.remap_zone_state(&mapping);
                self.last_action = format!("rolled zone group {index} again");
                self.refresh_overlay(0.0);
            }
            Err(error) => self.last_action = format!("zone group not rolled: {error}"),
        }
    }

    /// A control of material block `kind` (0 Plant, 1 Meat, 2 Fat, 3 Armor) of the Energy tab
    /// changed a parameter: the world takes the new table at once (`MatterMaterialManager`).
    fn edit_material(
        &mut self,
        kind: u8,
        edit: impl FnOnce(
            &mut bibites_core::settings::MaterialSetting,
            bibites_core::settings::MaterialKind,
        ),
    ) {
        let material = crate::zone_editor::material_kind(kind);
        // The material table is part of the settings: the edit joins the Ctrl + Z history.
        self.dyn_edit("material", |settings| {
            edit(settings.materials.get_mut(material), material);
            true
        });
        self.refresh_overlay(0.0);
    }

    /// A material slider of the Energy tab follows the cursor.
    pub fn material_slide(&mut self, kind: u8, field: u8, track: (f32, f32), cursor_x: f32) {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        let fraction = (cursor_x / scale - track.0) / span;
        self.edit_material(kind, |slot, material| {
            if let Some(info) = crate::zone_editor::material_slider_info(material, field) {
                let value = crate::dyn_panel::value_range(
                    info.mode,
                    info.min,
                    info.max,
                    info.default,
                    fraction,
                );
                crate::zone_editor::set_material_value(slot, material, field, value);
            }
        });
    }

    /// Feeds the pointer to the bar rows of the Biology panel (`OnHoverShow`, 0.3 s each way).
    pub fn update_bar_hover(&mut self, screen: Vec2, dt: f32) {
        let s = crate::ui::UiFrame::scaler(screen.x, screen.y);
        let reference = Vec2::new(self.cursor.x / s, self.cursor.y / s);
        let active = self.inspector_open
            && self.inspector_tab == InspectorTab::Biology
            && self
                .selection
                .as_ref()
                .is_some_and(|panel| panel.organs.is_some())
            && self.confirm_dialog.is_none();
        let dead = self.selection.as_ref().is_some_and(|panel| panel.dead);
        self.bar_hover.update(reference, dead, active, dt);
    }

    /// Feeds the pointer to the tooltips: a captured control with a `TooltipTrigger` under it, or
    /// else (with no UI under it) a pellet that no body covers (`PelletTooltipTrigger.OnMouseEnter`:
    /// the mouse-over goes to the topmost collider). A dialog's screen blocker hides both.
    pub fn update_tooltip(
        &mut self,
        frame: &crate::ui::UiFrame,
        cursor: Vec2,
        over_ui: bool,
        dt: f32,
    ) {
        use crate::tooltip::Target;
        let blocked = self.confirm_dialog.is_some()
            || self.save_dialog.is_some()
            || self.scenario_saver.is_some();
        let control = frame.tips.iter().rev().find(|rect| rect.contains(cursor));
        // A live tooltip (the lineage mesh's: its path starts with '@') belongs to the rectangle its shape registered as
        // a hit: with a panel drawn over it, the pointer is not on the shape and the tooltip does not show.
        let control = control.filter(|rect| {
            !rect.tip.path.starts_with('@')
                || frame.widget_at(cursor).is_some_and(|id| {
                    (crate::lineage_graph::HIT_PART..crate::lineage_graph::HIT_PART + 9_999)
                        .contains(&id)
                })
        });
        let target = match control {
            // `isUITooltip` false: `TooltipTrigger.Update` hides the box while the pointer is over
            // the UI, so it never shows on a UI element.
            Some(rect) if !blocked => rect.tip.ui.then_some(Target::Control(rect.tip)),
            Some(_) => None,
            None if !over_ui && !blocked && self.scene_options.pellets => self
                .pellet_target_at(self.camera.screen_to_world(cursor))
                .map(Target::Pellet),
            None => None,
        };
        self.tooltip.update(target, dt);
    }

    /// The pellet the pointer rests on at `point` (`PelletTooltipTrigger`). With the world on the simulation thread the
    /// thread answers, for the point the window asked about last: an answer for another point (the pointer or the camera
    /// has moved since) says nothing.
    fn pellet_target_at(&self, point: Vec2) -> Option<bibites_core::ids::PelletId> {
        if !self.world_away {
            return crate::tooltip::pellet_tooltip_target(&self.world, point);
        }
        let hover = self.snapshot.as_ref()?.hover.as_ref()?;
        if (hover.point - point).length_sq() > 1e-6 {
            return None;
        }
        hover.pellet.as_ref().map(|(id, _)| *id)
    }

    /// The text of the box of the pellet `id` (from the thread's answer while the world is away).
    #[must_use]
    pub fn pellet_tooltip_body(
        &self,
        id: bibites_core::ids::PelletId,
    ) -> Option<crate::tooltip::Body> {
        if !self.world_away {
            return crate::tooltip::pellet_body(&self.world, id);
        }
        let hover = self.snapshot.as_ref()?.hover.as_ref()?;
        hover
            .pellet
            .as_ref()
            .filter(|(shown, _)| *shown == id)
            .map(|(_, body)| body.clone())
    }

    /// The caret keys of this frame (the arrows extend the selection while Shift is held).
    pub(crate) fn edit_keys(&self, input: &FrameInput) -> crate::text_field::EditKeys {
        crate::text_field::EditKeys {
            backspace: input.backspace,
            delete: input.key_delete,
            left: input.key_left,
            right: input.key_right,
            home: input.key_home,
            end: input.key_end,
            select_all: input.select_all_key,
            shift: self.shift_held,
        }
    }

    /// Typing into a zone's name field: characters and Backspace edit it, Ctrl + V pastes, Enter
    /// submits (`TextLineHandle.FieldSubmit`: the zone is renamed at once).
    fn edit_zone_name(&mut self, input: &FrameInput) {
        if self.zone_name_edit.is_none() {
            return;
        }
        let mut typed = std::mem::take(&mut self.typed);
        if input.paste_tag {
            typed.push_str(&self.clipboard_in.take().unwrap_or_default());
        }
        let keys = self.edit_keys(input);
        if self.edit_caret_owner != 1 {
            self.edit_caret_owner = 1;
            self.edit_caret = crate::text_field::Caret::at_end(
                self.zone_name_edit.as_ref().map_or("", |(_, text)| text),
            );
        }
        let Some((_, text)) = self.zone_name_edit.as_mut() else {
            return;
        };
        crate::text_field::edit(text, &mut self.edit_caret, &typed, TAG_MAX_CHARS, keys);
        if input.enter {
            let Some((index, name)) = self.zone_name_edit.take() else {
                return;
            };
            if let Ok(reference) = u16::try_from(index)
                && let crate::zone_editor::ZoneRef::Animator(changer) =
                    crate::zone_editor::zone_ref(reference)
            {
                let _ = self
                    .world
                    .edit_settings_changer(changer, |changer| changer.name = name.clone());
            } else if let Ok(reference) = u16::try_from(index)
                && let crate::zone_editor::ZoneRef::Group(group) =
                    crate::zone_editor::zone_ref(reference)
            {
                self.edit_group(group, |group| group.name = name.clone());
            } else {
                self.edit_zone(index, |zone, _| zone.name = name.clone());
            }
        }
    }

    /// What typing a value into slider row `field` follows (the setting's `factor`, ends and kind) and
    /// the value it holds now; `None` when the row has no slider any more.
    pub(crate) fn typed_rules(
        &self,
        field: crate::dyn_panel::FieldRef,
    ) -> Option<(crate::value_edit::Rules, f32)> {
        use crate::dyn_panel::{FieldRef, info_rules, setting_rules};
        match field {
            FieldRef::Setting(index) => {
                let row = crate::setting_ui_data::SETTING_UI.get(usize::from(index))?;
                let (mode, _) = crate::dyn_panel::slider_info_or_default(row);
                Some((
                    setting_rules(row, mode),
                    crate::dyn_panel::read_value(&self.world.settings, row),
                ))
            }
            FieldRef::Zone(index, field) => {
                let size = self.world.settings.independents.simulation_size;
                if matches!(
                    crate::zone_editor::zone_ref(index),
                    crate::zone_editor::ZoneRef::Animator(_) | crate::zone_editor::ZoneRef::Creator
                ) {
                    let (info, value) = self.animator_slider(index, field)?;
                    return Some((info_rules(&info, false), value));
                }
                if let crate::zone_editor::ZoneRef::Group(group) =
                    crate::zone_editor::zone_ref(index)
                {
                    let group = self.world.zone_groups.get(group)?;
                    let info = crate::zone_editor::group_slider_info(field)?;
                    return Some((
                        info_rules(&info, field == crate::zone_editor::GROUP_COUNT),
                        crate::zone_editor::group_value_of(group, field),
                    ));
                }
                let zone = self.zone_like(index)?;
                let info = crate::zone_editor::slider_info(&zone, field, size)?;
                let mut rules = info_rules(&info, false);
                // `canGoOutOfBounds == false` for the position, the radius, the inside radius, the width and the height; the fertility, the
                // biomass density, the pellet size and the speed factor keep what is typed past their slider's ends.
                rules.out_of_bounds = matches!(
                    field,
                    crate::zone_editor::FERTILITY
                        | crate::zone_editor::BIOMASS
                        | crate::zone_editor::PELLET_SIZE
                        | crate::zone_editor::SPEED
                );
                Some((rules, crate::zone_editor::value_of(&zone, field)))
            }
            FieldRef::Material(kind, field) => {
                let material = crate::zone_editor::material_kind(kind);
                let info = crate::zone_editor::material_slider_info(material, field)?;
                let current = *self.world.settings.materials.get(material);
                Some((
                    info_rules(&info, false),
                    crate::zone_editor::material_value(&current, field),
                ))
            }
            FieldRef::Bibite(index, field) => {
                let row = self.world.bibite_spawns.get(usize::from(index))?;
                let info = crate::bibite_editor::slider_info(field)?;
                Some((
                    info_rules(&info, field == crate::bibite_editor::MINIMUM),
                    crate::bibite_editor::value_of(row, field),
                ))
            }
            // A gene slider never goes out of its range (`canGoOutOfBounds` is off for the gene settings).
            FieldRef::Gene(gene) => {
                let session = self.bibite_editor.as_ref()?;
                let gene = usize::from(gene).min(bibites_core::genome::N_GENES - 1);
                let def = &bibites_core::genome::GENE_DEFS[gene];
                let info = crate::gene_analysis::gene_info(gene);
                Some((
                    crate::value_edit::Rules {
                        factor: info.factor,
                        min: def.min,
                        max: def.max,
                        out_of_bounds: false,
                        integer: false,
                        log: false,
                    },
                    session.model.genes()[gene],
                ))
            }
            // The Brain tab's sliders: the open node's bias or value, the open connection's weight.
            FieldRef::BrainBias | FieldRef::BrainAct | FieldRef::BrainWeight => {
                self.editor_brain_typed_rules(field)
            }
            // A parameter of the Expanded Brain View.
            FieldRef::Expanded(_) => self.expanded_typed_rules(field),
            // `TimeController.targetTimeScale`: 0.1 to 100, `canGoOutOfBounds`, on a log slider (base 5) that has its own `SubmitEditValue`.
            FieldRef::TimeSpeed => Some((
                crate::value_edit::Rules {
                    factor: 1.0,
                    min: MIN_SPEED,
                    max: MAX_SPEED,
                    out_of_bounds: true,
                    integer: false,
                    log: true,
                },
                self.speed,
            )),
        }
    }

    /// `SettingSlider.OpenEditPanel`: the value text of a slider row becomes an edit field holding
    /// the value times the factor, all selected.
    fn open_value_edit(&mut self, field: crate::dyn_panel::FieldRef) {
        use crate::value_edit::{Content, ValueEdit};
        let Some((rules, current)) = self.typed_rules(field) else {
            return;
        };
        // The press took the focus off the other text fields.
        self.zone_name_edit = None;
        let content = if rules.integer {
            Content::Integer
        } else {
            Content::Decimal
        };
        self.value_edit = Some(ValueEdit::open(field, current * rules.factor, content));
    }

    /// Typing into the edit field: characters, Backspace and Ctrl + V edit it, Enter applies the
    /// number (`SubmitEditValue`); Escape and a press elsewhere close it without applying.
    fn edit_value(&mut self, input: &FrameInput) {
        let Some(edit) = self.value_edit.as_mut() else {
            return;
        };
        edit.idle += input.dt;
        let typed = std::mem::take(&mut self.typed);
        for character in typed.chars() {
            edit.type_char(character);
        }
        if input.paste_tag
            && let Some(text) = self.clipboard_in.take()
        {
            edit.paste(&text);
        }
        if input.backspace {
            edit.backspace();
        }
        {
            use crate::value_edit::CaretKey;
            if input.key_delete {
                edit.delete_forward();
            }
            for (pressed, key) in [
                (input.key_left, CaretKey::Left),
                (input.key_right, CaretKey::Right),
                (input.key_home, CaretKey::Home),
                (input.key_end, CaretKey::End),
            ] {
                if pressed {
                    edit.move_caret(key, self.shift_held);
                }
            }
            if input.select_all_key {
                edit.move_caret(CaretKey::SelectAll, false);
            }
        }
        if input.enter {
            self.submit_value_edit();
        }
    }

    /// Enter in the edit field: the setting takes the typed number and the field closes. A text
    /// that does not parse changes nothing (the C# logs it). Only a `LogSettingSlider` puts the
    /// change on the Ctrl + Z history.
    fn submit_value_edit(&mut self) {
        let Some(edit) = self.value_edit.take() else {
            return;
        };
        let Some((rules, _)) = self.typed_rules(edit.field) else {
            return;
        };
        let Some(value) = rules.submitted(&edit.text) else {
            return;
        };
        self.suppress_history = !rules.log;
        self.apply_typed_value(edit.field, value);
        self.suppress_history = false;
    }

    /// Writes a typed value (already divided by the factor) into the row's setting as it is.
    fn apply_typed_value(&mut self, field: crate::dyn_panel::FieldRef, value: f32) {
        use crate::dyn_panel::FieldRef;
        match field {
            FieldRef::Setting(index) => {
                let index = usize::from(index);
                if self.setting_is_animated(index) {
                    return;
                }
                let label = crate::setting_ui_data::SETTING_UI
                    .get(index)
                    .map_or("setting", |row| row.name);
                self.dyn_edit(label, |settings| {
                    crate::dyn_panel::set_value_balanced(settings, index, value)
                });
            }
            FieldRef::Zone(index, field) => {
                let size = self.world.settings.independents.simulation_size;
                if matches!(
                    crate::zone_editor::zone_ref(index),
                    crate::zone_editor::ZoneRef::Animator(_) | crate::zone_editor::ZoneRef::Creator
                ) {
                    self.animator_set_value(index, field, value, false);
                    return;
                }
                if let crate::zone_editor::ZoneRef::Group(group) =
                    crate::zone_editor::zone_ref(index)
                {
                    self.edit_group(group, |group| {
                        crate::zone_editor::set_group_value_unclamped(group, field, value);
                    });
                    return;
                }
                self.edit_zone(usize::from(index), |zone, _| {
                    crate::zone_editor::set_value_unclamped(zone, field, value, size);
                });
            }
            FieldRef::Material(kind, field) => {
                self.edit_material(kind, |slot, _| {
                    crate::zone_editor::set_material_value_unclamped(slot, field, value);
                });
            }
            FieldRef::Bibite(index, field) => {
                if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(index)) {
                    crate::bibite_editor::set_value_unclamped(row, field, value);
                }
            }
            FieldRef::Gene(gene) => {
                if let Some(session) = self.bibite_editor.as_mut() {
                    session.model.set_gene(
                        usize::from(gene).min(bibites_core::genome::N_GENES - 1),
                        value,
                    );
                }
            }
            FieldRef::BrainBias | FieldRef::BrainAct | FieldRef::BrainWeight => {
                self.editor_brain_apply_value(field, value);
            }
            FieldRef::Expanded(_) => self.expanded_apply_value(field, value),
            // `LogSettingSlider.SubmitEditValue` sets the target time scale: any positive value forces play (`TimeController.SetTarget`), and a zero is a pause
            // (`engineTimeScale` 0: `Time.timeScale = 0`). The game keeps what is typed past the slider's ends; Unity itself holds the time scale to 100.
            FieldRef::TimeSpeed => {
                if value > 0.0 {
                    self.set_target_speed(value);
                    self.paused = false;
                    self.accumulator = 0.0;
                } else {
                    self.paused = true;
                }
            }
        }
    }

    /// A zone slider of the Zones tab follows the cursor (`SettingSlider.SetValueFromSlider`).
    pub fn zone_slide(&mut self, index: usize, field: u8, track: (f32, f32), cursor_x: f32) {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        let fraction = (cursor_x / scale - track.0) / span;
        let size = self.world.settings.independents.simulation_size;
        if let Ok(reference) = u16::try_from(index)
            && matches!(
                crate::zone_editor::zone_ref(reference),
                crate::zone_editor::ZoneRef::Animator(_) | crate::zone_editor::ZoneRef::Creator
            )
        {
            self.animator_slide(reference, field, track, cursor_x);
            return;
        }
        if let Ok(reference) = u16::try_from(index)
            && let crate::zone_editor::ZoneRef::Group(group) =
                crate::zone_editor::zone_ref(reference)
        {
            if let Some(info) = crate::zone_editor::group_slider_info(field) {
                let value = crate::dyn_panel::value_range(
                    info.mode,
                    info.min,
                    info.max,
                    info.default,
                    fraction,
                );
                self.edit_group(group, |group| {
                    crate::zone_editor::set_group_value(group, field, value)
                });
            }
            return;
        }
        self.edit_zone(index, |zone, _| {
            if let Some(info) = crate::zone_editor::slider_info(zone, field, size) {
                let value = crate::dyn_panel::value_range(
                    info.mode,
                    info.min,
                    info.max,
                    info.default,
                    fraction,
                );
                crate::zone_editor::set_value(zone, field, value, size);
            }
        });
    }

    /// `ZonesEditorPanel.AddZone`: a Plant zone with the game's defaults named "Zone n" (n = the
    /// number of zones before) joins the world and its item opens.
    fn add_zone(&mut self) {
        use bibites_core::settings::{MaterialKind, ZoneSettings};
        let mut zone = ZoneSettings::game_defaults();
        zone.material = Some(MaterialKind::Plant);
        // (`Zone {zoneHandles.activeCount}`: the zones of the list, not the groups' ones.)
        zone.name = format!("Zone {}", self.world.zones.explicit_count());
        match self.world.add_zone(zone) {
            Ok(_) => {
                let index = self.world.zones.explicit_count() - 1;
                self.dyn_panel.open_items.push((0, index as u16));
                self.last_action = format!("added zone {index}");
                self.refresh_overlay(0.0);
            }
            Err(error) => self.last_action = format!("zone not added: {error}"),
        }
    }

    /// `ZonesEditorPanel.ZoneDeleted`: zone `index` leaves the world (its pellets go with it).
    /// Zones after it move up one place; when it was the target the target ends
    /// (`TargetableObject.OnDestroy`).
    fn delete_zone(&mut self, index: usize) {
        let Some(id) = self.world.zones.zone_id_at(index) else {
            return;
        };
        if self.world.remove_zone(id).is_err() {
            return;
        }
        self.drop_zone_history();
        self.zone_name_edit = None;
        let at = index as u16;
        self.dyn_panel.open_items.retain(|item| *item != (0, at));
        for item in &mut self.dyn_panel.open_items {
            if item.0 == 0 && item.1 > at {
                item.1 -= 1;
            }
        }
        self.dyn_panel.card_removed(0, index);
        match self.selected_zone {
            Some(selected) if selected == index => self.clear_target(),
            Some(selected) if selected > index => self.selected_zone = Some(selected - 1),
            _ => {}
        }
        self.last_action = format!("deleted zone {index}");
        self.refresh_overlay(0.0);
    }

    /// `ZonesEditorPanel.ActuallyDeleteAllZones`: every zone leaves the world.
    fn clear_zones(&mut self) {
        // From the last one, so the others are not renumbered over and over. The zones of the groups stay (`ScenarioSettings.RemoveAllZones`
        // clears `zones` only).
        while let Some(last) = self.world.zones.explicit_count().checked_sub(1) {
            let Some(id) = self.world.zones.zone_id_at(last) else {
                break;
            };
            if self.world.remove_zone(id).is_err() {
                break;
            }
        }
        self.dyn_panel.open_items.retain(|item| item.0 != 0);
        self.dyn_panel.cards_cleared(0);
        self.drop_zone_history();
        self.zone_name_edit = None;
        if self.selected_zone.is_some() {
            self.clear_target();
        }
        self.last_action = "removed all zones".to_owned();
        self.refresh_overlay(0.0);
    }

    /// Feeds the pointer to the toolbar buttons' `OnHoverShow` (`zones` are the screen rectangles of
    /// each button together with its open panel).
    pub fn update_toolbar_hover(
        &mut self,
        zones: &[Option<(Vec2, Vec2)>; 3],
        cursor: Vec2,
        dt: f32,
    ) {
        for (panel, zone) in self.toolbar.iter_mut().zip(zones) {
            let over = zone.is_some_and(|(pos, size)| {
                cursor.x >= pos.x
                    && cursor.y >= pos.y
                    && cursor.x < pos.x + size.x
                    && cursor.y < pos.y + size.y
            });
            panel.update(over, dt);
        }
    }

    /// The species tag of the selected bibite or egg.
    fn target_tag(&self) -> Option<String> {
        if let Some(id) = self.selected {
            return self.world.bibites.get(id)?.meta.species_tag.clone();
        }
        let id = self.selected_egg?;
        self.world.eggs.get(id)?.meta.species_tag.clone()
    }

    /// Typing into the Stats panel's tag field: characters and Backspace edit it, Enter confirms
    /// (`BibiteStatsPanel.UpdateSpeciesTag`), Ctrl + V pastes the clipboard.
    fn edit_species_tag(&mut self, input: &FrameInput) {
        let mut typed = std::mem::take(&mut self.typed);
        if self.tag_edit.is_none() {
            self.edit_caret_owner = 0;
            return;
        }
        if input.paste_tag {
            typed.push_str(&self.clipboard_in.take().unwrap_or_default());
        }
        let keys = self.edit_keys(input);
        if self.edit_caret_owner != 2 {
            self.edit_caret_owner = 2;
            self.edit_caret =
                crate::text_field::Caret::at_end(self.tag_edit.as_deref().unwrap_or(""));
        }
        let Some(text) = self.tag_edit.as_mut() else {
            return;
        };
        crate::text_field::edit(text, &mut self.edit_caret, &typed, TAG_MAX_CHARS, keys);
        if input.enter {
            self.commit_species_tag();
        }
    }

    /// `BibiteStatsPanel.UpdateSpeciesTag`: a typed tag is added to (an empty one removed from) the
    /// selected living bibite or egg; corpses keep theirs.
    fn commit_species_tag(&mut self) {
        let Some(text) = self.tag_edit.take() else {
            return;
        };
        // The placer's custom tag field (`StringFieldHandle`): the text becomes the tag.
        if std::mem::take(&mut self.tag_edit_is_placer) {
            self.placer_options.tag = text;
            return;
        }
        if self.challenge_is_running() {
            return;
        }
        let alive = match (self.selected, self.selected_egg) {
            (Some(id), _) => self
                .world
                .bibites
                .get(id)
                .is_some_and(|record| !record.body.dead),
            (None, Some(_)) => true,
            (None, None) => false,
        };
        if alive {
            self.set_selected_tag(&text);
        }
    }

    /// Ctrl + V: the clipboard (at most 100 characters) becomes the species tag of the multi
    /// selection (`SelectionPanel.TagTargets`) or of the target (`GUIManager.TagTarget`).
    fn paste_tag(&mut self) {
        let text: String = self
            .clipboard_in
            .take()
            .unwrap_or_default()
            .chars()
            .take(TAG_MAX_CHARS)
            .collect();
        let tag = Some(text.as_str());
        if let Some(multi) = &self.multi {
            for id in multi.bibites.clone() {
                self.world.set_bibite_species_tag(id, tag);
            }
            for id in multi.eggs.clone() {
                self.world.set_egg_species_tag(id, tag);
            }
        } else if let Some(id) = self.selected {
            self.world.set_bibite_species_tag(id, tag);
            self.tag_draft = text;
        } else if let Some(id) = self.selected_egg {
            self.world.set_egg_species_tag(id, tag);
            self.egg_tag_draft = text;
        } else {
            return;
        }
        self.refresh_overlay(0.0);
    }

    /// `BibiteStatsPanel.SelectRandomChild`: selects one of the selected bibite's living children
    /// (bibites and eggs whose first parent it is); nothing happens without any.
    fn select_random_child(&mut self) {
        use crate::selection::Entity;
        let Some(parent) = self.selected else {
            return;
        };
        let mut children: Vec<Entity> = self
            .world
            .bibites
            .iter()
            .filter(|(_, record)| !record.body.dead && record.meta.parent1 == Some(parent))
            .map(|(id, _)| Entity::Bibite(id))
            .collect();
        children.extend(
            self.world
                .eggs
                .ids()
                .filter(|egg| {
                    self.world
                        .eggs
                        .get(*egg)
                        .is_some_and(|record| record.meta.parent1 == Some(parent))
                })
                .map(Entity::Egg),
        );
        if children.is_empty() {
            return;
        }
        match children[(self.next_ui_random() % children.len() as u64) as usize] {
            Entity::Bibite(id) => self.select_bibite(id),
            Entity::Egg(id) => {
                self.select_egg(id);
            }
        }
    }

    /// What the default bibites list shows for each spawn row of the world.
    #[must_use]
    pub fn default_bibite_names(&self) -> Vec<String> {
        let library = self.template_names.get_or_init(|| {
            crate::menu::list_template_entries()
                .into_iter()
                .filter_map(|entry| {
                    let file = entry.path.file_name()?.to_str()?.to_owned();
                    Some((file, entry.name))
                })
                .collect()
        });
        self.world
            .bibite_spawns
            .iter()
            .map(|row| crate::bibite_editor::display_name(&row.path, library))
            .collect()
    }

    /// `DefaultBibitesPanel.AddBibite`: a new default bibite from the template file `path`; the
    /// world's spawner then keeps its lineage at the row's target count.
    pub fn add_default_bibite(&mut self, path: &std::path::Path) {
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        // The spawner finds templates by name: make sure this one is known to the world.
        let stem = |name: &str| {
            name.trim_end_matches(".bb8template")
                .trim_end_matches(".bb8")
                .to_owned()
        };
        if !self
            .world
            .templates
            .iter()
            .any(|template| stem(&template.name) == stem(file_name))
        {
            match bibites_io::load_template(path) {
                Ok(loaded) => {
                    let species_name = loaded.game_species_name(file_name);
                    self.world.templates.push(
                        TemplateSource::new(
                            file_name.to_owned(),
                            loaded.genome,
                            loaded.meta,
                            loaded.brain,
                        )
                        .with_species_name(Some(species_name)),
                    );
                }
                Err(error) => {
                    self.last_action = format!("could not read {file_name}: {error}");
                    return;
                }
            }
        }
        let mut rows = self.world.bibite_spawns.clone();
        rows.push(crate::bibite_editor::new_row(file_name));
        match self.world.set_bibite_spawns(rows) {
            Ok(()) => {
                // `ItemClicked`: the new item opens, the others close.
                self.dyn_panel.open_items.retain(|item| item.0 != 2);
                let last = self.world.bibite_spawns.len() - 1;
                self.dyn_panel.open_items.push((2, last as u16));
                self.last_action = format!("added default bibite {file_name}");
            }
            Err(error) => self.last_action = format!("could not add {file_name}: {error}"),
        }
    }

    /// `DefaultBibitesPanel.BibiteDeleted`: removes default bibite `index` at once.
    fn delete_default_bibite(&mut self, index: usize) {
        let mut rows = self.world.bibite_spawns.clone();
        if index >= rows.len() {
            return;
        }
        rows.remove(index);
        if self.world.set_bibite_spawns(rows).is_ok() {
            self.dyn_panel
                .open_items
                .retain(|item| *item != (2, index as u16));
            for item in &mut self.dyn_panel.open_items {
                if item.0 == 2 && usize::from(item.1) > index {
                    item.1 -= 1;
                }
            }
        }
    }

    /// Moves slider `field` of default bibite `index` to the cursor (`x` in screen px).
    pub fn bibite_slide(&mut self, index: usize, field: u8, track: (f32, f32), cursor_x: f32) {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let span = track.1 - track.0;
        let Some(info) = crate::bibite_editor::slider_info(field) else {
            return;
        };
        let Some(row) = self.world.bibite_spawns.get_mut(index) else {
            return;
        };
        if span <= 0.0 {
            return;
        }
        let value = crate::dyn_panel::value_range(
            info.mode,
            info.min,
            info.max,
            info.default,
            (cursor_x / scale - track.0) / span,
        );
        crate::bibite_editor::set_value(row, field, value);
    }

    /// `ChallengeManager.isChallenge`: a challenge is running.
    pub(crate) fn challenge_is_running(&self) -> bool {
        self.challenge.is_some() || self.challenge_params.is_some()
    }

    /// `GUIManager.targetIsBibiteOrEgg`.
    fn target_is_bibite_or_egg(&self) -> bool {
        self.selected.is_some() || self.selected_egg.is_some()
    }

    /// Whether an inspector panel shows: a bibite is selected and a panel is chosen
    /// (`GUIManager.curMenu`).
    #[must_use]
    pub fn inspector_visible(&self) -> bool {
        self.inspector_open && self.selection.is_some()
    }

    /// Whether `Right Panels/QuickStatsHolder` is inactive: `DynamicSettingsPanel.onOpen` deactivates it and `onClose` activates it again (the
    /// wiring of the world scene). With it go the Information panel (whether it was open or not: it shows again when the settings panel closes),
    /// the challenge's tracker, and the `OpenButtons` (the "Info +" button and the Challenge tab). Nothing of it is drawn or clicked meanwhile; the
    /// settings panel's creator and its OK button used to lie under the Information panel.
    #[must_use]
    pub fn quick_stats_hidden(&self) -> bool {
        self.panels.is_open(crate::ui::PanelKind::WorldDynamics)
    }

    /// `GUIManager.OpenBibitePanel(panel, toggle)`: shows `tab` and hides the other panels, or hides
    /// it again when it is the open one and `toggle` is set (the tab buttons and the digit keys).
    pub fn open_bibite_panel(&mut self, tab: InspectorTab, toggle: bool) {
        // An egg has no Biology panel (`OpenBiologyPanelButton` is inactive for it, key 3 is its Brain).
        if tab == InspectorTab::Biology && self.selected_egg.is_some() {
            return;
        }
        let open_now = self.inspector_open && self.inspector_tab == tab;
        if !open_now {
            self.inspector_tab = tab;
            self.inspector_open = true;
            self.genes_scroll = 0;
            // The panel that closes leaves the Escape stack and the new one joins on top.
            self.panels.close(crate::ui::PanelKind::Inspector);
            if self.target_is_bibite_or_egg() {
                self.panels.open_once(crate::ui::PanelKind::Inspector);
            }
        } else if toggle {
            self.inspector_open = false;
            self.panels.close(crate::ui::PanelKind::Inspector);
        }
    }

    /// Keeps the Escape stack in step with the state (`UINavigationManager`): a selected target,
    /// an open inspector panel and a multi-selection panel each hold one entry, in the order they
    /// appeared, so Escape peels them off newest first.
    pub(crate) fn sync_escape_stack(&mut self) {
        use crate::ui::PanelKind;
        let wanted = [
            (PanelKind::Target, self.has_target()),
            (PanelKind::Inspector, self.inspector_visible()),
            (
                PanelKind::ToolPanel,
                self.selected_tool.is_some() && self.tool_panel_open,
            ),
            (PanelKind::Multi, self.multi.is_some()),
            (PanelKind::BibitePlacer, self.placer.is_some()),
            (
                PanelKind::PelletPlacer,
                self.tool == crate::ui::ToolKind::Pellet,
            ),
        ];
        for (kind, want) in wanted {
            match (want, self.panels.is_open(kind)) {
                (true, false) => self.panels.open_once(kind),
                (false, true) => self.panels.close(kind),
                _ => {}
            }
        }
    }

    /// Escape: `UINavigationManager` pops the newest entry; with an empty stack the pause menu
    /// (`EscapePanel`) opens (`GUIManager.Update`).
    fn escape_pressed(&mut self) {
        use crate::ui::PanelKind;
        // An open dropdown list closes first (`DropdownItem.OnCancel`).
        if self.dropdown_open.take().is_some() {
            self.dropdown = None;
            return;
        }
        // The dialog's `EscapableAction` is the newest entry of the stack.
        if self.save_dialog.is_some() {
            self.close_save_dialog();
            return;
        }
        // The overwrite question over the scenario saver closes first, then the saver itself (its exit button).
        if self.scenario_saver.is_some() {
            if matches!(self.confirm_dialog, Some(ConfirmKind::OverwriteScenario(_))) {
                self.confirm_dialog = None;
            } else {
                self.close_scenario_saver();
            }
            return;
        }
        // Escape leaves the editor's text field first, then the editor closes (`UIPanel.Escape`).
        if let Some(session) = self.bibite_editor.as_mut()
            && session.view.focus.take().is_some()
        {
            return;
        }
        // A slider row's edit field closes before anything of the Brain tab does (it has the keyboard).
        if self.bibite_editor.is_some() && self.value_edit.take().is_some() {
            return;
        }
        // The Brain tab's own entries (the help, a field, the selection, a new connection, the add-node panel) are newer than the
        // editor's: the newest is undone first.
        if self.editor_brain_escape() {
            return;
        }
        // Escape closes a zone's name field without renaming it (`TextLineHandle.editField`).
        if self.zone_name_edit.take().is_some() {
            return;
        }
        // ... and a slider row's edit field without applying it (`closeEditPanel`).
        if self.value_edit.take().is_some() {
            return;
        }
        // The Expanded Brain View: its settings panel is the newest entry of the stack, then the view itself.
        if self.expanded_brain_escape() {
            return;
        }
        // A species text field gives up its edit, then the species panels close
        // (`CloseSpeciesPanels` is the newest entry of the stack), then the lineage panel.
        if self.panels.is_open(PanelKind::Lineage) {
            // The settings panel is a `UIPanel` of its own: Escape closes it.
            if self.lineage_settings_open {
                self.lineage_settings_open = false;
                return;
            }
            if self.species_cancel_edit() {
                return;
            }
            if self.species_info.is_some() {
                self.select_species_info(None);
                return;
            }
        }
        // Escape leaves the tag field without changing the tag.
        if self.tag_edit.take().is_some() {
            self.tag_edit_is_placer = false;
            return;
        }
        self.sync_escape_stack();
        match self.panels.pop_escape() {
            // `UserControl.bibiteSelectedAction`: `SelectTarget(null)`.
            Some(PanelKind::Target) => self.clear_target(),
            // `BibitePanel.OnPanelEscape`: `ResetPanelToNone`, then the panel closes.
            Some(PanelKind::Inspector) => self.inspector_open = false,
            Some(PanelKind::Multi) => self.multi = None,
            Some(PanelKind::BibiteEditor) => self.close_template_editor(),
            Some(PanelKind::BibitePlacer) => self.close_placer(),
            // `PelletPlacer.ClosePanel`.
            Some(PanelKind::PelletPlacer) => self.tool = crate::ui::ToolKind::Inspect,
            // `UIPanel.Escape` closes a tower's panel and keeps it selected; the colour killer's
            // panel deselects it instead (`ColorKillerPanel.Escape`).
            Some(PanelKind::ToolPanel) => {
                let killer = self.selected_tool_id().is_some_and(|id| {
                    matches!(
                        self.world.tools.get(id),
                        Some(bibites_core::tools::Tool::Killer(_))
                    )
                });
                if killer {
                    self.clear_target();
                } else {
                    self.tool_panel_open = false;
                }
            }
            // A panel closed; nothing else leaves with it.
            Some(_) => {}
            // The keyboard is blocked by the challenge's end (`GUIManager.Update` needs `AllowKeyboardControl`): no pause menu.
            None if self.challenge_end_shown => {}
            None => self.open_escape_menu(),
        }
    }

    /// `UserControl.SelectBibiteTarget`: like [`Self::select_bibite`], and with
    /// `ReselectOnCorpses` the target's death ends the selection.
    fn select_bibite_target(&mut self, id: BibiteId) {
        self.select_bibite(id);
        self.corpse_listener = true;
    }

    /// `UserControl.TargetDied`: without a repeat the selection ends (an egg's newborn takes over,
    /// see [`Self::update_target`]); with one the next pick comes after `ReselectionDelay`.
    fn target_died(&mut self) {
        if self.reselect.is_none() {
            self.clear_target();
        } else {
            self.reselect_timer = Some(self.reselection_delay.max(0.0));
        }
    }

    /// The target's life cycle (`TargetableObject.onDestroy` / `onDeathStatusChange`), checked
    /// after the world advanced by `game_dt` seconds of game time.
    fn update_target(&mut self, game_dt: f32) {
        // An egg that hatched hands the selection to its newborn; an aborted one just goes.
        if let Some(egg) = self.selected_egg
            && self.world.eggs.get(egg).is_none()
        {
            let child = self
                .world
                .take_hatched_children()
                .into_iter()
                .find(|(hatched, _)| *hatched == egg)
                .map(|(_, child)| child);
            match (child, self.reselect) {
                (Some(child), None) => self.select_bibite(child),
                _ => {
                    self.selected_egg = None;
                    self.selection = None;
                    self.target_died();
                }
            }
        }
        if let Some(id) = self.selected {
            match self.world.bibites.get(id) {
                // The corpse turned to meat: the object is destroyed.
                None => {
                    self.selected = None;
                    self.selection = None;
                    self.target_died();
                }
                // `OnSelectedBibiteCorpse`: a bibite picked with R / G / O ends the selection when it dies.
                Some(record) if record.body.dead && self.corpse_listener => {
                    self.corpse_listener = false;
                    if self.reselect_on_corpses {
                        self.target_died();
                    }
                }
                Some(_) => {}
            }
        }
        // `SelectNewTarget`: the delay ran out, so the repeat fires.
        if let Some(left) = self.reselect_timer {
            let left = left - game_dt;
            if left > 0.0 {
                self.reselect_timer = Some(left);
            } else {
                self.reselect_timer = None;
                match self.reselect {
                    Some(Reselect::Random) => self.select_random_bibite(),
                    Some(Reselect::HighestGeneration) => self.select_highest_generation(),
                    Some(Reselect::Oldest) => self.select_oldest(),
                    Some(Reselect::Species(species)) => self.select_random_of_species(species),
                    Some(Reselect::Tag) => {
                        if let Some(tag) = self.reselect_tag.clone() {
                            self.select_random_of_tag(&tag);
                        }
                    }
                    None => {}
                }
            }
        }
        // The data of an egg that hatched while nothing watched it must not pile up.
        if self.selected_egg.is_none() {
            let _ = self.world.take_hatched_children();
        }
    }

    /// Selects `id`, refreshes the inspector snapshot and follows it.
    pub(crate) fn select_bibite(&mut self, id: BibiteId) {
        self.corpse_listener = false;
        self.multi = None;
        self.selected_tool = None;
        self.selected_zone = None;
        self.selected_autopan = false;
        self.tool_panel_open = false;
        self.selected = Some(id);
        self.selected_egg = None;
        self.selection = SelectionPanel::collect(&self.world, id);
        self.status_bar_scale = self.selection.as_ref().map_or(1.0, |panel| panel.size);
        self.follow_selected = true;
    }

    /// `SaveController` autosave: every `AutoSavePeriod` minutes of wall-clock
    /// (`AutoSaveRealTime`) or simulated time, write
    /// `Autosaves/autosave_<yyyyMMddHHmmss>.zip` and keep `AutoSaveMaxFiles`.
    pub fn update_autosave(&mut self, wall_dt: f32, sim_seconds: f32) {
        // The write of the last autosave reports when it is done.
        if let Some(receiver) = &self.autosave_result {
            match receiver.try_recv() {
                Ok(message) => {
                    self.last_action = message;
                    self.autosave_result = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.autosave_result = None,
            }
        }
        // `AutoSave()` skips challenges (`!ScenarioSettings.Instance.isChallenge`).
        if !self.prefs.autosave || self.challenge_params.is_some() || self.challenge.is_some() {
            self.autosave_progress = 0.0;
            return;
        }
        let schedule = bibites_io::storage::AutosaveSchedule::from_preferences(&self.prefs);
        self.autosave_progress += if schedule.real_time {
            wall_dt
        } else {
            sim_seconds
        };
        if self.autosave_progress < schedule.interval().as_secs_f32() {
            return;
        }
        // The previous autosave is still being written: this one starts as soon as it is done.
        if self.autosave_result.is_some() {
            return;
        }
        // The world is on the simulation thread: the next frame gets it back and writes the save.
        if self.world_away {
            self.world_wanted = true;
            return;
        }
        self.autosave_progress = 0.0;
        if self.storage.ensure_layout().is_err() {
            return;
        }
        let mut contents = self.world.to_contents();
        contents.scene.version = GAME_VERSION.to_owned();
        if contents.scene.name.trim().is_empty() {
            contents.scene.name = "RUSTibites viewer".to_owned();
        }
        // An autosave carries the picture too (`SaveSystem` makes it for every save).
        contents.img_png = self.save_picture();
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        let stamp = autosave_timestamp();
        // Serialising and compressing a world with tens of thousands of pellets takes seconds: it happens on a thread of its
        // own, from a copy of the world's contents, so that the window does not freeze.
        let (sender, receiver) = std::sync::mpsc::channel();
        let write = move || {
            let message = match browser.autosave_file(&stamp, &contents, schedule) {
                Ok(path) => format!("autosaved {}", path.display()),
                Err(error) => format!("autosave failed: {error}"),
            };
            let _ = sender.send(message);
        };
        match std::thread::Builder::new()
            .name("autosave".to_owned())
            .spawn(write)
        {
            Ok(_) => self.autosave_result = Some(receiver),
            Err(error) => self.last_action = format!("autosave failed: {error}"),
        }
    }

    /// Whether the write of an autosave is still running (the tests wait for it).
    #[cfg(test)]
    #[must_use]
    pub fn autosave_in_progress(&self) -> bool {
        self.autosave_result.is_some()
    }

    /// Closes the pause menu without giving the pause back: the scene it belonged to is left ("Back to Menu") or rebuilt (a
    /// load: `UINavigationManager.OnSceneChange` empties the Escape stack), so its pause source is not released into the old state.
    fn close_pause_menu_for_good(&mut self) {
        if self.panels.is_open(crate::ui::PanelKind::Escape) {
            self.panels.close(crate::ui::PanelKind::Escape);
            self.escape_pause = None;
            self.paused = true;
        }
    }

    /// Opens the pause menu, pausing the simulation until it closes.
    fn open_escape_menu(&mut self) {
        if self.escape_pause.is_none() {
            self.escape_pause = Some(self.paused);
        }
        self.paused = true;
        self.accumulator = 0.0;
        self.panels.open(crate::ui::PanelKind::Escape);
    }

    /// Opens the KILL confirmation dialog.
    fn request_kill(&mut self, kind: ConfirmKind) {
        if self.world.live_bibite_ids().is_empty() {
            self.last_action = "kill: no living bibites".to_owned();
            return;
        }
        self.confirm_dialog = Some(kind);
        self.last_action = "confirm: kill?".to_owned();
    }

    /// The options, the current choice and the look of the list of the world's dropdown `target`.
    #[must_use]
    pub fn dropdown_choices(
        &self,
        target: crate::ui::DropdownTarget,
    ) -> Option<(Vec<crate::dropdown::Choice>, usize, crate::dropdown::Style)> {
        use crate::dropdown::{COMPARED, Choice, GRAPHS, LIBERATION, ROBOTO};
        use crate::ui::DropdownTarget;
        let zone_configs = || -> Vec<_> {
            self.world
                .zones
                .zones
                .iter()
                .map(|zone| zone.config.0.clone())
                .collect()
        };
        if let Some((choices, current)) = self.animator_dropdown_choices(target) {
            return Some((choices, current, ROBOTO));
        }
        match target {
            DropdownTarget::AnimatorPreset
            | DropdownTarget::AnimatorBase(_)
            | DropdownTarget::AnimatorInterpolation(_) => None,
            DropdownTarget::Zone(index, field) => {
                let zones = zone_configs();
                let zone = self.zone_like(index)?;
                Some((
                    crate::zone_editor::choices(field, &zones),
                    crate::zone_editor::current_choice(&zone, field, &zones),
                    ROBOTO,
                ))
            }
            DropdownTarget::Bibite(index, field) => {
                let zones = zone_configs();
                let row = self.world.bibite_spawns.get(usize::from(index))?;
                Some((
                    crate::bibite_editor::choices(field, &zones),
                    crate::bibite_editor::current_choice(row, field, &zones),
                    ROBOTO,
                ))
            }
            DropdownTarget::Placer(field) => Some((
                crate::bibite_editor::choices(field, &[]),
                crate::bibite_editor::current_choice(&self.placer_options, field, &[]),
                ROBOTO,
            )),
            // `PelletPlacer.InitPanel`: the physical materials, plant then meat.
            DropdownTarget::PelletMaterial => Some((
                vec![Choice::plain("Plant"), Choice::plain("Meat")],
                usize::from(matches!(
                    self.tool_settings.material,
                    bibites_core::pellet::MaterialKind::Meat
                )),
                ROBOTO,
            )),
            DropdownTarget::ToolZone => {
                let id = self.selected_tool_id()?;
                let tool = *self.world.tools.get(id)?;
                let zones = crate::tower_panel::zone_choices(&self.world, &tool);
                Some((
                    zones
                        .labels
                        .iter()
                        .map(|label| Choice::plain(label.clone()))
                        .collect(),
                    zones.current,
                    LIBERATION,
                ))
            }
            // `GraphsPanel.Start`: one option per stream group, with its description.
            DropdownTarget::GraphsData => Some((
                self.world
                    .data_logger
                    .groups
                    .iter()
                    .map(|group| Choice::described(group.title, group.description))
                    .collect(),
                self.graphs_stream_index(),
                GRAPHS,
            )),
            // `GraphsPanel.Start`: one option per gene (`geneSettingsOrdered`), with its help text.
            DropdownTarget::GraphsGene => Some((
                (0..bibites_core::genome::N_GENES)
                    .map(|gene| {
                        let info = crate::gene_analysis::gene_info(gene);
                        Choice::described(info.name, info.help)
                    })
                    .collect(),
                self.graphs_gene.min(bibites_core::genome::N_GENES - 1),
                crate::dropdown::GENES,
            )),
            // `GraphsPanel.ChangeSelectedHistoricalData`: one option per curve of the group.
            DropdownTarget::GraphsCurves => Some((
                self.world.data_logger.groups[self.graphs_stream_index()]
                    .streams
                    .iter()
                    .map(|stream| Choice::described(stream.label, stream.description))
                    .collect(),
                0,
                GRAPHS,
            )),
            // `SpeciesTabManager.RefillComparableSpecies`: the species of the graph, by name.
            DropdownTarget::SpeciesCompared => {
                let displayed = self.species_displayed();
                let selected = displayed
                    .iter()
                    .position(|(id, _)| Some(*id) == self.species_compared)
                    .unwrap_or(0);
                Some((
                    displayed
                        .into_iter()
                        .map(|(_, name)| Choice::plain(name))
                        .collect(),
                    selected,
                    COMPARED,
                ))
            }
            // `NodeEditPanel.functionDropdown`: the 13 functions a hidden node can have, with their tooltips.
            DropdownTarget::NodeFunction => {
                let (choices, current) = self.editor_brain_function_choices()?;
                Some((choices, current, ROBOTO))
            }
            DropdownTarget::Setting(_) | DropdownTarget::Modifier(_) | DropdownTarget::Captured => {
                None
            }
        }
    }

    /// The group the Graphs panel plots (`graphs_stream`, kept inside the groups).
    #[must_use]
    pub fn graphs_stream_index(&self) -> usize {
        self.graphs_stream
            .min(self.world.data_logger.groups.len().saturating_sub(1))
    }

    /// Whether each curve of the plotted group shows (`DataStreamDescription.state`).
    #[must_use]
    pub fn graphs_curve_marks(&self) -> Vec<bool> {
        let group = self.graphs_stream_index();
        let count = self.world.data_logger.groups[group].streams.len();
        let mut marks = self.graphs_curves.get(group).cloned().unwrap_or_default();
        marks.resize(count, true);
        marks
    }

    /// The Curves dropdown's caption (`TogglesDropdown.UpdateHandles`).
    #[must_use]
    pub fn graphs_curves_label(&self) -> String {
        let marks = self.graphs_curve_marks();
        let on = marks.iter().filter(|mark| **mark).count();
        if on == 0 {
            "None Selected".to_owned()
        } else if on == marks.len() {
            "All".to_owned()
        } else {
            format!("{on} Selected")
        }
    }

    /// `GraphsPanel.ChangeSelectedHistoricalData`: plots group `index`. A scale it has no data for
    /// falls back to the deepest one it has (`DataStreamLinesGraph.SetDataStream`).
    pub fn set_graphs_stream(&mut self, index: usize) {
        self.graphs_stream = index.min(self.world.data_logger.groups.len().saturating_sub(1));
        self.graphs_scale = self.graphs_scale.min(self.deepest_graphs_scale());
    }

    /// The deepest history scale of the plotted group that has data (0 when only the finest has).
    #[must_use]
    pub fn deepest_graphs_scale(&self) -> usize {
        let history = &self.world.data_logger.groups[self.graphs_stream_index()].history;
        (1..history.n_scales())
            .rev()
            .find(|depth| history.scale_has_data(*depth))
            .unwrap_or(0)
    }

    /// `scaleButtons[depth].interactable`: the finest scale always is, the others once the plotted
    /// group has data at that depth.
    #[must_use]
    pub fn graphs_depth_has_data(&self, depth: usize) -> bool {
        let history = &self.world.data_logger.groups[self.graphs_stream_index()].history;
        depth < history.n_scales() && (depth == 0 || history.scale_has_data(depth))
    }

    /// `TogglesDropdown.OnChange`: curve `index` of the plotted group switches on or off.
    pub fn toggle_graphs_curve(&mut self, index: usize) {
        let group = self.graphs_stream_index();
        let mut marks = self.graphs_curve_marks();
        let Some(mark) = marks.get_mut(index) else {
            return;
        };
        *mark = !*mark;
        if self.graphs_curves.len() <= group {
            self.graphs_curves.resize(group + 1, Vec::new());
        }
        self.graphs_curves[group] = marks;
    }

    /// `MyDropdown.OnPointerExit`: the list of a custom dropdown closes when the pointer is over
    /// neither the dropdown nor its list (`cursor` and `screen` in px at UI scale `scale`).
    pub fn close_dropdown_on_leave(&mut self, cursor: Vec2, screen: Vec2, scale: f32) {
        if self
            .dropdown_open
            .as_ref()
            .is_some_and(|open| open.leave_closes && !open.contains(cursor, screen, scale))
        {
            self.dropdown_open = None;
        }
    }

    /// `TMP_Dropdown.Show`: the list of `target` hangs under the dropdown at `anchor` (reference px).
    pub fn open_dropdown_list(&mut self, target: crate::ui::DropdownTarget, anchor: [f32; 4]) {
        // A second click on the dropdown closes its list (`Show` while shown is `Hide`); a custom
        // dropdown only keeps its template open (`MyDropdown.OnPointerClick`).
        if let Some(open) = self.dropdown_open.as_ref()
            && open.target == target
        {
            if !open.leave_closes {
                self.dropdown_open = None;
            }
            return;
        }
        self.dropdown_open = self
            .dropdown_choices(target)
            .map(|(choices, selected, style)| {
                let open = crate::dropdown::Open::new(target, anchor, choices, selected, style);
                match target {
                    crate::ui::DropdownTarget::GraphsData
                    | crate::ui::DropdownTarget::GraphsGene => open.leaving(),
                    crate::ui::DropdownTarget::GraphsCurves => {
                        open.with_checks(self.graphs_curve_marks())
                    }
                    _ => open,
                }
            });
    }

    /// A pick in the open list: the control takes the option and the list closes
    /// (`DropdownItem.OnPointerClick` -> `OnSelectItem`).
    pub fn pick_dropdown_list(&mut self, index: usize) {
        use crate::ui::DropdownTarget;
        // `TogglesDropdown`: an item switches its curve and the list stays open (the item stays
        // the selected one until the pointer leaves).
        if let Some(open) = self.dropdown_open.as_ref()
            && open.target == DropdownTarget::GraphsCurves
            && index < open.choices.len()
        {
            self.toggle_graphs_curve(index);
            let marks = self.graphs_curve_marks();
            if let Some(open) = self.dropdown_open.as_mut() {
                open.checked = Some(marks);
                open.tint = Some(index);
            }
            return;
        }
        let Some(open) = self.dropdown_open.take() else {
            return;
        };
        if index >= open.choices.len() {
            return;
        }
        if self.animator_dropdown_pick(open.target, index) {
            return;
        }
        match open.target {
            DropdownTarget::AnimatorPreset
            | DropdownTarget::AnimatorBase(_)
            | DropdownTarget::AnimatorInterpolation(_) => {}
            DropdownTarget::Zone(zone_index, field) => {
                let size = self.world.settings.independents.simulation_size;
                self.edit_zone(usize::from(zone_index), |zone, zones| {
                    crate::zone_editor::set_choice(zone, field, index, zones);
                    crate::zone_editor::cap_position(zone, size);
                });
            }
            DropdownTarget::Bibite(row_index, field) => {
                let zones: Vec<_> = self
                    .world
                    .zones
                    .zones
                    .iter()
                    .map(|zone| zone.config.0.clone())
                    .collect();
                if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(row_index)) {
                    crate::bibite_editor::set_choice(row, field, index, &zones);
                }
            }
            DropdownTarget::Placer(field) => {
                crate::bibite_editor::set_choice(&mut self.placer_options, field, index, &[]);
            }
            DropdownTarget::PelletMaterial => {
                self.tool_settings.material = if index == 1 {
                    bibites_core::pellet::MaterialKind::Meat
                } else {
                    bibites_core::pellet::MaterialKind::Plant
                };
            }
            DropdownTarget::ToolZone => {
                if let Some(id) = self.selected_tool_id() {
                    crate::tower_panel::set_zone(&mut self.world, id, index);
                    self.refresh_overlay(1.0);
                }
            }
            DropdownTarget::GraphsData => self.set_graphs_stream(index),
            // `BarGraph.UpdateSelectedData`.
            DropdownTarget::GraphsGene => {
                self.graphs_gene = index.min(bibites_core::genome::N_GENES - 1);
            }
            // `SpeciesTabManager.SelectComparedSpeciesFromDropdown`.
            DropdownTarget::SpeciesCompared => {
                if let Some((id, _)) = self.species_displayed().get(index) {
                    self.species_compared = Some(*id);
                    // `UpdateCompared`: the Brain tab marks the differences with it again.
                    self.brain_update_marks();
                }
            }
            DropdownTarget::Captured => self.pick_dropdown_choice(index as u32),
            // `NodeEditPanel.EditFunction`.
            DropdownTarget::NodeFunction => self.editor_brain_pick_function(index),
            DropdownTarget::Setting(_)
            | DropdownTarget::Modifier(_)
            | DropdownTarget::GraphsCurves => {}
        }
    }

    /// Whether the player switched the action warning off with its "do not show again" checkbox
    /// (`ActionWarning.doNotShowAgain`): kept in the user settings file, else for this run only.
    #[must_use]
    pub fn warning_off(&self, warning: crate::warnings::ActionWarning) -> bool {
        match &self.user_settings_path {
            Some(path) => {
                crate::user_settings::UserSettings::load(Some(path.clone())).warning_off(warning)
            }
            None => self.warnings_off.contains(&warning),
        }
    }

    /// `WarningHandle.Dismiss` with the box ticked: the warning is not shown again.
    fn switch_warning_off(&mut self, warning: crate::warnings::ActionWarning) {
        match self.user_settings_path.clone() {
            Some(path) => {
                crate::user_settings::UserSettings::load(Some(path)).set_warning_off(warning, true);
            }
            None => {
                self.warnings_off.insert(warning);
            }
        }
    }

    /// "Reset Warnings" (`UserSettingsManager.ResetAllWarnings`): the warnings of
    /// `ActionWarnings.allInfoShown` are shown again.
    fn reset_warnings(&mut self) {
        match self.user_settings_path.clone() {
            Some(path) => crate::user_settings::UserSettings::load(Some(path)).reset_warnings(),
            None => {
                for warning in crate::warnings::ALL_INFO_SHOWN {
                    self.warnings_off.remove(&warning);
                }
            }
        }
        self.last_action = "warnings reset".to_owned();
    }

    /// Executes the pending KILL confirmation.
    fn confirm_pending(&mut self) {
        let Some(kind) = self.confirm_dialog.take() else {
            return;
        };
        // `WarningHandle.Dismiss`: a ticked box switches the warning off before its action runs.
        let ticked = std::mem::take(&mut self.confirm_do_not_show);
        if ticked && let Some(warning) = kind.warning() {
            self.switch_warning_off(warning);
        }
        match kind {
            ConfirmKind::KillSelected => self.kill_selected(),
            // `ChallengeTrackerPanel.RetryChallenge`: the same scenario and champion again.
            ConfirmKind::RestartChallenge if self.challenge_setup.is_some() => {
                self.restart_challenge();
            }
            ConfirmKind::RestartChallenge => self.start_local_challenge(),
            ConfirmKind::OverwriteSave(name) => self.save_as_to(&name),
            ConfirmKind::OverwriteScenario(name) => self.scenario_saver_write(&name),
            ConfirmKind::DeleteSave(path) => {
                self.delete_save_path(&path);
            }
            ConfirmKind::PruneSpecies(id) => self.species_actually_prune(id),
            ConfirmKind::KillHalf => {
                // The selection is left alone: a selected bibite that dies stays as a corpse, an
                // aborted egg ends it (`update_target`).
                let (killed, aborted) = self.world.kill_random_half();
                self.last_action =
                    format!("killed {killed} bibites, aborted {aborted} eggs (half)");
                self.refresh_overlay(1.0);
                // `UserActions.KillHalfBibites`: once a session (`triggeredThanos`).
                if !self.achievements.triggered_snap {
                    self.achievements.triggered_snap = true;
                    self.trigger_achievement("ACH_USER_SNAP");
                }
            }
            ConfirmKind::ClearDefaultBibites => {
                // `ActuallyDeleteAllBibites`: the rows go; bibites already spawned stay.
                if self.world.set_bibite_spawns(Vec::new()).is_ok() {
                    self.dyn_panel.open_items.retain(|item| item.0 != 2);
                    self.last_action = "removed all default bibites".to_owned();
                }
            }
            ConfirmKind::DeleteZone(index) => self.delete_zone(index),
            ConfirmKind::ClearZones => self.clear_zones(),
            ConfirmKind::DeleteAnimator(index) => self.delete_animator(index),
            ConfirmKind::ClearAnimators => self.clear_animators(),
            ConfirmKind::RemoveHalfPellets => {
                let removed = self.world.remove_random_half_pellets();
                self.last_action = format!("removed {removed} pellets (half)");
                self.refresh_overlay(1.0);
            }
        }
    }

    /// Sets the selected bibite's or egg's species tag (TAG editor control).
    pub fn set_selected_tag(&mut self, tag: &str) -> bool {
        if let Some(id) = self.selected_egg {
            let value = Some(tag).filter(|tag| !tag.is_empty());
            let applied = self.world.set_egg_species_tag(id, value);
            self.egg_tag_draft = tag.to_owned();
            self.last_action = format!("egg tag: {tag}");
            self.refresh_overlay(1.0);
            return applied;
        }
        let Some(id) = self.selected else {
            return false;
        };
        let applied = self.world.set_bibite_species_tag(id, Some(tag));
        self.tag_draft = tag.to_owned();
        self.last_action = format!("tag: {tag}");
        self.refresh_overlay(1.0);
        applied
    }

    /// Selects an egg (inspector/TAG target).
    pub fn select_egg(&mut self, id: bibites_core::ids::EggId) {
        if let Some(record) = self.world.eggs.get(id) {
            self.corpse_listener = false;
            self.multi = None;
            self.selected_tool = None;
            self.selected_zone = None;
            self.selected_autopan = false;
            self.tool_panel_open = false;
            self.selected_egg = Some(id);
            self.selected = None;
            self.selection = SelectionPanel::collect_egg(&self.world, id);
            self.status_bar_scale = self.selection.as_ref().map_or(1.0, |panel| panel.size);
            self.follow_selected = true;
            self.egg_tag_draft = record.meta.species_tag.clone().unwrap_or_default();
            self.last_action = format!("egg {id} selected");
            // `BiologyPanel.FillPanel`: an egg has no Biology panel; when that one is open it hands over to the Stats
            // panel (`OpenBibitePanel(StatsPanel)`).
            if self.inspector_open && self.inspector_tab == InspectorTab::Biology {
                self.open_bibite_panel(InspectorTab::Stats, false);
            }
        }
    }

    /// SAVE inspector button for eggs: writes the first egg entity.
    #[allow(dead_code)] // the dialog replaced the direct save
    fn save_eggs(&mut self) {
        let egg = self
            .world
            .eggs
            .ids()
            .find_map(|id| self.world.egg_save(id).map(|save| (id, save)));
        let Some((id, save)) = egg else {
            self.last_action = "save egg: no eggs".to_owned();
            return;
        };
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("save egg failed: {error}");
            return;
        }
        // `SaveSystem.savedBibitePath`: single bibites and eggs go to `Bibites/`, not `Savefiles/`.
        let path = self.storage.bibites_dir().join(format!("egg-{id}.bb8"));
        match bibites_io::save_egg_entity(&path, &save) {
            Ok(()) => self.last_action = format!("saved egg to {}", path.display()),
            Err(error) => self.last_action = format!("save egg failed: {error}"),
        }
    }

    /// `SaveController.SaveBibiteOrEgg`: the Save Bibite dialog opens for the selected bibite or
    /// egg, named after its species; the game pauses and every control is blocked.
    fn open_save_dialog(&mut self) {
        use crate::save_dialog::{DEFAULT_NAME, Target};
        let (target, species) = match (self.selected, self.selected_egg) {
            (Some(id), _) => (
                Target::Bibite(id),
                self.world.bibites.get(id).and_then(|r| r.meta.species),
            ),
            (None, Some(egg)) => (
                Target::Egg(egg),
                self.world.eggs.get(egg).and_then(|e| e.meta.species),
            ),
            (None, None) => {
                self.last_action = "save: no selection".to_owned();
                return;
            }
        };
        let (name, description) = species
            .and_then(|species| self.world.species.get(species))
            .map_or((DEFAULT_NAME.to_owned(), String::new()), |record| {
                (record.name(), record.description.clone())
            });
        self.begin_save_dialog(target, name, description, true);
    }

    /// `SaveBibiteDialogHandle.OpenDialog(defaultText, defaultDescription, allowSaved)`: the dialog opens, the game pauses and every control is blocked. Without
    /// `allowSaved` (a species' template, `SaveController.SaveTemplateOfBibite`) "Save as template" is switched on and cannot be changed; switching it on
    /// stores the player's choice like a click on it does (`saveAsTemplate.onValueChanged`).
    pub(crate) fn begin_save_dialog(
        &mut self,
        target: crate::save_dialog::Target,
        name: String,
        description: String,
        allow_saved: bool,
    ) {
        use crate::save_dialog::{Field, SaveDialog};
        if !allow_saved && !self.save_as_template {
            self.save_as_template = true;
            self.store_save_option("Save as template", true);
        }
        self.save_dialog = Some(SaveDialog {
            target,
            name,
            description,
            as_template: self.save_as_template,
            allow_saved,
            format_json: self.format_bibite_json,
            focus: Field::Name,
            previous_pause: self.paused,
            caret: crate::text_field::Caret {
                pos: usize::MAX,
                anchor: None,
            },
        });
        self.paused = true;
        self.accumulator = 0.0;
    }

    /// `SaveBibiteDialogHandle.CloseDialog`: the pause the dialog held ends.
    fn close_save_dialog(&mut self) {
        if let Some(dialog) = self.save_dialog.take() {
            self.paused = dialog.previous_pause;
            self.accumulator = 0.0;
        }
    }

    /// The dialog's checkboxes keep the player's choice (`UserSettings.SaveBibiteAsTemplate`,
    /// `FormatBibiteJSON`): it persists to the viewer's user settings.
    fn toggle_save_dialog_option(&mut self, which: u8) {
        let Some(dialog) = self.save_dialog.as_mut() else {
            return;
        };
        // A species' template is always saved as a template: its box is not interactable (`OpenDialog(allowSaved: false)`).
        if which == 0 && !dialog.allow_saved {
            return;
        }
        let (label, value) = if which == 0 {
            dialog.as_template = !dialog.as_template;
            self.save_as_template = dialog.as_template;
            ("Save as template", dialog.as_template)
        } else {
            dialog.format_json = !dialog.format_json;
            self.format_bibite_json = dialog.format_json;
            ("Format JSON", dialog.format_json)
        };
        self.store_save_option(label, value);
    }

    /// The player's choice of one of the dialog's checkboxes goes to the user settings file (`UserSettings.SaveBibiteAsTemplate`, `FormatBibiteJSON`).
    fn store_save_option(&self, label: &str, value: bool) {
        if let Some(path) = self.user_settings_path.clone() {
            let mut settings = crate::user_settings::UserSettings::load(Some(path));
            if settings.flag(label) != value
                && let Some(index) = crate::user_settings::index_of(label)
            {
                settings.toggle(index);
            }
        }
    }

    /// Typing into the dialog: characters and Backspace edit the focused field, Enter breaks a line
    /// of the description, Ctrl + V pastes.
    fn edit_save_dialog(&mut self, input: &FrameInput) {
        // Only an open dialog takes the typed characters and the clipboard.
        if self.save_dialog.is_none() {
            return;
        }
        let typed = std::mem::take(&mut self.typed);
        let pasted = if input.paste_tag {
            self.clipboard_in.take().unwrap_or_default()
        } else {
            String::new()
        };
        let keys = self.edit_keys(input);
        let Some(dialog) = self.save_dialog.as_mut() else {
            return;
        };
        dialog.type_text(&typed);
        dialog.type_text(&pasted);
        if input.backspace {
            dialog.backspace();
        }
        dialog.keys(crate::text_field::EditKeys {
            backspace: false,
            ..keys
        });
        if input.enter {
            dialog.enter();
        }
    }

    /// `SaveController.SaveDialogConfirmed`: a template goes to the templates folder (named and
    /// described by the dialog), a plain bibite or egg to the saved bibites folder with the version
    /// and description; the JSON is indented with "Format JSON".
    fn confirm_save_dialog(&mut self) {
        use crate::save_dialog::Target;
        let Some(dialog) = self.save_dialog.clone() else {
            return;
        };
        if !dialog.can_save() {
            return;
        }
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("save failed: {error}");
            return;
        }
        let path = dialog.path(&self.storage.bibites_dir(), &self.storage.templates_dir());
        let result = if dialog.as_template {
            let source = match dialog.target {
                Target::Bibite(id) => self.world.bibite_template_source(id),
                Target::Species(id) => self.species_save_source(id),
                Target::Egg(id) => self.world.eggs.get(id).map(|egg| {
                    TemplateSource::new(
                        dialog.name.clone(),
                        egg.genome.clone(),
                        egg.meta.clone(),
                        egg.brain.clone(),
                    )
                }),
            };
            match source {
                Some(mut source) => {
                    source.name = dialog.name.clone();
                    bibites_io::save_template_source_described(
                        &path,
                        &source,
                        &dialog.description,
                        dialog.format_json,
                    )
                }
                None => Err(bibites_core::Error::invalid_data("nothing to save")),
            }
        } else {
            match dialog.target {
                Target::Bibite(id) => match self.world.bibite_save(id) {
                    Some(save) => bibites_io::save_bibite_entity_described(
                        &path,
                        &save,
                        GAME_VERSION,
                        &dialog.description,
                        dialog.format_json,
                    ),
                    None => Err(bibites_core::Error::invalid_data("nothing to save")),
                },
                // A species' template is only ever saved as a template (its box is locked on).
                Target::Species(_) => Err(bibites_core::Error::invalid_data("nothing to save")),
                Target::Egg(id) => match self.world.egg_save(id) {
                    Some(save) => bibites_io::save_egg_entity_described(
                        &path,
                        &save,
                        GAME_VERSION,
                        &dialog.description,
                        dialog.format_json,
                    ),
                    None => Err(bibites_core::Error::invalid_data("nothing to save")),
                },
            }
        };
        match result {
            Ok(()) => {
                self.last_action = format!("saved {}", path.display());
                if dialog.as_template {
                    // The Library and the template selector list it from now on.
                    self.template_names = std::cell::OnceCell::new();
                }
            }
            Err(error) => self.last_action = format!("save failed: {error}"),
        }
        self.close_save_dialog();
    }

    /// SAVE inspector button: entity save of the selected bibite.
    #[allow(dead_code)] // the dialog replaced the direct save
    fn save_selected_entity(&mut self) {
        let Some(id) = self.selected else {
            self.last_action = "save: no selection".to_owned();
            return;
        };
        let Some(save) = self.world.bibite_save(id) else {
            self.last_action = "save: no entity".to_owned();
            return;
        };
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("save failed: {error}");
            return;
        }
        let path = self.storage.bibites_dir().join(format!("bibite-{id}.bb8"));
        match bibites_io::save_bibite_entity(&path, &save) {
            Ok(()) => self.last_action = format!("saved bibite to {}", path.display()),
            Err(error) => self.last_action = format!("save failed: {error}"),
        }
    }

    /// EDIT inspector button: export the selected bibite as a template.
    #[allow(dead_code)] // kept for the template-export path
    fn save_selected_template(&mut self) {
        let Some(id) = self.selected else {
            self.last_action = "edit: no selection".to_owned();
            return;
        };
        let Some(template) = self.world.bibite_template_source(id) else {
            self.last_action = "edit: no template".to_owned();
            return;
        };
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("edit failed: {error}");
            return;
        }
        let path = self
            .storage
            .templates_dir()
            .join(format!("viewer-bibite-{id}.bb8template"));
        match bibites_io::save_template_source(&path, &template) {
            Ok(()) => self.last_action = format!("exported template {}", path.display()),
            Err(error) => self.last_action = format!("edit failed: {error}"),
        }
    }

    /// Saves the current world into the local storage saves directory.
    fn save_world(&mut self, quick: bool) {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("save failed: {error}");
            return;
        }
        let mut contents = self.world.to_contents();
        // `SaveSystem` writes `Application.version` into every scene.
        contents.scene.version = GAME_VERSION.to_owned();
        if contents.scene.name.trim().is_empty() {
            contents.scene.name = "RUSTibites viewer".to_owned();
        }
        // `SceneScreenShotHandler.SaveScreenshotToZip`: every save carries a picture of the world as it is.
        contents.img_png = self.save_picture();
        if quick {
            match browser.quick_save(&contents) {
                Ok(path) => self.last_action = format!("quick saved {}", path.display()),
                Err(error) => self.last_action = format!("save failed: {error}"),
            }
            self.refresh_save_entries();
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs());
        let name = format!("viewer-{stamp}");
        match browser.save_world_with_list(&name, &contents, true, false) {
            Ok((path, rows)) => {
                self.save_entries = rows;
                self.last_action = format!("saved {}", path.display());
            }
            Err(error) => self.last_action = format!("save failed: {error}"),
        }
    }

    /// `SaveGamePanel.Save` (also the overwrite dialog's OK): the world and its picture go to `Savefiles/<name>.zip`.
    pub(crate) fn save_as_to(&mut self, name: &str) {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        let mut contents = self.world.to_contents();
        contents.scene.version = GAME_VERSION.to_owned();
        // `SceneScreenShotHandler.SaveScreenshotToZip`: every save carries a picture of the world as it is.
        contents.img_png = self.save_picture();
        match browser.save_world_with_list(name, &contents, true, false) {
            Ok((path, rows)) => {
                self.save_entries = rows;
                self.last_action = format!("saved as {}", path.display());
                // `SaveGamePanel.Save` (also the overwrite dialog's OK): `SaveWorld`, then `ClosePanel` - back to what was under it.
                self.panels.close(crate::ui::PanelKind::SaveGame);
            }
            Err(error) => self.last_action = format!("save-as failed: {error}"),
        }
    }

    fn load_selected_save(&mut self) {
        let Some(entry) = self.save_entries.get(self.save_selected).cloned() else {
            self.last_action = "load: no rows".to_owned();
            return;
        };
        let path = entry.path.clone();
        self.load_save_path(&path);
    }

    fn delete_selected_save(&mut self) {
        let Some(entry) = self.save_entries.get(self.save_selected).cloned() else {
            self.last_action = "delete: no rows".to_owned();
            return;
        };
        // `PopupManager.DisplayActionWarning`: once "do not show again" was ticked the action
        // runs at once.
        if self.warning_off(crate::warnings::ActionWarning::DeleteSaveFile) {
            self.delete_save_path(&entry.path);
            return;
        }
        self.confirm_do_not_show = false;
        self.confirm_dialog = Some(ConfirmKind::DeleteSave(entry.path));
        self.last_action = "confirm: delete save?".to_owned();
    }

    /// A pellet placer slider follows the cursor: "Pellet Size Factor" is a logarithmic slider from
    /// 0.1 to 1000 (default 1) and "Pellet Number" a whole-number one from 1 to 10
    /// (`PelletPlacer.pelletSize`, `pelletCount`).
    pub fn pellet_slide(&mut self, field: u8, track: (f32, f32), cursor_x: f32) {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        let fraction = ((cursor_x / scale - track.0) / span).clamp(0.0, 1.0);
        match field {
            crate::placer_panel::PELLET_SIZE => {
                self.tool_settings.pellet_energy = crate::dyn_panel::value_range(
                    crate::dyn_panel::log(10.0, None),
                    0.1,
                    1000.0,
                    1.0,
                    fraction,
                )
                .clamp(0.1, 1000.0);
            }
            crate::placer_panel::PELLET_COUNT => {
                let count = crate::dyn_panel::value_range(
                    crate::dyn_panel::SliderMode::Int,
                    1.0,
                    10.0,
                    1.0,
                    fraction,
                );
                self.tool_settings.pellet_count = (count.round() as usize).clamp(1, 10);
            }
            _ => {}
        }
    }

    /// Applies a captured in-world Dynamics/Settings control to safe world
    /// settings (structural fields are staged with a status message).
    pub fn apply_world_captured_setting(
        &mut self,
        _key: &str,
        label: &str,
        value: crate::ui::ControlValue,
    ) {
        use crate::ui::ControlValue;
        use bibites_core::settings::{IndependentSettings, ScenarioSettings, SettingValue};
        let number = match value {
            ControlValue::Float(float) => Some(float),
            ControlValue::Integer(int) => Some(int as f32),
            ControlValue::Choice(choice) => Some(choice as f32),
            _ => None,
        };
        let flag = match value {
            ControlValue::Flag(flag) => Some(flag),
            ControlValue::Choice(choice) => Some(choice != 0),
            _ => None,
        };
        let label_lower = label.to_ascii_lowercase();
        let mut candidates: Vec<String> = Vec::new();
        for meta in ScenarioSettings::SETTINGS
            .iter()
            .chain(IndependentSettings::SETTINGS.iter())
        {
            let name = meta.label.to_ascii_lowercase();
            if label_lower.contains(&name) || name.contains(&label_lower) {
                candidates.push(meta.key.to_owned());
            }
        }
        if candidates.is_empty() {
            for (needle, key) in [
                ("biomass", "biomassDensity"),
                ("fertility", "pelletGrowth"),
                ("limit bibite", "limitBibiteBirth"),
                ("bibite limit", "bibiteLimit"),
                ("mutation", "backgroundMutationChance"),
            ] {
                if label_lower.contains(needle) {
                    candidates.push(key.to_owned());
                }
            }
        }
        if candidates.is_empty() {
            self.last_action = format!("no world setting matched: {label}");
            return;
        }
        let mut settings = self.world.settings.clone();
        let mut applied = false;
        for key in candidates {
            let attempts: Vec<SettingValue> = flag
                .map(SettingValue::Bool)
                .into_iter()
                .chain(number.map(SettingValue::Float))
                .chain(number.map(|value| SettingValue::Int(value as i32)))
                .collect();
            for attempt in attempts {
                if settings.independents.set_by_key(&key, attempt).is_some()
                    || settings.scenario.set_by_key(&key, attempt).is_some()
                {
                    applied = true;
                    break;
                }
            }
            if applied {
                break;
            }
        }
        if !applied {
            self.last_action = format!("setting rejected: {label}");
            return;
        }
        match self.world.apply_settings(settings) {
            Ok(()) => {
                self.last_action = format!("world setting applied: {label}");
                self.refresh_overlay(1.0);
            }
            Err(error) => self.last_action = format!("structural setting staged: {error}"),
        }
    }

    /// Starts the simulation thread (`--sim-thread`). From then on a frame that only watches runs without the world: the world
    /// moves to the thread, which ticks it and publishes what the window draws (see [`crate::sim_thread`]).
    pub fn enable_sim_thread(&mut self) {
        let root = self.assets.as_ref().map(|assets| assets.root.clone());
        self.sim = Some(crate::sim_thread::SimThread::spawn(root));
    }

    /// Whether the real world is on the simulation thread (`world` is a husk with its settings).
    #[must_use]
    pub fn world_away(&self) -> bool {
        self.world_away
    }

    /// Whether the app is in a state where frames can go on without the world: it only watches. Anything that looks at or
    /// changes the world's content (a panel, a selection, a tool, a placer, a challenge, a pause...) needs the world.
    fn watching_only(&self) -> bool {
        self.sim.is_some()
            && !self.paused
            && self.panels.top().is_none()
            && self.tool == crate::ui::ToolKind::Inspect
            && self.placer.is_none()
            && self.selected.is_none()
            && self.selected_egg.is_none()
            && self.selected_tool.is_none()
            && self.selected_zone.is_none()
            && !self.selected_autopan
            && !self.follow_selected
            && self.multi.is_none()
            && self.challenge.is_none()
            && self.challenge_params.is_none()
            && self.dropdown_open.is_none()
            && self.confirm_dialog.is_none()
            && self.save_dialog.is_none()
            && self.scenario_saver.is_none()
            && self.value_edit.is_none()
            && self.tag_edit.is_none()
            && self.zone_name_edit.is_none()
            && self.hotkey_listening.is_none()
            && self.template_pick.is_none()
            && self.reselect.is_none()
            && self.drag.is_none()
            && self.panel_pause.is_none()
            && self.escape_pause.is_none()
            && !self.inspector_visible()
            // The toolbar's hover panels list the world's zones, groups and spawns.
            && !self.toolbar.iter().any(|panel| panel.open)
            && !self.lineage_gate_popup
    }

    /// Whether this frame's input can be handled without the world: the camera's keys, wheel and drags, and the toggles of what
    /// is drawn. A click, a typed key, a hotkey that acts on a bibite or the world needs it.
    #[must_use]
    pub fn light_input(raw: &FrameInput) -> bool {
        !raw.primary_down
            && !raw.primary_pressed
            && !raw.primary_released
            && !raw.toggle_pause
            && !raw.step
            && !raw.fit
            && !raw.fit_bibites
            && !raw.reset_view
            && raw.digit.is_none()
            && !raw.quit
            && !raw.select_random_bibite
            && !raw.select_high_generation
            && !raw.select_oldest
            && !raw.select_random_egg
            && !raw.select_random_zone
            && !raw.select_autopanner
            && !raw.quick_save
            && !raw.brain_sort_keys.iter().any(|down| *down)
            && !raw.brain_hidden_down
            && !raw.lay_egg
            && !raw.kill_target
            && !raw.camera_home
            && !raw.undo
            && !raw.redo
            && !raw.copy_tag
            && !raw.paste_tag
            && !raw.backspace
            && !raw.enter
    }

    /// Decides where the world is for this frame: on the simulation thread after a few frames that only watched, back in the
    /// app (waiting for the tick in progress, at most) as soon as one frame needs it. Call before the frame's UI and input.
    pub fn frame_world(&mut self, raw: &FrameInput) {
        if self.sim.is_none() {
            return;
        }
        let light = self.watching_only() && Self::light_input(raw) && !self.world_wanted;
        if !light {
            self.light_streak = 0;
            self.ensure_world_home();
            return;
        }
        self.light_streak = self.light_streak.saturating_add(1);
        if !self.world_away
            && self.light_streak >= LIGHT_FRAMES_BEFORE_AWAY
            && self.sim.as_mut().is_some_and(|sim| sim.is_ready())
        {
            self.send_world_away();
        }
    }

    /// Hands the world to the simulation thread; `world` becomes a husk with its settings.
    fn send_world_away(&mut self) {
        let husk = crate::sim_thread::husk_like(&self.world);
        let world = std::mem::replace(&mut self.world, husk);
        self.accumulator = 0.0;
        // Until the thread publishes its first snapshot the window shows what it drew last, with the numbers of the world as
        // it leaves (the husk would read as an empty world with the clock at zero).
        let seed = std::sync::Arc::new(crate::sim_thread::Snapshot {
            seq: 0,
            scene: self.scene.clone(),
            sim_time: world.simulated_time(),
            tick: world.clock.tick(),
            hud: self.hud.clone(),
            hover: self
                .scene_request()
                .hover
                .map(|point| crate::sim_thread::hover_answer(&world, point)),
            pellets: world.pellets.len(),
            bibites: world.bibites.len(),
        });
        let request = self.scene_request();
        let engine = self.engine_speed();
        let Some(sim) = self.sim.as_mut() else {
            self.world = world;
            return;
        };
        if sim.is_running() {
            self.world = world;
            return;
        }
        sim.set_engine(engine);
        sim.set_request(request);
        sim.clear_snapshot();
        self.sim_ticks_seen = sim.ticks();
        sim.run(Box::new(world));
        self.world_away = true;
        self.snapshot = Some(seed);
    }

    /// After the frame's input is handled: a state that needs the world (a panel that opened under the pointer, a selection...)
    /// brings it home before the frame is simulated and drawn.
    pub fn settle_world(&mut self) {
        if self.world_away && !self.watching_only() {
            self.light_streak = 0;
            self.ensure_world_home();
        }
    }

    /// Takes the world back from the simulation thread (it finishes the tick it is in) if it has it.
    pub fn ensure_world_home(&mut self) {
        self.join_overlapped_ticks();
        if !self.world_away {
            return;
        }
        let Some(sim) = self.sim.as_mut() else {
            return;
        };
        let world = sim.reclaim();
        self.world = *world;
        self.world_away = false;
        self.world_wanted = false;
        self.snapshot = None;
        self.accumulator = 0.0;
        self.count_worker_ticks();
        // The auto-panner moves with every tick of the world (`AutoPanner.FixedUpdate`), the ones of the time away included;
        // it needs the world's zones, so it takes its steps now.
        let owed = std::mem::take(&mut self.autopan_owed).min(AUTOPAN_CATCH_UP_LIMIT);
        let fixed = self.world.settings.fixed_dt();
        for _ in 0..owed {
            self.step_autopan(fixed);
        }
        self.hud = HudInfo::collect(&mut self.world);
    }

    /// Counts the ticks the simulation thread has run since the last count (for the ticks per second and the autosave).
    fn count_worker_ticks(&mut self) -> u64 {
        let Some(sim) = self.sim.as_ref() else {
            return 0;
        };
        let total = sim.ticks();
        let delta = total.saturating_sub(self.sim_ticks_seen);
        self.sim_ticks_seen = total;
        self.sim_ticks += delta;
        self.autopan_owed += delta;
        let fixed = self.world.settings.fixed_dt();
        for _ in 0..delta.min(10_000) {
            self.time_keeper.fixed_tick(self.wall_time, fixed);
        }
        delta
    }

    /// What the simulation thread draws for the window.
    fn scene_request(&self) -> crate::sim_thread::SceneRequest {
        crate::sim_thread::SceneRequest {
            camera: self.camera,
            selected: self.selected,
            options: self.draw_options(),
            tool_view: self.tool_view(),
            hover: Some(self.camera.screen_to_world(self.cursor)),
        }
    }

    /// The frame of an app whose world is on the simulation thread: the camera, the numbers of the time panel, the HUD from the
    /// newest snapshot. Nothing here reads the world.
    fn advance_light(&mut self, frame_dt: f32) {
        // A tick that panicked on the thread took the world with it: end the window as a tick in the loop would have.
        assert!(
            !self.sim.as_ref().is_some_and(|sim| sim.has_died()),
            "the simulation thread died (a tick panicked, see the message above)"
        );
        self.wall_time += f64::from(frame_dt.max(0.0));
        let dt = frame_dt.clamp(0.0, 0.25);
        self.update_ruler();
        self.update_zoom(dt);
        self.count_worker_ticks();
        let engine = self.engine_speed();
        let request = self.scene_request();
        if let Some(sim) = self.sim.as_ref() {
            sim.set_engine(engine);
            sim.set_request(request);
            if let Some(snapshot) = sim.latest()
                && self
                    .snapshot
                    .as_ref()
                    .is_none_or(|old| old.seq != snapshot.seq)
            {
                self.hud = snapshot.hud.clone();
                self.snapshot = Some(snapshot);
            }
        }
        self.last_tick_secs = 0.0;
        // `TimeKeeper.Update` hands each measured frame rate to `TimeController.CheckMinFPS`.
        if let Some(present_fps) = self.time_keeper.render_frame(self.wall_time, false) {
            self.check_min_fps(present_fps);
        }
        self.fps = self.time_keeper.fps().round() as i32;
    }

    /// The display list to draw this frame: the simulation thread's newest while the world is away, the app's own otherwise.
    #[must_use]
    pub fn drawn_scene(&self) -> &Scene {
        match (&self.snapshot, self.world_away()) {
            (Some(snapshot), true) => &snapshot.scene,
            _ => &self.scene,
        }
    }

    /// Live pellets and bibites, from the snapshot while the world is away.
    #[must_use]
    pub fn frame_counts(&self) -> (usize, usize) {
        match (&self.snapshot, self.world_away()) {
            (Some(snapshot), true) => (snapshot.pellets, snapshot.bibites),
            _ => (self.world.pellets.len(), self.world.bibites.len()),
        }
    }

    /// The time scale the simulation really runs at (`engineTimeScale`, what Unity's `Time.timeScale` is): the slider's target,
    /// slowed down by the minimum-FPS governor when the frame rate fell under the player's minimum.
    #[must_use]
    pub fn engine_speed(&self) -> f32 {
        self.speed * self.engine_fraction
    }

    /// Sets the time slider's target (`TimeController.SetTarget`): the engine scale follows at once when it is lowered or
    /// when there is no minimum FPS, and is left to the governor when it is raised.
    pub fn set_target_speed(&mut self, speed: f32) {
        let engine = self.engine_speed();
        let target = speed.clamp(MIN_SPEED, MAX_SPEED);
        self.speed = target;
        let engine = crate::time_keeper::engine_scale_after_target(
            engine,
            target,
            self.prefs.min_fps,
            self.time_keeper.first_update(),
            self.time_keeper.fps(),
            self.paused,
        );
        self.engine_fraction = (engine / target).clamp(0.0, 1.0);
    }

    /// `TimeController.CheckMinFPS` after a measurement of the frame rate.
    fn check_min_fps(&mut self, present_fps: f32) {
        let present_fps = self.frame_rate_for_governor(present_fps);
        if let Some(engine) = crate::time_keeper::min_fps_scale(
            self.engine_speed(),
            self.speed,
            present_fps,
            self.prefs.min_fps,
            self.paused,
        ) {
            self.engine_fraction = (engine / self.speed).clamp(0.0, 1.0);
        }
    }

    /// Time-speed slider position `0..=1` of `speed` (`LogFloatSettingSlider(targetTimeScale, 5)`:
    /// default 1, range 0.1..100, so the slider space is `log5(v)`).
    #[must_use]
    pub fn speed_fraction(speed: f32) -> f32 {
        let (min, max) = (
            (0.1_f32).ln() / 5.0_f32.ln(),
            (100.0_f32).ln() / 5.0_f32.ln(),
        );
        let position = if speed > 0.0 {
            speed.ln() / 5.0_f32.ln()
        } else {
            min
        };
        ((position - min) / (max - min)).clamp(0.0, 1.0)
    }

    /// Moves the time-speed slider to the cursor (`x` in screen px); moving it resumes play
    /// (`TimeController.SetTarget` -> `ForcePlay`).
    pub fn speed_slide(&mut self, track: (f32, f32), cursor_x: f32) {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        if !self.slider_moved(cursor_x) {
            return;
        }
        let fraction = ((cursor_x / scale - self.slider_grab - track.0) / span).clamp(0.0, 1.0);
        let (min, max) = (
            (0.1_f32).ln() / 5.0_f32.ln(),
            (100.0_f32).ln() / 5.0_f32.ln(),
        );
        let position = min + fraction * (max - min);
        let speed = if fraction <= 0.0 {
            MIN_SPEED
        } else {
            5.0_f32.powf(position)
        };
        self.set_target_speed(speed);
        self.paused = false;
    }

    /// Applies an edit of the dynamic panel to a copy of the world settings and installs it.
    fn dyn_edit(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut bibites_core::settings::SimSettings) -> bool,
    ) {
        let before = self.world.settings.clone();
        let mut settings = before.clone();
        if !edit(&mut settings) {
            return;
        }
        match self.world.apply_settings(settings) {
            Ok(()) => {
                self.last_action = format!("{label} updated");
                if self.suppress_history {
                    return;
                }
                let after = self.world.settings.clone();
                if self.dyn_panel.drag.is_some() || self.dyn_panel.material_drag.is_some() {
                    // A drag is one action: keep the settings it started from.
                    match &mut self.undo_drag {
                        Some(UndoAction::Settings(pair)) => pair.1 = after,
                        _ => {
                            self.flush_undo_drag();
                            self.undo_drag = Some(UndoAction::Settings(Box::new((before, after))));
                        }
                    }
                } else {
                    self.flush_undo_drag();
                    self.undo
                        .push(UndoAction::Settings(Box::new((before, after))));
                }
            }
            Err(error) => self.last_action = format!("{label}: {error}"),
        }
    }

    /// Closes the action a finished slider drag made.
    fn flush_undo_drag(&mut self) {
        if let Some(action) = self.undo_drag.take() {
            self.undo.push(action);
        }
    }

    /// A control of a zone item changed the zone's settings: the edit joins the history (a slider
    /// drag counts once, as the game's `ChangeSettingHandleAction` does for the zone's settings).
    fn record_zone_edit(
        &mut self,
        before: bibites_core::settings::ZoneSettings,
        after: bibites_core::settings::ZoneSettings,
    ) {
        if before == after || self.suppress_history {
            return;
        }
        let id = after.zone_id;
        if self.dyn_panel.zone_drag.is_some() {
            match &mut self.undo_drag {
                Some(UndoAction::Zone {
                    id: held,
                    after: latest,
                    ..
                }) if *held == id => **latest = after,
                _ => {
                    self.flush_undo_drag();
                    self.undo_drag = Some(UndoAction::Zone {
                        id,
                        before: Box::new(before),
                        after: Box::new(after),
                    });
                }
            }
        } else {
            self.flush_undo_drag();
            self.undo.push(UndoAction::Zone {
                id,
                before: Box::new(before),
                after: Box::new(after),
            });
        }
    }

    /// The zones were renumbered by a removal: the steps that edited zones are forgotten.
    fn drop_zone_history(&mut self) {
        self.flush_undo_drag();
        self.undo.drop_zone_steps();
    }

    /// Puts a zone's settings back (or forward) as the history says: the zone is found by its
    /// persistent id, and a zone that is gone leaves the step without effect.
    fn apply_zone_history(
        &mut self,
        id: Option<u32>,
        settings: bibites_core::settings::ZoneSettings,
    ) {
        let zones = self.zone_settings_list();
        let Some(index) = zones.iter().position(|zone| zone.zone_id == id) else {
            return;
        };
        let Some(zone) = self.world.zones.zone_id_at(index) else {
            return;
        };
        match self.world.apply_zone_settings(zone, settings) {
            Ok(()) => self.refresh_overlay(0.0),
            Err(error) => self.last_action = format!("zone history rejected: {error}"),
        }
    }

    /// Ctrl + Z / Ctrl + Shift + Z (`UINavigationManager.Update`): only with something open on the
    /// Escape stack, exactly like the game (`emptyEscapeStack` returns first).
    fn undo_or_redo(&mut self, redo: bool) {
        if self.panels.is_empty() {
            return;
        }
        self.flush_undo_drag();
        let target = if redo {
            self.undo.redo()
        } else {
            self.undo.revert()
        };
        match target {
            Some(UndoAction::Settings(pair)) => {
                let settings = if redo { pair.1 } else { pair.0 };
                match self.world.apply_settings(settings) {
                    Ok(()) => {
                        self.last_action = if redo { "redo" } else { "undo" }.to_owned();
                    }
                    Err(error) => self.last_action = format!("undo failed: {error}"),
                }
            }
            Some(UndoAction::Zone { id, before, after }) => {
                self.apply_zone_history(id, if redo { *after } else { *before });
                self.last_action = if redo { "redo" } else { "undo" }.to_owned();
            }
            None => {}
        }
    }

    /// Flips a toggle of the dynamic panel.
    fn dyn_toggle(&mut self, index: usize) {
        if self.setting_is_animated(index) {
            return;
        }
        let label = crate::setting_ui_data::SETTING_UI
            .get(index)
            .map_or("setting", |row| row.name);
        self.dyn_edit(label, |settings| {
            crate::dyn_panel::toggle_value(settings, index)
        });
    }

    /// Resets dynamic-panel settings to their defaults.
    fn dyn_reset(&mut self, indices: &[usize]) {
        let indices: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|index| !self.setting_is_animated(*index))
            .collect();
        let indices = &indices[..];
        let tps = self.tps_defaults;
        self.dyn_edit("settings", |settings| {
            crate::dyn_panel::reset_values(settings, indices, tps)
        });
    }

    /// Moves a dynamic-panel slider to the cursor (`x` in screen px).
    pub fn dyn_slide(&mut self, index: usize, track: (f32, f32), cursor_x: f32) {
        if self.setting_is_animated(index) {
            return;
        }
        let label = crate::setting_ui_data::SETTING_UI
            .get(index)
            .map_or("setting", |row| row.name);
        if !self.slider_moved(cursor_x) {
            return;
        }
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let x = cursor_x / scale - self.slider_grab;
        let tps = self.tps_defaults;
        self.dyn_edit(label, |settings| {
            crate::dyn_panel::slide_value(settings, index, track, x, tps)
        });
    }

    /// `Slider.OnPointerDown` for the time-speed slider: how far from its handle's middle (reference px) a press at screen `cursor_x` is, when it is
    /// on the handle (the handle then keeps its place and the speed does not jump), `None` on the track (the handle goes under the pointer).
    #[must_use]
    pub fn speed_slider_grab(&self, track: (f32, f32), cursor_x: f32) -> Option<f32> {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let handle = track.0 + Self::speed_fraction(self.speed) * (track.1 - track.0);
        crate::menu::slider_grab_on(handle, cursor_x / scale, 1.0)
    }

    /// The same for the slider of setting row `index` (a dynamic settings panel row): the handle is at the setting's value.
    #[must_use]
    pub fn dyn_slider_grab(&self, index: usize, track: (f32, f32), cursor_x: f32) -> Option<f32> {
        let row = crate::setting_ui_data::SETTING_UI.get(index)?;
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let (mode, _) = crate::dyn_panel::slider_info_or_default(row);
        let default = crate::dyn_panel::default_of(row, self.tps_defaults);
        let value = crate::dyn_panel::read_value(&self.world.settings, row);
        let handle = track.0
            + crate::dyn_panel::fraction_of(mode, row, default, value) * (track.1 - track.0);
        crate::menu::slider_grab_on(handle, cursor_x / scale, 1.0)
    }

    /// A press has taken a slider at screen `cursor_x`: `grab` is [`Self::speed_slider_grab`] / [`Self::dyn_slider_grab`]'s answer. On the handle
    /// the slider keeps the offset and waits for the pointer to move; on the track it follows the pointer from the first call.
    pub fn begin_slider_hold(&mut self, grab: Option<f32>, cursor_x: f32) {
        self.slider_grab = grab.unwrap_or(0.0);
        self.slider_press_x = grab.map(|_| cursor_x);
    }

    /// Whether the held slider is to follow the pointer at screen `cursor_x`: not while a press on its handle has not moved yet.
    fn slider_moved(&mut self, cursor_x: f32) -> bool {
        match self.slider_press_x {
            Some(at) if (cursor_x - at).abs() < 0.5 => false,
            Some(_) => {
                self.slider_press_x = None;
                true
            }
            None => true,
        }
    }

    /// Whether a settings animator animates the setting of row `index`: it cannot be edited by hand meanwhile (`SetInteractable(false)`).
    #[must_use]
    pub fn setting_is_animated(&self, index: usize) -> bool {
        crate::setting_ui_data::SETTING_UI
            .get(index)
            .is_some_and(|row| self.world.is_animated(row.field))
    }

    /// Flips a boolean scenario setting (dynamic-settings checkbox).
    fn toggle_scenario_setting(&mut self, index: usize) {
        use bibites_core::settings::{ScenarioSettings, SettingValue};
        let Some(meta) = ScenarioSettings::SETTINGS.get(index) else {
            return;
        };
        let Some(SettingValue::Bool(current)) = self.world.settings.scenario.get_by_key(meta.key)
        else {
            return;
        };
        let mut settings = self.world.settings.clone();
        if settings
            .scenario
            .set_by_key(meta.key, SettingValue::Bool(!current))
            .is_none()
        {
            return;
        }
        match self.world.apply_settings(settings) {
            Ok(()) => {
                self.last_action = format!("{} = {}", meta.label, !current);
                self.refresh_overlay(1.0);
            }
            Err(error) => self.last_action = format!("setting rejected: {error}"),
        }
    }

    /// Local achievement progress `(name, achieved, progress text)`.
    #[must_use]
    pub fn achievement_progress(&self) -> Vec<(String, bool, String)> {
        let days = self.world.simulated_time() / 86_400.0;
        let population = self.hud.population;
        let generation = self.hud.generation_mean;
        vec![
            (
                "Bibite 100 children".to_owned(),
                population >= 100,
                format!("population {population}/100"),
            ),
            (
                "Bibite 1 day old".to_owned(),
                self.hud.age_mean_hours >= 24.0,
                format!("mean age {:.1}/24 h", self.hud.age_mean_hours),
            ),
            (
                "Bibite Editor 100".to_owned(),
                self.editor_genome.is_some(),
                "open the genome editor".to_owned(),
            ),
            (
                "Bibite Einstein".to_owned(),
                generation >= 10.0,
                format!("gen {generation:.1}/10"),
            ),
            (
                "Simulation 1 FPS".to_owned(),
                self.fps <= 1 && self.fps > 0,
                format!("fps {}", self.fps),
            ),
            (
                "Simulation 7 days".to_owned(),
                days >= 7.0,
                format!("{days:.2}/7 days"),
            ),
            (
                "User snapshot".to_owned(),
                self.save_entries
                    .iter()
                    .any(|entry| entry.name.contains("viewer")),
                "save a world".to_owned(),
            ),
        ]
    }

    /// Refreshes challenge/champion candidates and opens the picker.
    pub fn open_challenge_picker(&mut self) {
        let _ = self.storage.ensure_layout();
        let all_scenarios: Vec<(String, PathBuf)> =
            bibites_io::storage::list_scenarios(&self.storage)
                .map(|entries| {
                    entries
                        .into_iter()
                        .map(|entry| (entry.name, entry.path))
                        .collect()
                })
                .unwrap_or_default();
        // `ScenarioSelectorPanel` lists challenges separately: only scenarios that define
        // a challenge. Without any, fall back to every scenario so a custom challenge can
        // still be started locally.
        let challenge_only: Vec<(String, PathBuf)> = all_scenarios
            .iter()
            .filter(|(_, path)| {
                bibites_io::load_scenario_bundle(path)
                    .is_ok_and(|bundle| bundle.settings_file.challenge.is_some())
            })
            .cloned()
            .collect();
        self.challenge_scenarios = if challenge_only.is_empty() {
            all_scenarios
        } else {
            challenge_only
        };
        self.champion_templates = bibites_io::storage::list_template_entries(&self.storage)
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| (entry.name, entry.path))
                    .collect()
            })
            .unwrap_or_default();
        self.challenge_scenario_selected = self
            .challenge_scenario_selected
            .min(self.challenge_scenarios.len().saturating_sub(1));
        self.champion_selected = self
            .champion_selected
            .min(self.champion_templates.len().saturating_sub(1));
        if self.challenge_draft.is_none() {
            self.challenge_draft = Some(
                self.challenge_params
                    .clone()
                    .unwrap_or_else(bibites_core::settings::ChallengeParameters::game_defaults),
            );
        }
        self.panels.open(crate::ui::PanelKind::ChallengePicker);
        self.last_action = format!(
            "{} challenge(s), {} champion template(s)",
            self.challenge_scenarios.len(),
            self.champion_templates.len()
        );
    }

    /// Rebuilds the draft parameters from the selected timer/star presets.
    fn rebuild_challenge_draft(&mut self) {
        use bibites_core::settings::{
            ChallengeParameters, Comparator, ConditionGroup, SimCondition, SimMetric,
        };
        const TIMERS: [&str; 6] = ["300", "600", "1200", "1800", "3600", "7200"];
        const STARS: [&str; 6] = ["10", "25", "50", "100", "200", "400"];
        let tag_condition = |value: &'static str| {
            ConditionGroup::single(SimCondition::new(
                SimMetric::TagCount,
                "Champion",
                Comparator::GreaterThanOrEqual,
                SimMetric::Constant,
                value,
            ))
        };
        let mut params = ChallengeParameters::game_defaults();
        params.exit_condition = ConditionGroup::single(SimCondition::new(
            SimMetric::Time,
            "",
            Comparator::GreaterThanOrEqual,
            SimMetric::Constant,
            TIMERS[self.challenge_timer_index.min(TIMERS.len() - 1)],
        ));
        params.one_star_condition = tag_condition(STARS[self.challenge_star_indices[0].min(5)]);
        params.two_star_condition = tag_condition(STARS[self.challenge_star_indices[1].min(5)]);
        params.three_star_condition = tag_condition(STARS[self.challenge_star_indices[2].min(5)]);
        self.challenge_draft = Some(params);
    }

    /// Adjusts timer/stars in the challenge parameters panel.
    pub fn adjust_challenge_param(&mut self, index: usize, delta: i32) {
        match index {
            0 => {
                self.challenge_timer_index =
                    (self.challenge_timer_index as i32 + delta).clamp(0, 5) as usize;
            }
            star @ 1..=3 => {
                let slot = star - 1;
                self.challenge_star_indices[slot] =
                    (self.challenge_star_indices[slot] as i32 + delta).clamp(0, 5) as usize;
            }
            _ => return,
        }
        self.rebuild_challenge_draft();
        self.last_action = "challenge parameters updated".to_owned();
    }

    /// Persists draft challenge parameters into the source scenario.
    pub fn save_challenge_params(&mut self) {
        let Some(path) = self.source_scenario.clone() else {
            self.last_action = "challenge save: no source scenario".to_owned();
            return;
        };
        let Some(draft) = self.challenge_draft.clone() else {
            return;
        };
        let result = (|| {
            let mut bundle =
                bibites_io::load_scenario_bundle(&path).map_err(|error| error.to_string())?;
            bundle.settings_file.challenge = Some(draft);
            bibites_io::storage::update_scenario_settings(&path, &bundle.settings_file)
                .map_err(|error| error.to_string())
        })();
        match result {
            Ok(()) => self.last_action = format!("challenge saved {}", path.display()),
            Err(error) => self.last_action = format!("challenge save failed: {error}"),
        }
    }

    /// Puts a freshly built world in the place of the running one (what loading a scenario or a save does to the app).
    pub(crate) fn adopt_world(&mut self, loaded: LoadedWorld) {
        self.world = loaded.world;
        self.undo.clear();
        self.undo_drag = None;
        self.tail_states = initial_tail_states(&self.world);
        self.selected = None;
        self.selected_egg = None;
        self.selection = None;
        self.follow_selected = false;
        self.multi = None;
        self.selected_tool = None;
        self.tool_panel_open = false;
        self.tool_drag = None;
        self.placer = None;
        self.template_pick = None;
        self.placer_pause = None;
        self.forget_zone_editor();
        self.accumulator = 0.0;
        self.sim_ticks = 0;
        self.fit_bibites();
    }

    /// Starts the local scored challenge (game-default parameters, local only).
    pub fn start_local_challenge(&mut self) {
        use bibites_core::settings::ChallengeParameters;
        // A challenge scenario with a champion picked: the game's own start (`StartChallenge(true)`).
        if let (Some((_, scenario)), Some((champion_name, champion_path))) = (
            self.challenge_scenarios
                .get(self.challenge_scenario_selected)
                .cloned(),
            self.champion_templates.get(self.champion_selected).cloned(),
        ) {
            let start = crate::challenge_run::ChallengeStart {
                scenario,
                champion: Some(crate::challenge_run::Champion {
                    path: champion_path,
                    name: champion_name,
                }),
                as_challenge: true,
            };
            let seed = self.world.seed ^ 0x5EED_C0DE;
            if let Ok((loaded, Some(setup))) =
                LoadedWorld::load_challenge_start(&start, seed, self.world.threads())
            {
                self.adopt_world(loaded);
                self.begin_challenge(setup);
                self.last_action = "challenge started".to_owned();
                return;
            }
        }
        let mut parameters = self
            .challenge_draft
            .clone()
            .or_else(|| self.challenge_params.clone())
            .unwrap_or_else(ChallengeParameters::game_defaults);
        // `ChallengeManager` / `ScenarioSelectorPanel.StartChallenge`: a challenge runs in
        // a *fresh* world built from its scenario (so the `Time` metric starts at 0 and
        // pre-existing "Champion" tags cannot count). Fall back to the running world only
        // when the scenario cannot be loaded.
        if let Some((_, path)) = self
            .challenge_scenarios
            .get(self.challenge_scenario_selected)
            .cloned()
        {
            // The challenge definition (exit condition, scoring, star conditions) is part
            // of the scenario file; the local draft only applies to scenarios without one.
            if let Some(embedded) = bibites_io::load_scenario_bundle(&path)
                .ok()
                .and_then(|bundle| bundle.settings_file.challenge.clone())
            {
                parameters = embedded;
            }
            match LoadedWorld::load(Some(&path), 12_345, 1, self.world.threads()) {
                Ok(loaded) => {
                    self.world = loaded.world;
                    self.undo.clear();
                    self.undo_drag = None;
                    self.tail_states = initial_tail_states(&self.world);
                    self.selected = None;
                    self.selected_egg = None;
                    self.selection = None;
                    self.follow_selected = false;
                    self.multi = None;
                    self.selected_tool = None;
                    self.tool_panel_open = false;
                    self.tool_drag = None;
                    self.placer = None;
                    self.template_pick = None;
                    self.placer_pause = None;
                    self.forget_zone_editor();
                    self.accumulator = 0.0;
                    self.sim_ticks = 0;
                    self.fit_bibites();
                }
                Err(error) => {
                    self.last_action = format!("challenge scenario not loaded: {error}");
                }
            }
        }
        let started = self.world.simulated_time();
        let scenario_name = self
            .challenge_scenarios
            .get(self.challenge_scenario_selected)
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| "Local Challenge".to_owned());
        let champion_name = self
            .champion_templates
            .get(self.champion_selected)
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        let champion_path = self
            .champion_templates
            .get(self.champion_selected)
            .map(|(_, path)| path.display().to_string())
            .unwrap_or_default();
        self.challenge_high = self.challenge.as_ref().map(|session| session.score_info());
        // Insert the champion spawn row, then spawn the champion immediately so
        // the challenge starts with it on the field.
        if let Some((_, champion_path)) =
            self.champion_templates.get(self.champion_selected).cloned()
        {
            parameters.champion.path = champion_path.display().to_string();
            parameters.champion.is_external = true;
            parameters.champion.tagging = bibites_core::settings::Tagging::CustomTagging;
            parameters.champion.tag = "Champion".to_owned();
            // The spawn row is what spawns the champions: `minimum` of them at the spawner's next pass (the game's rows do the
            // same; spawning one more at the camera was this port's own addition).
            if let Err(error) = self.world.add_bibite_spawn(parameters.champion.clone()) {
                self.last_action = format!("champion spawn row rejected: {error}");
            }
        } else if !parameters.champion.path.is_empty() {
            // Scenario-embedded challenge champion row (no picker override).
            if let Err(error) = self.world.add_bibite_spawn(parameters.champion.clone()) {
                self.last_action = format!("champion spawn row rejected: {error}");
            } else {
                self.last_action = "champion spawned".to_owned();
            }
        }
        self.challenge = Some(bibites_core::world::ChallengeSession::new(
            parameters,
            scenario_name,
            "Survive and grow the Champion line (local score)",
            champion_name,
            champion_path,
            started,
        ));
        self.challenge_end_shown = false;
        self.challenge_record = None;
        self.last_action = "challenge started".to_owned();
    }

    /// Advances the challenge session; called once per viewer frame after ticks.
    pub fn update_challenge(&mut self, sim_dt: f32) {
        let Some(session) = self.challenge.as_mut() else {
            return;
        };
        if session.tick(&self.world, sim_dt) {
            let info = session.score_info();
            let high_is_better = session.parameters.high_score_is_better;
            self.challenge_high = Some(info.clone());
            self.challenge_record = match bibites_io::storage::record_challenge_result_over(
                &self.storage,
                &info,
                high_is_better,
                &utc_iso8601(),
                Some(bibites_io::prefs::GamePrefs::global()),
            ) {
                Ok(outcome) => Some(outcome),
                Err(error) => {
                    self.last_action = format!("could not store challenge result: {error}");
                    None
                }
            };
            self.challenge_stars_achievements(&info.challenge_name, info.star_attained);
            self.challenge_end_shown = true;
            // `ChallengeManager.RunChallenge` pauses the game ("ChallengeEnd")
            // before showing the end popup (cs:84-85); `ContinueAsScenario` gives that pause back.
            self.challenge_end_pause = Some(self.paused);
            self.paused = true;
            self.last_action = "challenge ended".to_owned();
        }
    }

    /// Current challenge status line for HUD/tests.
    #[cfg(test)]
    #[must_use]
    pub fn challenge_status(&self) -> Option<(u32, u8, f64, bool)> {
        let session = self.challenge.as_ref()?;
        Some((
            session.stars as u32,
            session.stars,
            session.elapsed_s,
            session.state == bibites_core::world::ChallengeState::Ended,
        ))
    }

    /// Hotkey action names in display order (prefs default keys).
    #[must_use]
    pub fn hotkey_actions() -> [&'static str; 8] {
        [
            "pause",
            "step",
            "fit",
            "fit_bibites",
            "reset_view",
            "toggle_grid",
            "toggle_pheromones",
            "screenshot",
        ]
    }

    /// Assigns a captured key string to a hotkey action (UserPreferences).
    pub fn assign_hotkey(&mut self, index: usize, key: &str) {
        let actions = Self::hotkey_actions();
        let Some(action) = actions.get(index) else {
            return;
        };
        self.prefs
            .hotkeys
            .insert((*action).to_owned(), key.to_owned());
        self.hotkey_listening = None;
        if let Err(error) = bibites_io::storage::save_user_preferences(&self.storage, &self.prefs) {
            self.last_action = format!("hotkey save failed: {error}");
        } else {
            self.last_action = format!("hotkey {action} = {key}");
        }
    }

    /// Resets hotkeys to the game defaults (UserPreferences).
    pub fn reset_hotkeys(&mut self) {
        self.prefs.hotkeys = bibites_io::storage::default_hotkeys();
        if let Err(error) = bibites_io::storage::save_user_preferences(&self.storage, &self.prefs) {
            self.last_action = format!("hotkey reset failed: {error}");
        } else {
            self.last_action = "hotkeys reset".to_owned();
        }
    }

    /// Renames the selected local Workshop item to the draft name.
    pub fn rename_workshop_selected(&mut self) {
        let Some((_name, path, _kind)) = self.workshop.get(self.workshop_selected).cloned() else {
            self.last_action = "workshop rename: no selection".to_owned();
            return;
        };
        let name = self.workshop_name_draft.trim().to_owned();
        if name.is_empty() {
            self.last_action = "workshop rename: empty name".to_owned();
            return;
        }
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        match browser.rename_workshop(&path, &name) {
            Ok(_) => {
                self.refresh_workshop();
                self.last_action = format!("renamed workshop item to {name}");
            }
            Err(error) => self.last_action = format!("workshop rename failed: {error}"),
        }
    }

    /// Refreshes the local Workshop browser entries.
    pub fn refresh_workshop(&mut self) {
        self.workshop.clear();
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("workshop layout failed: {error}");
            return;
        }
        match bibites_io::storage::list_workshop_entries(&self.storage) {
            Ok(entries) => {
                self.workshop = entries
                    .into_iter()
                    .map(|entry| (entry.name, entry.path, entry.kind))
                    .collect();
                self.workshop_selected = self
                    .workshop_selected
                    .min(self.workshop.len().saturating_sub(1));
                self.last_action = format!("{} workshop item(s)", self.workshop.len());
            }
            Err(error) => self.last_action = format!("workshop list failed: {error}"),
        }
    }

    /// Exports the selected Workshop entry into `target/workshop-export/`.
    pub fn export_workshop_selected(&mut self) {
        let Some((name, path, _kind)) = self.workshop.get(self.workshop_selected).cloned() else {
            self.last_action = "workshop export: no selection".to_owned();
            return;
        };
        let dest_dir = Path::new("target").join("workshop-export");
        if let Err(error) = std::fs::create_dir_all(&dest_dir) {
            self.last_action = format!("export failed: {error}");
            return;
        }
        let dest = dest_dir.join(&name);
        match bibites_io::storage::export_workshop_item(&path, &dest) {
            Ok(()) => self.last_action = format!("exported {}", dest.display()),
            Err(error) => self.last_action = format!("export failed: {error}"),
        }
    }

    /// Deletes the selected Workshop entry.
    pub fn delete_workshop_selected(&mut self) {
        let Some((name, path, _kind)) = self.workshop.get(self.workshop_selected).cloned() else {
            self.last_action = "workshop delete: no selection".to_owned();
            return;
        };
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        match browser.delete_workshop(&path) {
            Ok(_rows) => {
                self.refresh_workshop();
                self.last_action = format!("deleted workshop item {name}");
            }
            Err(error) => self.last_action = format!("delete failed: {error}"),
        }
    }

    /// Applies viewer preferences to live scene state.
    pub fn apply_user_preferences(&mut self) {
        self.scene_options.grid = self.prefs.show_grid;
        self.scene_options.pheromones = self.prefs.show_pheromones;
        if let Err(error) = bibites_io::storage::save_user_preferences(&self.storage, &self.prefs) {
            self.last_action = format!("prefs save failed: {error}");
        } else {
            self.last_action = "preferences applied".to_owned();
        }
    }

    /// Maps a captured settings control to a viewer preference.
    pub fn set_pref_by_key(&mut self, key: &str, value: crate::ui::ControlValue) -> bool {
        use crate::ui::ControlValue;
        let flag = match value {
            ControlValue::Flag(flag) => Some(flag),
            ControlValue::Choice(choice) => Some(choice != 0),
            _ => None,
        };
        let number = match value {
            ControlValue::Float(float) => Some(float),
            ControlValue::Integer(int) => Some(int as f32),
            ControlValue::Choice(choice) => Some(choice as f32),
            _ => None,
        };
        let applied = if key.contains("fullscreen") {
            if let Some(flag) = flag {
                self.prefs.fullscreen = flag;
            }
            true
        } else if key.contains("resolution") || key.contains("screen size") {
            if let Some(choice) = number {
                let presets = [
                    (1280, 720),
                    (1600, 900),
                    (1920, 1080),
                    (2560, 1440),
                    (3840, 2160),
                ];
                let (width, height) = presets[(choice as usize).min(presets.len() - 1)];
                self.prefs.resolution_width = width;
                self.prefs.resolution_height = height;
            }
            true
        } else if key.contains("ui scale") || key.contains("uiscale") {
            if let Some(number) = number {
                self.prefs.ui_scale = number.clamp(0.5, 3.0);
            }
            true
        } else if key.contains("pheromone") && !key.contains("production") {
            if let Some(flag) = flag {
                self.prefs.show_pheromones = flag;
                self.scene_options.pheromones = flag;
            } else if let Some(number) = number {
                self.prefs.pheromone_opacity = number.clamp(0.0, 1.0);
            }
            true
        } else if key.contains("background") {
            self.prefs.background_mode = format!("{value:?}");
            true
        } else if key.contains("grid") {
            if let Some(flag) = flag {
                self.prefs.show_grid = flag;
                self.scene_options.grid = flag;
            }
            true
        } else if key.contains("node name") {
            if let Some(flag) = flag {
                self.prefs.show_node_names = flag;
            }
            true
        } else if key.contains("autosave") && key.contains("period") {
            if let Some(number) = number {
                self.prefs.autosave_period_minutes = number.max(0.0) as u32;
            }
            true
        } else if key.contains("max") && key.contains("save") {
            if let Some(number) = number {
                self.prefs.autosave_max_files = number.max(0.0) as u32;
            }
            true
        } else if key.contains("pause after") {
            if let Some(flag) = flag {
                self.prefs.pause_after_load = flag;
            }
            true
        } else if key.contains("reload after") {
            if let Some(flag) = flag {
                self.prefs.reload_after_autosaves = flag;
            }
            true
        } else if key.contains("minimum fps") || key.contains("min fps") {
            if let Some(number) = number {
                self.prefs.min_fps = number.max(0.0) as u32;
            }
            true
        } else if key.contains("selection") {
            if let Some(flag) = flag {
                self.prefs.selection_outline = flag;
            }
            true
        } else if key.contains("camera") {
            if let Some(number) = number {
                self.prefs.camera_pan_speed = number.max(0.1);
            }
            true
        } else {
            false
        };
        if applied {
            self.last_action = format!("pref {key}");
        }
        applied
    }

    /// `BibiteStatsPanel.EditBibite`: `new BibiteTemplate(body)` (named after its species, or its tag, with its genes and its brain),
    /// then `BibiteTemplateSelectorPanel.OpenForBibiteEditor`: the Library opens and the Bibite Editor on the template over it.
    pub fn open_template_editor_for_selection(&mut self) {
        let Some(id) = self.selected else {
            return;
        };
        let Some(record) = self.world.bibites.get(id) else {
            return;
        };
        let name = record
            .meta
            .species
            .and_then(|species| self.world.species.get(species))
            .map(|species| species.name())
            .or_else(|| record.meta.species_tag.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| crate::template_editor::DEFAULT_NAME.to_owned());
        let model = self.make_template_editor(
            record.genome.genes,
            name,
            String::new(),
            record.brain.clone(),
        );
        self.open_library_for_editor(model);
    }

    /// `SpeciesPanel.EditBibite`: `new BibiteTemplate(selectedSpecies.template)` (named after the species, with its genes and its
    /// brain) in the Bibite Editor over the Library.
    pub fn species_edit(&mut self) {
        let Some(id) = self.species_info else {
            return;
        };
        let Some(record) = self.world.species.get(id) else {
            return;
        };
        let model = self.make_template_editor(
            record.template.genome.genes,
            record.name(),
            String::new(),
            record.template.brain.clone(),
        );
        self.open_library_for_editor(model);
    }

    /// A model for the Bibite Editor on a template's parts, with the player's template folder behind its name check.
    #[must_use]
    pub fn make_template_editor(
        &self,
        genes: [f32; bibites_core::genome::N_GENES],
        name: String,
        description: String,
        brain: Brain,
    ) -> crate::template_editor::TemplateEditor {
        let folder = self.storage.templates_dir();
        let official = crate::template_editor::official_names(&folder);
        crate::template_editor::TemplateEditor::from_parts(
            genes,
            name,
            description,
            brain,
            std::collections::BTreeMap::new(),
            official,
            move |name| folder.join(format!("{name}.bb8template")).is_file(),
        )
    }

    /// `BibiteTemplateSelectorPanel.OpenForBibiteEditor(template)`: the Library opens (it pauses the game while it is open) and the
    /// editor opens on the template over it, with "Save and submit" (`AfterEditorSubmit`).
    pub fn open_library_for_editor(&mut self, model: crate::template_editor::TemplateEditor) {
        self.sync_escape_stack();
        self.panels.open_once(crate::ui::PanelKind::Library);
        self.open_template_editor(model, true);
    }

    /// The Library's buttons `EditSelectedBibite` (the selected template or saved bibite, `path`) and `OpenEditorForNewBibite`
    /// (`path` is `None`: `EditTemplate(null)`). `submit` is whether the editor has "Save and submit".
    pub fn open_editor_from_library(&mut self, path: Option<&Path>, submit: bool) {
        let folder = self.storage.templates_dir();
        let official = crate::template_editor::official_names(&folder);
        let exists = move |name: &str| folder.join(format!("{name}.bb8template")).is_file();
        let model = match path {
            Some(path) => {
                match crate::template_editor::TemplateEditor::from_file(path, official, exists) {
                    Ok(model) => model,
                    Err(error) => {
                        self.last_action = format!("could not read {}: {error}", path.display());
                        return;
                    }
                }
            }
            None => crate::template_editor::TemplateEditor::new_empty(
                crate::template_editor::blank_brain(),
                official,
                exists,
            ),
        };
        self.open_template_editor(model, submit);
    }

    /// `BibiteEditorPanel.EditTemplate`: the editor shows over everything, on its Genes tab. `submit` is whether it has the
    /// "Save and submit" button (`actionOnSubmit != null`).
    pub fn open_template_editor(
        &mut self,
        model: crate::template_editor::TemplateEditor,
        submit: bool,
    ) {
        self.value_edit = None;
        self.library_refill = None;
        // `BibiteBrainEditor.FillEditor`: the brain editor takes the template's nodes, connections and kept positions, and sizes its
        // canvas by the window.
        let mut session = crate::template_editor_ui::EditorSession::for_screen(
            model,
            [self.camera.screen.x, self.camera.screen.y],
        );
        session.submit = submit;
        self.bibite_editor = Some(session);
        // The target's and the inspector's Escape entries come first, so the editor is the newest (`UINavigationManager`).
        self.sync_escape_stack();
        self.panels.open_once(crate::ui::PanelKind::BibiteEditor);
        self.last_action = "Bibite Editor opened".to_owned();
    }

    /// `BibiteEditorPanel.ClosePanel`: the Library under it fills its lists again (`AfterEditorClose`).
    pub fn close_template_editor(&mut self) {
        self.bibite_editor = None;
        self.value_edit = None;
        self.panels.close(crate::ui::PanelKind::BibiteEditor);
        self.library_refill = Some(None);
    }

    /// A control of the Bibite Editor was clicked.
    pub fn apply_editor_action(&mut self, action: crate::template_editor_ui::EditorAction) {
        use crate::template_editor_ui::{EditorAction, VISIBLE_ROWS, max_scroll_rows};
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        match action {
            EditorAction::Tab(tab) => {
                session.view.tab = tab;
                session.view.focus = None;
            }
            EditorAction::Save => self.editor_save(false),
            EditorAction::Submit => self.editor_save(true),
            EditorAction::Back => self.close_template_editor(),
            // `BibiteEditorPreview.ToggleOpenPreview`.
            EditorAction::Info => {
                session.view.info_open = !session.view.info_open;
                session.view.focus = None;
            }
            // `SpriteGenerator.SaveSpriteOfPreview` asks for a file with the system's save dialog and builds the picture from the
            // previewer's sprites: neither is available here.
            EditorAction::SaveSprite => self.editor_save_sprite(),
            // A slider follows the cursor while it is held (`editor_gene_slide`).
            EditorAction::GeneSlide(..) => {}
            EditorAction::GeneReset(gene) => {
                let gene = usize::from(gene).min(bibites_core::genome::N_GENES - 1);
                session.model.reset_gene(gene);
            }
            EditorAction::Focus(field) => {
                session.view.focus = Some(field);
                session.view.idle = 0.0;
                // The keyboard is the field's now: the Brain tab's label and filter fields let go of it.
                session.view.brain.label_focus = false;
                session.view.brain.filter_focus = false;
            }
            EditorAction::Page(up) => {
                let rows = &mut session.view.scroll_rows;
                *rows = if up {
                    rows.saturating_sub(VISIBLE_ROWS)
                } else {
                    (*rows + VISIBLE_ROWS).min(max_scroll_rows())
                };
            }
            EditorAction::Brain(action) => self.editor_brain_action(action),
        }
    }

    /// `SaveSpriteOfBibite`: the previewer's sprites on one sheet (see `sprite_export.rs`), as `bibite_<time>.png` in the data folder (the game asks with the
    /// system's save dialog).
    fn editor_save_sprite(&mut self) {
        let Some(session) = self.bibite_editor.as_ref() else {
            return;
        };
        let Some(assets) = self.assets.as_ref() else {
            if let Some(session) = self.bibite_editor.as_mut() {
                session.view.status = "The sprites of the bibite are not available".to_owned();
            }
            return;
        };
        let genome = session.model.genome();
        let size = crate::preview::editor_size(&genome, self.procedural_size);
        let numbers = crate::preview::scale_of(
            assets,
            &genome,
            size,
            &crate::preview::EDITOR,
            crate::preview::ProceduralSize::Both,
        );
        let Some(bytes) = crate::sprite_export::png(
            assets,
            &genome,
            numbers.size_index,
            crate::sprite_export::PIXEL_RATIO,
        ) else {
            if let Some(session) = self.bibite_editor.as_mut() {
                session.view.status = "The sprites of the bibite are not available".to_owned();
            }
            return;
        };
        let path = self.storage.root.join(format!(
            "bibite_{}.png",
            crate::menu::file_stamp(std::time::SystemTime::now())
        ));
        let status = match std::fs::write(&path, bytes) {
            Ok(()) => format!("Saved {}", path.display()),
            Err(error) => format!("System.IO: {error}"),
        };
        self.last_action.clone_from(&status);
        if let Some(session) = self.bibite_editor.as_mut() {
            session.view.status = status;
        }
    }

    /// `SaveAndContinue` / `SaveAndSubmit`: the template goes to the templates folder; a submit closes the editor.
    fn editor_save(&mut self, close: bool) {
        let folder = self.storage.templates_dir();
        let pretty = self.format_bibite_json;
        // The buttons work while the name and the brain are valid (`UpdateValidity`).
        if !self
            .bibite_editor
            .as_ref()
            .is_some_and(crate::template_editor_ui::EditorSession::can_save)
        {
            return;
        }
        // `SaveTemplate`: `brainEditor.PrepareForTemplateSave()` first, then the template takes its nodes, connections and positions.
        if let Err(error) = self.editor_brain_into_template() {
            self.last_action = format!("could not save the template: {error}");
            if let Some(session) = self.bibite_editor.as_mut() {
                session.view.status = format!("Could not save: {error}");
            }
            return;
        }
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        // `anyChange || brainEditor.anyChange` (the brain's was handed to the model above).
        let changed = session.model.any_change;
        match session.model.save(&folder, pretty) {
            Ok((path, _source)) => {
                session.view.status = format!("Saved {}", path.display());
                self.last_action = format!("saved {}", path.display());
                if changed {
                    self.editor_saved_achievements();
                }
                let Some(session) = self.bibite_editor.as_mut() else {
                    return;
                };
                if close && session.submit {
                    // `submitAction(SaveTemplate())` is `AfterEditorSubmit`: the Library fills its lists again and selects the
                    // template that was saved; `ClosePanel` then finds no close listener left.
                    let name = session.model.name().to_owned();
                    self.close_template_editor();
                    self.library_refill = Some(Some(name));
                }
            }
            Err(error) => {
                session.view.status = format!("Could not save: {error}");
                self.last_action = format!("could not save the template: {error}");
            }
        }
    }

    /// The picture of the editor's template: its procedural bibite, `size` canvas units across, rendered at `pixels_per_unit` screen
    /// pixels per unit; `None` without the game's sprites.
    #[must_use]
    pub fn editor_picture(
        &self,
        size: [f32; 2],
        pixels_per_unit: f32,
    ) -> Option<std::sync::Arc<crate::ui::UiTexture>> {
        let assets = self.assets.as_ref()?;
        let session = self.bibite_editor.as_ref()?;
        let genome = session.model.genome();
        // `ProceduralGenePreviewer.UpdatePreview`: its own size, and the sprite tier is always the one closest to it.
        let request = crate::preview::PreviewRequest {
            genome: &genome,
            size: Some(crate::preview::editor_size(&genome, self.procedural_size)),
            style: crate::preview::EDITOR,
            procedural: crate::preview::ProceduralSize::Both,
            picture: size,
            pixels_per_unit,
        };
        self.previews.get(assets, &request)
    }

    /// A gene slider of the editor was pressed on its track (`gene`, the track's ends in reference px).
    pub fn editor_gene_press(&mut self, gene: u8, track: (f32, f32), cursor_x: f32) {
        if let Some(session) = self.bibite_editor.as_mut() {
            session.view.drag = Some((gene, track.0 as u16, track.1 as u16));
            session.view.focus = None;
        }
        self.editor_gene_slide(cursor_x);
    }

    /// The held slider follows the cursor (`Slider.UpdateDrag`).
    pub fn editor_gene_slide(&mut self, cursor_x: f32) {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        let Some((gene, x0, x1)) = session.view.drag else {
            return;
        };
        let gene = usize::from(gene).min(bibites_core::genome::N_GENES - 1);
        let value = crate::template_editor_ui::value_at(
            gene,
            f32::from(x0),
            f32::from(x1),
            cursor_x / scale,
        );
        session.model.set_gene(gene, value);
    }

    /// Whether a gene slider of the editor is held.
    #[must_use]
    pub fn editor_gene_dragging(&self) -> bool {
        self.bibite_editor
            .as_ref()
            .is_some_and(|session| session.view.drag.is_some())
    }

    /// The held slider was let go.
    pub fn editor_gene_release(&mut self) {
        if let Some(session) = self.bibite_editor.as_mut() {
            session.view.drag = None;
        }
    }

    /// The mouse wheel over the editor scrolls the genes list a row a notch (up is positive); over the Brain tab it zooms the canvas
    /// and scrolls its lists (`cursor` in window px).
    pub fn editor_wheel(&mut self, cursor: Vec2, notches: f32) {
        use crate::template_editor_ui::{Tab, max_scroll_rows};
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        if session.view.tab == Tab::Brain {
            self.editor_brain_wheel(cursor, notches);
            return;
        }
        if session.view.tab != Tab::Genes || notches == 0.0 {
            return;
        }
        let rows = &mut session.view.scroll_rows;
        *rows = if notches > 0.0 {
            rows.saturating_sub(1)
        } else {
            (*rows + 1).min(max_scroll_rows())
        };
    }

    /// Typing into the editor's focused text field: characters and Backspace edit it, Ctrl + V pastes, Enter leaves the name field
    /// and breaks a line in the description.
    fn edit_editor_text(&mut self, input: &FrameInput) {
        use crate::template_editor_ui::{TextField, type_into};
        // The Brain tab's keys and clock, and what is typed into its label and filter fields.
        self.editor_brain_frame(input);
        if self.editor_brain_type(input) {
            return;
        }
        let keys = self.edit_keys(input);
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        session.view.idle += input.dt;
        // With nothing focused the typed characters are left to the others (and dropped at the end of the frame).
        let Some(field) = session.view.focus else {
            return;
        };
        let typed = std::mem::take(&mut self.typed);
        let pasted = if input.paste_tag {
            self.clipboard_in.take().unwrap_or_default()
        } else {
            String::new()
        };
        let folder = self.storage.templates_dir();
        let exists = move |name: &str| folder.join(format!("{name}.bb8template")).is_file();
        let (model, view) = (&mut session.model, &mut session.view);
        let mut text = match field {
            TextField::Name => model.name().to_owned(),
            TextField::Description => model.description.clone(),
        };
        let before = text.clone();
        let owner = if field == TextField::Name { 4 } else { 5 };
        if self.edit_caret_owner != owner {
            self.edit_caret_owner = owner;
            self.edit_caret = crate::text_field::Caret::at_end(&text);
        }
        self.edit_caret.clamp(&text);
        // `type_into` decides which characters the field takes; the taken one goes in at the caret.
        let put = |text: &mut String, caret: &mut crate::text_field::Caret, character: char| {
            let mut probe = text.clone();
            type_into(&mut probe, field, character);
            if probe.chars().count() > text.chars().count()
                && let Some(taken) = probe.chars().last()
            {
                if taken == '\n' {
                    caret.insert_newline(text);
                } else {
                    caret.insert(text, &taken.to_string());
                }
            }
        };
        for character in typed.chars().chain(pasted.chars()) {
            put(&mut text, &mut self.edit_caret, character);
        }
        crate::text_field::edit(&mut text, &mut self.edit_caret, "", usize::MAX, keys);
        if input.enter {
            match field {
                TextField::Name => view.focus = None,
                TextField::Description => put(&mut text, &mut self.edit_caret, '\n'),
            }
        }
        if text != before {
            view.idle = 0.0;
            match field {
                TextField::Name => model.set_name(text, exists),
                TextField::Description => {
                    model.description = text;
                    model.any_change = true;
                }
            }
        }
    }

    /// Opens the genome editor on the selected bibite (or a starter genome).
    pub fn open_gene_editor(&mut self) {
        let genome = self
            .selected
            .and_then(|id| self.world.bibites.get(id))
            .map(|record| record.genome.clone())
            .unwrap_or_else(Genome::starter);
        self.editor_genome = Some(genome);
        self.editor_gene = 0;
        self.panels.open(crate::ui::PanelKind::GeneEditor);
        self.last_action = "genome editor opened".to_owned();
    }

    /// Opens the brain editor on the selected bibite (or a starter brain).
    pub fn open_brain_editor(&mut self) {
        let brain = self
            .selected
            .and_then(|id| self.world.bibites.get(id))
            .map(|record| record.brain.clone())
            .unwrap_or_else(Brain::starter);
        self.editor_node = 0;
        self.editor_prev_node = 0;
        self.editor_validation.clear();
        self.editor_brain = Some(brain);
        self.panels.open(crate::ui::PanelKind::BrainEditor);
        self.last_action = "brain editor opened".to_owned();
    }

    /// Rows `(name, value)` for the genome editor list.
    #[must_use]
    pub fn gene_editor_rows(&self) -> Vec<(String, f32)> {
        let Some(genome) = &self.editor_genome else {
            return Vec::new();
        };
        bibites_core::genome::ALL_GENES
            .iter()
            .enumerate()
            .map(|(index, gene)| (gene.def().display_name.to_owned(), genome.values()[index]))
            .collect()
    }

    fn adjust_editor_gene(&mut self, delta: i32) {
        let Some(genome) = self.editor_genome.as_mut() else {
            return;
        };
        let genes = bibites_core::genome::ALL_GENES;
        let index = self.editor_gene.min(genes.len() - 1);
        let gene = genes[index];
        let def = gene.def();
        let step = (def.max - def.min) * 0.01 * f32::from(delta as i16);
        let value = (genome.values()[index] + step).clamp(def.min, def.max);
        genome.set_gene(gene, value);
        self.last_action = format!("gene {} = {value:.3}", def.display_name);
    }

    fn editor_randomize_genome(&mut self) {
        if let Some(genome) = self.editor_genome.as_mut() {
            let mut rng = bibites_core::rng::Rng::from_seed(0x5EED_0001);
            genome.randomize_in_place(&mut rng);
            self.last_action = "genome randomized".to_owned();
        }
    }

    fn editor_mutate_gene(&mut self) {
        let Some(genome) = self.editor_genome.as_mut() else {
            return;
        };
        let genes = bibites_core::genome::ALL_GENES;
        let index = self.editor_gene.min(genes.len() - 1);
        let gene = genes[index];
        let mut rng = bibites_core::rng::Rng::from_seed(0x5EED_0002);
        let factor = bibites_core::genome::MutationFactor::default();
        let value = genome.mutate_gene(gene, &mut rng, &self.world.settings, &factor);
        self.last_action = format!("gene {} mutated -> {value:.3}", gene.def().display_name);
    }

    fn editor_add_node(&mut self) {
        if let Some(brain) = self.editor_brain.as_mut()
            && let Some(index) = brain.add_hidden_node(bibites_core::brain::NodeType::Sigmoid, None)
        {
            self.editor_node = index;
            self.last_action = format!("brain node added {index}");
        }
    }

    fn editor_remove_node(&mut self) {
        if let Some(brain) = self.editor_brain.as_mut()
            && brain.remove_hidden_node(self.editor_node)
        {
            // Indices shift after a removal; restart the selection.
            self.editor_node = 0;
            self.editor_prev_node = 0;
            self.last_action = "brain node removed".to_owned();
        }
    }

    fn editor_add_synapse(&mut self) {
        let Some(brain) = self.editor_brain.as_mut() else {
            return;
        };
        // Connect the previously selected node to the selected one (the game
        // adds a synapse from a node's panel to another clicked node).
        let (from, to) = (self.editor_prev_node, self.editor_node);
        if from == to {
            self.last_action = "select two different nodes first".to_owned();
            return;
        }
        match brain.add_synapse_connection(from, to, 0.5, true) {
            Some(index) => self.last_action = format!("synapse {from}->{to} added ({index})"),
            None => self.last_action = format!("cannot connect {from}->{to}"),
        }
    }

    /// Toggles the favourite flag of the species of the panel.
    fn species_toggle_favorite(&mut self) {
        self.species_set_favorite();
    }

    /// `SpeciesInfoPanel.SelectRandomOfSpecies`: closes the lineage panel and
    /// selects a random living member (needs at least one).
    fn species_select_random_member(&mut self) {
        let Some(entry) = self.species_info_entry() else {
            return;
        };
        let species = entry.id;
        let members: Vec<BibiteId> = self
            .world
            .bibites
            .iter()
            .filter(|(_, record)| !record.body.dead && record.meta.species == Some(species))
            .map(|(id, _)| id)
            .collect();
        if members.is_empty() {
            self.last_action = "species has no living members".to_owned();
            return;
        }
        let pick = members[(self.next_ui_random() % members.len() as u64) as usize];
        self.panels.close(crate::ui::PanelKind::Lineage);
        self.select_bibite(pick);
    }

    /// Edits the connection from the previously selected node to the selected
    /// one (`ConnectionEditPanel`: weight, enabled toggle, remove).
    fn editor_edit_synapse(&mut self, edit: SynapseEdit) {
        let (from, to) = (self.editor_prev_node, self.editor_node);
        let Some(brain) = self.editor_brain.as_mut() else {
            return;
        };
        let found = brain
            .graph_view()
            .synapses
            .into_iter()
            .find(|synapse| synapse.node_in == from && synapse.node_out == to);
        let Some(synapse) = found else {
            self.last_action = format!("no connection {from}->{to}");
            return;
        };
        match edit {
            SynapseEdit::Weight(delta) => {
                let weight = (synapse.weight + delta).clamp(-5.0, 5.0);
                if brain.set_synapse_weight(synapse.index, weight) {
                    self.last_action = format!("connection {from}->{to} weight {weight:.2}");
                }
            }
            SynapseEdit::Toggle => {
                if brain.set_synapse_enabled(synapse.index, !synapse.enabled) {
                    self.last_action = format!(
                        "connection {from}->{to} {}",
                        if synapse.enabled {
                            "disabled"
                        } else {
                            "enabled"
                        }
                    );
                }
            }
            SynapseEdit::Remove => {
                if brain.remove_synapse_at(synapse.index) {
                    self.last_action = format!("connection {from}->{to} removed");
                }
            }
        }
    }

    /// Cycles the selected hidden node through the activation functions
    /// (`NodeEditPanel` function dropdown).
    fn editor_cycle_node_type(&mut self) {
        let Some(brain) = self.editor_brain.as_mut() else {
            return;
        };
        let Some(current) = brain.node_type(self.editor_node) else {
            return;
        };
        let mut next = current as u8;
        loop {
            next = if next >= 13 { 1 } else { next + 1 };
            if let Some(kind) = bibites_core::brain::NodeType::from_u8(next) {
                if brain.set_hidden_node_type(self.editor_node, kind) {
                    self.last_action = format!("node {} -> {}", self.editor_node, kind.name());
                } else {
                    self.last_action = "only hidden nodes can change function".to_owned();
                }
                break;
            }
        }
    }

    /// Adjusts the selected node's bias by +/-0.25 within the editor's bounds
    /// (`NodeEditPanel`: Inhibitory 0.0001..10, SoftLatch 0.0001..1000,
    /// everything else -5..5).
    fn editor_adjust_bias(&mut self, direction: f32) {
        use bibites_core::brain::NodeType;
        let Some(brain) = self.editor_brain.as_mut() else {
            return;
        };
        let (Some(kind), Some(records)) = (
            brain.node_type(self.editor_node),
            Some(brain.to_node_records()),
        ) else {
            return;
        };
        let Some(record) = records.get(self.editor_node) else {
            return;
        };
        let (low, high) = match kind {
            NodeType::Inhibitory => (0.0001, 10.0),
            NodeType::SoftLatch => (0.0001, 1000.0),
            _ => (-5.0, 5.0),
        };
        let bias = (record.base_activation + 0.25 * direction).clamp(low, high);
        if brain.set_node_bias_at(self.editor_node, bias) {
            self.last_action = format!("node {} bias {bias:.2}", self.editor_node);
        }
    }

    fn editor_validate_brain(&mut self) {
        if let Some(brain) = &self.editor_brain {
            let validation = brain.validate_editor();
            self.editor_validation = if validation.errors.is_empty() {
                format!("valid ({} floating)", validation.floating_hidden.len())
            } else {
                validation.errors.join("; ")
            };
            self.last_action = self.editor_validation.clone();
        }
    }

    fn editor_save_template(&mut self) {
        let Some(brain) = self.editor_brain.clone() else {
            return;
        };
        let genome = self.editor_genome.clone().unwrap_or_else(Genome::starter);
        let mut loaded = bibites_io::LoadedGenome::starter_template("viewer-editor");
        loaded.genome = genome;
        loaded.brain = brain;
        for (innovation, (x, y)) in &self.editor_anchors {
            loaded.template.set_node_anchor(*innovation, *x, *y);
        }
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("template save failed: {error}");
            return;
        }
        let path = self
            .storage
            .templates_dir()
            .join("viewer-editor.bb8template");
        let result = loaded
            .to_json()
            .map_err(|error| error.to_string())
            .and_then(|json| std::fs::write(&path, json).map_err(|error| error.to_string()));
        match result {
            Ok(()) => self.last_action = format!("template saved {}", path.display()),
            Err(error) => self.last_action = format!("template save failed: {error}"),
        }
    }

    fn editor_load_template(&mut self) {
        let path = self
            .storage
            .templates_dir()
            .join("viewer-editor.bb8template");
        match bibites_io::load_template(&path) {
            Ok(loaded) => {
                self.editor_genome = Some(loaded.genome);
                self.editor_brain = Some(loaded.brain);
                self.editor_anchors = loaded
                    .template
                    .node_anchors
                    .iter()
                    .map(|(innovation, anchor)| {
                        let (x, y) = anchor.position();
                        (*innovation, (x, y))
                    })
                    .collect();
                self.last_action = format!("template loaded {}", path.display());
            }
            Err(error) => self.last_action = format!("template load failed: {error}"),
        }
    }

    /// Anchors the selected brain node at a deterministic editor position.
    pub fn editor_anchor_node(&mut self) {
        let Some(brain) = &self.editor_brain else {
            return;
        };
        let graph = brain.graph_view();
        let Some(node) = graph.nodes.get(self.editor_node) else {
            return;
        };
        let innovation = node.innovation;
        let x = 30.0 + (self.editor_node % 14) as f32 * 55.0;
        let y = 60.0 + (self.editor_node / 14) as f32 * 44.0;
        self.editor_anchors.insert(innovation, (x, y));
        self.last_action = format!("anchored node {innovation}");
    }

    /// Opens the scenario editor with a working copy of the settings.
    pub fn open_scenario_editor(&mut self) {
        self.editor_settings = Some(self.world.settings.clone());
        self.editor_dirty = false;
        self.panels.open(crate::ui::PanelKind::ScenarioEditor);
        self.last_action = "scenario editor opened".to_owned();
    }

    /// Edits one setting key in the editor working copy.
    pub fn editor_set(&mut self, key: &str, value: bibites_core::settings::SettingValue) -> bool {
        let Some(settings) = self.editor_settings.as_mut() else {
            return false;
        };
        let applied = settings
            .independents
            .set_by_key(key, value)
            .or_else(|| settings.scenario.set_by_key(key, value));
        self.editor_dirty = applied.is_some();
        applied.is_some()
    }

    /// Applies the working copy; structural changes are staged until Save.
    pub fn apply_editor_settings(&mut self) {
        let Some(settings) = self.editor_settings.clone() else {
            return;
        };
        match self.world.apply_settings(settings) {
            Ok(()) => {
                self.editor_dirty = false;
                self.last_action = "editor settings applied".to_owned();
            }
            Err(error) => {
                self.last_action = format!("structural settings staged: {error}");
            }
        }
    }

    /// Persists the edited settings into the source scenario (in place).
    pub fn save_editor_scenario(&mut self) {
        let Some(path) = self.source_scenario.clone() else {
            self.last_action = "editor save: no source scenario".to_owned();
            return;
        };
        let Some(settings) = self.editor_settings.clone() else {
            return;
        };
        let result = (|| {
            let mut bundle =
                bibites_io::load_scenario_bundle(&path).map_err(|error| error.to_string())?;
            bundle.settings_file.scenario = settings.scenario.clone();
            bundle.settings_file.recommended = Some(settings.independents.clone());
            bundle.settings_file.materials = settings.materials;
            bibites_io::storage::update_scenario_settings(&path, &bundle.settings_file)
                .map_err(|error| error.to_string())
        })();
        match result {
            Ok(()) => {
                self.editor_dirty = false;
                self.last_action = format!("scenario saved {}", path.display());
            }
            Err(error) => self.last_action = format!("editor save failed: {error}"),
        }
    }

    /// Adds a default-ish zone to the world (scenario editor).
    pub fn editor_add_zone(&mut self) {
        let zone = bibites_core::settings::ZoneSettings {
            fertility: 1.0,
            biomass_density: 1.0,
            ..Default::default()
        };
        match self.world.add_zone(zone) {
            Ok(id) => {
                self.editor_dirty = true;
                self.last_action = format!("zone added {id}");
            }
            Err(error) => self.last_action = format!("add zone failed: {error}"),
        }
    }

    /// Removes the last zone (scenario editor); ids become stale afterwards.
    pub fn editor_remove_zone(&mut self) {
        let Some(zone) = self.world.zones.zones.last() else {
            return;
        };
        let id = zone.id;
        match self.world.remove_zone(id) {
            Ok(removed) => {
                self.editor_dirty = true;
                self.last_action = format!("zone removed ({removed} pellets cleared)");
            }
            Err(error) => self.last_action = format!("remove zone failed: {error}"),
        }
    }

    /// Applies fertility/biomass to a zone by list index (re-read after edits).
    #[cfg(test)] // The live zone editor dispatches its fields through ZoneEdit actions.
    pub fn editor_apply_zone(&mut self, index: usize, fertility: f32, density: f32) -> bool {
        let Some(zone) = self.world.zones.zones.get(index) else {
            return false;
        };
        let id = zone.id;
        let mut config = zone.config.0.clone();
        config.fertility = fertility.clamp(0.001, 100.0);
        config.biomass_density = density.clamp(0.001, 100.0);
        match self.world.apply_zone_settings(id, config) {
            Ok(()) => {
                self.editor_dirty = true;
                self.last_action = format!("zone {id} updated");
                true
            }
            Err(error) => {
                self.last_action = format!("zone update failed: {error}");
                false
            }
        }
    }

    /// Rebuilds the lineage tree snapshot used by the graph panel.
    pub fn refresh_lineage(&mut self) {
        // The members are counted again first: the registry keeps its counts at the tick boundary, and a world that was
        // just loaded (or is paused) has not had one, so every species would say it has none.
        self.world.reconcile_species_counts();
        self.lineage = Some(self.world.species.lineage_tree());
        self.lineage_species = self.world.species.species_list();
        self.species_selected = self
            .species_selected
            .min(self.lineage_species.len().saturating_sub(1));
        self.lineage_selected = None;
        // `LineageTreePanel.BuildTree`: the tree is laid out afresh and fits the view (or the mesh is made again).
        self.rebuild_lineage_view();
        self.last_action = "lineage refreshed".to_owned();
    }

    /// Selects a species list row and mirrors it into the lineage graph.
    pub fn select_species(&mut self, index: usize) {
        if index >= self.lineage_species.len() {
            return;
        }
        let id = self.lineage_species[index].id;
        self.select_species_info(Some(id));
        self.species_selected = index;
        self.last_action = format!("species {}", self.lineage_species[index].name);
    }

    /// Selected species entry, when available.
    #[cfg(test)]
    #[must_use]
    pub fn selected_species_entry(&self) -> Option<&bibites_core::species::SpeciesListEntry> {
        self.lineage_species.get(self.species_selected)
    }

    /// Selected lineage record (`species`, parents/children counts).
    #[cfg(test)]
    #[must_use]
    pub fn selected_lineage(&self) -> Option<bibites_core::species::LineageSelection> {
        let tree = self.lineage.as_ref()?;
        let index = self.lineage_selected?;
        let id = tree.nodes.get(index)?.id;
        self.world.species.selected_lineage(id)
    }

    /// Refreshes the cached save/load browser rows.
    pub fn refresh_save_entries(&mut self) {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        // The fallback browser shows the metadata of its first rows only; a folder of a thousand autosaves must not be opened zip by zip on
        // every refresh (a freeze of seconds on F5, on Load Game and after a delete).
        match browser.refresh_save_entries_head(self.include_autosaves, SAVE_BROWSER_ROWS) {
            Ok(rows) => {
                self.save_entries = rows;
                self.save_selected = self
                    .save_selected
                    .min(self.save_entries.len().saturating_sub(1));
                self.last_action = format!("{} save(s)", self.save_entries.len());
            }
            Err(error) => self.last_action = format!("refresh saves failed: {error}"),
        }
    }

    /// Refreshes cached content lists after importing a save, bibite or template.
    pub fn refresh_imported_content(&mut self) {
        self.refresh_save_entries();
        self.template_names = std::cell::OnceCell::new();
        if self.panels.is_open(crate::ui::PanelKind::ChallengePicker) {
            self.open_challenge_picker();
        }
    }

    /// Loads a save from the browser (panel row activation).
    pub fn load_save_path(&mut self, path: &std::path::Path) -> bool {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        // `CheckTemplatesOfArchive`: the templates the save brings that the player does not have go to their folders.
        let added = browser.restore_missing_templates(path);
        // `LoadWorld`: a save older than the game can update from is refused with an error popup; one that needs updating is loaded with a warning.
        let version = bibites_io::storage::save_version(path);
        let compat = version.map(bibites_io::version::save_compat);
        if let (Some(version), Some(bibites_io::version::SaveCompat::Incompatible)) =
            (version, compat)
        {
            self.error_popups.push((
                "Save System".to_owned(),
                format!(
                    "This save file is from an earlier version. ({version}) that is incompatible with the present version ({}).",
                    bibites_io::version::PRESENT
                ),
            ));
            self.last_action = format!("load failed: save version {version} is incompatible");
            return false;
        }
        let contents = match browser.load_world(path) {
            Ok(contents) => contents,
            Err(error) => {
                self.last_action = format!("load failed: {error}");
                return false;
            }
        };
        match World::from_contents(contents) {
            Ok(mut world) => {
                // A loaded world starts serial: it keeps the worker count of the one it replaces.
                world.set_threads(self.world.threads());
                resume_spawner_of_loaded_world(&mut world, &self.storage);
                self.world = world;
                self.undo.clear();
                self.undo_drag = None;
                self.tail_states = initial_tail_states(&self.world);
                self.selected = None;
                self.selected_egg = None;
                self.selection = None;
                self.follow_selected = false;
                self.multi = None;
                self.selected_tool = None;
                self.tool_panel_open = false;
                self.tool_drag = None;
                self.placer = None;
                self.template_pick = None;
                self.placer_pause = None;
                self.forget_zone_editor();
                self.after_world_loaded();
                self.refresh_overlay(1.0);
                self.last_action = format!("loaded {}", path.display());
                if let (Some(version), Some(bibites_io::version::SaveCompat::Updated)) =
                    (version, compat)
                {
                    // The game raises a dialog: "...changes were made to the save files structure since this version. However it seems like it might be compatible...".
                    self.last_action = format!(
                        "{}; saved by {version}: the files' structure changed since, so it was updated and might still run into issues",
                        self.last_action
                    );
                }
                if !added.is_empty() {
                    // The game raises a dialog here ("This file contained one or more bibite templates that you did not posses...").
                    self.last_action = format!(
                        "{}; templates added to your folder: {}",
                        self.last_action,
                        added.join(", ")
                    );
                }
                true
            }
            Err(error) => {
                self.last_action = format!("load failed: {error}");
                false
            }
        }
    }

    /// `SimulationManager` (cs:69): `PauseAfterLoad` pauses the freshly loaded
    /// world.
    fn after_world_loaded(&mut self) {
        self.autosave_progress = 0.0;
        // The scene is built again: the Expanded Brain View is closed (its canvas place and graph type are the old scene's).
        self.close_expanded_brain();
        self.expanded_pan = [0.0, 0.0];
        self.expanded_graph = crate::expanded_brain::GraphType::Linear;
        self.expanded_settings_open = false;
        self.panels.close(crate::ui::PanelKind::ExpandedSettings);
        // A load issued from the pause menu (it stays open under the Load Game panel) ends both: the scene is built again and
        // `UINavigationManager.OnSceneChange` empties the Escape stack, so the menu's pause (a fresh `TimeController` runs) is not
        // given back to the old state when it closes.
        if self.panels.is_open(crate::ui::PanelKind::Escape) {
            self.panels.close(crate::ui::PanelKind::Escape);
            self.paused = false;
            self.accumulator = 0.0;
        }
        self.panels.close(crate::ui::PanelKind::LoadGame);
        self.escape_pause = None;
        if self.prefs.pause_after_load {
            self.paused = true;
            self.accumulator = 0.0;
        }
    }

    /// Deletes a save and refreshes the browser rows.
    pub fn delete_save_path(&mut self, path: &std::path::Path) -> bool {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        match browser.delete_save(path, false) {
            Ok(_rows) => {
                self.refresh_save_entries();
                // The Save Game panel's list follows (`SaveGamePanel.DeleteSelectedSave`).
                self.save_panel_after_delete(path);
                self.last_action = "save deleted".to_owned();
                true
            }
            Err(error) => {
                self.last_action = format!("delete failed: {error}");
                false
            }
        }
    }

    /// Applies a value emitted by a captured toggle/slider/dropdown.
    pub fn apply_control_value(
        &mut self,
        control: &crate::ui_runtime::RuntimeControl,
        value: crate::ui::ControlValue,
    ) {
        self.apply_control_by_key(&control.session, &control.path, &control.label, value);
    }

    /// Opens a captured dropdown for item selection: its list hangs under the control (`scale` is
    /// the UI scale the control's rectangle is in px of).
    pub fn open_dropdown(&mut self, control: &crate::ui_runtime::RuntimeControl, scale: f32) {
        let options = control.option_labels().to_vec();
        if options.is_empty() {
            return;
        }
        let selected = control
            .value
            .as_ref()
            .and_then(|meta| meta.selected_index)
            .map_or(0, |index| index as usize);
        let scale = scale.max(f32::EPSILON);
        let anchor = control.rect.map(|value| value / scale);
        self.dropdown_open = Some(crate::dropdown::Open::new(
            crate::ui::DropdownTarget::Captured,
            anchor,
            options
                .iter()
                .map(|label| crate::dropdown::Choice::plain(label.clone()))
                .collect(),
            selected,
            crate::dropdown::ROBOTO,
        ));
        self.dropdown = Some(DropdownState {
            options,
            rect: control.rect,
            session: control.session.clone(),
            path: control.path.clone(),
            label: control.label.clone(),
        });
    }

    /// Picks an option from the open dropdown.
    pub fn pick_dropdown_choice(&mut self, index: u32) {
        let Some(dropdown) = self.dropdown.take() else {
            return;
        };
        self.apply_control_by_key(
            &dropdown.session,
            &dropdown.path,
            &dropdown.label,
            crate::ui::ControlValue::Choice(index),
        );
    }

    fn apply_control_by_key(
        &mut self,
        session: &str,
        path: &str,
        label: &str,
        value: crate::ui::ControlValue,
    ) {
        use crate::ui::ControlValue;
        let key = format!("{session} {path} {label}").to_ascii_lowercase();
        let flag = match value {
            ControlValue::Flag(flag) => Some(flag),
            ControlValue::Choice(choice) => Some(choice != 0),
            ControlValue::Integer(int) => Some(int != 0),
            _ => None,
        };
        let number = match value {
            ControlValue::Float(float) => Some(float),
            ControlValue::Integer(int) => Some(int as f32),
            ControlValue::Choice(choice) => Some(choice as f32),
            _ => None,
        };
        if key.contains("world_settings") || key.contains("dynamic_parameters") {
            self.apply_world_captured_setting(&key, label, value);
            return;
        }
        if key.contains("settings") && self.set_pref_by_key(&key, value) {
            return;
        }
        if self.editor_settings.is_some() {
            let structural =
                key.contains("simulationsize") || key.contains("size of the simulation");
            let editor_key = if key.contains("biomass") {
                Some("biomassDensity")
            } else if key.contains("fertility") || key.contains("pelletgrowth") {
                Some("pelletGrowth")
            } else if structural {
                Some("SimulationSize")
            } else {
                None
            };
            if let Some(editor_key) = editor_key {
                let number = match value {
                    ControlValue::Float(float) => Some(float),
                    ControlValue::Integer(int) => Some(int as f32),
                    ControlValue::Choice(choice) => Some(choice as f32),
                    _ => None,
                };
                if let Some(number) = number {
                    self.editor_set(
                        editor_key,
                        bibites_core::settings::SettingValue::Float(number),
                    );
                }
                self.last_action = format!("editor {editor_key} = {value:?}");
                return;
            }
        }
        if key.contains("grid") {
            if let Some(flag) = flag {
                self.scene_options.grid = flag;
            }
        } else if key.contains("pheromone") {
            if let Some(flag) = flag {
                self.scene_options.pheromones = flag;
            }
        } else if key.contains("pellet") {
            if let Some(flag) = flag {
                self.scene_options.pellets = flag;
            }
        } else if key.contains("zone") || key.contains("fertility") {
            if let Some(flag) = flag {
                self.scene_options.zones = flag;
            }
        } else if key.contains("hud") {
            if let Some(flag) = flag {
                self.show_hud = flag;
            }
        } else if key.contains("tps") || key.contains("speed") {
            if let Some(number) = number {
                // Through the world, which changes the tick's length with the setting (the clock and the bodies must agree).
                if let Err(error) = self
                    .world
                    .set_sim_tps(number.round().clamp(1.0, 1000.0) as u32)
                {
                    self.last_action = format!("{label}: {error}");
                    return;
                }
            }
        }
        self.last_action = format!("set {label} = {value:?}");
        self.refresh_overlay(1.0);
    }

    /// Quick-saves and restores through the local storage `saves` directory.
    #[cfg(test)]
    fn quick_save_path(&self) -> PathBuf {
        self.storage.saves_dir().join("quick.zip")
    }

    fn load_quick_save(&mut self) {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        match browser.quick_load() {
            Ok(contents) => match World::from_contents(contents) {
                Ok(mut world) => {
                    world.set_threads(self.world.threads());
                    resume_spawner_of_loaded_world(&mut world, &self.storage);
                    self.world = world;
                    self.undo.clear();
                    self.undo_drag = None;
                    self.tail_states = initial_tail_states(&self.world);
                    self.selected = None;
                    self.selected_egg = None;
                    self.selection = None;
                    self.follow_selected = false;
                    self.multi = None;
                    self.selected_tool = None;
                    self.tool_panel_open = false;
                    self.tool_drag = None;
                    self.placer = None;
                    self.template_pick = None;
                    self.placer_pause = None;
                    self.forget_zone_editor();
                    self.after_world_loaded();
                    self.refresh_overlay(1.0);
                    self.last_action = "loaded quick save".to_owned();
                }
                Err(error) => self.last_action = format!("load failed: {error}"),
            },
            Err(error) => self.last_action = format!("load failed: {error}"),
        }
    }

    /// Spawns a starter-template bibite at the camera centre (toolbar action).
    fn spawn_bibite_at_cursor(&mut self) {
        let pos = self.camera.center;
        let spawned = self
            .world
            .spawn_bibite_by_template_path(
                "starter",
                GrowthAtSpawn::Adult,
                Tagging::NoTagging,
                "",
                pos,
            )
            .or_else(|_| {
                // No named template in this world: clone the first living
                // bibite's template source (game "spawn from current" behaviour).
                let source = self
                    .world
                    .live_bibite_ids()
                    .first()
                    .copied()
                    .and_then(|id| self.world.bibite_template_source(id));
                match source {
                    Some(template) => self
                        .world
                        .spawn_template_at(
                            &template,
                            pos,
                            None,
                            GrowthAtSpawn::Adult,
                            Tagging::NoTagging,
                            "",
                        )
                        .map(|spawned| match spawned {
                            bibites_core::world::TemplateSpawn::Bibite(id) => id,
                            bibites_core::world::TemplateSpawn::Egg(_) => {
                                self.world.live_bibite_ids()[0]
                            }
                        }),
                    None => Err(bibites_core::Error::InvalidData(
                        "no local template or living bibite to copy".to_owned(),
                    )),
                }
            });
        match spawned {
            Ok(id) => {
                self.last_action = format!("spawned bibite {id}");
                self.refresh_overlay(1.0);
            }
            Err(error) => self.last_action = format!("spawn failed: {error}"),
        }
    }

    /// KILL inspector/toolbar action.
    fn kill_selected(&mut self) {
        // `GUIManager.TryKillTarget`: a selected colour killer is destroyed (the two towers have
        // no case there).
        if let Some(id) = self.selected_tool_id()
            && matches!(
                self.world.tools.get(id),
                Some(bibites_core::tools::Tool::Killer(_))
            )
        {
            self.remove_selected_tool();
            return;
        }
        // `GUIManager.TryKillTarget` / `BibiteStatsPanel.KillCurrentBibite`: a selected
        // egg is aborted; a living bibite dies and stays selected as a corpse (a
        // second kill explodes it into meat).
        if let Some(egg) = self.selected_egg
            && self.world.abort_egg(egg)
        {
            self.last_action = format!("aborted egg {egg}");
            self.refresh_overlay(1.0);
            return;
        }
        if let Some(id) = self.selected
            && self.world.kill_or_explode_bibite(id)
        {
            if self.world.bibites.get(id).is_none() {
                self.selected = None;
                self.selection = None;
                self.follow_selected = false;
            }
            self.last_action = format!("killed {id}");
            self.refresh_overlay(1.0);
        }
    }

    /// Applies/resets viewer+sim settings and persists them for the menu.
    fn persist_settings(&mut self, reset: bool) {
        if reset {
            self.scene_options = SceneOptions {
                grid: false,
                ..SceneOptions::default()
            };
            self.show_hud = true;
            // Through the world: the tick's length follows the setting.
            let _ = self.world.set_sim_tps(30);
        }
        let settings = crate::menu::MenuSettings {
            grid: self.scene_options.grid,
            zones: self.scene_options.zones,
            pellets: self.scene_options.pellets,
            pheromones: self.scene_options.pheromones,
            hud: self.show_hud,
            sim_tps: self.world.settings.sim_tps,
        };
        if let Some(parent) = Path::new("target").parent() {
            let _ = parent;
        }
        let settings_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("viewer-menu-settings.txt");
        match crate::menu::save_settings(&settings_path, settings) {
            Ok(()) => {
                self.last_action = if reset {
                    "settings reset"
                } else {
                    "settings applied"
                }
                .to_owned()
            }
            Err(error) => self.last_action = format!("settings save failed: {error}"),
        }
    }

    /// Applies the active tool at a world position (placer/tower/killer).
    pub fn apply_tool(&mut self, pos: Vec2) {
        match self.tool {
            crate::ui::ToolKind::Pellet => {
                let spawned = self.world.place_pellets_like_game(
                    self.tool_settings.material,
                    pos,
                    self.tool_settings.pellet_count,
                    self.tool_settings.pellet_energy,
                );
                self.pellet_last_placement = Some(pos);
                self.last_action = format!("placed {} pellet(s)", spawned.len());
            }
            // `EffectTower.Place`: the tower goes down where the cursor is, follows no zone (its
            // panel's dropdown sets one), is placed once (unlike the pellet painter) and becomes
            // the selected target, which opens its panel.
            crate::ui::ToolKind::Tower => {
                let id = self.world.place_rad_tower_at(pos, None);
                self.last_action = "placed radiation tower".to_owned();
                self.tool = crate::ui::ToolKind::Inspect;
                self.select_placed_tool(id);
            }
            crate::ui::ToolKind::PheroTower => {
                let id = self.world.place_phero_tower_at(pos, None);
                self.last_action = "placed pheromone tower".to_owned();
                self.tool = crate::ui::ToolKind::Inspect;
                self.select_placed_tool(id);
            }
            // `ColorKiller.Place` does not select the killer: its panel opens when it is clicked.
            crate::ui::ToolKind::Killer => {
                self.world.place_color_killer_at(pos, None);
                self.last_action = "placed colour killer".to_owned();
                self.tool = crate::ui::ToolKind::Inspect;
            }
            crate::ui::ToolKind::Inspect => {}
        }
        self.refresh_overlay(1.0);
    }

    /// Centres the camera on the selected bibite (selecting the first living
    /// one when nothing is selected). Used by `--center-on-selected`/`C`.
    pub fn center_on_selected(&mut self) -> bool {
        if self.selected.is_none() {
            self.select_first();
        }
        let Some(id) = self.selected else {
            return false;
        };
        let Some(record) = self.world.bibites.get(id) else {
            return false;
        };
        self.camera.center = record.pos;
        self.view_mode = ViewMode::Manual;
        true
    }

    /// Selects the most recently placed tower or colour killer and opens its panel (headless
    /// verification helper, `--select-tool`).
    pub fn select_last_tool(&mut self) -> bool {
        let Some(save_id) = self
            .world
            .tools
            .tools()
            .last()
            .map(bibites_core::tools::Tool::save_id)
        else {
            return false;
        };
        self.select_tool(save_id);
        self.selected_tool == Some(save_id)
    }

    /// Selects the first living bibite (headless demo/verification helper).
    pub fn select_first(&mut self) -> bool {
        self.multi = None;
        self.selected_egg = None;
        let id = self
            .world
            .bibites
            .iter()
            .find(|(_, record)| !record.is_corpse)
            .map(|(id, _)| id);
        self.selected = id;
        self.selection = id.and_then(|id| SelectionPanel::collect(&self.world, id));
        self.status_bar_scale = self.selection.as_ref().map_or(1.0, |panel| panel.size);
        id.is_some()
    }

    /// Advances the simulation by at most `frame_dt` seconds of wall time,
    /// scaled by the speed multiplier, using the world's fixed timestep.
    ///
    /// This is the *only* place the viewer ticks the world, and it calls
    /// [`World::tick`] with no other state changes, so playback is
    /// bit-identical to a headless `world.run(n)`.
    /// Smoothly approaches the wheel-zoom target while keeping the cursor anchor.
    fn update_zoom(&mut self, dt: f32) {
        let Some(target) = self.zoom_target else {
            return;
        };
        let current = self.camera.zoom;
        if !(current.is_finite() && current > 0.0 && target.is_finite() && target > 0.0) {
            self.zoom_target = None;
            return;
        }
        let next = crate::render::smooth_zoom(current, target, dt, 0.12);
        let settled = (next - target).abs() <= target * 1e-3;
        let applied = if settled { target } else { next };
        let factor = applied / current;
        self.camera.zoom_at(self.zoom_anchor, factor);
        if settled {
            self.zoom_target = None;
        }
    }

    pub fn advance(&mut self, frame_dt: f32) {
        // The ticks of the last frame may still be running on the helper (the window joins them before it gets here).
        self.join_overlapped_ticks();
        self.ticks_deferred = false;
        if self.world_away {
            self.advance_light(frame_dt);
            return;
        }
        // The player's easter egg settings reach whichever world is running (a loaded one has the defaults).
        self.world.settings.allow_easter_eggs = self.allow_easter_eggs;
        self.world.settings.easter_eggs_period = self.easter_eggs_period;
        // Real time passes whatever is simulated of it (`TimeKeeper` measures against it).
        self.wall_time += f64::from(frame_dt.max(0.0));
        // The pheromone particles follow the game's clock, frame by frame (the scene build does it too, for a world that runs elsewhere).
        crate::phero_particles::advance(
            &self.world,
            self.scene_options.pheromones,
            self.prefs.pheromone_opacity,
        );
        crate::blood_particles::advance(&self.world);
        // `ZoneManager.CountBiomass(1f)`: the Information panel's numbers, once a second of real time.
        self.information.frame(
            self.panels.is_open(crate::ui::PanelKind::Information),
            &self.world,
            frame_dt,
        );
        // Clamp huge frame times (e.g. after dragging the window) so a single
        // stall cannot make the viewer simulate minutes in one frame.
        let dt = frame_dt.clamp(0.0, 0.25);
        // A selected tower that is gone (another world was loaded) leaves the selection.
        if self.selected_tool.is_some() && self.selected_tool_id().is_none() {
            self.clear_target();
        }
        self.update_ruler();
        // The Graphs and Lineage (species) panels pause the game while open, and so does the Library (`TogglePauseGame("BibiteLibrary")`;
        // while it picks a template for the placer the placer's own pause holds) with the Bibite Editor over it.
        let panel_wants_pause = self.panels.is_open(crate::ui::PanelKind::Graphs)
            || self.panels.is_open(crate::ui::PanelKind::Lineage)
            || (self.panels.is_open(crate::ui::PanelKind::Library)
                && self.template_pick != Some(TemplateUse::PlaceBibite))
            || self.panels.is_open(crate::ui::PanelKind::BibiteEditor)
            // `ExpandedBrainPanel.OpenPanel`: `TogglePauseGame("ExpendedBrainPanel")`.
            || self.expanded_brain.is_some();
        if panel_wants_pause && self.panel_pause.is_none() {
            self.panel_pause = Some(self.paused);
            self.paused = true;
            self.accumulator = 0.0;
        } else if !panel_wants_pause && let Some(previous) = self.panel_pause.take() {
            self.paused = previous;
            self.accumulator = 0.0;
        }
        // Closing the Escape panel (by any route) restores the previous pause.
        if self.escape_pause.is_some() && !self.panels.is_open(crate::ui::PanelKind::Escape) {
            if let Some(previous) = self.escape_pause.take() {
                self.paused = previous;
                self.accumulator = 0.0;
            }
        }
        self.update_zoom(dt);
        self.hud_timer += dt;
        if self.hud_timer >= HUD_REFRESH_SECS {
            self.hud_timer = 0.0;
            self.hud = HudInfo::collect(&mut self.world);
            self.selection = self.collect_selection();
        }
        self.sync_inspector_brain();
        if self.paused {
            // `WaitForSeconds` does not advance while the game is paused.
            self.update_target(0.0);
            // A body held by the pointer or placed by a tool moves while paused: the camera still follows it.
            self.follow_target_camera();
            // `TimeKeeper.Update` notes the pause and keeps the numbers it has.
            self.time_keeper.render_frame(self.wall_time, true);
            self.achievements_frame(frame_dt, false);
            return;
        }
        let fixed = f64::from(self.world.settings.fixed_dt());
        let engine = self.engine_speed();
        self.accumulator += f64::from(dt) * f64::from(engine);
        if self.overlap_worth_it(fixed) {
            // The owed ticks run on the helper thread while the window draws and presents this frame
            // ([`App::dispatch_overlapped_ticks`]); they stay in the accumulator until then. What follows in this method is about
            // the world as it is now, which is the world this frame draws.
            self.ticks_deferred = true;
        } else {
            // The player's minimum FPS allows a frame `1 / min_fps` seconds; what the last frame spent besides its ticks (drawing,
            // the UI, waiting for the display) is spent again, and what is left is the room for this frame's ticks. The game keeps
            // its frames by running at most one tick a frame (`maximumDeltaTime = fixedDeltaTime`) and by lowering the time scale;
            // here several ticks may run in a frame, and without this a world whose ticks are slow would owe more ticks after every
            // long frame (the frame time is what is added to the accumulator) and the frames would grow without bound.
            let room = (self.prefs.min_fps >= 1).then(|| {
                let rest = (f64::from(frame_dt.max(0.0)) - self.last_tick_secs).max(0.0);
                (1.0 / f64::from(self.prefs.min_fps) - rest).max(0.0)
            });
            let mut spent = 0.0_f64;
            let mut steps = 0_u32;
            let cap = self.catchup_cap();
            while self.accumulator >= fixed && steps < cap {
                // One tick always runs when one is owed; more only while the next is expected to fit the room.
                if steps >= 1 && room.is_some_and(|room| spent + self.tick_cost > room) {
                    break;
                }
                let started = std::time::Instant::now();
                self.world.tick();
                self.step_autopan(self.world.settings.fixed_dt());
                self.accumulator -= fixed;
                self.sim_ticks += 1;
                // `TimeKeeper.FixedUpdate`: every tick that really ran counts towards the ticks per second.
                self.time_keeper
                    .fixed_tick(self.wall_time, self.world.settings.fixed_dt());
                steps += 1;
                let took = self.tick_seconds(started.elapsed());
                spent += took;
                self.tick_cost = if self.tick_cost == 0.0 {
                    took
                } else {
                    0.7 * self.tick_cost + 0.3 * took
                };
            }
            self.last_tick_secs = spent;
            if self.accumulator >= fixed {
                // The cap or the room is used up: drop the backlog instead of spiralling.
                self.accumulator = 0.0;
            }
        }
        self.update_target(dt * engine);
        // `CameraManager.LateUpdate`: after the frame's physics ticks, on the target as they left it.
        self.follow_target_camera();
        // `TimeKeeper.Update` hands each measured frame rate to `TimeController.CheckMinFPS`.
        if let Some(present_fps) = self.time_keeper.render_frame(self.wall_time, false) {
            self.check_min_fps(present_fps);
        }
        self.fps = self.time_keeper.fps().round() as i32;
        self.achievements_frame(frame_dt, true);
    }

    /// The most ticks one frame may run: [`MAX_CATCHUP_TICKS`], or, in a world whose ticks are cheap (a world of pellets at rest ticks in tens of microseconds),
    /// as many as fit in half a frame of the minimum FPS at the cost the ticks have had (up to [`MAX_CHEAP_CATCHUP_TICKS`]). The room the pacing gives the ticks
    /// stops a batch when they run long; this is the cap on how many a frame OWES, and at the top time speed (100x of 30 ticks a second is 3,000 ticks a second)
    /// 32 a frame is as far as a 60 Hz display goes in a world that could run twice as fast: the backlog was dropped and the speed stopped at 64x.
    fn catchup_cap(&self) -> u32 {
        if self.tick_cost <= 0.0 {
            return MAX_CATCHUP_TICKS;
        }
        let frame = if self.prefs.min_fps >= 1 {
            1.0 / f64::from(self.prefs.min_fps)
        } else {
            1.0 / 15.0
        };
        ((0.9 * frame / self.tick_cost) as u32).clamp(MAX_CATCHUP_TICKS, MAX_CHEAP_CATCHUP_TICKS)
    }

    /// Whether this frame's owed ticks go to the tick helper: always, whatever the size of the world (a world of a few bibites
    /// ticks in microseconds and gains nothing from running beside the drawing, but the hand-off costs next to nothing either),
    /// unless nothing else may have the world, none is owed, or no tick has been timed yet (the first frame runs its ticks
    /// itself: the frame pacing needs what a tick costs to tell how many fit the room).
    fn overlap_worth_it(&self, fixed: f64) -> bool {
        self.overlap_ticks
            && self.sim.is_none()
            && !self.world_away
            && !self.ticks_in_flight
            && self.accumulator >= fixed
            && self.tick_cost > 0.0
    }

    /// Tests: the cost every tick counts as in the frame pacing (a model machine), if one was set.
    fn model_tick(&self) -> Option<f64> {
        #[cfg(test)]
        {
            self.model_tick_secs
        }
        #[cfg(not(test))]
        {
            None
        }
    }

    /// The window calls this when it begins a frame (after [`App::join_overlapped_ticks`]).
    pub fn begin_frame(&mut self) {
        self.frame_started = Some(std::time::Instant::now());
    }

    /// Hands this frame's owed ticks to the helper thread (see [`crate::tick_overlap`]), to run while the frame is drawn and
    /// presented. Call it after everything that reads the world in the frame (the display list, the UI) and before the drawing;
    /// [`App::join_overlapped_ticks`] takes the world back after the frame is presented, and nothing may read `world` in between.
    /// Does nothing when `advance` ran the ticks itself or none are owed.
    pub fn dispatch_overlapped_ticks(&mut self) {
        if !std::mem::take(&mut self.ticks_deferred) || self.ticks_in_flight {
            return;
        }
        let fixed = f64::from(self.world.settings.fixed_dt());
        let owed = ((self.accumulator / fixed).floor().max(0.0) as u32).min(self.catchup_cap());
        if owed == 0 {
            return;
        }
        // The player's minimum FPS allows a frame `1 / min_fps` seconds. What the frame did before this point (input, the UI's
        // routing, the display list, the UI) is serial with the ticks; the drawing and the wait for the display run beside them,
        // so only the first is taken off the room.
        let before = self
            .frame_started
            .map_or(0.0, |started| started.elapsed().as_secs_f64());
        // A frame whose drawing and display take longer than that (`overlap_hidden`) has the ticks for as long as they last: they run beside it and
        // hold nothing up, and a window that is slow to draw (4K) must not get the simulation less than a small one.
        let room = (self.prefs.min_fps >= 1).then(|| {
            (1.0 / f64::from(self.prefs.min_fps) - before)
                .max(if legacy_pacing() {
                    0.0
                } else {
                    self.overlap_hidden
                })
                .max(0.0)
        });
        let husk = self
            .world_husk
            .take()
            .unwrap_or_else(|| crate::sim_thread::husk_like(&self.world));
        let real = std::mem::replace(&mut self.world, husk);
        let batch = crate::tick_overlap::Batch {
            world: Box::new(real),
            owed,
            room,
            tick_cost: self.tick_cost,
            model_tick_secs: self.model_tick(),
        };
        self.tick_worker
            .get_or_insert_with(crate::tick_overlap::TickWorker::spawn)
            .start(batch);
        self.ticks_in_flight = true;
        self.overlap_dispatched = Some(std::time::Instant::now());
    }

    /// Takes the world back from the tick helper, waiting for the ticks it is running, and does what `advance` does for every tick
    /// that ran (the counters, the time keeper's ticks per second, the auto-panner, the accumulator). Does nothing when no ticks
    /// are out. Returns the ticks that ran. The window calls it right after `next_frame`; every method that reads the world calls
    /// it first as well, so that a world on the helper can never be read.
    pub fn join_overlapped_ticks(&mut self) -> u32 {
        if !self.ticks_in_flight {
            return 0;
        }
        let beside = self
            .overlap_dispatched
            .take()
            .map_or(0.0, |at| at.elapsed().as_secs_f64());
        let waiting_since = std::time::Instant::now();
        let finished = self
            .tick_worker
            .as_mut()
            .expect("ticks are out, so the helper exists")
            .finish();
        let waited = waiting_since.elapsed().as_secs_f64();
        let (beside, waited) = self
            .model_overlap(finished.spent)
            .unwrap_or((beside, waited));
        self.note_overlap(beside, waited);
        self.ticks_in_flight = false;
        let husk = std::mem::replace(&mut self.world, *finished.world);
        self.world_husk = Some(husk);
        let fixed = self.world.settings.fixed_dt();
        for _ in 0..finished.ticks {
            self.step_autopan(fixed);
            self.sim_ticks += 1;
            // `TimeKeeper.FixedUpdate`: every tick that really ran counts towards the ticks per second.
            self.time_keeper.fixed_tick(self.wall_time, fixed);
        }
        self.accumulator -= f64::from(finished.ticks) * f64::from(fixed);
        if self.accumulator >= f64::from(fixed) {
            // The cap or the room is used up: drop the backlog instead of spiralling.
            self.accumulator = 0.0;
        }
        self.last_tick_secs = finished.spent;
        self.tick_cost = finished.tick_cost;
        self.joined_ticks += finished.ticks;
        finished.ticks
    }

    /// What a batch of ticks that ran beside `beside` seconds of drawing and display, and made the frame wait `waited` seconds for them, tells the pacing.
    fn note_overlap(&mut self, beside: f64, waited: f64) {
        // (One stall is not what the display usually takes.)
        let beside = beside.min(0.5);
        self.overlap_hidden = if self.overlap_hidden == 0.0 {
            beside
        } else if beside > self.overlap_hidden {
            0.5 * self.overlap_hidden + 0.5 * beside
        } else {
            0.8 * self.overlap_hidden + 0.2 * beside
        };
        self.overlap_wait_secs += waited;
        self.overlap_batches += 1;
    }

    /// Tests: a model machine's `(beside, waited)` for a batch of ticks that took `spent` seconds, if the machine has a model display.
    fn model_overlap(&self, spent: f64) -> Option<(f64, f64)> {
        #[cfg(test)]
        {
            if self.model_tick_secs.is_some() {
                if let Some(beside) = self.model_beside_secs {
                    return Some((beside, (spent - beside).max(0.0)));
                }
            }
        }
        let _ = spent;
        None
    }

    /// The frame rate `TimeController.CheckMinFPS` is asked about after a measurement of `present_fps`. The game slows the simulation when the frames fall under
    /// the minimum because its ticks and its drawing take turns, so fewer ticks mean quicker frames. Here the ticks run beside the drawing: when the frames of the
    /// window did not wait for them (the drawing and the display held the frame up, a window of 4K on a modest graphics card), fewer ticks would not make the
    /// frames quicker and only slowed the simulation down to a tenth, so the rule is asked as if the frame rate were twice the minimum: it takes nothing off the
    /// time scale and raises it towards the target again. When the frames did wait for the ticks the measured frame rate goes to the rule as it is.
    fn frame_rate_for_governor(&mut self, present_fps: f32) -> f32 {
        let window = (self.wall_time - self.govern_since).max(1e-3);
        let batches = std::mem::take(&mut self.overlap_batches);
        let waited = std::mem::take(&mut self.overlap_wait_secs);
        self.govern_since = self.wall_time;
        let minimum = self.prefs.min_fps as f32;
        if !legacy_pacing()
            && batches > 0
            && minimum >= 1.0
            && present_fps < minimum
            && waited < 0.05 * window
        {
            return 2.0 * minimum;
        }
        present_fps
    }

    /// The ticks the joins have brought in since the last call (the frame's challenge and autosave clocks count them).
    pub fn take_joined_ticks(&mut self) -> u32 {
        std::mem::take(&mut self.joined_ticks)
    }

    /// `CameraManager.LateUpdate`: while a target is followed the camera is put on its position, whatever it is (a bibite, an egg, a tool, a zone, the
    /// auto-panner). Unity runs `LateUpdate` after the frame's `FixedUpdate`s (the ticks) and before the picture is drawn, so the camera ends every frame on
    /// the position the target has in the picture. (The follow used to run BEFORE the frame's ticks: on every frame that ran a tick the target was drawn one
    /// tick's movement off the centre and on the frames without one exactly on it, which showed as a vibration of the locked bibite, the tester's "vibrates
    /// when you lock onto a bibite".)
    fn follow_target_camera(&mut self) {
        if !self.follow_selected || self.zoom_target.is_some() {
            return;
        }
        let target = self
            .selected
            .and_then(|id| self.world.bibites.get(id).map(|record| record.pos))
            .or_else(|| {
                self.selected_egg
                    .and_then(|id| self.world.eggs.get(id).map(|egg| egg.pos))
            })
            .or_else(|| {
                self.selected_tool_id()
                    .and_then(|id| self.world.tools.get(id))
                    .map(|tool| tool.base().pos)
            })
            .or_else(|| {
                self.selected_zone
                    .and_then(|index| self.world.zones.zones.get(index))
                    .map(|zone| zone.pos)
            })
            .or_else(|| self.selected_autopan.then_some(self.autopan.pos));
        match target {
            Some(pos) => {
                self.camera.center = pos;
                self.view_mode = ViewMode::Manual;
            }
            None => self.follow_selected = false,
        }
    }

    /// `AchievementManager.Trigger(id)`: unlocks an achievement that is not unlocked yet and shows its popup.
    pub fn trigger_achievement(&mut self, id: &str) {
        // The popup is the notice; `last_action` is the action's own text.
        self.achievements.trigger(id);
    }

    /// One frame of the achievements: the popup's life (real time, also while paused; the pointer on it keeps it) and, while the game
    /// runs, what `TimeKeeper.Update` checks (a minute below 1.5 frames a second, 168 hours of simulated time) and what the bibites'
    /// own updates check (a day of age, 100 children, a newborn with 100 hidden nodes: looked at once a second here).
    pub(crate) fn achievements_frame(&mut self, real_dt: f32, running: bool) {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let (x, y) = (self.cursor.x / scale, self.cursor.y / scale);
        let hovered = self.achievements.shown_at.get().is_some_and(|rect| {
            x >= rect[0] && x < rect[0] + rect[2] && y >= rect[1] && y < rect[1] + rect[3]
        });
        self.achievements.tick(real_dt, hovered);
        if !running {
            return;
        }
        // `TimeKeeper.Update`: `timeScale > 0 && fps < 1.5 && !firstUpdate` counts real time; any other frame starts over.
        if self.time_keeper.fps() < 1.5 && !self.time_keeper.first_update() {
            self.achievements.seconds_below_one_fps += real_dt;
            self.achievements.frames_below_one_fps += 1;
            if self.achievements.seconds_below_one_fps >= 60.0
                && self.achievements.frames_below_one_fps > 10
            {
                self.trigger_achievement("ACH_SIM_1FPS");
            }
        } else {
            self.achievements.seconds_below_one_fps = 0.0;
            self.achievements.frames_below_one_fps = 0;
        }
        if !self.achievements.triggered_seven_days {
            let hours = crate::time_keeper::parse_time(self.simulated_time())[0];
            if (168..170).contains(&hours) {
                self.achievements.triggered_seven_days = true;
                self.trigger_achievement("ACH_SIM_7DAYS");
            }
        }
        if self.world_away {
            return;
        }
        self.achievements.scan_timer += real_dt;
        if self.achievements.scan_timer < 1.0 {
            return;
        }
        self.achievements.scan_timer = 0.0;
        // `InternalClock`: `timeAlive` of a living bibite past 86 400 s; `BibiteEggLayingOrgan`: 100 children.
        let (mut elder, mut matriarch) = (false, false);
        for (_, record) in self.world.bibites.iter() {
            if record.body.dead {
                continue;
            }
            elder |= record.clock.time_alive >= 86_400.0;
            matriarch |= record.children.len() >= 100;
            if elder && matriarch {
                break;
            }
        }
        if elder {
            self.trigger_achievement("ACH_BIBITE_1DAY");
        }
        if matriarch {
            self.trigger_achievement("ACH_BIBITE_100CHILDREN");
        }
        // `BibiteBody.Born`: a natural birth with 100 hidden nodes.
        if self.world.take_einstein_births() > 0 {
            self.trigger_achievement("ACH_BIBITE_EINSTEIN");
        }
    }

    /// What `BibiteEditorPanel.SaveTemplate` triggers after a save with a change: the first one, and with the hundredth (`savedBibiteCount.Trigger()
    /// > 100`) the second.
    pub(crate) fn editor_saved_achievements(&mut self) {
        self.trigger_achievement("ACH_BIBITE_EDITOR");
        let count = self.achievements.count("BibiteEditorSaved");
        if count > 100 {
            self.trigger_achievement("ACH_BIBITE_EDITOR_100");
        }
    }

    /// What a challenge's result earns (`ChallengesProgress.TrySetHighScoreOfChallenge`: an achievement for every star attained).
    pub(crate) fn challenge_stars_achievements(&mut self, challenge: &str, stars: u8) {
        for level in 1..=stars.min(3) {
            self.trigger_achievement(&crate::achievements::challenge_id(challenge, level));
        }
    }

    /// What a tick that took `elapsed` counts as in the frame pacing (tests may give every tick a model cost).
    fn tick_seconds(&self, elapsed: std::time::Duration) -> f64 {
        #[cfg(test)]
        if let Some(model) = self.model_tick_secs {
            return model;
        }
        elapsed.as_secs_f64()
    }

    /// Refreshes overlay data without advancing the simulation (used after a
    /// single-step and before a screenshot).
    pub fn refresh_overlay(&mut self, dt: f32) {
        self.join_overlapped_ticks();
        self.hud_timer += dt;
        self.hud = HudInfo::collect(&mut self.world);
        self.selection = self.collect_selection();
        self.sync_inspector_brain();
    }

    /// The inspector snapshot of the current bibite or egg target (`None` without one).
    fn collect_selection(&self) -> Option<SelectionPanel> {
        match (self.selected, self.selected_egg) {
            (Some(id), _) => SelectionPanel::collect(&self.world, id),
            (None, Some(egg)) => SelectionPanel::collect_egg(&self.world, egg),
            (None, None) => None,
        }
    }

    /// Rebuilds the display list from the current world/camera state.
    /// Advances the render-only tails exactly once per simulated world tick.
    fn step_tails(&mut self) {
        let dt = self.world.settings.fixed_dt();
        let world = &self.world;
        let states = &mut self.tail_states;
        states.retain(|id, _| world.bibites.get(*id).is_some());
        for (id, record) in world.bibites.iter() {
            let up = Vec2::Y.rotate(record.rot);
            let d1 = record.body.geometry.d1_size;
            let state = states
                .entry(id)
                .or_insert_with(|| TailState::new(record.pos, up, d1));
            state.step(record.pos, up, d1, dt);
            // `BibiteBody.Hurting` / `CorpseUpdate` / `Update`: a hit that took `dmg` of `health` sets the flash to `min(2 dmg / health, 1)` (it
            // only ever goes up), a corpse flashes by how little of it is left, and the flash falls by 2 a second.
            let health = record.body.health.amount;
            if state.last_health > 0.0 && health < state.last_health {
                let taken = state.last_health - health;
                state.hurt = state.hurt.max((2.0 * taken / state.last_health).min(1.0));
            }
            state.last_health = health;
            if record.body.dead {
                state.hurt = state
                    .hurt
                    .max((1.0 - record.body.health_ratio()).clamp(0.0, 1.0).powi(8));
            }
            state.hurt = (state.hurt - dt / 0.5).max(0.0);
        }
    }

    pub fn rebuild_scene(&mut self) {
        self.join_overlapped_ticks();
        if self.panels.is_open(crate::ui::PanelKind::Lineage) {
            self.sync_lineage_canvas();
        }
        if self.world_away {
            // The simulation thread builds it (see `drawn_scene`).
            return;
        }
        self.scene.tool_view = self.tool_view();
        let options = self.draw_options();
        build_scene(
            &mut self.scene,
            &self.world,
            &self.camera,
            self.selected,
            &options,
            self.assets.as_ref(),
            Some(&self.tail_states),
        );
    }

    /// The overlay switches the scene is built with: the view switches of `scene_options` and the "Show Targets" one (`show_targets`).
    fn draw_options(&self) -> SceneOptions {
        SceneOptions {
            targets: self.show_targets,
            pheromone_strength: self.prefs.pheromone_opacity,
            ..self.scene_options
        }
    }

    /// Renders the current frame with the software rasteriser and writes a PNG.
    ///
    /// Used by the `F12` screenshot hotkey (window mode) and by the CLI
    /// `--screenshot` path. When `path` is `None` the file is
    /// `target/viewer-<unix-seconds>.png`. Returns the written path.
    #[allow(dead_code)]
    pub fn save_screenshot(&mut self, path: Option<&Path>) -> Result<PathBuf, String> {
        let width = self.camera.screen.x.round().max(1.0) as u32;
        let height = self.camera.screen.y.round().max(1.0) as u32;
        let path = path.map(Path::to_path_buf).unwrap_or_else(|| {
            let seconds = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            PathBuf::from("target").join(format!("viewer-{seconds}.png"))
        });
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        }
        self.rebuild_scene();
        let atlases: &[crate::assets::Atlas] = self
            .assets
            .as_ref()
            .map_or(&[], |assets| assets.atlases.as_slice());
        let image = render_scene(&self.scene, &self.camera, width, height, 2, atlases);
        image
            .write_png(&path)
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        Ok(path)
    }

    /// Simulation time in seconds.
    #[must_use]
    pub fn simulated_time(&self) -> f64 {
        match (&self.snapshot, self.world_away()) {
            (Some(snapshot), true) => snapshot.sim_time,
            _ => self.world.simulated_time(),
        }
    }

    /// Current simulation tick number (world clock).
    #[must_use]
    pub fn world_tick(&self) -> u64 {
        match (&self.snapshot, self.world_away()) {
            (Some(snapshot), true) => snapshot.tick,
            _ => self.world.clock.tick(),
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;

#[cfg(test)]
mod sprite_renderer_tests;

#[cfg(test)]
mod simulation_thread_tests;
