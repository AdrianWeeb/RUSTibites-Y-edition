//! Command-line argument parsing and usage text.

use super::*;

// ---------------------------------------------------------------------------
// CLI parsing
// ---------------------------------------------------------------------------

/// Parses the command line, rejecting unknown options and non-numeric values.
pub(super) fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args::default();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--help" | "-h" => parsed.help = true,
            "--seed" => {
                parsed.seed = next_value(&mut args, "--seed")?
                    .parse()
                    .map_err(invalid_number)?
            }
            "--bibites" => {
                parsed.bibites = next_value(&mut args, "--bibites")?
                    .parse()
                    .map_err(invalid_number)?
            }
            "--threads" => {
                parsed.threads = next_value(&mut args, "--threads")?
                    .parse()
                    .map_err(invalid_number)?
            }
            "--fast-math" => {
                bibites_core::math::set_fast_math(true);
            }
            "--screenshot" => {
                parsed.screenshot = Some(PathBuf::from(next_value(&mut args, "--screenshot")?))
            }
            "--frames" => {
                parsed.frames = next_value(&mut args, "--frames")?
                    .parse()
                    .map_err(invalid_number)?
            }
            "--width" => {
                parsed.size_given = true;
                parsed.width = next_value(&mut args, "--width")?
                    .parse()
                    .map_err(invalid_number)?
            }
            "--height" => {
                parsed.size_given = true;
                parsed.height = next_value(&mut args, "--height")?
                    .parse()
                    .map_err(invalid_number)?
            }
            "--fit" => {
                parsed.fit_given = true;
                let value = next_value(&mut args, "--fit")?;
                parsed.fit = match value.as_str() {
                    "bibites" => FitMode::Bibites,
                    "world" => FitMode::World,
                    other => {
                        return Err(format!(
                            "invalid `--fit {other}` (expected `bibites` or `world`)"
                        ));
                    }
                };
            }
            "--center" => parsed.center = Some(parse_center(&next_value(&mut args, "--center")?)?),
            "--assets" => parsed.assets = Some(PathBuf::from(next_value(&mut args, "--assets")?)),
            "--no-assets" => parsed.no_assets = true,
            "--ortho-size" => {
                parsed.ortho_size = Some(next_value(&mut args, "--ortho-size")?.parse().map_err(
                    |error: std::num::ParseFloatError| format!("invalid number: {error}"),
                )?)
            }
            "--compare-ref" => {
                parsed.compare_ref = Some(PathBuf::from(next_value(&mut args, "--compare-ref")?))
            }
            "--simple-hud" => parsed.simple_hud = true,
            "--runtime-ui" => parsed.runtime_ui = true,
            "--no-runtime-ui" => parsed.runtime_ui = false,
            "--ui-only" => parsed.ui_only = true,
            "--ui-text" => parsed.ui_text = Some(next_value(&mut args, "--ui-text")?),
            "--ui-runtime" => {
                parsed.ui_runtime = Some(PathBuf::from(next_value(&mut args, "--ui-runtime")?));
            }
            "--ui-controls" => parsed.ui_controls = true,
            "--ui-functional-audit" => parsed.ui_functional_audit = true,
            "--ui-functional-matrix" => parsed.ui_functional_matrix = true,
            "--ui-controls-session" => {
                let value = next_value(&mut args, "--ui-controls-session")?;
                for name in value.split(',') {
                    if !name.trim().is_empty() {
                        parsed.ui_controls_sessions.push(name.trim().to_owned());
                    }
                }
            }
            "--ui-controls-out" => {
                parsed.ui_controls_out =
                    Some(PathBuf::from(next_value(&mut args, "--ui-controls-out")?));
            }
            "--ui-session" => {
                let value = next_value(&mut args, "--ui-session")?;
                for name in value.split(',') {
                    let name = name.trim();
                    if !name.is_empty() {
                        parsed.ui_session.push(name.to_owned());
                    }
                }
            }
            "--ui-session-list" => parsed.ui_session_list = true,
            "--time-load-list" => parsed.time_load_list = true,
            "--ui-background" => {
                parsed.ui_background =
                    Some(PathBuf::from(next_value(&mut args, "--ui-background")?));
            }
            "--select-first" => parsed.select_first = true,
            "--follow-first" => parsed.follow_first = true,
            "--paused" => parsed.paused = true,
            "--show-targets" => parsed.show_targets = true,
            "--select-tool" => parsed.select_tool = true,
            "--save-dialog" => parsed.save_dialog = true,
            "--scenario-saver" => {
                parsed.scenario_saver = Some(next_value(&mut args, "--scenario-saver")?)
            }
            "--dyn-tab" => {
                let value = next_value(&mut args, "--dyn-tab")?;
                parsed.dyn_tab = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --dyn-tab: {error}"))?,
                );
            }
            "--add-animator" => {
                let preset = next_value(&mut args, "--add-animator")?
                    .parse()
                    .map_err(|error| format!("invalid --add-animator: {error}"))?;
                parsed.add_animators.push(preset);
            }
            "--animator-creator" => {
                parsed.animator_creator = Some(
                    next_value(&mut args, "--animator-creator")?
                        .parse()
                        .map_err(|error| format!("invalid --animator-creator: {error}"))?,
                );
            }
            "--animator-base" => {
                parsed.animator_bases = next_value(&mut args, "--animator-base")?
                    .parse()
                    .map_err(|error| format!("invalid --animator-base: {error}"))?;
            }
            "--animator-point" => {
                parsed.animator_point = Some(
                    next_value(&mut args, "--animator-point")?
                        .parse()
                        .map_err(|error| format!("invalid --animator-point: {error}"))?,
                );
            }
            "--add-zone-group" => {
                parsed.add_zone_groups = next_value(&mut args, "--add-zone-group")?
                    .parse()
                    .map_err(|error| format!("invalid --add-zone-group: {error}"))?;
            }
            "--dyn-open" => {
                let value = next_value(&mut args, "--dyn-open")?;
                parsed.dyn_open.push(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --dyn-open: {error}"))?,
                );
            }
            "--dyn-edit" => {
                let value = next_value(&mut args, "--dyn-edit")?;
                let (key, text) = value.split_once(':').unwrap_or((value.as_str(), ""));
                parsed.dyn_edit = Some((key.to_owned(), text.to_owned()));
            }
            "--zone-preview" => parsed.zone_preview = true,
            "--warning-popup" => parsed.warning_popup = true,
            "--hover" => parsed.hover = Some(parse_center(&next_value(&mut args, "--hover")?)?),
            "--dyn-scroll" => {
                let value = next_value(&mut args, "--dyn-scroll")?;
                parsed.dyn_scroll = value
                    .parse()
                    .map_err(|error| format!("invalid --dyn-scroll: {error}"))?;
            }
            "--brain-differences" => parsed.brain_differences = true,
            "--lineage-mesh" => parsed.lineage_mesh = true,
            "--lineage-show-extinct" => parsed.lineage_show_extinct = true,
            "--node-names" => parsed.node_names = true,
            "--bibite-editor" => parsed.bibite_editor = true,
            "--editor-info" => parsed.editor_info = true,
            "--achievement" => {
                parsed.achievement = Some(next_value(&mut args, "--achievement")?);
            }
            "--challenge-champion" => {
                parsed.challenge_champion = Some(PathBuf::from(next_value(
                    &mut args,
                    "--challenge-champion",
                )?));
            }
            "--open-tracker" => parsed.open_tracker = true,
            "--challenge-seconds" => {
                parsed.challenge_seconds = next_value(&mut args, "--challenge-seconds")?
                    .parse()
                    .map_err(|error| format!("invalid --challenge-seconds: {error}"))?;
            }
            "--expanded-brain" => {
                parsed.expanded_brain = Some(next_value(&mut args, "--expanded-brain")?);
            }
            "--editor-brain" => {
                parsed.editor_brain = Some(next_value(&mut args, "--editor-brain")?);
            }
            "--editor-scroll" => {
                let value = next_value(&mut args, "--editor-scroll")?;
                parsed.editor_scroll = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --editor-scroll: {error}"))?,
                );
            }
            "--genes-gene" => {
                let value = next_value(&mut args, "--genes-gene")?;
                parsed.genes_gene = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --genes-gene: {error}"))?,
                );
            }
            "--genes-time" => {
                let value = next_value(&mut args, "--genes-time")?;
                parsed.genes_time = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --genes-time: {error}"))?,
                );
            }
            "--position-time" => {
                let value = next_value(&mut args, "--position-time")?;
                parsed.position_time = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --position-time: {error}"))?,
                );
            }
            "--lineage-tab" => {
                let value = next_value(&mut args, "--lineage-tab")?;
                parsed.lineage_tab = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --lineage-tab: {error}"))?,
                );
            }
            "--lineage-settings" => {
                let value = next_value(&mut args, "--lineage-settings")?;
                parsed.lineage_settings = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --lineage-settings: {error}"))?,
                );
            }
            "--lineage-zoom" => {
                let value = next_value(&mut args, "--lineage-zoom")?;
                parsed.lineage_zoom = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --lineage-zoom: {error}"))?,
                );
            }
            "--lineage-pos" => {
                let value = next_value(&mut args, "--lineage-pos")?;
                let (x, y) = value
                    .split_once(',')
                    .ok_or_else(|| "--lineage-pos needs x,y".to_owned())?;
                parsed.lineage_pos = Some((
                    x.trim()
                        .parse()
                        .map_err(|error| format!("invalid --lineage-pos: {error}"))?,
                    y.trim()
                        .parse()
                        .map_err(|error| format!("invalid --lineage-pos: {error}"))?,
                ));
            }
            "--lineage-species" => {
                let value = next_value(&mut args, "--lineage-species")?;
                parsed.lineage_species = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --lineage-species: {error}"))?,
                );
            }
            "--select-zone" => {
                let value = next_value(&mut args, "--select-zone")?;
                parsed.select_zone = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --select-zone: {error}"))?,
                );
            }
            "--placer" => {
                parsed.placer_template = Some(PathBuf::from(next_value(&mut args, "--placer")?));
            }
            "--placer-tagging" => {
                parsed.placer_tagging = Some(next_value(&mut args, "--placer-tagging")?);
            }
            "--center-on-selected" => parsed.center_on_selected = true,
            "--gpu-hue-shader" => parsed.gpu_hue_shader = true,
            "--no-gpu-hue-shader" => parsed.gpu_hue_shader = false,
            "--sim-thread" => parsed.sim_thread = true,
            "--overlap" => parsed.overlap_ticks = true,
            "--no-overlap" => parsed.overlap_ticks = false,
            "--slow-motion" => {
                let value = next_value(&mut args, "--slow-motion")?;
                parsed.slow_motion = Some(match value.trim().to_ascii_lowercase().as_str() {
                    "constant" => SlowMotionMode::Constant,
                    "vanilla" => SlowMotionMode::Vanilla,
                    _ => {
                        return Err(format!(
                            "invalid --slow-motion: {value} (expected constant or vanilla)"
                        ));
                    }
                });
            }
            "--speed" => {
                parsed.speed = Some(
                    next_value(&mut args, "--speed")?
                        .parse()
                        .map_err(|error| format!("invalid --speed: {error}"))?,
                )
            }
            "--menu" => parsed.menu = true,
            "--no-menu" => parsed.no_menu = true,
            "--saves-dir" => {
                parsed.saves_dir = Some(PathBuf::from(next_value(&mut args, "--saves-dir")?))
            }
            "--menu-view" => parsed.menu_view = Some(next_value(&mut args, "--menu-view")?),
            "--menu-click" => {
                let point = parse_center(&next_value(&mut args, "--menu-click")?)?;
                parsed.menu_clicks.push(point);
            }
            "--menu-drag" => {
                let value = next_value(&mut args, "--menu-drag")?;
                let numbers: Vec<f32> = value
                    .split(',')
                    .map(|part| {
                        part.trim()
                            .parse::<f32>()
                            .map_err(|_| format!("--menu-drag expects x0,y0,x1,y1, got `{value}`"))
                    })
                    .collect::<Result<_, _>>()?;
                let [x0, y0, x1, y1] = numbers[..] else {
                    return Err(format!("--menu-drag expects x0,y0,x1,y1, got `{value}`"));
                };
                parsed
                    .menu_drags
                    .push((Vec2::new(x0, y0), Vec2::new(x1, y1)));
            }
            "--save-panel" => parsed.save_panel = Some(next_value(&mut args, "--save-panel")?),
            "--menu-champion" => {
                parsed.menu_champion =
                    Some(PathBuf::from(next_value(&mut args, "--menu-champion")?));
            }
            "--click" => {
                let point = parse_center(&next_value(&mut args, "--click")?)?;
                if parsed.click.is_none() {
                    parsed.click = Some(point);
                } else {
                    parsed.extra_clicks.push(point);
                }
            }
            "--drag" => {
                let value = next_value(&mut args, "--drag")?;
                let numbers: Vec<f32> = value
                    .split(',')
                    .map(|part| part.trim().parse::<f32>())
                    .collect::<Result<_, _>>()
                    .map_err(|error| format!("invalid --drag value: {error}"))?;
                let [x0, y0, x1, y1] = numbers[..] else {
                    return Err("`--drag` must be `X0,Y0,X1,Y1`".to_owned());
                };
                parsed.drag = Some([x0, y0, x1, y1]);
            }
            "--drag-hold" => parsed.drag_hold = true,
            "--only-layer" => {
                let value = next_value(&mut args, "--only-layer")?;
                parsed.only_layer = Some(sprites::OnlyLayer::parse(&value)?);
            }
            "--dump-layer-bbox" => parsed.dump_layer_bbox = true,
            "--tab" => {
                let value = next_value(&mut args, "--tab")?;
                parsed.tab = Some(match value.as_str() {
                    "stats" => ui::InspectorTab::Stats,
                    "genes" => ui::InspectorTab::Genes,
                    "biology" => ui::InspectorTab::Biology,
                    "brain" => ui::InspectorTab::Brain,
                    other => return Err(format!("invalid --tab {other}")),
                });
            }
            "--zoom" => {
                parsed.zoom = Some(next_value(&mut args, "--zoom")?.parse().map_err(
                    |error: std::num::ParseFloatError| format!("invalid number: {error}"),
                )?)
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option `{other}`"));
            }
            path => {
                if parsed.input.is_some() {
                    return Err(format!("unexpected second path `{path}`"));
                }
                parsed.input = Some(PathBuf::from(path));
            }
        }
    }
    if parsed.width == 0 || parsed.height == 0 {
        return Err("--width/--height must be positive".to_owned());
    }
    if parsed.bibites == 0 {
        return Err("--bibites must be positive".to_owned());
    }
    Ok(parsed)
}

pub(super) fn next_value(
    args: &mut impl Iterator<Item = String>,
    option: &str,
) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("`{option}` needs a value"))
}

pub(super) fn invalid_number(error: std::num::ParseIntError) -> String {
    format!("invalid number: {error}")
}

/// Parses `X,Y` (world units) for `--center`.
pub(super) fn parse_center(value: &str) -> Result<Vec2, String> {
    let (x, y) = value
        .split_once(',')
        .ok_or_else(|| format!("`--center {value}` must be `X,Y`"))?;
    let x: f32 = x
        .trim()
        .parse()
        .map_err(|error| format!("invalid --center X: {error}"))?;
    let y: f32 = y
        .trim()
        .parse()
        .map_err(|error| format!("invalid --center Y: {error}"))?;
    if !x.is_finite() || !y.is_finite() {
        return Err("--center values must be finite".to_owned());
    }
    Ok(Vec2::new(x, y))
}

pub(super) fn print_usage() {
    println!(
        "RUSTibites viewer (alpha)\n\
         \n\
         USAGE:\n\
         \x20   rustibites-view [PATH] [options]\n\
         \n\
         PATH:\n\
         \x20   save/scenario .zip, or a .bb8/.bb8template genome.\n\
         \x20   Omit it for a generated starter world with 200 bibites.\n\
         \n\
         OPTIONS:\n\
         \x20   --seed N            RNG seed for a freshly built world (default {DEFAULT_SEED})\n\
         \x20   --bibites N         bibites in the generated fallback world (default {DEFAULT_FALLBACK_BIBITES})\n\
         \x20   --threads N         simulation worker threads, 0 = auto (default 0); the world times its own ticks and uses\n\
         \x20                       them when that is faster (a small world ticks on one thread); 1 = the serial tick\n\
         \x20   --follow-first      select the first living bibite and follow it (window; as a click on it does)\n\
         \x20   --sim-thread        tick the world on a thread of its own while only the camera is used (window; also RUSTIBITES_SIM_THREAD=1)\n\
         \x20   --no-overlap        run a frame's ticks before it is drawn, not beside the drawing (window; also RUSTIBITES_OVERLAP=0)\n\
         \x20   --speed X           the time speed the window starts at (the slider's target; default 1)\n\
         \x20   --slow-motion MODE  below X 1: `constant` (one full step per tick) or `vanilla` (the game's shorter steps);\n\
         \x20                       wins over the Settings' Simulation page for this launch (default: that page, off = constant)\n\
         \x20   --width N           window/screenshot width (default {DEFAULT_WIDTH})\n\
         \x20   --height N          window/screenshot height (default {DEFAULT_HEIGHT})\n\
         \x20   --fit MODE          initial camera: `bibites` (default) or `world`\n\
         \x20   --center X,Y        initial camera centre in world units\n\
         \x20   --zoom N            initial camera zoom in screen pixels per world unit\n\
         \x20   --ortho-size N      Unity orthographic size (half visible world height)\n\
         \x20   --assets DIR        game asset directory (default assets/game)\n\
         \x20   --no-assets         force the built-in procedural renderer\n\
         \x20   --compare-ref PNG   side-by-side comparison against a game frame\n\
         \x20   --simple-hud        use the built-in text HUD instead of themed UI\n\
         \x20   --runtime-ui        force the committed exact game UI layout (default when present)\n\
         \x20   --no-runtime-ui     keep the curated HUD layout instead of the runtime layout\n\
         \x20   --ui-only           write only the UI draw list into a transparent PNG (HUD A/B)\n\
         \x20   --ui-text MODE      UI text rasteriser: auto (default), sdf (TMP), ttf\n\
         \x20   --ui-session NAME   render captured runtime UI session(s) headlessly (repeatable/comma)\n\
         \x20   --ui-session-list    print all captured runtime UI session names\n\
         \x20   --ui-background PNG  background image for composed UI-session renders\n\
         \x20   --gpu-hue-shader    draw the skin / eye / egg sprites in the window with the GPU hue-match\n\
         \x20                       material (the default; --no-gpu-hue-shader recolours them on the\n\
         \x20                       processor instead, same colours, slower with many bibites;\n\
         \x20                       --screenshot always uses the software rasteriser)\n\
         \x20   --sim-thread        tick the world on a thread of its own while the window only watches\n\
         \x20                       (smooth frames with a big world; a click, a key or a panel takes the\n\
         \x20                       world back; also RUSTIBITES_SIM_THREAD=1)\n\
         \x20   --menu / --no-menu  force or bypass the game-style title menu (argument-less\n\
         \x20                       interactive windows show the menu by default)\n\
         \x20   --saves-dir DIR     directory scanned by Continue / Load Game\n\
         \x20   --screenshot PATH   render one frame headlessly to a PNG and exit\n\
         \x20   --frames N          frames simulated before the screenshot (default {DEFAULT_SCREENSHOT_FRAMES})\n\
         \x20   -h, --help          show this help\n\
         \n\
         CONTROLS (the game's own):\n\
         \x20   right-drag = pan (and deselect) · Ctrl + right-drag = slide towards the cursor\n\
         \x20   wheel or = / - = zoom · middle-drag = drag-zoom · PageUp / PageDown = camera speed\n\
         \x20   arrows / WASD = move (setting: Allow Arrow Key) · Home = origin and deselect\n\
         \x20   left click = select a bibite or egg · left-drag = rectangle selection\n\
         \x20   Esc = close the newest panel, then deselect, then the pause menu\n\
         \x20   space = pause · H = hide the UI · F5 = quick save\n\
         \x20   R / G / O / E = random / highest-generation / oldest bibite / random egg\n\
         \x20   1-4 = Stats / Genes / Biology / Brain panel of the selected bibite (again = close)\n\
         \x20   Insert = lay an egg · Delete = kill (a corpse: explode it into meat)\n\
         \x20   F12 = save the window (UI included) to screenshots/ next to the program\n\
         \n\
         EXAMPLES:\n\
         \x20   rustibites-view testdata/real/Default.zip\n\
         \x20   rustibites-view testdata/real/Default.zip --screenshot target/default-overview.png --frames 180\n\
         \x20   rustibites-view testdata/real/Default.zip --select-first --center-on-selected --ortho-size 30 --screenshot target/default-closeup.png\n\
         \x20   rustibites-view --screenshot target/viewer-screenshot.png --frames 180\n\
         \x20   rustibites-view testdata/real/Ring.zip            # historical fixture (opt-in)\n\
         \x20   rustibites-view testdata/real/saves/lol.zip --threads 8   # historical save (opt-in)"
    );
}
