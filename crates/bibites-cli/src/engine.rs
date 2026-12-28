//! Engine wiring for the CLI.
//!
//! Everything simulation-related lives in `bibites-core`; file formats live in
//! `bibites-io`. This module is the only place that knows both crates and wires
//! them to the command-line arguments.

use std::time::Instant;

use bibites_core::body::{BibiteSpawn, CorpseSleepStats, SpawnVitals};
use bibites_core::brain::Brain;
use bibites_core::genome::{Genome, GenomeMeta};
use bibites_core::math::Vec2;
use bibites_core::pellet::MaterialKind;
use bibites_core::settings::SimSettings;
use bibites_core::world::{ScenarioData, TemplateSource, World};

use crate::args::{BenchArgs, BenchPreset, CalibrateArgs, CorpseShare, RunArgs, StatsFormat};
use crate::report::{BenchDetail, RepeatSpread, RunReport, TickModes, TickTimes};
use crate::windows::{
    TickSample, TickSampler, attribute, largest_differences, summarize_windows, tps_variation_pct,
    window_csv_header, window_csv_row,
};
use bibites_core::settings::{SettingBase, SettingsChanger, SplinePoint};

/// Runs a world/scenario/genome and prints statistics.
pub fn run(args: &RunArgs) -> Result<(), String> {
    let input = &args.input;
    let extension = input
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let settings_override = match &args.settings {
        Some(path) => Some(bibites_io::load_settings_file(path).map_err(|error| {
            format!(
                "could not load settings override {}: {error}",
                path.display()
            )
        })?),
        None => None,
    };

    let mut prepared = if extension == "zip" {
        prepare_zip(
            input,
            args.seed,
            settings_override.as_ref(),
            args.templates.as_deref(),
        )?
    } else if extension == "bb8" || extension == "bb8template" {
        prepare_genome(input, args.seed)?
    } else {
        return Err(format!(
            "`run` supports scenarios/saves (.zip) and genomes (.bb8/.bb8template); got {}",
            input.display()
        ));
    };

    // Propagates the thread count to the sensing pool and the brain-tick path.
    prepared.world.set_threads(args.threads);

    // Restore the checkpoint sidecar (if any) so resumed runs are bit-identical
    // to a single long process. Scenario zips have no sidecar and are untouched.
    if extension == "zip" && !args.no_state {
        if let Some(snapshot) = bibites_io::read_checkpoint_state_checked(input, args.seed)
            .map_err(|error| {
                format!(
                    "could not load checkpoint state for {}: {error}",
                    input.display()
                )
            })?
        {
            prepared
                .world
                .restore_checkpoint_state(&snapshot)
                .map_err(|error| format!("could not restore checkpoint state: {error}"))?;
        }
    }

    if !args.quiet {
        eprintln!(
            "prepared {} ({} bibites, {} zones, {} plants) at {:.0} TPS with {} thread(s)",
            prepared.label,
            prepared.spawned,
            prepared.world.zones.zones.len(),
            prepared.world.pellets.ids().count(),
            prepared.world.settings.sim_tps,
            prepared.world.threads()
        );
    }

    let start_counts = Counts::of(&prepared.world);
    let start = Instant::now();
    if let Some(capture_dir) = &args.capture {
        crate::capture::write_world_capture(
            &mut prepared.world,
            capture_dir,
            &args.input,
            args.seed,
            args.ticks,
            &[0, args.ticks],
        )?;
    } else {
        prepared.world.run(args.ticks);
    }
    let wall_secs = start.elapsed().as_secs_f64();
    let state_fingerprint = bibites_core::sim::state_fingerprint(&prepared.world);
    let stats = prepared.world.sample_stats();

    let report = RunReport {
        label: prepared.label.clone(),
        ticks: args.ticks,
        bibites_start: start_counts.bibites,
        bibites_end: stats.counts.bibites as usize,
        corpses_start: start_counts.corpses,
        corpses_end: stats.counts.corpses as usize,
        warmup_ticks: 0,
        wall_secs,
        sim_secs: args.ticks as f64 * f64::from(prepared.world.settings.fixed_dt()),
        threads: prepared.world.threads(),
        peak_bytes: crate::memory::peak_bytes(),
        state_fingerprint: Some(state_fingerprint),
        detail: None,
    };

    match args.stats {
        StatsFormat::Human => {
            println!("{}", report.summary());
            println!(
                "final: {} bibites, {} eggs, {} corpses, {} plant pellets, {} meat pellets, species={}",
                stats.counts.bibites,
                stats.counts.eggs,
                stats.counts.corpses,
                stats.pellets.plant_n,
                stats.pellets.meat_n,
                stats.species.n
            );
        }
        StatsFormat::Json => println!("{}", report.to_json()),
        StatsFormat::Csv => {
            println!("{}", RunReport::CSV_HEADER);
            println!("{}", report.to_csv());
        }
    }

    if let Some(save_path) = &args.save {
        let started = Instant::now();
        let contents = prepared.world.to_contents();
        let contents_time = started.elapsed();
        bibites_io::save_world_contents(save_path, &contents)
            .map_err(|error| format!("could not save world to {}: {error}", save_path.display()))?;
        let write_time = started.elapsed() - contents_time;
        if !args.no_state {
            let snapshot = prepared
                .world
                .capture_checkpoint_state()
                .map_err(|error| format!("could not capture checkpoint state: {error}"))?;
            bibites_io::write_checkpoint_state_with_seed(save_path, &snapshot, args.seed).map_err(
                |error| {
                    format!(
                        "could not write checkpoint state for {}: {error}",
                        save_path.display()
                    )
                },
            )?;
        }
        if !args.quiet {
            eprintln!(
                "saved world to {} (contents {:.0} ms, serialising and compressing {:.0} ms)",
                save_path.display(),
                contents_time.as_secs_f64() * 1000.0,
                write_time.as_secs_f64() * 1000.0
            );
        }
    }
    Ok(())
}

/// Runs the benchmark harness.
pub fn bench(args: &BenchArgs) -> Result<(), String> {
    let mut reports: Vec<RunReport> = Vec::new();
    for repetition in 0..args.repeat {
        // Every repetition runs the same world unless `--vary-seed`: the same work, so the spread is timing noise (SPEC-054 D4).
        let seed = bench_seed(repetition, args.vary_seed);
        let prepared = match &args.scenario {
            Some(path) => prepare_zip(path, seed, None, None)?,
            None => prepare_synthetic_with(
                SyntheticSpec {
                    count: args.bibites,
                    pellets: args.pellets,
                    corpses: args.corpses,
                    corpse_decay: args.corpse_decay,
                    preset: args.preset,
                },
                seed,
            )?,
        };
        let mut world = prepared.world;
        // `--start-time`: a long game is a world whose clock, and with it every animator, is already hours along (SPEC-054 D7).
        if let Some(hours) = args.start_hours {
            world.set_simulated_time(hours * 3600.0);
        }
        // Propagates the thread count to the sensing pool and brain-tick path.
        world.set_threads(args.threads);
        // `RUSTIBITES_GATES` picks how the tick uses the pool: `scaled` (what a world starts with: it times its own ticks inline
        // and on the pool and keeps the faster, from a first guess of where the pool pays), `scaled:<percent>` (the sizes of that
        // guess times the percentage), `fixed` (the same sizes with no measuring: the pool from that size, the reference the
        // measuring is checked against), `pooled:<level>` (every world on the pool at one of the four levels of eagerness, no
        // measuring: what a level costs on this machine), `always` (every stage on the pool from one item, whatever the work: the
        // reference for what that costs a small world, = `pooled:3`), `eager` (also the resting-pellet layer from one pellet),
        // `nosleep` (`scaled` with resting pellets kept in the physics step: the reference the sleeping layer is checked against).
        // Any of them takes sizes by stage after a comma (`scaled,sensing=2000`, `fixed,sorts=max`; `max` = never on the pool) (SPEC-050).
        if let Ok(mode) = std::env::var("RUSTIBITES_GATES") {
            match bibites_core::sim::ParallelGates::from_mode(&mode) {
                Some(gates) => world.set_parallel_gates(gates),
                None => eprintln!(
                    "warning: RUSTIBITES_GATES={mode} is not scaled, scaled:<percent>, fixed, pooled:<level>, always, eager, nosleep, exact or sleep:<pellets>, optionally followed by ,<stage>=<size|max> sizes: ignored"
                ),
            }
        }
        // `--warmup`: ticks the figures do not include (the first ticks run cold and settle the world; SPEC-054 D3).
        for _ in 0..args.warmup {
            world.tick();
        }
        let start_counts = Counts::of(&world);
        world.reset_phase_timings();
        let corpses_before = world.corpse_bridge_stats();
        // The bench times every tick from outside the world (SPEC-037 D2): `World::run` is this same loop.
        let mut tick_nanos =
            Vec::with_capacity(usize::try_from(args.ticks).unwrap_or(0).min(1 << 20));
        // `--window`: the counters are read after each tick, outside its clock (SPEC-042).
        let mut sampler = (args.window > 0).then(|| TickSampler::new(&world));
        let mut samples: Vec<TickSample> = Vec::new();
        for _ in 0..args.ticks {
            let incumbent = TickSampler::incumbent(&world);
            let started = Instant::now();
            world.tick();
            let nanos = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
            tick_nanos.push(nanos);
            if let Some(sampler) = sampler.as_mut() {
                samples.push(sampler.after_tick(&world, nanos, incumbent));
            }
        }
        // The time inside the ticks, not the loop around them: the counters read between ticks do not count (SPEC-054 D1).
        let wall_secs = wall_seconds(&tick_nanos);
        let state_fingerprint = bibites_core::sim::state_fingerprint(&world);
        let stats = world.sample_stats();
        let report = RunReport {
            label: format!("{} [rep {}]", prepared.label, repetition + 1),
            ticks: args.ticks,
            bibites_start: start_counts.bibites,
            bibites_end: stats.counts.bibites as usize,
            corpses_start: start_counts.corpses,
            corpses_end: stats.counts.corpses as usize,
            warmup_ticks: args.warmup,
            wall_secs,
            sim_secs: args.ticks as f64 * f64::from(world.settings.fixed_dt()),
            threads: world.threads(),
            peak_bytes: crate::memory::peak_bytes(),
            state_fingerprint: Some(state_fingerprint),
            detail: Some(bench_detail(&world, &tick_nanos)),
        };
        if args.json {
            println!("{}", report.to_json());
        } else {
            println!("{}", report.summary());
            if let Some(times) = report.detail.as_ref().and_then(|detail| detail.tick_times) {
                println!("{}", times.summary());
            }
            if let Some(modes) = report.detail.as_ref().and_then(|detail| detail.tick_modes) {
                println!("{}", modes.summary());
            }
            if let Some(peak) = report.peak_bytes {
                println!("peak memory of the process: {:.1} MB", peak as f64 / 1e6);
            }
            print_phase_table(&world, corpses_before);
        }
        if args.window > 0 {
            report_windows(args, repetition, &samples)?;
        }
        reports.push(report);
    }
    if let Some(spread) = RepeatSpread::of(&reports) {
        if args.json {
            println!("{}", spread.to_json());
        } else {
            println!("{}", spread.summary());
        }
    }
    // The same seed means the same world, so every repetition must end in the same state (SPEC-054 D4).
    if !args.vary_seed && !same_fingerprints(&reports) {
        eprintln!(
            "DETERMINISM FAILURE: repetitions with the same seed ended in different states (see state_fingerprint of each)"
        );
    }
    // The headline is the median repetition, never the fastest one (SPEC-054 D5).
    if !args.json
        && let Some(index) = RepeatSpread::median_index(&reports)
        && reports.len() > 1
    {
        println!("median repetition: {}", reports[index].summary());
    }
    Ok(())
}

/// The seed of repetition `repetition` of a bench: the same for all of them unless `vary` (SPEC-054 D4).
fn bench_seed(repetition: u32, vary: bool) -> u64 {
    0x5255_5354_0000_0000 ^ if vary { u64::from(repetition) } else { 0 }
}

/// Seconds spent inside the ticks of `tick_nanos` (SPEC-054 D1).
fn wall_seconds(tick_nanos: &[u64]) -> f64 {
    tick_nanos
        .iter()
        .map(|&nanos| u128::from(nanos))
        .sum::<u128>() as f64
        / 1e9
}

/// Whether every report ended in the state of the first one.
fn same_fingerprints(reports: &[RunReport]) -> bool {
    reports
        .windows(2)
        .all(|pair| pair[0].state_fingerprint == pair[1].state_fingerprint)
}

/// The living bibites and the corpses of a world (corpses are bodies of `world.bibites` that are not bibites; SPEC-054 D2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Counts {
    bibites: usize,
    corpses: usize,
}

impl Counts {
    /// Counted without `World::sample_stats`, which records a statistics sample in the world: reading the counts must not change it.
    fn of(world: &World) -> Self {
        let corpses = world
            .bibites
            .iter()
            .filter(|(_, record)| record.body.dead)
            .count();
        Self {
            bibites: world.bibites.len() - corpses,
            corpses,
        }
    }
}

/// Prints the windows of one repetition (a line per window and the attribution), and appends them to `--window-csv`.
fn report_windows(args: &BenchArgs, repetition: u32, samples: &[TickSample]) -> Result<(), String> {
    use std::io::Write;
    let per_window = usize::try_from(args.window).unwrap_or(usize::MAX);
    let windows = summarize_windows(samples, per_window);
    if let Some(path) = &args.window_csv {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|error| format!("could not open {}: {error}", path.display()))?;
        if repetition == 0 && file.metadata().map_or(true, |meta| meta.len() == 0) {
            writeln!(file, "rep,{}", window_csv_header())
                .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        }
        for window in &windows {
            writeln!(file, "{},{}", repetition + 1, window_csv_row(window))
                .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        }
    }
    let out = |line: String| {
        // With `--json` stdout stays one JSON object per line, so the window log goes to stderr.
        if args.json {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    };
    out(format!(
        "windows of {} ticks, repetition {}: window  tps  mean/p95/max ms  promoted slept woken per tick  inline/pool/probe ticks  island bodies, largest island, awake pellets, corpses",
        args.window,
        repetition + 1
    ));
    for window in &windows {
        out(format!(
            "  w{:<4} {:>7.1} tps  {:>7.2}/{:>7.2}/{:>7.2} ms  {:>7.1} {:>6.1} {:>6.1}  {}/{}/{}  {:>7.0} {:>6.0} {:>7.0} {:>7.0}",
            window.index,
            window.tps,
            window.mean_ms,
            window.p95_ms,
            window.max_ms,
            window.promoted,
            window.slept,
            window.woken,
            window.inline_ticks,
            window.pooled_ticks,
            window.probe_ticks,
            window.island_bodies,
            window.largest_island,
            window.awake,
            window.corpses
        ));
    }
    if let Some(cv) = tps_variation_pct(&windows) {
        out(format!("tps variation between windows (CV): {cv:.1}%"));
    }
    let slow = windows
        .iter()
        .max_by(|a, b| a.mean_ms.total_cmp(&b.mean_ms));
    let fast = windows
        .iter()
        .min_by(|a, b| a.mean_ms.total_cmp(&b.mean_ms));
    if let (Some(slow), Some(fast)) = (slow, fast) {
        out(format!(
            "slowest window w{} ({:.1} tps, {:.2} ms/tick) vs fastest w{} ({:.1} tps, {:.2} ms/tick); where the slow one spends more (ms/tick):",
            slow.index, slow.tps, slow.mean_ms, fast.index, fast.tps, fast.mean_ms
        ));
        for (name, extra) in largest_differences(slow, fast, 6) {
            out(format!("    {name:<28} {extra:+.3}"));
        }
    }
    let verdict = attribute(samples, &windows);
    let show = |value: Option<f64>| value.map_or_else(|| "-".to_owned(), |v| format!("{v:+.2}"));
    out(format!(
        "attribution: corr(tick ms, promoted pellets) per tick {} / inside windows {} / between windows {}; probes {} ticks (mean {} ms vs {:.2} ms of the others); {} of the slowest {} ticks were probes",
        show(verdict.tick_vs_promoted),
        show(verdict.tick_vs_promoted_within),
        show(verdict.window_vs_promoted),
        verdict.probe_ticks,
        verdict
            .probe_mean_ms
            .map_or_else(|| "-".to_owned(), |v| format!("{v:.2}")),
        verdict.steady_mean_ms,
        verdict.probes_in_slowest,
        verdict.slowest
    ));
    Ok(())
}

/// What a repetition of the bench adds to its report: the end counts, the spread of `tick_nanos` and the mean of every phase and stage.
fn bench_detail(world: &World, tick_nanos: &[u64]) -> BenchDetail {
    use bibites_core::sim::{Phase, Stage};
    let timings = world.phase_timings();
    BenchDetail {
        pellets_end: world.pellets.len(),
        eggs_end: world.eggs.len(),
        tick_times: TickTimes::from_nanos(tick_nanos),
        tick_modes: TickModes::detect(tick_nanos),
        phase_ms: Phase::ALL
            .into_iter()
            .map(|phase| (phase.name(), timings.mean_nanos(phase) / 1e6))
            .collect(),
        stage_ms: Stage::ALL
            .into_iter()
            .map(|stage| {
                (
                    format!("{}/{}", stage.phase().name(), stage.name()),
                    timings.mean_stage_nanos(stage) / 1e6,
                )
            })
            .collect(),
    }
}

/// Calibrates the machine (see `bibites_core::calibration`): how many workers a tick should use, from what size of world the pool of workers pays, and at which
/// level; prints the numbers it found and, with `--save` or `--out`, keeps them.
pub fn calibrate(args: &CalibrateArgs) -> Result<(), String> {
    use bibites_core::calibration;
    let threads = if args.threads == 0 {
        calibration::available_threads()
    } else {
        args.threads
    };
    let config = if args.quick {
        calibration::Config::quick(threads)
    } else {
        calibration::Config::full(threads)
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    println!(
        "calibrating this machine for {threads} threads ({} test) ...",
        if args.quick { "quick" } else { "full" }
    );
    let result = calibration::run(&config, &cancel, &mut |progress| {
        eprintln!(
            "[{}/{}] {}",
            progress.done + 1,
            progress.total,
            progress.what
        );
    })
    .map_err(|stop| format!("the calibration did not finish: {stop:?}"))?;
    println!(
        "took {:.1} s; noise between blocks of the same way: {:.0} %{}",
        result.seconds,
        result.noise * 100.0,
        if result.noisy() {
            " (the machine was busy: run it again)"
        } else {
            ""
        }
    );
    if !result.worker_rows.is_empty() {
        println!(
            "\nworkers ({} bibites; the fastest level at each number of workers), ms per tick:",
            config.workers_bibites
        );
        for row in &result.worker_rows {
            println!(
                "  {:>3} workers: {:>8.3}  (level {})",
                row.workers,
                row.ns / 1e6,
                row.level
            );
        }
    }
    if !result.rows.is_empty() {
        println!("\nsizes with {} workers, ms per tick:", result.workers);
        println!(
            "  {:>8} {:>8} {:>9} {:>9} {:>9} {:>9} {:>9}   best way",
            "bibites", "bodies", "inline", "level 0", "level 1", "level 2", "level 3"
        );
        for row in &result.rows {
            let (level, best) = row.best_pooled();
            let way = if best < row.ns[0] {
                format!("level {level}, {:.2}x", row.ns[0] / best)
            } else {
                "inline".to_owned()
            };
            println!(
                "  {:>8} {:>8} {:>9.3} {:>9.3} {:>9.3} {:>9.3} {:>9.3}   {way}",
                row.bibites,
                row.bodies,
                row.ns[0] / 1e6,
                row.ns[1] / 1e6,
                row.ns[2] / 1e6,
                row.ns[3] / 1e6,
                row.ns[4] / 1e6
            );
        }
    }
    println!(
        "\nresult: {} workers; the pool pays from about {} bibites; a world that big starts at level {}; up to {:.2}x faster than one thread at the biggest size measured",
        result.workers, result.pool_bibites, result.start_level, result.speedup
    );
    let text = result.to_text();
    let mut targets: Vec<std::path::PathBuf> = args.out.iter().cloned().collect();
    if args.save {
        targets.push(
            bibites_io::storage::StoragePaths::default_local()
                .root
                .join("calibration.txt"),
        );
    }
    for path in targets {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        }
        std::fs::write(&path, &text)
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        println!("saved: {}", path.display());
    }
    Ok(())
}

/// A world prepared for a run/benchmark.
struct PreparedWorld {
    world: World,
    spawned: usize,
    label: String,
}

/// Builds a world from a scenario or save zip.
fn prepare_zip(
    path: &std::path::Path,
    seed: u64,
    settings_override: Option<&SimSettings>,
    templates_dir: Option<&std::path::Path>,
) -> Result<PreparedWorld, String> {
    match prepare_scenario(path, seed, settings_override, templates_dir) {
        Ok(prepared) => Ok(prepared),
        Err(scenario_error) => {
            prepare_save(path, seed, settings_override, templates_dir).map_err(|save_error| {
                format!("not a scenario ({scenario_error}) and not a save ({save_error})")
            })
        }
    }
}

/// Builds a world from a save zip.
fn prepare_save(
    path: &std::path::Path,
    seed: u64,
    settings_override: Option<&SimSettings>,
    templates_dir: Option<&std::path::Path>,
) -> Result<PreparedWorld, String> {
    let mut contents = bibites_io::load_world_contents(path, settings_override)
        .map_err(|error| error.to_string())?;
    contents.seed = seed;
    let label = format!("save {} ({})", contents.scene.name, contents.scene.version);
    let spawned = contents.bibites.len();
    let mut world = World::from_contents(contents)
        .map_err(|error| format!("could not load world contents: {error}"))?;

    // A resumed save can still have an active fresh-scenario spawner (mid-spawn
    // checkpoint). The spawner resolves rows by template name, so load the same
    // external templates the scenario path uses before running.
    if let Some(dir) = templates_dir
        .map(std::path::Path::to_path_buf)
        .or_else(default_templates_dir)
    {
        let rows: Vec<String> = world
            .bibite_spawns
            .iter()
            .map(|row| row.path.clone())
            .collect();
        let templates = load_template_dir(&dir, &rows)?;
        if !templates.is_empty() {
            eprintln!(
                "loaded {} template(s) from {}",
                templates.len(),
                dir.display()
            );
        }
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
        // `SaveSystem.LoadWorld` -> `ResumeSpawners`: a loaded world runs its default-bibite spawner (unless a checkpoint brought the spawner's own state).
        if !world.fresh_scenario_spawner_started() {
            let _ = world.resume_spawner_after_load();
        }
    }

    Ok(PreparedWorld {
        world,
        spawned,
        label,
    })
}

/// Builds a world from a scenario zip and seeds/spawns its starting population.
fn prepare_scenario(
    path: &std::path::Path,
    seed: u64,
    settings_override: Option<&SimSettings>,
    templates_dir: Option<&std::path::Path>,
) -> Result<PreparedWorld, String> {
    let bundle = bibites_io::load_scenario_bundle(path).map_err(|error| error.to_string())?;
    let label = format!("scenario {}", bundle.info.name);
    let mut settings = bundle.settings;
    if let Some(over) = settings_override {
        settings.independents = over.independents.clone();
        settings.sync_rates_from_independents();
    }
    let mut templates = bundle.templates;
    let external_templates_dir = templates_dir
        .map(std::path::Path::to_path_buf)
        .or_else(default_templates_dir);
    if let Some(dir) = &external_templates_dir {
        let rows: Vec<String> = bundle
            .scenario
            .bibite_spawns
            .iter()
            .map(|row| row.path.clone())
            .collect();
        let external = load_template_dir(dir, &rows)?;
        if !external.is_empty() {
            eprintln!(
                "loaded {} template(s) from {}",
                external.len(),
                dir.display()
            );
        }
        templates.extend(external);
    }
    let mut world = World::new(settings, bundle.scenario, seed)
        .map_err(|error| format!("could not build world: {error}"))?;
    let _ = world.seed_scenario_world();
    // The game's fresh-scenario spawner: one bibite immediately, then
    // `virginSpawnRate` (default 1/s) until each spawn row's minimum is met.
    // (The old up-front mass spawn is replaced; save loading is unaffected.)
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
    Ok(PreparedWorld {
        world,
        spawned,
        label,
    })
}

/// The installed game's user template folder, when present. Used only when
/// `--templates` is not supplied, so scenario runs resolve the same templates
/// the game would use.
fn default_templates_dir() -> Option<std::path::PathBuf> {
    let user_profile = std::env::var_os("USERPROFILE")?;
    let dir = std::path::PathBuf::from(user_profile)
        .join("AppData")
        .join("LocalLow")
        .join("The Bibites")
        .join("The Bibites")
        .join("Bibites")
        .join("Templates");
    dir.is_dir().then_some(dir)
}

/// Which of the template files `paths` can a spawn row with one of the paths `rows` resolve to (`World::template_name_matches`)? The others are never looked
/// at by the world, so they are not read: a folder of 224 templates (10 MB) cost 0.2 s before every run, twenty times the run of a small pellet scenario.
fn wanted_template_files(
    paths: Vec<std::path::PathBuf>,
    rows: &[String],
) -> Vec<std::path::PathBuf> {
    paths
        .into_iter()
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                rows.iter()
                    .any(|row| World::template_name_matches(row, &name))
            })
        })
        .collect()
}

/// Loads the `.bb8template` files of a directory (sorted by file name) that a spawn row can resolve to, so scenario spawn rows can resolve templates the
/// scenario does not bundle (`rows` are the rows' paths).
fn load_template_dir(
    dir: &std::path::Path,
    rows: &[String],
) -> Result<Vec<(String, bibites_io::LoadedGenome)>, String> {
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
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
    let paths = wanted_template_files(paths, rows);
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
            // User template folders can contain edited/broken files that the
            // game itself repairs or ignores; one bad file must not block a run.
            Err(error) => eprintln!(
                "warning: skipping unreadable template {}: {error}",
                path.display()
            ),
        }
    }
    Ok(templates)
}

/// Builds a synthetic benchmark world: default ecology + N starter bibites.
///
/// The world area scales with `sqrt(N)` so every population is benchmarked at
/// the same density as the 2,000-bibite reference world (4,000 × 4,000 units);
/// zone count scales with area, keeping pellet/zone density constant.
#[cfg(test)]
fn prepare_synthetic(
    count: usize,
    pellets: usize,
    seed: u64,
    preset: BenchPreset,
) -> Result<PreparedWorld, String> {
    prepare_synthetic_with(
        SyntheticSpec {
            count,
            pellets,
            corpses: CorpseShare::None,
            corpse_decay: None,
            preset,
        },
        seed,
    )
}

/// What `bench` asks of the synthetic world.
struct SyntheticSpec {
    /// Total bibites, corpses included (the population is constant across `--corpses` values).
    count: usize,
    pellets: usize,
    corpses: CorpseShare,
    corpse_decay: Option<f32>,
    preset: BenchPreset,
}

/// Builds the synthetic world of [`SyntheticSpec`] (SPEC-041: the first `corpses` bibites are killed through the game's own
/// death path, so they become real corpses with their bodies, colliders and joints, before the first tick is timed).
fn prepare_synthetic_with(spec: SyntheticSpec, seed: u64) -> Result<PreparedWorld, String> {
    let SyntheticSpec {
        count,
        pellets,
        corpses,
        corpse_decay,
        preset,
    } = spec;
    let mut settings = SimSettings::game_defaults();
    // `seasons` is a game's world: the game's size whatever the few bibites it holds.
    let scale = if preset == BenchPreset::Seasons {
        1.0
    } else {
        (count as f32 / 2_000.0).sqrt()
    };
    settings.independents.simulation_size = (2_000.0 * scale).min(20_000.0);
    if let Some(factor) = corpse_decay {
        settings.scenario.corpse_decay_factor = factor;
    }
    let mut scenario = ScenarioData::with_default_zone_group();
    match preset {
        BenchPreset::Rich => scenario.zone_groups = vec![rich_zone_group()],
        // No zone grows pellets: the thousands that lie there are the ones the long game left, and they rest.
        BenchPreset::Seasons => scenario = ScenarioData::default(),
        BenchPreset::Default => {}
    }
    let mut world = World::new(settings, scenario, seed)
        .map_err(|error| format!("could not build world: {error}"))?;
    let _ = world.seed_scenario_world();
    if preset == BenchPreset::Seasons {
        world
            .add_settings_changer(seasons_drag_animator())
            .map_err(|error| format!("could not add the seasons animator: {error}"))?;
    }
    let spawned = spawn_synthetic_bibites(&mut world, count)?;
    spawn_synthetic_pellets(&mut world, pellets)?;
    let dead = corpses.of(count);
    if dead > 0 {
        make_synthetic_corpses(&mut world, dead)?;
    }
    let kind = match preset {
        BenchPreset::Default => "synthetic",
        BenchPreset::Rich => "synthetic rich",
        BenchPreset::Seasons => "synthetic seasons",
    };
    let mut label = format!("{kind} {count} bibites");
    if pellets > 0 {
        label.push_str(&format!(" + {pellets} pellets"));
    }
    if dead > 0 {
        label.push_str(&format!(" ({dead} corpses)"));
    }
    Ok(PreparedWorld {
        world,
        spawned,
        label,
    })
}

/// Seconds of the ramp of [`seasons_drag_animator`].
const SEASONS_RAMP_SECONDS: f32 = 1000.0;
/// How much the ramp of [`seasons_drag_animator`] adds to the factor by its end (1 %).
const SEASONS_RAMP_RISE: f32 = 0.01;

/// The animator of `--preset seasons` (SPEC-054 D7): `dragCoefficient` × a ramp from 1 to 1.01 over 1,000 simulated seconds that
/// starts over. The factor grows about 1e-6 every 0.1 s evaluation, far above one `f32` step of a drag of 5, so the stored value changes
/// at every evaluation, at any simulated time: the case that made the resting-pellet layer wake every sleeper (SPEC-053).
fn seasons_drag_animator() -> SettingsChanger {
    SettingsChanger {
        name: "seasons drag ramp".to_owned(),
        settings_bases: vec![SettingBase {
            key: "dragCoefficient".to_owned(),
            base: SimSettings::game_defaults().scenario.drag_coefficient,
        }],
        points: vec![
            SplinePoint::new(0.0, 1.0),
            SplinePoint::new(SEASONS_RAMP_SECONDS, 1.0 + SEASONS_RAMP_RISE),
        ],
        repeat: true,
        start: 0.0,
    }
}

/// Kills the first `count` bibites (by id, so the choice is deterministic) with `World::kill_bibite` and resolves the deaths,
/// which leaves them as corpses when the world has corpses enabled (the `BibiteBody.Die` path).
fn make_synthetic_corpses(world: &mut World, count: usize) -> Result<(), String> {
    let ids: Vec<_> = world.bibites.ids().take(count).collect();
    for id in ids {
        if !world.kill_bibite(id) {
            return Err("could not kill a synthetic bibite".into());
        }
    }
    world.step_death_resolution();
    let corpses = world.sample_stats().counts.corpses as usize;
    if corpses != count {
        return Err(format!(
            "asked for {count} corpses but the world has {corpses} (are corpses enabled?)"
        ));
    }
    Ok(())
}

/// The zones of `--preset rich` (SPEC-037 D4): the default group's plant zones, scaled with the world and with more
/// fertility and biomass, so the pellets are not eaten out in the ticks a bench measures.
fn rich_zone_group() -> bibites_core::settings::ZoneGroupSettings {
    let mut group = bibites_core::settings::ZoneGroupSettings::game_defaults();
    group.scale_with_sim = true;
    group.template.fertility *= RICH_ZONE_FACTOR;
    group.template.biomass_density *= RICH_ZONE_FACTOR;
    group.template.radius_relative *= RICH_ZONE_RADIUS_FACTOR;
    group
}

/// How much more fertile and dense the zones of `--preset rich` are than the default group's. With the radius below, 2,000
/// bibites end 3,000 ticks with more pellets than bibites (×4 left 98; measured in SPEC-037, stage 1).
const RICH_ZONE_FACTOR: f32 = 10.0;
/// How much wider the zones of `--preset rich` are than the default group's.
const RICH_ZONE_RADIUS_FACTOR: f32 = 2.0;

/// Amount in `u²` of each plant pellet of a dense synthetic world.
const SYNTHETIC_PELLET_AMOUNT: f32 = 20.0;

/// Adds `count` plant pellets at deterministic random positions inside the world bounds.
fn spawn_synthetic_pellets(world: &mut World, count: usize) -> Result<(), String> {
    let min = world.bounds.min();
    let max = world.bounds.max();
    for index in 0..count {
        let mut rng = world
            .rng
            .fork(0x09E1_1E75 ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let pos = Vec2::new(rng.f32_range(min.x, max.x), rng.f32_range(min.y, max.y));
        world
            .spawn_pellet_with_amount(MaterialKind::Plant, pos, SYNTHETIC_PELLET_AMOUNT)
            .ok_or_else(|| format!("could not place synthetic pellet {index}"))?;
    }
    Ok(())
}

/// Builds a world containing a single bibite from a genome file.
fn prepare_genome(path: &std::path::Path, seed: u64) -> Result<PreparedWorld, String> {
    let loaded = if path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("bb8template"))
    {
        bibites_io::load_template(path)
    } else {
        bibites_io::load_genome(path)
    }
    .map_err(|error| error.to_string())?;
    let label = format!("genome {}", path.display());
    let settings = SimSettings::game_defaults();
    let scenario = ScenarioData::with_default_zone_group();
    let mut world = World::new(settings, scenario, seed)
        .map_err(|error| format!("could not build world: {error}"))?;
    let _ = world.seed_scenario_world();
    spawn_one(
        &mut world,
        &loaded.genome,
        &loaded.meta,
        &loaded.brain,
        SpawnVitals::Adult,
        0,
        true,
    )?;
    Ok(PreparedWorld {
        world,
        spawned: 1,
        label,
    })
}

/// Spawns `count` starter adult bibites at deterministic random positions.
fn spawn_synthetic_bibites(world: &mut World, count: usize) -> Result<usize, String> {
    for index in 0..count {
        spawn_one(
            world,
            &Genome::starter(),
            &GenomeMeta::default(),
            &Brain::starter(),
            SpawnVitals::Adult,
            index as u64,
            false,
        )?;
    }
    Ok(count)
}

/// Spawns one bibite at a deterministic random position inside the world bounds.
///
/// `spawn_index` gives each spawn its own RNG stream (`Rng::fork` is
/// position-independent, so re-forking the same tag would put every bibite at
/// the same position — see `docs/PERF_DIAGNOSIS.md` F1). `zone_spawn` selects
/// the game's shape-aware zone spawn location (for explicit template/genome
/// runs) instead of a uniform point in the world (synthetic benchmarks).
fn spawn_one(
    world: &mut World,
    genome: &Genome,
    meta: &GenomeMeta,
    brain: &Brain,
    vitals: SpawnVitals,
    spawn_index: u64,
    zone_spawn: bool,
) -> Result<(), String> {
    let mut rng = world
        .rng
        .fork(0xB1B1_7E50 ^ spawn_index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let pos = if zone_spawn && !world.zones.zones.is_empty() {
        let index = (rng.next_u64() as usize) % world.zones.zones.len();
        world.zones.zones[index].spawn_location()
    } else {
        let min = world.bounds.min();
        let max = world.bounds.max();
        let margin = (max - min).length() * 0.05;
        let low = min + Vec2::splat(margin);
        let high = max - Vec2::splat(margin);
        Vec2::new(rng.f32_range(low.x, high.x), rng.f32_range(low.y, high.y))
    };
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

/// Inspects a file without simulating.
pub fn info(path: &std::path::Path) -> Result<(), String> {
    let kind = file_kind(path);
    match kind {
        FileKind::Genome => {
            let summary = bibites_io::inspect(path).map_err(|error| error.to_string())?;
            println!("file:       {}", path.display());
            println!("shape:      {}", shape_label(summary.shape));
            println!("version:    {}", summary.version);
            println!(
                "genes:      {} (expected {})",
                summary.gene_count,
                bibites_core::genome::N_GENES
            );
            println!(
                "nodes:      {} (inputs {}, outputs {}, hidden {})",
                summary.node_count, summary.input_count, summary.output_count, summary.hidden_count
            );
            println!("synapses:   {}", summary.synapse_count);
            if let Some(tag) = &summary.species_tag {
                println!("species:    {tag}");
            }
            println!("generation: {}", summary.generation);
            Ok(())
        }
        FileKind::Settings => {
            let settings =
                bibites_io::load_settings_file(path).map_err(|error| error.to_string())?;
            print_settings_summary(path, &settings);
            Ok(())
        }
        FileKind::Bundle => info_bundle(path),
        FileKind::Unknown => Err(format!(
            "unsupported file type for `info`: {} (supported: .bb8, .bb8template, \
             .bb8settings, .zip)",
            path.display()
        )),
    }
}

fn print_settings_summary(path: &std::path::Path, settings: &SimSettings) {
    println!("file:       {}", path.display());
    println!("kind:       settings (.bb8settings)");
    println!("sim tps:    {}", settings.sim_tps);
    println!("brain tps:  {}", settings.brain_tps);
    println!("decay tps:  {}", settings.decay_tps);
    println!("sim size:   {}", settings.independents.simulation_size);
    println!(
        "scenario:   initialSeeding={} pelletEnergy={}",
        settings.scenario.initial_seeding, settings.scenario.pellet_energy
    );
}

fn info_bundle(path: &std::path::Path) -> Result<(), String> {
    match bibites_io::load_scenario_bundle(path) {
        Ok(bundle) => {
            println!("file:       {}", path.display());
            println!("kind:       scenario (.zip)");
            println!("name:       {}", bundle.info.name);
            println!("version:    {}", bundle.info.version_text);
            println!(
                "settings:   simTPS={} brainTPS={} decayTPS={} simSize={}",
                bundle.settings.sim_tps,
                bundle.settings.brain_tps,
                bundle.settings.decay_tps,
                bundle.settings.independents.simulation_size
            );
            println!(
                "world:      {} zones, {} zone groups, {} spawn rows",
                bundle.scenario.zones.len(),
                bundle.scenario.zone_groups.len(),
                bundle.scenario.bibite_spawns.len()
            );
            println!(
                "tools:      {} rad towers, {} phero towers, {} colour killers",
                bundle.scenario.rad_towers.len(),
                bundle.scenario.phero_towers.len(),
                bundle.scenario.color_killers.len()
            );
            println!("templates:  {} bundled", bundle.templates.len());
            Ok(())
        }
        Err(scenario_error) => {
            let save = bibites_io::load_save_bundle(path).map_err(|save_error| {
                format!("not a scenario ({scenario_error}) and not a save ({save_error})")
            })?;
            println!("file:       {}", path.display());
            println!("kind:       save (.zip)");
            println!("version:    {}", save.version);
            println!(
                "settings:   simTPS={} brainTPS={} decayTPS={} simSize={}",
                save.settings.sim_tps,
                save.settings.brain_tps,
                save.settings.decay_tps,
                save.settings.independents.simulation_size
            );
            println!(
                "entities:   {} bibites, {} eggs",
                save.bibites.len(),
                save.eggs.len()
            );
            println!(
                "sections:   pellets={} pheromones={} species={} data.bin={} templates={}",
                save.pellets.is_some(),
                save.pheromones.is_some(),
                save.species.is_some() || save.species_raw.is_some(),
                save.data_bin.as_ref().map_or(0, Vec::len),
                save.templates.len()
            );
            Ok(())
        }
    }
}

/// Validates a file and its round-trip.
pub fn check(path: &std::path::Path) -> Result<(), String> {
    match file_kind(path) {
        FileKind::Genome => {
            let loaded = if is_template(path) {
                bibites_io::load_template(path).map_err(|error| error.to_string())?
            } else {
                bibites_io::load_genome(path).map_err(|error| error.to_string())?
            };
            let written = loaded.to_json().map_err(|error| error.to_string())?;
            let reparsed = bibites_io::from_json(&written).map_err(|error| error.to_string())?;

            if loaded.genome != reparsed.genome {
                return Err(format!("round-trip mismatch in genes: {}", path.display()));
            }
            // The I1 writer intentionally serializes genome + brain *structure*
            // only (templates carry no runtime state, and living .bb8 files are
            // re-emitted as genome-only). Compare the serialized structure, not
            // the transient Value/LastInput/LastOutput state.
            if !brains_structurally_equal(&loaded.brain, &reparsed.brain) {
                return Err(format!(
                    "round-trip mismatch in brain topology/parameters: {}",
                    path.display()
                ));
            }
            println!(
                "OK: {} ({} -> {}) genes={} nodes={} synapses={} [structural round-trip]",
                path.display(),
                loaded.version,
                bibites_io::present_version(),
                loaded.genome.genes.len(),
                loaded.brain.node_count(),
                loaded.brain.synapse_count()
            );
            Ok(())
        }
        FileKind::Settings => {
            let settings =
                bibites_io::load_settings_file(path).map_err(|error| error.to_string())?;
            let serialized = bibites_io::serialize_save_settings(&settings)
                .map_err(|error| error.to_string())?;
            bibites_io::parse_settings_json(&serialized).map_err(|error| error.to_string())?;
            println!(
                "OK: {} settings round-trip (simTPS={} brainTPS={} decayTPS={})",
                path.display(),
                settings.sim_tps,
                settings.brain_tps,
                settings.decay_tps
            );
            Ok(())
        }
        FileKind::Bundle => {
            info_bundle(path)?;
            println!("OK: bundle parsed");
            Ok(())
        }
        FileKind::Unknown => Err(format!(
            "unsupported file type for `check`: {} (supported: .bb8, .bb8template, \
             .bb8settings, .zip)",
            path.display()
        )),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileKind {
    Genome,
    Settings,
    Bundle,
    Unknown,
}

fn file_kind(path: &std::path::Path) -> FileKind {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("bb8") | Some("bb8template") => FileKind::Genome,
        Some("bb8settings") => FileKind::Settings,
        Some("zip") => FileKind::Bundle,
        _ => FileKind::Unknown,
    }
}

fn is_template(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("bb8template"))
}

fn shape_label(shape: bibites_io::SourceShape) -> &'static str {
    use bibites_io::SourceShape;
    match shape {
        SourceShape::Template => "template (.bb8template)",
        SourceShape::GenomeOnlyBb8 => "genome (.bb8)",
        SourceShape::LivingBb8 => "living bibite (.bb8)",
        SourceShape::EggBb8 => "egg (.bb8)",
    }
}

/// Compares the parts of a brain that the I1 serializer round-trips: node
/// topology/types/innovations/base activations/descriptions and every synapse
/// record (weight, enabled, ids). Runtime state is intentionally excluded.
fn brains_structurally_equal(
    left: &bibites_core::brain::Brain,
    right: &bibites_core::brain::Brain,
) -> bool {
    if left.node_count() != right.node_count() || left.synapse_count() != right.synapse_count() {
        return false;
    }
    let left_nodes = left.to_node_records();
    let right_nodes = right.to_node_records();
    if left_nodes.len() != right_nodes.len() {
        return false;
    }
    for (a, b) in left_nodes.iter().zip(right_nodes.iter()) {
        if a.node_type != b.node_type
            || a.index != b.index
            || a.innovation != b.innovation
            || a.base_activation.to_bits() != b.base_activation.to_bits()
        {
            return false;
        }
        // `desc` is deliberately not compared: the game derives canonical names
        // for base/hidden nodes during load normalisation (e.g. "Hidden0"), so
        // None and the derived name are equivalent. Custom descriptions are
        // preserved by the writer and covered by the io unit tests.
    }
    left.to_synapse_records() == right.to_synapse_records()
}

/// What the resting-corpse layer did since `before` (SPEC-059 D1): the counters are kept since the world was made, the figures of the
/// bench are those of the measured ticks only. `asleep` is the number now.
fn corpse_sleep_since(world: &World, before: CorpseSleepStats) -> CorpseSleepStats {
    let now = world.corpse_bridge_stats();
    CorpseSleepStats {
        ticks: now.ticks - before.ticks,
        skipped: now.skipped - before.skipped,
        slept: now.slept - before.slept,
        changed: now.changed - before.changed,
        touched: now.touched - before.touched,
        asleep: now.asleep,
        positions: now.positions - before.positions,
        build_visits: now.build_visits - before.build_visits,
        after_visits: now.after_visits - before.after_visits,
    }
}

/// The bench line of the resting-corpse layer, per tick on average.
fn corpse_sleep_line(stats: &CorpseSleepStats) -> String {
    let ticks = stats.ticks.max(1) as f64;
    format!(
        "resting corpses: {} asleep; per tick {:.1} skipped, {:.2} fell asleep, {:.2} woken by a change, {:.2} by a touch; bridge walk per tick: build {:.1}, write-back {:.1} of {:.1} bodies",
        stats.asleep,
        stats.skipped as f64 / ticks,
        stats.slept as f64 / ticks,
        stats.changed as f64 / ticks,
        stats.touched as f64 / ticks,
        stats.build_visits as f64 / ticks,
        stats.after_visits as f64 / ticks,
        stats.positions as f64 / ticks
    )
}

/// Prints the per-phase simulation timing breakdown collected by `World`.
fn print_phase_table(world: &World, corpses_before: CorpseSleepStats) {
    let timings = world.phase_timings();
    println!("{:<18} {:>10} {:>8}", "phase", "ms/tick", "share");
    for phase in bibites_core::sim::Phase::ALL {
        println!(
            "{:<18} {:>10.3} {:>7.1}%",
            phase.name(),
            timings.mean_nanos(phase) / 1e6,
            timings.share(phase) * 100.0
        );
        // The stages inside the phase, indented, with their share of the phase.
        let phase_nanos = timings.nanos(phase).max(1) as f64;
        for stage in bibites_core::sim::Stage::ALL
            .into_iter()
            .filter(|stage| stage.phase() == phase)
        {
            println!(
                "  {:<18} {:>10.3} {:>7.1}%  of {}",
                stage.name(),
                timings.mean_stage_nanos(stage) / 1e6,
                timings.stage_nanos[stage as usize] as f64 / phase_nanos * 100.0,
                phase.name()
            );
        }
    }
    println!(
        "at the end: {} bibites, {} pellets, {} eggs",
        world.bibites.len(),
        world.pellets.len(),
        world.eggs.len()
    );
    let sleep = world.pellet_sleep_stats();
    if sleep.ticks > 0 {
        println!(
            "resting pellets: {} asleep, {} awake; per tick {:.1} promoted into the step, {:.1} fell asleep ({:.1} of them over another sleeper), {:.1} woke",
            sleep.asleep,
            sleep.awake,
            sleep.promoted as f64 / sleep.ticks as f64,
            sleep.slept as f64 / sleep.ticks as f64,
            sleep.overlapped as f64 / sleep.ticks as f64,
            sleep.woken as f64 / sleep.ticks as f64
        );
    }
    let corpses = corpse_sleep_since(world, corpses_before);
    if corpses.ticks > 0 && (corpses.asleep > 0 || corpses.slept > 0) {
        println!("{}", corpse_sleep_line(&corpses));
    }
    let load = world.load_stats();
    let ticks = timings.ticks.max(1) as f64;
    println!("senses due per tick: {:.1}", load.sense_due as f64 / ticks);
    if load.solver_ticks > 0 {
        let passes = load.solver_ticks as f64;
        println!(
            "islands per solver pass: {:.1} holding {:.1} bodies; largest {:.1} bodies on average ({:.1}% of the held), {} at most",
            load.islands as f64 / passes,
            load.island_bodies as f64 / passes,
            load.largest_island_bodies as f64 / passes,
            load.largest_island_bodies as f64 / load.island_bodies.max(1) as f64 * 100.0,
            load.largest_island
        );
    }
    let order = load.order;
    if order.ticks() > 0 {
        let counted = order.ticks() as f64;
        println!(
            "x-order: {:.1}% repaired, {:.1}% carried through bodies entering or leaving ({:.1} swaps per carried tick); sorted from scratch {:.1}% (too few bodies kept), {:.1}% (budget spent); {:.1}% of the ticks on the pool",
            order.repaired as f64 / counted * 100.0,
            order.carried_changed as f64 / counted * 100.0,
            order.swaps as f64 / (order.repaired + order.carried_changed).max(1) as f64,
            order.scratch_changed as f64 / counted * 100.0,
            order.scratch_budget as f64 / counted * 100.0,
            order.pooled as f64 / counted * 100.0
        );
    }
    // Which of the bibites' pass-B turns ran on the worker pool (parallel ticks only).
    let lanes = world.pass_b_lanes();
    let turns = (lanes.light + lanes.heavy).max(1) as f64;
    if lanes.ticks > 0 {
        println!(
            "pass-b turns: {:.1}% on the pool; in dense order {:.1}% (mouth {:.1}%, held {:.1}%, vomit {:.1}%, eggs {:.1}%, pheromone {:.1}%, dead {:.1}%)",
            lanes.light as f64 / turns * 100.0,
            lanes.heavy as f64 / turns * 100.0,
            lanes.mouth as f64 / turns * 100.0,
            lanes.held as f64 / turns * 100.0,
            lanes.vomit as f64 / turns * 100.0,
            lanes.eggs as f64 / turns * 100.0,
            lanes.emit as f64 / turns * 100.0,
            lanes.dead as f64 / turns * 100.0
        );
        if lanes.corpses_in_sweep > 0 {
            println!(
                "corpses: {:.1}% of the turns were a corpse's decay taken on the pool",
                lanes.corpses_in_sweep as f64 / turns * 100.0
            );
        }
        // The dense-order turns that were cut in parts: what of them the pool took.
        let heavy = lanes.heavy.max(1) as f64;
        println!(
            "dense-order turns cut in parts: head taken in the sweep {:.1}%, last part on the pool {:.1}% of the dense-order turns",
            lanes.head_in_sweep as f64 / heavy * 100.0,
            lanes.post_on_pool as f64 / heavy * 100.0
        );
    }
    // How a world that measures its own ticks ran them (inline, on the pool at each level), what the probes found, and the way it ended on.
    let tuner = world.pool_tuner_stats();
    if tuner.inline_ticks + tuner.pooled_ticks > 0 {
        let mean = |nanos: Option<f64>| {
            nanos.map_or_else(|| "-".to_owned(), |nanos| format!("{:.3}", nanos / 1e6))
        };
        println!(
            "pool tuner: {} ticks inline, {} on the pool (by level {:?}); {} probes ({} dropped early), {} switches, ended {}; latest mean tick in ms: inline {}, pool level 0 {}, 1 {}, 2 {}, 3 {}",
            tuner.inline_ticks,
            tuner.pooled_ticks,
            tuner.level_ticks,
            tuner.probes,
            tuner.aborted_probes,
            tuner.switches,
            world.pool_arm().label(),
            mean(tuner.arm_ns[0]),
            mean(tuner.arm_ns[1]),
            mean(tuner.arm_ns[2]),
            mean(tuner.arm_ns[3]),
            mean(tuner.arm_ns[4])
        );
    }
}

/// Emits Rust brain evaluator outputs for the independent Python checker.
pub fn braincheck(fixture: &std::path::Path, out: Option<&std::path::Path>) -> Result<(), String> {
    crate::braincheck::run(fixture, out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_template_files_a_spawn_row_can_name_are_loaded() {
        use std::path::PathBuf;
        let files: Vec<PathBuf> = [
            "A.bb8template",
            "Basic bibite.bb8template",
            "Basic bibite 2.bb8template",
            "Z.bb8template",
        ]
        .iter()
        .map(|name| PathBuf::from("T").join(name))
        .collect();
        let names = |wanted: Vec<PathBuf>| -> Vec<String> {
            wanted
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            names(super::wanted_template_files(files.clone(), &[])),
            Vec::<String>::new()
        );
        assert_eq!(
            names(super::wanted_template_files(
                files.clone(),
                &[String::new()]
            )),
            Vec::<String>::new()
        );
        assert_eq!(
            names(super::wanted_template_files(
                files.clone(),
                &["Basic bibite".to_owned()]
            )),
            vec!["Basic bibite.bb8template"]
        );
        assert_eq!(
            names(super::wanted_template_files(
                files,
                &[
                    "C:\\x\\Z.bb8template".to_owned(),
                    "A".to_owned(),
                    "Q".to_owned()
                ]
            )),
            vec!["A.bb8template", "Z.bb8template"]
        );
    }

    use super::*;

    /// A save+sidecar resume must produce exactly the same world as one long run.
    #[test]
    fn checkpoint_sidecar_resume_is_bit_identical() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(std::path::Path::parent)
            .expect("workspace root");
        let default = root.join("testdata/real/Default.zip");
        if !default.exists() {
            eprintln!("skipping: testdata/real/Default.zip is absent");
            return;
        }
        let seed = 12_345u64;
        let single = {
            let mut prepared = prepare_zip(&default, seed, None, None).expect("default scenario");
            prepared.world.set_threads(1);
            prepared.world.run(400);
            bibites_core::sim::state_fingerprint(&prepared.world)
        };

        let split = {
            let mut first = prepare_zip(&default, seed, None, None).expect("default scenario");
            first.world.set_threads(1);
            // Split mid-virgin-spawn (Default starts 1 and reaches 10 around
            // tick 270); this also exercises spawner template resolution after
            // the save reload.
            first.world.run(200);
            let fp_first = bibites_core::sim::state_fingerprint(&first.world);

            let save = root.join("target/checkpoint_cli_test.zip");
            let contents = first.world.to_contents();
            bibites_io::save_world_contents(&save, &contents).expect("save world");
            let snapshot = first
                .world
                .capture_checkpoint_state()
                .expect("capture checkpoint");
            bibites_io::write_checkpoint_state_with_seed(&save, &snapshot, seed)
                .expect("write sidecar");

            let mut resumed = prepare_save(&save, seed, None, None).expect("reload save");
            resumed.world.set_threads(1);
            let snapshot = bibites_io::read_checkpoint_state_checked(&save, seed)
                .expect("read sidecar")
                .expect("sidecar present");
            resumed
                .world
                .restore_checkpoint_state(&snapshot)
                .expect("restore checkpoint");
            let fp_restored = bibites_core::sim::state_fingerprint(&resumed.world);
            eprintln!("fp first after 200 = {fp_first}, restored = {fp_restored}");
            resumed.world.run(200);
            bibites_core::sim::state_fingerprint(&resumed.world)
        };

        let _ = std::fs::remove_file(root.join("target/checkpoint_cli_test.zip"));
        let _ = std::fs::remove_file(bibites_io::checkpoint_path(
            &root.join("target/checkpoint_cli_test.zip"),
        ));
        assert_eq!(split, single, "sidecar resume diverged from a single run");
    }

    #[test]
    fn template_spawn_lands_inside_a_zone() {
        let mut world = World::new(
            SimSettings::game_defaults(),
            ScenarioData::with_default_zone_group(),
            7,
        )
        .expect("default world");
        let _ = world.seed_scenario_world();
        assert!(
            !world.zones.zones.is_empty(),
            "default zone group should seed zones"
        );
        spawn_one(
            &mut world,
            &Genome::starter(),
            &GenomeMeta::default(),
            &Brain::starter(),
            SpawnVitals::Adult,
            0,
            true,
        )
        .expect("template spawn");
        let pos = world
            .bibites
            .ids()
            .next()
            .and_then(|id| world.bibites.view(id).map(|view| view.pos))
            .expect("spawned bibite");
        assert!(
            world.zones.zones.iter().any(|zone| zone.contains(pos)),
            "zone-aware spawn at {pos:?} is outside every zone"
        );
    }

    /// SPEC-037 D4: the rich preset keeps pellets where the default one is eaten out, and the default preset is the world it was.
    #[test]
    fn rich_preset_keeps_pellets() {
        let run = |preset| {
            let mut prepared =
                prepare_synthetic(500, 0, 0x5255_5354_0000_0000, preset).expect("world");
            prepared.world.set_threads(1);
            prepared.world.run(300);
            (
                prepared.world.pellets.len(),
                prepared.world.bibites.len(),
                prepared.label,
            )
        };
        let (plain, plain_bibites, plain_label) = run(crate::args::BenchPreset::Default);
        let (rich, rich_bibites, rich_label) = run(crate::args::BenchPreset::Rich);
        assert_eq!(plain_label, "synthetic 500 bibites");
        assert_eq!(rich_label, "synthetic rich 500 bibites");
        assert_eq!((plain_bibites, rich_bibites), (500, 500));
        // Measured: 26 and 252 pellets.
        assert!(
            rich >= 5 * plain.max(1),
            "rich {rich} pellets, default {plain}"
        );
        assert!(
            rich >= rich_bibites / 4,
            "rich {rich} pellets for {rich_bibites} bibites"
        );
    }

    /// SPEC-037 D2: timing every tick from the bench leaves the world as `World::run` leaves it.
    #[test]
    fn timed_ticks_match_world_run() {
        let make = || {
            prepare_synthetic(64, 0, 9, crate::args::BenchPreset::Rich)
                .expect("world")
                .world
        };
        let mut plain = make();
        plain.set_threads(1);
        plain.run(40);
        let mut timed = make();
        timed.set_threads(1);
        let mut nanos = Vec::new();
        for _ in 0..40 {
            let started = Instant::now();
            timed.tick();
            nanos.push(started.elapsed().as_nanos() as u64);
        }
        assert_eq!(
            bibites_core::sim::state_fingerprint(&plain),
            bibites_core::sim::state_fingerprint(&timed)
        );
        let detail = bench_detail(&timed, &nanos);
        assert!(
            detail
                .tick_times
                .is_some_and(|times| times.max_ms >= times.p50_ms)
        );
        assert_eq!(detail.phase_ms.len(), bibites_core::sim::Phase::ALL.len());
        assert!(
            detail
                .stage_ms
                .iter()
                .any(|(name, _)| name == "physics/solve")
        );
    }

    /// SPEC-042 D3: sampling the counters after every tick (`bench --window`) leaves the world as `World::run` leaves it.
    #[test]
    fn window_sampling_does_not_change_the_world() {
        let make = || {
            let mut world = prepare_synthetic(64, 0, 11, crate::args::BenchPreset::Rich)
                .expect("world")
                .world;
            world.set_threads(2);
            world
        };
        let mut plain = make();
        plain.run(60);
        let mut sampled = make();
        let mut sampler = TickSampler::new(&sampled);
        let mut samples = Vec::new();
        for _ in 0..60 {
            let incumbent = TickSampler::incumbent(&sampled);
            let started = Instant::now();
            sampled.tick();
            let nanos = started.elapsed().as_nanos() as u64;
            samples.push(sampler.after_tick(&sampled, nanos, incumbent));
        }
        assert_eq!(
            bibites_core::sim::state_fingerprint(&plain),
            bibites_core::sim::state_fingerprint(&sampled)
        );
        // The per-tick deltas add up to what the world's own counters say.
        let phases: u64 = samples
            .iter()
            .map(|tick| tick.phase.iter().sum::<u64>())
            .sum();
        assert_eq!(phases, sampled.phase_timings().nanos.iter().sum::<u64>());
        let promoted: u64 = samples.iter().map(|tick| tick.promoted).sum();
        assert_eq!(promoted, sampled.pellet_sleep_stats().promoted);
        let windows = summarize_windows(&samples, 20);
        assert_eq!(windows.len(), 3);
    }

    /// SPEC-041: `--corpses` leaves the asked share of the population dead through the normal death path, keeps the total, is
    /// deterministic, and `0` corpses is the world it was.
    /// SPEC-059 T1: the bench counters report the corpses at rest as asleep after the warm-up, and none when corpses are off.
    #[test]
    fn resting_corpses_show_in_the_bench_counters() {
        let resting = |corpses_enabled: bool| {
            let mut prepared = prepare_synthetic_with(
                SyntheticSpec {
                    count: 40,
                    pellets: 0,
                    corpses: CorpseShare::None,
                    corpse_decay: None,
                    // (No zone grows pellets in this preset: none lands on a corpse.)
                    preset: BenchPreset::Seasons,
                },
                5,
            )
            .expect("world");
            let world = &mut prepared.world;
            world.settings.scenario.corpses_enabled = corpses_enabled;
            world.settings.scenario.corpse_decay_factor = 0.01;
            let ids: Vec<_> = world.bibites.ids().collect();
            for id in ids {
                assert!(world.kill_bibite(id));
            }
            world.step_death_resolution();
            // Apart from each other and still: boxes that overlap never sleep both, and a sliding corpse takes long to come to rest.
            let ids: Vec<_> = world.bibites.ids().collect();
            for (index, id) in ids.into_iter().enumerate() {
                let motion = world.bibites.motion_mut(id).expect("a corpse");
                motion.pos = Vec2::new(
                    (index % 8) as f32 * 100.0 - 350.0,
                    (index / 8) as f32 * 100.0 - 200.0,
                );
                motion.vel = Vec2::ZERO;
                motion.ang_vel = 0.0;
                motion.rot = 0.0;
            }
            world.run(20);
            let before = world.corpse_bridge_stats();
            world.run(50);
            (corpse_sleep_since(world, before), prepared)
        };
        let (on, _) = resting(true);
        assert_eq!(on.asleep, 40, "{on:?}");
        assert_eq!(on.ticks, 50);
        assert_eq!(on.skipped, 40 * 50);
        assert_eq!(on.positions, 40 * 50);
        assert!(
            corpse_sleep_line(&on).starts_with("resting corpses: 40 asleep; per tick 40.0 skipped")
        );
        let (off, _) = resting(false);
        assert_eq!(
            (off.asleep, off.skipped, off.positions),
            (0, 0, 0),
            "{off:?}"
        );
    }

    /// SPEC-059 T2: what the bridge walks per tick follows the awake, not the sleeping corpses.
    #[test]
    fn sleeping_corpses_are_not_walked_by_the_bridge() {
        let walked = |corpses: usize| {
            const LIVING: usize = 4;
            let mut prepared = prepare_synthetic_with(
                SyntheticSpec {
                    count: corpses + LIVING,
                    pellets: 0,
                    corpses: CorpseShare::None,
                    corpse_decay: None,
                    // (No zone grows pellets in this preset: none lands on a corpse.)
                    preset: BenchPreset::Seasons,
                },
                5,
            )
            .expect("world");
            let world = &mut prepared.world;
            world.settings.scenario.corpses_enabled = true;
            world.settings.scenario.corpse_decay_factor = 0.01;
            let ids: Vec<_> = world.bibites.ids().collect();
            for &id in &ids[..corpses] {
                assert!(world.kill_bibite(id));
            }
            world.step_death_resolution();
            for (index, id) in ids.into_iter().enumerate() {
                let motion = world
                    .bibites
                    .motion_mut(id)
                    .expect("a bibite or its corpse");
                // The corpses in rows, the living far below them.
                motion.pos = if index < corpses {
                    Vec2::new(
                        (index % 8) as f32 * 100.0 - 350.0,
                        (index / 8) as f32 * 100.0,
                    )
                } else {
                    Vec2::new((index - corpses) as f32 * 200.0 - 300.0, -900.0)
                };
                motion.vel = Vec2::ZERO;
                motion.ang_vel = 0.0;
                motion.rot = 0.0;
            }
            world.run(20);
            let before = world.corpse_bridge_stats();
            world.run(50);
            corpse_sleep_since(world, before)
        };
        let (few, many) = (walked(8), walked(40));
        assert_eq!((few.asleep, many.asleep), (8, 40), "{few:?} {many:?}");
        assert_eq!(many.positions, few.positions + 32 * 50);
        assert_eq!(
            (many.build_visits, many.after_visits),
            (few.build_visits, few.after_visits),
            "{few:?} {many:?}"
        );
    }

    #[test]
    fn synthetic_corpses_come_from_the_death_path_and_keep_the_population() {
        let build = |corpses| {
            prepare_synthetic_with(
                SyntheticSpec {
                    count: 40,
                    pellets: 0,
                    corpses,
                    corpse_decay: Some(0.01),
                    preset: BenchPreset::Default,
                },
                5,
            )
            .expect("world")
        };
        let mut none = build(CorpseShare::None);
        let mut quarter = build(CorpseShare::Percent(25.0));
        let again = build(CorpseShare::Percent(25.0));
        let stats = quarter.world.sample_stats();
        assert_eq!(stats.counts.corpses, 10);
        // `counts.bibites` counts the living ones: with the corpses the total of bodies stays constant.
        assert_eq!(stats.counts.bibites + stats.counts.corpses, 40);
        assert_eq!(quarter.world.bibites.len(), 40);
        assert_eq!(none.world.sample_stats().counts.corpses, 0);
        assert_eq!(
            bibites_core::sim::state_fingerprint(&quarter.world),
            bibites_core::sim::state_fingerprint(&again.world)
        );
        let mut plain = prepare_synthetic(40, 0, 5, BenchPreset::Default).expect("world");
        assert_eq!(plain.world.sample_stats().counts.corpses, 0);
        // The corpses are real bodies: they keep being counted after ticks while decay is slow.
        let mut world = quarter.world;
        for _ in 0..5 {
            world.tick();
        }
        assert_eq!(world.sample_stats().counts.corpses, 10);
    }

    /// SPEC-054 D2: the counts of a report are living bibites and corpses apart, and reading them leaves the world as it was.
    #[test]
    fn counts_separate_the_living_from_the_corpses_without_touching_the_world() {
        let prepared = prepare_synthetic_with(
            SyntheticSpec {
                count: 40,
                pellets: 0,
                corpses: CorpseShare::Count(10),
                corpse_decay: Some(0.01),
                preset: crate::args::BenchPreset::Default,
            },
            3,
        )
        .expect("world");
        // `prepared.spawned` is what the old report counted as the population: every body, corpses included.
        assert_eq!(prepared.spawned, 40);
        let before = bibites_core::sim::state_fingerprint(&prepared.world);
        let counts = Counts::of(&prepared.world);
        assert_eq!(
            counts,
            Counts {
                bibites: 30,
                corpses: 10
            }
        );
        assert_eq!(
            bibites_core::sim::state_fingerprint(&prepared.world),
            before
        );
    }

    /// SPEC-054 D1, D4, D5: the clock is the sum of the ticks, repetitions share a seed unless asked, and a differing fingerprint is seen.
    #[test]
    fn bench_clock_seed_and_fingerprint_rules() {
        assert!((wall_seconds(&[1_000_000_000, 500_000_000]) - 1.5).abs() < 1e-12);
        assert_eq!(wall_seconds(&[]), 0.0);
        assert_eq!(bench_seed(0, false), bench_seed(7, false));
        assert_eq!(bench_seed(0, true), 0x5255_5354_0000_0000);
        assert_ne!(bench_seed(0, true), bench_seed(1, true));
        let report = |fingerprint| RunReport {
            label: String::new(),
            ticks: 1,
            bibites_start: 1,
            bibites_end: 1,
            corpses_start: 0,
            corpses_end: 0,
            warmup_ticks: 0,
            wall_secs: 1.0,
            sim_secs: 1.0,
            threads: 1,
            peak_bytes: None,
            state_fingerprint: fingerprint,
            detail: None,
        };
        assert!(same_fingerprints(&[report(Some(5)), report(Some(5))]));
        assert!(!same_fingerprints(&[report(Some(5)), report(Some(6))]));
        assert!(same_fingerprints(&[]));
    }

    /// SPEC-054 D3: a warm-up is ticks of the same world, so `warmup + ticks` ticks end in the state `World::run` gives.
    #[test]
    fn warm_up_ticks_are_ordinary_ticks_of_the_world() {
        let make = || {
            let mut world = prepare_synthetic(48, 0, 21, crate::args::BenchPreset::Default)
                .expect("world")
                .world;
            world.set_threads(1);
            world
        };
        let mut plain = make();
        plain.run(30);
        let mut warmed = make();
        for _ in 0..10 {
            warmed.tick();
        }
        warmed.reset_phase_timings();
        for _ in 0..20 {
            warmed.tick();
        }
        assert_eq!(
            bibites_core::sim::state_fingerprint(&plain),
            bibites_core::sim::state_fingerprint(&warmed)
        );
    }

    /// SPEC-054 D7: the `seasons` world has few living bibites, corpses, thousands of pellets and an animated drag that changes at
    /// every evaluation, and it is deterministic.
    #[test]
    fn seasons_world_is_a_long_game_with_a_drag_that_moves_every_evaluation() {
        use crate::args::{
            SEASONS_BIBITES, SEASONS_CORPSE_DECAY, SEASONS_CORPSES, SEASONS_PELLETS,
        };
        let build = || {
            let mut prepared = prepare_synthetic_with(
                SyntheticSpec {
                    count: SEASONS_BIBITES,
                    pellets: SEASONS_PELLETS,
                    corpses: CorpseShare::Count(SEASONS_CORPSES),
                    corpse_decay: Some(SEASONS_CORPSE_DECAY),
                    preset: crate::args::BenchPreset::Seasons,
                },
                9,
            )
            .expect("world");
            prepared.world.set_simulated_time(115.0 * 3600.0);
            prepared.world.set_threads(1);
            prepared
        };
        let mut a = build();
        assert!(a.label.contains("seasons"), "{}", a.label);
        assert_eq!(
            Counts::of(&a.world),
            Counts {
                bibites: SEASONS_BIBITES - SEASONS_CORPSES,
                corpses: SEASONS_CORPSES
            }
        );
        assert_eq!(a.world.pellets.len(), SEASONS_PELLETS);
        assert!(a.world.zones.zones.is_empty(), "no zone grows pellets");
        assert_eq!(a.world.settings_changers.len(), 1);
        // Over 30 ticks (ten evaluations of 0.1 s at 30 ticks/s) the stored drag takes a new value at every evaluation.
        let mut seen = vec![a.world.settings.scenario.drag_coefficient.to_bits()];
        for _ in 0..30 {
            a.world.tick();
            let bits = a.world.settings.scenario.drag_coefficient.to_bits();
            if seen.last() != Some(&bits) {
                seen.push(bits);
            }
        }
        assert!(
            seen.len() >= 10,
            "the drag changed {} times in 30 ticks: {seen:?}",
            seen.len() - 1
        );
        assert!(a.world.simulated_time() > 115.0 * 3600.0);
        // The same seed gives the same world.
        let mut b = build();
        b.world.run(30);
        assert_eq!(
            bibites_core::sim::state_fingerprint(&a.world),
            bibites_core::sim::state_fingerprint(&b.world)
        );
    }

    #[test]
    fn synthetic_spawns_use_distinct_positions() {
        let mut world = World::new(
            SimSettings::game_defaults(),
            ScenarioData::with_default_zone_group(),
            7,
        )
        .expect("default world");
        let count = spawn_synthetic_bibites(&mut world, 64).expect("spawn");
        assert_eq!(count, 64);
        assert_eq!(world.bibites.len(), 64);

        let positions: Vec<Vec2> = world
            .bibites
            .ids()
            .filter_map(|id| world.bibites.view(id).map(|view| view.pos))
            .collect();
        assert_eq!(positions.len(), 64);

        // Regression for the coincident-spawn bug (docs/PERF_DIAGNOSIS.md F1).
        assert!(
            positions.windows(2).any(|pair| pair[0] != pair[1]),
            "all spawn positions are identical"
        );
        let mut min_distance = f32::INFINITY;
        for (index, left) in positions.iter().enumerate() {
            for right in &positions[index + 1..] {
                min_distance = min_distance.min(left.distance(*right));
            }
        }
        assert!(
            min_distance > 1.0,
            "spawn positions are clustered (min distance {min_distance})"
        );
    }
}

#[cfg(test)]
mod synthetic_world_tests {
    use super::prepare_synthetic;

    /// SPEC-023 stage 1: the dense reference worlds add exactly the asked plant pellets, the same ones every time.
    #[test]
    fn dense_synthetic_worlds_add_the_asked_pellets_deterministically() {
        let plain = prepare_synthetic(20, 0, 7, crate::args::BenchPreset::Default)
            .expect("world")
            .world;
        let dense = prepare_synthetic(20, 500, 7, crate::args::BenchPreset::Default)
            .expect("world")
            .world;
        let again = prepare_synthetic(20, 500, 7, crate::args::BenchPreset::Default)
            .expect("world")
            .world;
        assert_eq!(dense.pellets.len(), plain.pellets.len() + 500);
        assert_eq!(
            bibites_core::sim::state_fingerprint(&dense),
            bibites_core::sim::state_fingerprint(&again)
        );
    }
}
