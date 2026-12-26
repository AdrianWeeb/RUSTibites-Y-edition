//! CLI/window host orchestration for `rustibites-view`.

mod button_guard;
mod cli;
#[cfg(test)]
mod click_audit_tests;
mod headless;
mod key_repeat;
mod menu_repaint;
mod menu_text;
#[cfg(test)]
mod save_folder_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod ui_scale_tests;
mod window;

pub use headless::load_native_sprite_manifest;
pub use window::{format_clock, route_ui_frame};

use crate::*;
use cli::*;
use headless::*;
use window::*;

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bibites_core::brain::Output as BrainOutput;
use bibites_core::math::Vec2;
use bibites_core::world::SlowMotionMode;
use macroquad::miniquad;
use macroquad::prelude::*;

use app::{App, FrameInput, LoadedWorld, ViewMode};
use assets::GameAssets;
use render::ImageStats;

/// Default window/screenshot width in logical pixels.
const DEFAULT_WIDTH: u32 = 1280;
/// Default window/screenshot height in logical pixels.
const DEFAULT_HEIGHT: u32 = 800;
/// Default number of generated-world bibites when no path is given.
const DEFAULT_FALLBACK_BIBITES: usize = 200;
/// Default RNG seed for newly built worlds.
const DEFAULT_SEED: u64 = 12_345;
/// `RUSTIBITES_LOG_FRAMES=1`: once a second the window prints where its CPU time goes (the means over that second, in
/// milliseconds per frame): the simulation steps (`advance`), the scene build, the scene's draw calls, the UI, and the wait in
/// `next_frame` (presenting the frame and waiting for the display).
///
/// SPEC-036 adds what a tick-rate burst needs: the longest frame of the second (its length and the ticks it ran), the frame that ran the
/// most ticks (and its length), the route the ticks take (`loop`, `overlap` or `sim-thread`), and, when an autosave started, the seconds
/// `to_contents` and `save_picture` held the window thread.
///
/// SPEC-046 adds, for the thread that ticks and for the window's, the CPU and the kind of core (P/E) it runs on and its clock, and, for the
/// ticker, its ticks and ms per tick, the way the pool tuner runs them and what each way costs, and the cost of each phase of a tick
/// (`app::tick_probe`). Nothing here changes the pace of the ticks.
struct FrameLog {
    pub(super) enabled: bool,
    pub(super) since: std::time::Instant,
    pub(super) frames: u32,
    pub(super) ticks: u64,
    pub(super) advance: std::time::Duration,
    pub(super) scene: std::time::Duration,
    pub(super) draw_scene: std::time::Duration,
    pub(super) ui: std::time::Duration,
    pub(super) present: std::time::Duration,
    /// Waiting for the ticks that ran beside the drawing (they took longer than the drawing and the wait for the display).
    pub(super) join: std::time::Duration,
    /// The longest frame of the second (seconds) and the ticks counted in it.
    pub(super) longest_frame: f64,
    pub(super) longest_frame_ticks: u64,
    /// The frame with the most ticks of the second, and its length (seconds).
    pub(super) busiest_frame_ticks: u64,
    pub(super) busiest_frame: f64,
    /// Autosaves that started in the second: how many, and the longest `to_contents` and `save_picture` (seconds).
    pub(super) autosaves: u32,
    pub(super) to_contents_max: f64,
    pub(super) save_picture_max: f64,
    /// Menu textures rebuilt in the second (`build_menu_texture`), and the time they took.
    pub(super) menu_builds: u32,
    pub(super) menu_build: std::time::Duration,
    /// Text-key events the system sent in the second (first presses and auto-repeats), and how many of them reached a field (one per key per frame).
    pub(super) key_events: u32,
    pub(super) key_applied: u32,
}

impl FrameLog {
    fn from_env() -> Self {
        let enabled = std::env::var("RUSTIBITES_LOG_FRAMES").is_ok_and(|value| value != "0");
        // SPEC-046: the routes that tick time their batches for this log only while it is on.
        app::tick_probe::set_enabled(enabled);
        Self {
            enabled,
            since: std::time::Instant::now(),
            frames: 0,
            ticks: 0,
            advance: std::time::Duration::ZERO,
            scene: std::time::Duration::ZERO,
            draw_scene: std::time::Duration::ZERO,
            ui: std::time::Duration::ZERO,
            present: std::time::Duration::ZERO,
            join: std::time::Duration::ZERO,
            longest_frame: 0.0,
            longest_frame_ticks: 0,
            busiest_frame_ticks: 0,
            busiest_frame: 0.0,
            autosaves: 0,
            to_contents_max: 0.0,
            save_picture_max: 0.0,
            menu_builds: 0,
            menu_build: std::time::Duration::ZERO,
            key_events: 0,
            key_applied: 0,
        }
    }

    /// Notes one rebuilt menu texture and what it cost.
    fn note_menu_build(&mut self, took: std::time::Duration) {
        self.menu_builds += 1;
        self.menu_build += took;
    }

    /// Notes the text keys of this frame (events from the system, presses the fields saw).
    fn note_keys(&mut self, (events, applied): (u32, u32)) {
        self.key_events += events;
        self.key_applied += applied;
    }

    /// Notes one frame: its length (`get_frame_time`, the clock the viewer's time keeper runs on) and the ticks counted in it.
    fn note_frame(&mut self, frame_dt: f32, ticks: u64) {
        if !self.enabled {
            return;
        }
        let frame = f64::from(frame_dt);
        if frame > self.longest_frame {
            self.longest_frame = frame;
            self.longest_frame_ticks = ticks;
        }
        if ticks > self.busiest_frame_ticks {
            self.busiest_frame_ticks = ticks;
            self.busiest_frame = frame;
        }
    }

    /// Notes the seconds an autosave that just started spent on the window thread.
    fn note_autosave(&mut self, (to_contents, save_picture): (f64, f64)) {
        if !self.enabled {
            return;
        }
        self.autosaves += 1;
        self.to_contents_max = self.to_contents_max.max(to_contents);
        self.save_picture_max = self.save_picture_max.max(save_picture);
    }

    /// Prints and resets the means when a second has passed.
    fn report(
        &mut self,
        scene: &render::Scene,
        pellets: usize,
        bibites: usize,
        keeper: &time_keeper::TimeKeeper,
        route: &str,
    ) {
        if !self.enabled {
            return;
        }
        self.frames += 1;
        let elapsed = self.since.elapsed();
        if elapsed.as_secs_f64() < 1.0 {
            return;
        }
        let frames = f64::from(self.frames);
        let ms = |total: std::time::Duration| total.as_secs_f64() * 1000.0 / frames;
        // How often consecutive sprites use different atlas textures (each change ends a batch of draw calls).
        let mut atlas_switches = 0_usize;
        let mut last_atlas = None;
        for primitive in &scene.primitives {
            if let render::Primitive::Sprite { sprite, .. } = primitive {
                if last_atlas.is_some_and(|atlas| atlas != sprite.atlas) {
                    atlas_switches += 1;
                }
                last_atlas = Some(sprite.atlas);
            }
        }
        let autosave = if self.autosaves == 0 {
            String::new()
        } else {
            format!(
                " | autosave x{}: to_contents {:.1} ms, save_picture {:.1} ms (window thread)",
                self.autosaves,
                self.to_contents_max * 1000.0,
                self.save_picture_max * 1000.0,
            )
        };
        let primitives = scene.primitives.len();
        let dots = scene.dots.len();
        // SPEC-046: where the ticker and the window run, what the tuner does, and where a tick's time goes.
        let ticker = app::tick_probe::fields(
            app::tick_probe::drain().as_ref(),
            bibites_sysprobe::current_place(),
        );
        eprintln!(
            "frame log: {:.1} fps over {} frames | ms/frame: advance {:.2} ({:.1} ticks/frame), scene {:.2}, draw scene {:.2}, ui {:.2}, present {:.2}, join {:.2} | {primitives} primitives ({atlas_switches} atlas switches) + {dots} dots, {pellets} pellets, {bibites} bibites | time panel: {:.0} fps / {:.0} tps / sim-real x{:.2} (counted here: {:.1} ticks/s) | route {route}: longest frame {:.1} ms ({} ticks), busiest frame {} ticks ({:.1} ms){autosave} | menu rebuilds {} ({:.2} ms total), text keys {} from the system / {} applied | {ticker}",
            frames / elapsed.as_secs_f64(),
            self.frames,
            ms(self.advance),
            self.ticks as f64 / frames,
            ms(self.scene),
            ms(self.draw_scene),
            ms(self.ui),
            ms(self.present),
            ms(self.join),
            keeper.fps(),
            keeper.tps(),
            keeper.sim_seconds_per_second(),
            self.ticks as f64 / elapsed.as_secs_f64(),
            self.longest_frame * 1000.0,
            self.longest_frame_ticks,
            self.busiest_frame_ticks,
            self.busiest_frame * 1000.0,
            self.menu_builds,
            self.menu_build.as_secs_f64() * 1000.0,
            self.key_events,
            self.key_applied,
        );
        *self = Self {
            enabled: true,
            ..Self::from_env()
        };
    }
}

/// Frames simulated before a `--screenshot` capture (60 frames = 1 s at 60 fps).
const DEFAULT_SCREENSHOT_FRAMES: u32 = 60;

/// Initial-camera mode (`--fit`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FitMode {
    /// Frame the bibite population with context (default; readable).
    #[default]
    Bibites,
    /// Fit the whole simulation square (everything visible, bibites tiny).
    World,
}

/// Parsed command-line options.
#[derive(Clone, Debug)]
struct Args {
    pub(super) input: Option<PathBuf>,
    pub(super) seed: u64,
    pub(super) bibites: usize,
    pub(super) threads: usize,
    pub(super) screenshot: Option<PathBuf>,
    pub(super) frames: u32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) fit: FitMode,
    /// `--fit` was given (otherwise the window opens on the game's own initial camera).
    pub(super) fit_given: bool,
    /// `--width`/`--height` was given (otherwise the window opens 16:9 like the game's UI).
    pub(super) size_given: bool,
    pub(super) center: Option<Vec2>,
    pub(super) zoom: Option<f32>,
    /// Explicit `assets/game` directory (`--assets`).
    pub(super) assets: Option<PathBuf>,
    /// Disable the game-asset renderer (`--no-assets`).
    pub(super) no_assets: bool,
    /// Unity orthographic camera size for reference-frame matching.
    pub(super) ortho_size: Option<f32>,
    /// Reference game frame to build a side-by-side comparison against.
    pub(super) compare_ref: Option<PathBuf>,
    /// Keep the built-in text HUD instead of the themed game-asset HUD.
    pub(super) simple_hud: bool,
    /// Use the committed exact-layout runtime UI when the dump is present.
    pub(super) runtime_ui: bool,
    /// Render only the UI into a transparent PNG (HUD pixel A/B).
    pub(super) ui_only: bool,
    /// Text rasteriser for UI rendering (`ttf`, `sdf`, `auto`).
    pub(super) ui_text: Option<String>,
    /// Explicit runtime UI atlas (e.g. assets/game/ui_runtime_native.json.gz).
    pub(super) ui_runtime: Option<PathBuf>,
    /// Dump native runtime controls for all sessions.
    pub(super) ui_controls: bool,
    /// Dump native runtime controls for specific session(s).
    pub(super) ui_controls_sessions: Vec<String>,
    /// Output JSON path for `--ui-controls*`.
    pub(super) ui_controls_out: Option<PathBuf>,
    /// Headless functional-coverage audit over every native control.
    pub(super) ui_functional_audit: bool,
    /// Representative click→state-effect matrix per native session.
    pub(super) ui_functional_matrix: bool,
    /// Captured runtime sessions to render headlessly (`--ui-session`).
    pub(super) ui_session: Vec<String>,
    /// Print all available runtime UI session names and exit.
    pub(super) ui_session_list: bool,
    /// Time the title menu's Load click against the real save folders and exit (`--time-load-list`).
    pub(super) time_load_list: bool,
    /// Optional background image for composed UI-session renders.
    pub(super) ui_background: Option<PathBuf>,
    /// Select the first living bibite before a screenshot (UI verification).
    pub(super) select_first: bool,
    /// Select the first living bibite and follow it with the camera, as a click on it does (SPEC-047: tps with a followed bibite, window only).
    pub(super) follow_first: bool,
    /// Start paused (the window's captures then show a still world).
    pub(super) paused: bool,
    /// Switch "Show Targets" on (the target labels of the selected bibite's field of view; UI verification).
    pub(super) show_targets: bool,
    /// Select the most recently placed tower or colour killer before a screenshot (opens its
    /// panel; a placed colour killer is not selected by itself).
    pub(super) select_tool: bool,
    /// Open the Save Bibite dialog for the selected bibite before a screenshot
    /// (`--select-first --save-dialog`).
    pub(super) save_dialog: bool,
    /// Opens the scenario saver with this name typed (a screenshot flag: the form is shown, never answered).
    pub(super) scenario_saver: Option<String>,
    /// Select zone `n` before a screenshot, as the Z key does (opens the Zones tab on its item).
    pub(super) select_zone: Option<usize>,
    /// Verification: open the lineage panel on the species at this list index.
    pub(super) lineage_species: Option<usize>,
    /// Verification: the species panel's tab (0 info, 1 genes, 2 brain, 3 position).
    pub(super) lineage_tab: Option<u8>,
    /// `--lineage-mesh`: the lineage panel shows the mesh view instead of the tree (headless).
    pub(super) lineage_mesh: bool,
    /// `--lineage-show-extinct`: "Hide Extinct Lineages" is off for this run (headless).
    pub(super) lineage_show_extinct: bool,
    /// `--position-time N`: the Position tab's time slider value (headless).
    pub(super) position_time: Option<i32>,
    /// `--bibite-editor`: the Bibite Editor is open on the selected bibite (or a new template) (headless).
    pub(super) bibite_editor: bool,
    /// `--editor-scroll N`: the editor's genes list is scrolled N rows (headless).
    pub(super) editor_scroll: Option<usize>,
    /// `--editor-info`: the editor's stats panel is open (headless).
    pub(super) editor_info: bool,
    /// `--editor-brain "tab;click 700,500;space 600,400;type tanh"`: steps on the editor's Brain tab (headless).
    pub(super) editor_brain: Option<String>,
    /// `--expanded-brain "settings;graph;start;run 2;bfs 40"`: the Expanded Brain View of the selected bibite, with steps (headless).
    pub(super) expanded_brain: Option<String>,
    /// `--achievement ACH_BIBITE_EDITOR`: unlocks that achievement (its popup is up in the screenshot, headless).
    pub(super) achievement: Option<String>,
    /// `--challenge-champion FILE`: with `--input SCENARIO.zip` (a challenge) the screenshot is of that challenge played with that
    /// champion (headless).
    pub(super) challenge_champion: Option<PathBuf>,
    /// `--open-tracker`: the challenge tracker is open in the screenshot (headless).
    pub(super) open_tracker: bool,
    /// `--challenge-seconds N`: simulated seconds the challenge ran before the screenshot (headless).
    pub(super) challenge_seconds: f32,
    /// `--genes-gene N`: the Gene Analysis page's gene, an index of the genes in the game's order (headless).
    pub(super) genes_gene: Option<usize>,
    /// `--genes-time N`: the Gene Analysis page's time slider value (headless; `-1` is now).
    pub(super) genes_time: Option<i32>,
    /// `--brain-differences`: the Brain tab shows the differences with the compared species (headless).
    pub(super) brain_differences: bool,
    /// `--node-names`: the Brain tab shows the nodes' names (headless; the user setting "Show Node Names").
    pub(super) node_names: bool,
    /// The lineage panel's Settings panel is open, scrolled by this much (`--lineage-settings 0`).
    pub(super) lineage_settings: Option<f32>,
    /// The lineage tree's zoom (`--lineage-zoom 0.3`).
    pub(super) lineage_zoom: Option<f32>,
    /// The lineage tree's scroll position, x right and y up (`--lineage-pos 0,-1200`).
    pub(super) lineage_pos: Option<(f32, f32)>,
    /// Open the Dynamic settings panel on tab `n` (0 Simulation .. 4 Animation) before a screenshot,
    /// scrolled down by `dyn_scroll` reference px.
    pub(super) dyn_tab: Option<u8>,
    /// See `dyn_tab`.
    pub(super) dyn_scroll: f32,
    /// Open the edit field of setting `key` on that tab with `text` typed into it (`--dyn-edit key:text`).
    pub(super) dyn_edit: Option<(String, String)>,
    /// Rest the pointer here (logical px) long enough for its tooltip to show before a screenshot.
    pub(super) hover: Option<Vec2>,
    /// Show the Zones tab's Preview panel (`--dyn-tab 1 --zone-preview`).
    pub(super) zone_preview: bool,
    /// Show the delete-save warning popup (with its "do not show again" checkbox) in the world.
    pub(super) warning_popup: bool,
    /// Sub-panels (group ids) of that tab to open, and zone items (`z<n>`) to open.
    pub(super) dyn_open: Vec<u16>,
    /// `--add-zone-group N`: presses the Zone Groups list's `+` N times (a screenshot of the group cards).
    pub(super) add_zone_groups: u32,
    /// `--add-animator P`: adds a settings animator made by creator preset `P` (0 linear, 1 sine, 2 cosine); repeatable.
    pub(super) add_animators: Vec<usize>,
    /// `--animator-creator P`: leaves the animator creator open on preset `P`.
    pub(super) animator_creator: Option<usize>,
    /// `--animator-base N`: gives the first animator `N` bases (the first free settings).
    pub(super) animator_bases: usize,
    /// `--animator-point I`: selects point `I` of the first animator's curve.
    pub(super) animator_point: Option<usize>,
    /// Enter the bibite placer's placement mode with this template file before a screenshot
    /// (shows its options panel; `--placer-tagging custom` shows the tag field).
    pub(super) placer_template: Option<PathBuf>,
    /// The placer's tagging choice for the screenshot (`none`, `species`, `random`, `custom`).
    pub(super) placer_tagging: Option<String>,
    /// Inspector tab for headless UI verification shots.
    pub(super) tab: Option<ui::InspectorTab>,
    /// Debug-only headless layer filter (body/mouth/eyes/arms/right-arm/left-arm/exoskeleton).
    pub(super) only_layer: Option<sprites::OnlyLayer>,
    /// Debug-only: print each sprite layer's analytic alpha bbox for the
    /// selected/first bibite (headless art diagnostics).
    pub(super) dump_layer_bbox: bool,
    /// Centre the camera on the selected bibite for demo screenshots.
    pub(super) center_on_selected: bool,
    /// Simulated HUD click (logical pixels) for deterministic UI verification.
    pub(super) click: Option<Vec2>,
    /// `--menu-view NAME`: open this title-menu view (new, load, ...) for captures.
    pub(super) menu_view: Option<String>,
    /// `--menu-click X,Y` (repeatable): clicks applied to the title menu before a capture.
    pub(super) menu_clicks: Vec<Vec2>,
    /// `--menu-drag x0,y0,x1,y1`: a press at the first point (menu pixels), the pointer dragged to the second, the button let go.
    pub(super) menu_drags: Vec<(Vec2, Vec2)>,
    /// `--menu-champion FILE`: the champion picked in the New Game screen's challenge list before a capture.
    pub(super) menu_champion: Option<PathBuf>,
    /// `--save-panel NAME`: the pause menu's Save Game panel open over the world for a capture (`-` leaves the name empty, `row:N`
    /// selects the N-th row of the list, anything else is typed into the field).
    pub(super) save_panel: Option<String>,
    /// Further clicks (`--click` may be repeated; applied in order after `click`).
    pub(super) extra_clicks: Vec<Vec2>,
    /// `--drag X0,Y0,X1,Y1`: a left-button drag on the world (selection rectangle) before a capture.
    pub(super) drag: Option<[f32; 4]>,
    /// `--drag-hold`: stop before the release, so the rectangle is still being drawn.
    pub(super) drag_hold: bool,
    /// Draw the bibites' skin, eye and egg sprites in the interactive window with the GPU hue-match material
    /// (default ON; `--no-gpu-hue-shader` turns it off, and a shader the driver does not take has the same effect: the sprites are then recoloured
    /// on the processor, with the same maths, slower with many bibites). `--screenshot` mode uses the software rasteriser, which has the same maths.
    pub(super) gpu_hue_shader: bool,
    /// Tick the world on a thread of its own while the window only watches (`--sim-thread`, or `RUSTIBITES_SIM_THREAD=1`).
    pub(super) sim_thread: bool,
    /// Run each frame's ticks on a helper thread while the frame is drawn and presented, so that the drawing and the wait for the
    /// display do not take the simulation's time (default ON; `--no-overlap`, or `RUSTIBITES_OVERLAP=0`, turns it off).
    pub(super) overlap_ticks: bool,
    /// The time speed the window starts at (`--speed X`, the slider's target).
    pub(super) speed: Option<f32>,
    /// `--slow-motion constant|vanilla` (SPEC-035): what a tick does below 1x for the whole launch, whatever the Simulation page says.
    pub(super) slow_motion: Option<SlowMotionMode>,
    /// Force the game-style title menu (also the default for an argument-less
    /// interactive window).
    pub(super) menu: bool,
    /// Bypass the title menu and go straight to the world.
    pub(super) no_menu: bool,
    /// Directory scanned for `Continue`/`Load Game` saves.
    pub(super) saves_dir: Option<PathBuf>,
    pub(super) help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            input: None,
            seed: DEFAULT_SEED,
            bibites: DEFAULT_FALLBACK_BIBITES,
            threads: 0,
            screenshot: None,
            frames: DEFAULT_SCREENSHOT_FRAMES,
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            fit: FitMode::Bibites,
            fit_given: false,
            size_given: false,
            center: None,
            zoom: None,
            assets: None,
            no_assets: false,
            ortho_size: None,
            compare_ref: None,
            simple_hud: false,
            runtime_ui: true,
            ui_only: false,
            ui_text: None,
            ui_runtime: None,
            ui_controls: false,
            ui_controls_sessions: Vec::new(),
            ui_controls_out: None,
            ui_functional_audit: false,
            ui_functional_matrix: false,
            ui_session: Vec::new(),
            ui_session_list: false,
            time_load_list: false,
            ui_background: None,
            select_first: false,
            follow_first: false,
            paused: false,
            show_targets: false,
            select_tool: false,
            save_dialog: false,
            scenario_saver: None,
            select_zone: None,
            lineage_species: None,
            lineage_tab: None,
            lineage_mesh: false,
            lineage_show_extinct: false,
            position_time: None,
            bibite_editor: false,
            editor_scroll: None,
            editor_info: false,
            editor_brain: None,
            expanded_brain: None,
            achievement: None,
            challenge_champion: None,
            open_tracker: false,
            challenge_seconds: 0.0,
            genes_gene: None,
            genes_time: None,
            brain_differences: false,
            node_names: false,
            lineage_zoom: None,
            lineage_settings: None,
            lineage_pos: None,
            dyn_tab: None,
            dyn_edit: None,
            dyn_scroll: 0.0,
            hover: None,
            zone_preview: false,
            warning_popup: false,
            dyn_open: Vec::new(),
            add_zone_groups: 0,
            add_animators: Vec::new(),
            animator_creator: None,
            animator_bases: 0,
            animator_point: None,
            placer_template: None,
            placer_tagging: None,
            tab: None,
            only_layer: None,
            dump_layer_bbox: false,
            center_on_selected: false,
            click: None,
            menu_view: None,
            menu_clicks: Vec::new(),
            menu_drags: Vec::new(),
            menu_champion: None,
            save_panel: None,
            extra_clicks: Vec::new(),
            drag: None,
            drag_hold: false,
            gpu_hue_shader: true,
            sim_thread: std::env::var("RUSTIBITES_SIM_THREAD").is_ok_and(|value| value != "0"),
            overlap_ticks: std::env::var("RUSTIBITES_OVERLAP").map_or(true, |value| value != "0"),
            speed: None,
            slow_motion: None,
            menu: false,
            no_menu: false,
            saves_dir: None,
            help: false,
        }
    }
}

pub fn run_main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        eprintln!("run `rustibites-view --help` for usage");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    // SPEC-051: the pool that runs the ticks' parallel work asks for fast cores like the thread that hands it the batches.
    bibites_core::world::install_global_pool(|| {
        let _ = bibites_sysprobe::prefer_fast_cores();
    });
    // Read the installed game's preferences (registry) while the assets load.
    bibites_io::prefs::GamePrefs::prefetch();
    // The title menu's gallery shows the unlocks of this port too.
    achievements::publish_stored(&bibites_io::storage::StoragePaths::default_content());
    let mut args = parse_args(std::env::args().skip(1))?;
    if args.screenshot.is_none() && !args.size_given {
        // The game's UI is authored for 16:9; the 1280x800 default letterboxes it.
        args.height = args.width * 9 / 16;
    }
    if args.help {
        print_usage();
        return Ok(());
    }
    // The machine's calibration (Settings > Calibration), when one was run: every world made from here on starts from it.
    machine_calibration::init(load_user_settings().flag(machine_calibration::LABEL_USE));

    if args.ui_functional_matrix {
        return run_functional_matrix(&args);
    }
    if args.ui_functional_audit {
        return run_functional_audit(&args);
    }
    if args.ui_controls || !args.ui_controls_sessions.is_empty() {
        return run_ui_controls(&args);
    }
    if args.ui_session_list {
        return list_ui_sessions(&args);
    }
    if args.time_load_list {
        time_load_list(&args);
        return Ok(());
    }
    if !args.ui_session.is_empty() {
        return run_ui_sessions(&args);
    }

    let menu_mode =
        args.menu || (args.input.is_none() && !args.no_menu && args.screenshot.is_none());
    if menu_mode {
        let assets = load_assets(&args);
        let mut themed_args = args.clone();
        // The title/menu screens need the extracted game UI fonts even when the
        // in-world HUD was asked to use the simple text fallback.
        themed_args.simple_hud = false;
        let themed = load_themed_ui(&themed_args);
        let mut menu = make_menu(&args);
        if args.menu_view.as_deref() == Some("editor") {
            // The scenario editor on the Default scenario (`--dyn-tab N` picks its tab, `--add-animator P`, `--add-zone-group N` and
            // `--animator-point I` fill it like they fill the world's panel).
            menu.open_editor_for_capture();
            if let Some(tab) = args.dyn_tab {
                let _ = menu.editor_action(ui::UiAction::DynTab(tab));
            }
            for preset in &args.add_animators {
                let _ = menu.editor_action(ui::UiAction::Invoke(
                    ui::ControlCommand::OpenAnimatorCreator,
                ));
                menu.editor_creator_preset_for_capture(*preset);
                let _ = menu.editor_action(ui::UiAction::Invoke(
                    ui::ControlCommand::SubmitAnimatorCreator,
                ));
            }
            for _ in 0..args.add_zone_groups {
                menu.editor_add_for_capture(1);
            }
            for slot in 0..args.animator_bases {
                menu.editor_base_for_capture(1 + slot * 7);
            }
            if let Some(point) = args.animator_point {
                menu.editor_pick_point_for_capture(0, point);
            }
        } else if let Some(view) = args.menu_view.as_deref() {
            menu.open_view_for_capture(match view {
                "new" => menu::MenuView::NewGame,
                "load" => menu::MenuView::LoadGame,
                "settings" => menu::MenuView::Settings,
                "library" => menu::MenuView::Library,
                "achievements" => menu::MenuView::Achievements,
                "tools" => menu::MenuView::Tools,
                "credits" => menu::MenuView::Credits,
                other => return Err(format!("unknown --menu-view `{other}`")),
            });
        }
        if args.screenshot.is_some()
            && let Some(themed) = themed.as_ref()
        {
            // Headless clicks on native panels (deterministic UI verification).
            let mut fonts = load_themed_ui(&themed_args)
                .map(|themed| themed.fonts)
                .ok_or_else(|| "menu clicks need the extracted game UI assets".to_owned())?;
            for point in args.menu_clicks.iter().copied() {
                let _ = menu.click_native(
                    &themed.ui,
                    &mut fonts,
                    args.width as f32,
                    args.height as f32,
                    themed.runtime.as_ref(),
                    point,
                );
            }
            // A press on a slider, the pointer dragged to a second point and the button let go: the window's own calls, in a row.
            for (from, to) in args.menu_drags.iter().copied() {
                let (w, h) = (args.width as f32, args.height as f32);
                let under =
                    menu.slider_under(&themed.ui, &mut fonts, w, h, themed.runtime.as_ref(), from);
                let _ =
                    menu.click_native(&themed.ui, &mut fonts, w, h, themed.runtime.as_ref(), from);
                let held = menu.slider_dragging();
                let moved = menu.slider_drag_move(to);
                menu.slider_release();
                println!(
                    "menu-drag: slider under the press: {under}, held after it: {held}, moved by the drag: {moved}"
                );
            }
            if let Some(path) = args.menu_champion.as_ref() {
                menu.set_champion(path.clone());
            }
        }
        if let Some(path) = args.screenshot.as_ref() {
            let mut menu = menu;
            return run_menu_screenshot(&args, path, assets, themed, &mut menu);
        }
        if themed.is_none() {
            return Err(
                "the title menu needs extracted game UI assets (assets/game); run with --assets \
                 or pass --no-menu for a generated world"
                    .to_owned(),
            );
        }
        // A tiny generated world keeps the shared `App` state valid while the
        // menu is in front; it is replaced as soon as a save/scenario is chosen.
        let loaded = LoadedWorld::load(None, args.seed, 1, args.threads)?;
        run_window(loaded, args, assets, themed, Some(menu));
        return Ok(());
    }

    if let Some(layer) = args.only_layer {
        sprites::set_only_layer(Some(layer));
    }
    let (loaded, challenge_setup) = match (args.challenge_champion.as_ref(), args.input.as_ref()) {
        // The scenario played as a challenge with that champion (`StartChallenge(true)`).
        (Some(champion), Some(scenario)) => {
            let start = challenge_run::ChallengeStart {
                scenario: scenario.clone(),
                champion: Some(challenge_run::Champion {
                    path: champion.clone(),
                    name: champion
                        .file_stem()
                        .map(|stem| stem.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                }),
                as_challenge: true,
            };
            LoadedWorld::load_challenge_start(&start, args.seed, args.threads)?
        }
        _ => (
            LoadedWorld::load(args.input.as_deref(), args.seed, args.bibites, args.threads)?,
            None,
        ),
    };
    let assets = load_assets(&args);
    let themed = load_themed_ui(&args);
    eprintln!(
        "loaded {}: {} bibites spawned, {} live, {} eggs, {} zones, {} pellets, {} species, {} TPS, seed {}",
        loaded.label,
        loaded.spawned,
        loaded.world.bibites.len(),
        loaded.world.eggs.len(),
        loaded.world.zones.zones.len(),
        loaded.world.pellets.len(),
        loaded.world.species.active_species_count(),
        loaded.world.settings.sim_tps,
        loaded.world.seed,
    );

    match &args.screenshot {
        Some(path) => run_screenshot(loaded, challenge_setup, &args, path, assets, themed),
        None => {
            run_window(loaded, args, assets, themed, None);
            Ok(())
        }
    }
}

/// Canonical scenario offered by the menu's `New Game` entry.
/// Applies the game's user settings (Settings screens) to a freshly opened world.
/// `UserSettings.showBrainDifferences` (the Brain tabs' "Highlight differences" toggle, not on the Settings screens): the player's stored
/// value, off by default. Read once when a world opens: the toggle changes it from then on.
fn apply_stored_toggles(app: &mut App) {
    let prefs = bibites_io::prefs::GamePrefs::global();
    app.show_brain_differences = prefs.flag("showBrainDifferences").unwrap_or(false);
    app.sort_energy_details = prefs.flag("SortBiologyPanelEnergyDetails").unwrap_or(false);
    // `UserSettings.EasterEggsProbability`: 1 to 100 000 000, the Settings screen's slider for it is not wired.
    app.easter_eggs_period = prefs
        .int("EasterEggsProbability")
        .and_then(|period| u32::try_from(period).ok())
        .map_or(500_000, |period| period.clamp(1, 100_000_000));
}

/// The command line's time options: `--speed X` (the slider's target) and `--slow-motion` (SPEC-035 D6: it wins over the Simulation page's check box
/// for the whole launch).
fn apply_cli_time(app: &mut App, args: &Args) {
    if let Some(speed) = args.speed {
        app.set_target_speed(speed);
    }
    if let Some(mode) = args.slow_motion {
        app.slow_motion_cli = Some(mode);
        app.slow_motion = mode;
    }
}

/// `UIScaler`: hands the settings that scale the interface to the UI. `true` when the scale is another one from now on (what was painted before is stale).
fn apply_ui_scale(settings: &user_settings::UserSettings) -> bool {
    let before = ui::ui_scale_settings();
    ui::set_ui_scale_settings(
        settings.flag("Automatically Detect Screen Resolution"),
        [0.667, 0.711, 0.833, 1.0, 1.333, 2.0][settings.choice("Screen Resolution").min(5)],
        [0.5, 0.75, 1.0, 1.15, 1.25][settings.choice("UI Scale").min(4)],
    );
    before != ui::ui_scale_settings()
}

/// SPEC-064 D1: what the title menu's loop does with the settings once per frame, after its clicks and before it paints. `true`: paint the menu again.
fn title_settings_frame(menu: &menu::MenuState) -> bool {
    apply_ui_scale(menu.user_settings())
}

fn apply_user_settings(app: &mut App, settings: &user_settings::UserSettings) {
    app.tps_defaults = settings.tps_defaults();
    // SPEC-035 D6: the Simulation page's check box, unless `--slow-motion` named the mode for this launch.
    app.slow_motion = app.slow_motion_cli.unwrap_or(
        if settings.flag(settings_pages::LABEL_VANILLA_SLOW_MOTION) {
            SlowMotionMode::Vanilla
        } else {
            SlowMotionMode::Constant
        },
    );
    machine_calibration::calibrator().set_use(settings.flag(machine_calibration::LABEL_USE));
    apply_ui_scale(settings);
    if let Some(assets) = app.assets.as_mut() {
        // `UserSettings.FertilityColor` (zone shader base) and `Background`
        // (camera clear colour).
        let fertility = settings.color("Fertility Color");
        assets.background.zone_base = fertility;
        assets.background.color = settings.color("Background Color");
        settings.apply_grid(&mut assets.background);
        assets.background.texture = settings
            .flag("Show Experimental Background")
            .then(|| settings.color("Texture Color"));
    }
    app.scene_options.grid = settings.flag("Show Grid");
    app.scene_options.pheromones = settings.flag("Show Pheromones");
    app.scene_options.zones = settings.flag("Show Fertility");
    app.scene_options.fov = settings.flag("Show Selected Bibite Field Of View");
    app.show_ruler = settings.flag("Show Ruler");
    app.show_status_bars = settings.flag("Show Status Bars");
    app.show_targets = settings.flag("Show Targets Priority of Selected Bibite");
    app.prefs.show_node_names = settings.flag("Show Node Names");
    app.allow_easter_eggs = settings.flag("Allow Easter Eggs");
    app.easter_eggs_period = (settings.number("Easter Eggs Probability Period") as u32).max(1);
    app.show_brain_differences = settings.flag("Show Difference");
    app.sort_energy_details = settings.flag("Sort Biology Panel Energy Details");
    app.include_autosaves = settings.flag("Include autosaves");
    app.save_as_template = settings.flag("Save as template");
    app.format_bibite_json = settings.flag("Format JSON");
    app.prefs.autosave = settings.flag("Autosave");
    app.prefs.autosave_real_time = settings.flag("Real-time autosave period");
    app.prefs.autosave_period_minutes = settings.autosave_period_minutes();
    app.prefs.autosave_max_files = settings.number("AutoSave Max Files") as u32;
    app.prefs.reload_after_autosaves = settings.flag("Reload After AutoSaves");
    app.prefs.pause_after_load = settings.flag("Pause After Load");
    app.prefs.min_fps = settings.number("Minimum FPS") as u32;
    app.selection_radius = settings.number("Selection Radius").clamp(0.0, 1.0);
    app.reselect_on_corpses = settings.flag("Reselect On Corpses");
    app.open_zone_editor_on_select = settings.flag("Open Zone Editor On Select");
    app.reselection_delay = settings.number("Reselection Delay").clamp(0.0, 10.0);
    app.allow_arrow_keys = settings.flag("Allow Arrow Key");
    app.prefs.pheromone_opacity = settings.number("Pheromones Strength").clamp(0.0, 1.0);
    app.procedural_size = preview::ProceduralSize::of_choice(settings.choice("Procedural Size"));
    sprites::set_procedural_size(app.procedural_size);
}

/// `--time-load-list`: what the click on the title menu's "Load" costs on this machine's own save folders. The click itself (it must return at
/// once: the window cannot repaint before it does), the background check of every save until it is done, and, for comparison, what the click
/// cost when it read every save before returning (the old way, on the files the check has just warmed).
fn time_load_list(args: &Args) {
    let mut menu = make_menu(args);
    let started = std::time::Instant::now();
    menu.open_load_game();
    let click = started.elapsed();
    let saves = menu.save_count();
    while menu.save_check_running() {
        menu.poll_background();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let checked = started.elapsed();
    println!("saves in the list: {saves}");
    println!(
        "the click on Load returned after {:.0} ms",
        click.as_secs_f64() * 1000.0
    );
    println!(
        "the check of every save ran beside the window for {:.0} ms more; {} unreadable (popups)",
        (checked - click).as_secs_f64() * 1000.0,
        menu.pending_error_count()
    );
    let old = std::time::Instant::now();
    let mut unreadable = 0;
    for row in 0..saves {
        if let Some(path) = menu.save_path(row)
            && bibites_io::storage::save_problem(&path).is_some()
        {
            unreadable += 1;
        }
    }
    println!(
        "for comparison, the old click read every save before it returned: {:.0} ms ({unreadable} unreadable), with the files already in the cache",
        old.elapsed().as_secs_f64() * 1000.0
    );
}

/// A fresh title menu (also used by the Escape panel's "Back to Menu").
fn make_menu(args: &Args) -> menu::MenuState {
    let settings_path = menu_settings_path();
    let mut menu = menu::MenuState::new_with_settings(
        default_scenario_path(),
        &menu_saves_dir(args),
        &settings_path,
    );
    menu.set_data_roots(menu_data_roots());
    menu
}

/// The player's user settings (the game's `PlayerPrefs` overlaid with this port's changes).
/// The viewer's own user settings file (the changes made in this port).
fn user_settings_file() -> PathBuf {
    bibites_io::storage::StoragePaths::default_local()
        .root
        .join("game_user_settings.json")
}

/// The Biology pop-up's Sort and the Brain tabs' difference toggles are user settings in the game (`SortBiologyPanelEnergyDetails`,
/// `showBrainDifferences`): a change made in the window is stored.
/// F12: the window's current picture (menu or world, UI included) as `screenshots/rustibites-<time>.png` next to the program.
fn save_window_capture() {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let dir = std::path::Path::new("screenshots");
    let path = dir.join(format!("rustibites-{seconds}.png"));
    if std::fs::create_dir_all(dir).is_ok() {
        macroquad::prelude::get_screen_data().export_png(&path.to_string_lossy());
        eprintln!("screenshot saved to {}", path.display());
    }
}

/// `RUSTIBITES_SELF_SHOT=<world frame>:<png path>`: the window writes what the GPU drew (the framebuffer, UI included) at that frame and exits,
/// so a real-window check does not depend on an operating-system capture of the window (`tools/window_capture.ps1`).
fn self_shot_request() -> Option<(usize, std::path::PathBuf)> {
    let value = std::env::var("RUSTIBITES_SELF_SHOT").ok()?;
    let (frame, path) = value.split_once(':')?;
    Some((frame.parse().ok()?, std::path::PathBuf::from(path)))
}

/// `RUSTIBITES_INPUT_LOG` is set: the title screen's clicks are logged to stderr with the window's idea of the pointer and the screen.
fn input_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RUSTIBITES_INPUT_LOG").is_some())
}

fn persist_view_toggles(app: &App) {
    thread_local! {
        static LAST: std::cell::Cell<Option<(bool, bool)>> = const { std::cell::Cell::new(None) };
    }
    let now = (app.sort_energy_details, app.show_brain_differences);
    let last = LAST.with(std::cell::Cell::get);
    LAST.with(|cell| cell.set(Some(now)));
    let Some(last) = last else {
        return;
    };
    if last == now {
        return;
    }
    let mut settings = load_user_settings();
    for (label, value, before) in [
        ("Sort Biology Panel Energy Details", now.0, last.0),
        ("Show Difference", now.1, last.1),
    ] {
        if value != before
            && let Some(index) = user_settings::index_of(label)
        {
            settings.set(index, user_settings::Value::Bool(value));
        }
    }
}

fn load_user_settings() -> user_settings::UserSettings {
    user_settings::UserSettings::load(Some(user_settings_file()))
}

/// Points an interactive world's saves, autosaves, scenarios and single-bibite files at the
/// game's own data folder (`%USERPROFILE%/AppData/LocalLow/The Bibites/The Bibites`, so the
/// original game lists them), or at `RUSTIBITES_DATA_DIR` / `./userdata` without the game.
/// Headless screenshot runs keep the default local folder and never write to the game's.
fn use_game_storage(app: &mut App) {
    // Interactive worlds keep the Save Bibite dialog's two checkboxes in the user settings file.
    app.user_settings_path = Some(user_settings_file());
    app.storage = bibites_io::storage::StoragePaths::default_content();
    // The lists also show what the other data folder holds (SPEC-066 D3).
    app.other_data_roots = menu_data_roots().split_off(1);
    // The achievements this port unlocked (the game's own are `GamePrefs`').
    app.achievements = achievements::Achievements::load(&app.storage);
    eprintln!(
        "storage: saves, scenarios and bibites go to {}",
        app.storage.root.display()
    );
}

/// Imports supported files dropped onto the window and refreshes every open library.
fn handle_dropped_files(
    files: Vec<macroquad::DroppedFile>,
    app: &mut App,
    menu: &mut Option<menu::MenuState>,
    overlay_menu: &mut Option<menu::MenuState>,
    menu_dirty: &mut bool,
    overlay_dirty: &mut bool,
) {
    if files.is_empty() {
        return;
    }

    let mut messages = Vec::new();
    let mut imported = false;
    for dropped in files {
        let Some(path) = dropped.path else {
            let message = "Import failed: the dropped file path is unavailable".to_owned();
            app.error_popups
                .push(("Import failed".to_owned(), message.clone()));
            messages.push(message);
            continue;
        };
        match importer::import_file(&path, &app.storage) {
            Ok(file) => {
                imported = true;
                let kind = match file.kind {
                    importer::ImportedFileKind::Save => "save",
                    importer::ImportedFileKind::Bibite => "bibite",
                    importer::ImportedFileKind::Template => "template",
                };
                messages.push(format!(
                    "Imported {kind}: {}",
                    file.path.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
            Err(error) => {
                let message = format!(
                    "Import failed for {}: {error}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                );
                app.error_popups
                    .push(("Import failed".to_owned(), message.clone()));
                messages.push(message);
            }
        }
    }

    let message = messages.join("; ");
    if imported {
        app.refresh_imported_content();
        let root = app.storage.root.clone();
        if let Some(menu) = menu {
            menu.refresh_after_import(&root, message.clone());
            *menu_dirty = true;
        }
        if let Some(menu) = overlay_menu {
            menu.refresh_after_import(&root, message.clone());
            *overlay_dirty = true;
        }
    } else {
        if let Some(menu) = menu {
            menu.report_import(&message);
            *menu_dirty = true;
        }
        if let Some(menu) = overlay_menu {
            menu.report_import(&message);
            *overlay_dirty = true;
        }
    }
    app.last_action = message;
}

/// Data roots the title menu reads scenarios/saves from (SPEC-066 D1): the folder that receives the saves first, then the installed game's folder
/// (`%USERPROFILE%/AppData/LocalLow/The Bibites/The Bibites`) and the viewer's own data folder, whichever is another one and exists.
fn menu_data_roots() -> Vec<PathBuf> {
    data_roots_of(
        bibites_io::storage::StoragePaths::default_content().root,
        bibites_io::storage::StoragePaths::game_root_guess(),
        bibites_io::storage::StoragePaths::default_local().root,
    )
}

/// [`menu_data_roots`] for the folder in use, the installed game's folder and the port's own one.
fn data_roots_of(in_use: PathBuf, game: Option<PathBuf>, local: PathBuf) -> Vec<PathBuf> {
    let mut roots = vec![in_use];
    for other in game.into_iter().chain(Some(local)) {
        if other.is_dir() && !roots.contains(&other) {
            roots.push(other);
        }
    }
    roots
}

fn default_scenario_path() -> Option<PathBuf> {
    let canonical = PathBuf::from("testdata/real/Default.zip");
    if canonical.is_file() {
        return Some(canonical);
    }
    None
}

/// Directory scanned for `Continue`/`Load Game`; defaults to `saves` and then
/// the committed test saves directory.
fn menu_saves_dir(args: &Args) -> PathBuf {
    if let Some(dir) = &args.saves_dir {
        return dir.clone();
    }
    let user_saves = PathBuf::from("saves");
    if user_saves.is_dir() {
        return user_saves;
    }
    PathBuf::from("testdata/real/saves")
}

/// Persisted menu/settings state for the interactive title menu.
fn menu_settings_path() -> PathBuf {
    PathBuf::from("target/viewer-menu-settings.txt")
}

/// Renders one deterministic menu frame headlessly (`--menu --screenshot`).
fn run_menu_screenshot(
    args: &Args,
    path: &Path,
    assets: Option<GameAssets>,
    themed: Option<ThemedUi>,
    menu: &mut menu::MenuState,
) -> Result<(), String> {
    let Some(mut themed) = themed else {
        return Err(
            "the menu screenshot needs extracted game UI assets (assets/game); pass --assets"
                .to_owned(),
        );
    };
    // The Library's preview picture needs the game's sprites.
    menu.refresh_library_picture(
        assets.as_ref(),
        &preview::PreviewCache::default(),
        ui::UiFrame::scaler(args.width as f32, args.height as f32),
    );
    // What the window pays for every repaint of a menu screen (a hover, a slider drag step): the frame, its draw list and the software
    // picture. The first pass also builds what is cached (fonts, sprites), so the second is the steady cost; the picture is the second's.
    let mut passes = Vec::new();
    let mut picture = None;
    for _ in 0..2 {
        let started = std::time::Instant::now();
        let frame = menu.build_frame(
            &themed.ui,
            &mut themed.fonts,
            args.width as f32,
            args.height as f32,
            themed.runtime.as_ref(),
        );
        let built = started.elapsed();
        let overlay = menu::menu_overlay(&themed.ui, &frame, &mut themed.fonts);
        picture = Some(render::render_ui_only(
            args.width,
            args.height,
            1,
            Some(overlay),
        ));
        passes.push((started.elapsed(), built));
    }
    let Some(image) = picture else {
        return Err("the menu was not rendered".to_owned());
    };
    let ms = |time: std::time::Duration| time.as_secs_f64() * 1000.0;
    println!(
        "menu-render: {}x{}: first {:.1} ms, repaint {:.1} ms (frame {:.1} ms, picture {:.1} ms)",
        args.width,
        args.height,
        ms(passes[0].0),
        ms(passes[1].0),
        ms(passes[1].1),
        ms(passes[1].0 - passes[1].1)
    );
    if let Some(click) = args.click {
        let runtime = themed
            .runtime
            .as_ref()
            .ok_or("menu hit test needs the runtime layout")?;
        let rows = runtime.menu_button_rects(args.width as f32, args.height as f32);
        let row = rows.iter().position(|(pos, size)| {
            click.x >= pos.x
                && click.y >= pos.y
                && click.x < pos.x + size.x
                && click.y < pos.y + size.y
        });
        match row {
            Some(row) => println!("menu-hit: row {row} at ({:.0},{:.0})", click.x, click.y),
            None => println!("menu-hit: no row at ({:.0},{:.0})", click.x, click.y),
        }
    }
    println!("menu-screenshot hash: {:016x}", menu_image_hash(&image));
    image.write_png(path).map_err(|error| error.to_string())?;
    println!("screenshot: {}", path.display());
    println!("  image:  {}x{} (menu)", args.width, args.height);
    println!("  menu:   {:?} selected={}", menu.view(), menu.selected());
    Ok(())
}

/// Deterministic FNV-1a hash of a rendered menu image (regression checks).
fn menu_image_hash(image: &render::Image) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in &image.rgba {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Applies the CLI camera overrides on top of the app's default bibite view.
/// Mouse wheel movement in notches (`Input.mouseScrollDelta.y`: +-1 per notch). miniquad
/// reports the raw Windows wheel delta (120 per notch), which would slam the camera zoom to its
/// limits on the first notch.
fn wheel_notches() -> f32 {
    let (_, wheel) = mouse_wheel();
    if cfg!(windows) { wheel / 120.0 } else { wheel }
}

/// The game's initial camera: the scene's Main Camera sits at the origin with orthographic
/// size 400 (`level2`), and `CameraManager` only changes it on player input. Used by the
/// interactive window unless the command line asks for a specific view.
fn apply_game_camera(app: &mut App, args: &Args, screen_height: f32) {
    if args.fit_given || args.center.is_some() || args.zoom.is_some() || args.ortho_size.is_some() {
        return;
    }
    app.set_view(Some(Vec2::ZERO), None);
    app.set_ortho_size(400.0, screen_height);
}

/// `--lineage-species N` and its companions (`--lineage-mesh`, `--lineage-zoom`, `--lineage-pos`, `--lineage-tab`, ...): opens the Lineage panel on the
/// species at that index of its list, for the headless pictures and the real-window captures alike.
fn apply_lineage_flags(app: &mut App, args: &Args) {
    if let Some(index) = args.lineage_species {
        // The panel opens past its five-record gate, as it would after a long run.
        let records = app.world.species.n_records().max(5);
        app.world.species.set_n_records(records);
        if args.lineage_show_extinct {
            app.lineage_options = Some(lineage_tree::TreeSettings {
                hide_extinct: false,
                ..app.lineage_tree_settings()
            });
        }
        app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::OpenLineage)]);
        if args.lineage_mesh {
            app.apply_ui_actions(&[ui::UiAction::SelectLineagePanel(false)]);
        }
        // The Position tab's slider is set before the species is selected, as a value kept from the last one.
        if let Some(time) = args.position_time {
            app.position_value = time;
        }
        if let Some(id) = app.lineage_species.get(index).map(|entry| entry.id) {
            app.select_species_info(Some(id));
        }
        if let Some(tab) = args.lineage_tab {
            app.lineage_tab = tab.min(3);
        }
        if args.node_names {
            app.prefs.show_node_names = true;
        }
        if args.brain_differences {
            app.brain_toggle_differences();
        }
        if let Some(zoom) = args.lineage_zoom {
            app.lineage_view.zoom_to(zoom);
        }
        if let Some(scroll) = args.lineage_settings {
            app.lineage_settings_open = true;
            app.lineage_settings_scroll = scroll;
        }
        if let Some((x, y)) = args.lineage_pos {
            app.lineage_view.pos = [x, y];
            app.lineage_view.clamp();
        }
    }
}

fn apply_view_options(app: &mut App, args: &Args) {
    if args.fit == FitMode::World {
        app.fit_world();
    }
    app.set_view(args.center, args.zoom);
    if args.paused {
        app.paused = true;
    }
}

// ---------------------------------------------------------------------------
// Game assets / reference comparison
// ---------------------------------------------------------------------------

/// Loads the game-asset renderer when available, logging the reason for any
/// fallback (a missing `assets/game` folder is a normal, supported state).
fn load_assets(args: &Args) -> Option<GameAssets> {
    if args.no_assets {
        eprintln!("renderer: procedural fallback (--no-assets)");
        return None;
    }
    let loaded = match &args.assets {
        Some(directory) => GameAssets::load(directory)
            .map(Some)
            .map_err(|error| format!("{}: {error}", directory.display())),
        None => GameAssets::discover(),
    };
    match loaded {
        Ok(Some(assets)) => {
            eprintln!(
                "game assets: {} atlases, {} bibite size tiers, ortho {:.0}, skin hue {:.2} from {}",
                assets.atlases.len(),
                assets.part_sizes.len(),
                assets.camera.orthographic_size,
                assets.parameters.initial_hue,
                assets.root.display(),
            );
            Some(assets)
        }
        Ok(None) => {
            eprintln!(
                "game assets not found (looked for assets/game/manifest.json); \
                 using the built-in procedural renderer - see docs/VIEWER.md"
            );
            None
        }
        Err(error) => {
            eprintln!(
                "warning: game assets unusable ({error}); \
                 using the built-in procedural renderer"
            );
            None
        }
    }
}

/// Decodes a reference screenshot (PNG, RGBA/RGB/grayscale).
fn load_reference(path: &Path) -> Result<render::Image, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder
        .read_info()
        .map_err(|error| format!("reference PNG header error: {error}"))?;
    let mut buffer = vec![0_u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| format!("reference PNG decode error: {error}"))?;
    let raw = &buffer[..info.buffer_size()];
    let mut rgba = Vec::with_capacity((info.width * info.height * 4) as usize);
    match info.color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(raw),
        png::ColorType::Rgb => {
            for pixel in raw.chunks_exact(3) {
                rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        png::ColorType::Grayscale => {
            for &value in raw {
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for pixel in raw.chunks_exact(2) {
                rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        png::ColorType::Indexed => {
            return Err("indexed reference PNG is not supported".to_owned());
        }
    }
    Ok(render::Image {
        width: info.width,
        height: info.height,
        rgba,
    })
}

/// Places two images side by side with a neutral separator (for visual parity
/// review: left = RUSTibites, right = the game).
fn side_by_side(left: &render::Image, right: &render::Image, gap: u32) -> render::Image {
    let width = left.width + gap + right.width;
    let height = left.height.max(right.height);
    let mut rgba = vec![0_u8; (width * height * 4) as usize];
    // Separator: mid grey so the two panels are visually distinct.
    for y in 0..height {
        for x in left.width..(left.width + gap).min(width) {
            let offset = ((y * width + x) * 4) as usize;
            rgba[offset..offset + 4].copy_from_slice(&[70, 70, 76, 255]);
        }
    }
    blit(&mut rgba, width, left, 0, 0);
    blit(&mut rgba, width, right, left.width + gap, 0);
    render::Image {
        width,
        height,
        rgba,
    }
}

fn blit(
    target: &mut [u8],
    target_width: u32,
    source: &render::Image,
    x_offset: u32,
    y_offset: u32,
) {
    for y in 0..source.height {
        let target_row = y_offset + y;
        if target_row >= (target.len() as u32 / (target_width * 4).max(1)) {
            break;
        }
        for x in 0..source.width {
            let source_offset = ((y * source.width + x) * 4) as usize;
            let target_offset = (((target_row) * target_width + (x + x_offset)) * 4) as usize;
            if target_offset + 4 <= target.len() {
                target[target_offset..target_offset + 4]
                    .copy_from_slice(&source.rgba[source_offset..source_offset + 4]);
            }
        }
    }
}

/// `foo.png` -> `foo-compare.png`.
fn comparison_path(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("viewer");
    path.with_file_name(format!("{stem}-compare.png"))
}

// ---------------------------------------------------------------------------
// Window icon
// ---------------------------------------------------------------------------

/// Loads `assets/icon/rustibites_256.png` as a window icon.
///
/// The tracked `.ico` is a multi-resolution Windows resource (used by
/// `assets/icon/rustibites.rc` for the executable); decoding it would need an
/// extra dependency, so the window icon is derived from the same artwork's PNG
/// export instead. Returns `None` when the asset is not found (e.g. an installed
/// binary without the source tree), and miniquad's default is kept.
fn load_window_icon() -> Option<miniquad::conf::Icon> {
    let candidates = [
        PathBuf::from("assets/icon/rustibites_256.png"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets")
            .join("icon")
            .join("rustibites_256.png"),
    ];
    for path in candidates {
        match decode_icon(&path) {
            Ok(icon) => return Some(icon),
            Err(error) => eprintln!("window icon: {}: {error}", path.display()),
        }
    }
    None
}

/// Decodes a PNG into a miniquad window icon (16/32/64 px levels).
fn decode_icon(path: &Path) -> Result<miniquad::conf::Icon, String> {
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder
        .read_info()
        .map_err(|error| format!("PNG header error: {error}"))?;
    let mut buffer = vec![0_u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| format!("PNG decode error: {error}"))?;
    let raw = &buffer[..info.buffer_size()];
    let rgba = to_rgba(raw, info.width, info.height, info.color_type)?;

    let mut icon = miniquad::conf::Icon {
        small: [0; 16 * 16 * 4],
        medium: [0; 32 * 32 * 4],
        big: [0; 64 * 64 * 4],
    };
    icon.small
        .copy_from_slice(&resample_rgba(&rgba, info.width, info.height, 16));
    icon.medium
        .copy_from_slice(&resample_rgba(&rgba, info.width, info.height, 32));
    icon.big
        .copy_from_slice(&resample_rgba(&rgba, info.width, info.height, 64));
    Ok(icon)
}

/// Expands any PNG colour type to tightly packed RGBA8.
fn to_rgba(
    raw: &[u8],
    width: u32,
    height: u32,
    color_type: png::ColorType,
) -> Result<Vec<u8>, String> {
    let pixels = (width * height) as usize;
    let mut rgba = Vec::with_capacity(pixels * 4);
    match color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(raw),
        png::ColorType::Rgb => {
            for pixel in raw.chunks_exact(3) {
                rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        png::ColorType::Grayscale => {
            for &value in raw {
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for pixel in raw.chunks_exact(2) {
                rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        png::ColorType::Indexed => {
            return Err("indexed PNG was not expanded".to_owned());
        }
    }
    if rgba.len() != pixels * 4 {
        return Err(format!(
            "unexpected PNG layout ({color_type:?}, {width}x{height})"
        ));
    }
    Ok(rgba)
}

/// Nearest-neighbour resample of an RGBA8 image to a square icon level.
fn resample_rgba(src: &[u8], width: u32, height: u32, size: usize) -> Vec<u8> {
    let mut out = vec![0_u8; size * size * 4];
    if width == 0 || height == 0 {
        return out;
    }
    for y in 0..size {
        for x in 0..size {
            let source_x = x * width as usize / size;
            let source_y = y * height as usize / size;
            let source = (source_y * width as usize + source_x) * 4;
            let target = (y * size + x) * 4;
            out[target..target + 4].copy_from_slice(&src[source..source + 4]);
        }
    }
    out
}
