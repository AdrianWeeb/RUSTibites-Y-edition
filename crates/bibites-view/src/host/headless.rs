//! Headless screenshot, functional audit, and UI session capture modes.

use super::*;

// ---------------------------------------------------------------------------
// Screenshot mode (headless)
// ---------------------------------------------------------------------------

/// Simulates `--frames` frames and rasterises one frame to a PNG, without
/// creating a window or GPU context.
/// Representative click -> observable App-state matrix for every native session.
pub(super) fn run_functional_matrix(args: &Args) -> Result<(), String> {
    let runtime = load_ui_runtime(args)?;
    let controls = runtime.controls(1920.0, 1080.0);
    let session_names = runtime.session_names();
    let candidates = [
        "continue",
        "new",
        "load",
        "settings",
        "graphic settings",
        "game settings",
        "hotkeys",
        "pause",
        "play",
        "step",
        "speed",
        "placer",
        "user actions",
        "view",
        "stats",
        "genes",
        "biology",
        "brain",
        "info",
        "close",
        "back",
        "save",
        "edit",
        "reset",
        "tower",
        "pellet",
        "kill",
    ];
    let mut report = serde_json::Map::new();
    let mut total_clicked = 0_usize;
    let mut total_effect = 0_usize;
    let mut no_effect: Vec<serde_json::Value> = Vec::new();
    for session in &session_names {
        let loaded = app::LoadedWorld::load(None, 1234, 4, 1)?;
        let mut app = app::App::new(loaded, Vec2::new(1280.0, 800.0), None);
        let mut clicked = 0_usize;
        let mut effects = 0_usize;
        let mut seen = std::collections::BTreeSet::new();
        for control in controls
            .iter()
            .filter(|control| control.session == *session)
        {
            let label = format!("{} {}", control.name, control.label).to_ascii_lowercase();
            if !candidates.iter().any(|candidate| label.contains(candidate)) {
                continue;
            }
            if !seen.insert(control.id) {
                continue;
            }
            let before = app_signature(&app);
            let actions = dispatch_runtime_control(control);
            app.apply_ui_actions(&actions);
            let after = app_signature(&app);
            clicked += 1;
            total_clicked += 1;
            if before != after {
                effects += 1;
                total_effect += 1;
            } else {
                no_effect.push(serde_json::json!({
                    "session": session,
                    "name": control.name,
                    "label": control.label,
                    "kind": format!("{:?}", control.kind),
                    "actions": format!("{actions:?}"),
                }));
            }
            if clicked >= 6 {
                break;
            }
        }
        report.insert(
            session.clone(),
            serde_json::json!({ "clicked": clicked, "effects": effects }),
        );
    }
    let document = serde_json::json!({
        "schema": "rustibites.viewer.functional_matrix.v1",
        "sessions": report,
        "clicked": total_clicked,
        "effects": total_effect,
        "no_effect": no_effect,
    });
    let path = args
        .ui_controls_out
        .clone()
        .unwrap_or_else(|| PathBuf::from("target/ui_functional_matrix.json"));
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&document).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let md_path = path.with_extension("md");
    let mut md = String::from("# Native UI functional click matrix\n\n");
    md.push_str(&format!(
        "Clicked {total_clicked} representative controls; {total_effect} produced an observable app-state change; {} no-effect.\n\n",
        document["no_effect"].as_array().map_or(0, Vec::len)
    ));
    for (session, value) in report.iter() {
        md.push_str(&format!(
            "- `{session}`: {}/{} effective\n",
            value["effects"], value["clicked"]
        ));
    }
    std::fs::write(&md_path, md).map_err(|error| error.to_string())?;
    println!(
        "functional-matrix: {total_clicked} clicks, {total_effect} observable effects, {} no-effect -> {} (+md)",
        document["no_effect"].as_array().map_or(0, Vec::len),
        path.display()
    );
    Ok(())
}

/// Compact observable App state used by the functional click matrix.
pub(super) fn app_signature(app: &app::App) -> String {
    format!(
        "paused={} speed={} selected={:?} ticks={} last={} hud={} panels={:?}",
        app.paused,
        app.speed,
        app.selected,
        app.sim_ticks,
        app.last_action,
        app.show_hud,
        app.panels,
    )
}

/// Audits every native control for a concrete dispatch (functional coverage).
pub(super) fn run_functional_audit(args: &Args) -> Result<(), String> {
    let runtime = load_ui_runtime(args)?;
    let controls = runtime.controls(1920.0, 1080.0);
    let mut concrete = 0_usize;
    let mut keyword = 0_usize;
    let mut unsupported_count = 0_usize;
    let mut inert: Vec<serde_json::Value> = Vec::new();
    let mut by_kind: std::collections::BTreeMap<String, (usize, usize)> =
        std::collections::BTreeMap::new();
    for control in &controls {
        let entry = by_kind
            .entry(format!("{:?}", control.kind))
            .or_insert((0, 0));
        entry.0 += 1;
        let dispatched = dispatch_runtime_control(control);
        let unsupported =
            dispatched == vec![ui::UiAction::Invoke(ui::ControlCommand::UnsupportedControl)];
        if control.action.is_some() {
            concrete += 1;
        } else if !dispatched.is_empty() && !unsupported {
            keyword += 1;
            concrete += 1;
        } else {
            if unsupported {
                unsupported_count += 1;
            } else {
                inert.push(serde_json::json!({
                "session": control.session,
                "path": control.path,
                "name": control.name,
                "label": control.label,
                    "kind": format!("{:?}", control.kind),
                    "rect": control.rect,
                }));
            }
        }
    }
    let document = serde_json::json!({
        "schema": "rustibites.viewer.functional_audit.v1",
        "total": controls.len(),
        "concrete": concrete,
        "keyword": keyword,
        "inert": inert.len(),
        "unsupported": unsupported_count,
        "by_kind": by_kind.iter().map(|(kind, (total, missing))| serde_json::json!({
            "kind": kind, "total": total, "inert": missing,
        })).collect::<Vec<_>>(),
        "inert_controls": inert,
    });
    let path = args
        .ui_controls_out
        .clone()
        .unwrap_or_else(|| PathBuf::from("target/ui_functional_audit.json"));
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&document).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    println!(
        "functional-audit: {} controls, {concrete} dispatchable ({} keyword), {unsupported_count} explicit-unsupported, {} inert -> {}",
        controls.len(),
        keyword,
        document["inert"],
        path.display()
    );
    Ok(())
}

/// Dumps native runtime controls as JSON for registry regeneration.
pub(super) fn run_ui_controls(args: &Args) -> Result<(), String> {
    let runtime = load_ui_runtime(args)?;
    let names: Vec<String> = if args.ui_controls_sessions.is_empty() {
        runtime.session_names()
    } else {
        args.ui_controls_sessions.clone()
    };
    let mut sessions = serde_json::Map::new();
    let mut count = 0_usize;
    for name in &names {
        if runtime.session_by_name(name).is_none() {
            eprintln!("ui-controls: unknown session {name}");
            continue;
        }
        let mut records: Vec<serde_json::Value> = runtime
            .controls(1920.0, 1080.0)
            .into_iter()
            .filter(|control| control.session == *name)
            .map(|control| {
                count += 1;
                serde_json::json!({
                    "session": control.session,
                    "id": control.id,
                    "path": control.path,
                    "name": control.name,
                    "label": control.label,
                    "kind": format!("{:?}", control.kind),
                    "rect": control.rect,
                    "value": control.value.map(|value| format!("{value:?}")),
                    "action": control.action.map(|action| format!("{action:?}")),
                    "binding": control.binding,
                })
            })
            .collect();
        records.sort_by(|left, right| left["path"].as_str().cmp(&right["path"].as_str()));
        sessions.insert(name.clone(), serde_json::Value::Array(records));
    }
    let document = serde_json::json!({
        "schema": "rustibites.viewer.controls.v1",
        "screen": { "width": 1920, "height": 1080 },
        "count": count,
        "sessions": sessions,
    });
    let json = serde_json::to_string_pretty(&document)
        .map_err(|error| format!("control JSON encode failed: {error}"))?;
    let path = args
        .ui_controls_out
        .clone()
        .unwrap_or_else(|| PathBuf::from("target/viewer_controls_native.json"));
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&path, json)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    println!(
        "ui-controls: {count} controls from {} session(s) -> {}",
        names.len(),
        path.display()
    );
    Ok(())
}

/// Loads the runtime atlas requested on the command line (native or curated).
pub(super) fn load_ui_runtime(args: &Args) -> Result<ui_runtime::RuntimeUi, String> {
    if let Some(path) = &args.ui_runtime {
        if path.as_os_str() == "auto" {
            let native = ui::resolve_repo_path(NATIVE_ATLAS);
            if native.is_file() {
                return ui_runtime::RuntimeUi::load_native(&native);
            }
            return ui_runtime::RuntimeUi::discover()?.ok_or(
                "runtime UI atlas not found (tools/ui/ui_runtime_atlas.json.gz)".to_owned(),
            );
        }
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.contains("ui_runtime_atlas"))
        {
            return ui_runtime::RuntimeUi::load(path);
        }
        return ui_runtime::RuntimeUi::load_native(path);
    }
    // Prefer the native 1920 recapture for session rendering when present.
    let native = ui::resolve_repo_path(NATIVE_ATLAS);
    if native.is_file() {
        return ui_runtime::RuntimeUi::load_native(&native);
    }
    ui_runtime::RuntimeUi::discover()?
        .ok_or("runtime UI atlas not found (tools/ui/ui_runtime_atlas.json.gz)".to_owned())
}

/// Native 1920 runtime recapture shipped by parity.
pub(super) const NATIVE_ATLAS: &str = "assets/game/ui_runtime_native.json.gz";

/// Registers native sprite names from parity's sprite manifest as UI aliases.
pub fn load_native_sprite_manifest(ui: &mut ui::UiAssets) -> Result<usize, String> {
    let path = ui.resolve("assets/game/reference/functional_ui_native/sprite_manifest.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(0);
    };
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| format!("invalid sprite manifest: {error}"))?;
    let Some(sprites) = value.get("sprites").and_then(serde_json::Value::as_object) else {
        return Ok(0);
    };
    let mut loaded = 0_usize;
    for (name, entry) in sprites {
        let Some(file) = entry.get("file").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let resolved = ui.resolve(file);
        if ui.add_texture_alias(name, &resolved).is_ok() {
            loaded += 1;
        }
    }
    // The lineage tree's sprites (`tools/unity/export_named_sprites.py`), under their sprite names.
    let lineage_dir = ui.resolve("assets/game/reference/functional_ui_native/lineage");
    if let Ok(read) = std::fs::read_dir(&lineage_dir) {
        for entry in read.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("png") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if ui.add_texture_alias(stem, &path).is_ok() {
                loaded += 1;
            }
        }
    }
    // Achievement icons in both states (the Achievements screen swaps them live).
    let sheets_dir = ui.resolve("assets/game/ui/sharedassets0.assets/sheets");
    if let Ok(read) = std::fs::read_dir(&sheets_dir) {
        for entry in read.flatten() {
            let path = entry.path();
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if (stem.starts_with("ACH_") || stem.starts_with("rockstar_placeholder"))
                && ui.add_texture_alias(stem, &path).is_ok()
            {
                loaded += 1;
            }
        }
    }
    // `tiled_bars_2` and `tiled_bars_3` (the ends of the rate sliders' fills) are the right and the left five columns of `tiled_bars_0`; the extracted
    // files of those two sprites are empty.
    if ui.add_cropped_alias("tiled_bars_2", "tiled_bars_0", [33, 0, 5, 12]) {
        loaded += 1;
    }
    if ui.add_cropped_alias("tiled_bars_3", "tiled_bars_0", [0, 0, 5, 12]) {
        loaded += 1;
    }
    // The species panel's favourite heart is drawn with `flatMat`: the sprite's alpha in the `Image`'s colour.
    if ui.add_flat_alias("output_want2heal#flat", "output_want2heal") {
        loaded += 1;
    }
    // The blue outline of a selected neuron (the Brain tab's highlighted differences): `nodeActivation` samples the sprite two texels away.
    if ui.add_outline_alias(
        "small_circle_base_icon#selected",
        "small_circle_base_icon",
        2,
    ) {
        loaded += 1;
    }
    // The other sizes of the pellet sprites (the Biology panel's stomach shows the pellet of the size its amount asks for).
    for name in ["tiny_plant", "tiny_meat", "large_plant", "large_meat"] {
        let sprite_path = ui.resolve(&format!("assets/game/sprites/{name}.png"));
        if ui.texture_of_alias(name).is_none() && ui.add_texture_alias(name, &sprite_path).is_ok() {
            loaded += 1;
        }
    }
    Ok(loaded)
}

/// Prints every captured runtime UI session name.
pub(super) fn list_ui_sessions(args: &Args) -> Result<(), String> {
    let runtime = load_ui_runtime(args)?;
    let mut names = runtime.session_names();
    names.sort();
    for name in names {
        println!("{name}");
    }
    Ok(())
}

/// Loads a PNG as an RGBA image (used for UI-session backgrounds).
pub(super) fn load_ui_background(path: &Path) -> Result<render::Image, String> {
    load_reference(path)
}

/// Composites a transparent UI image over a background at 1920x1080.
pub(super) fn compose_ui_over_background(
    ui_image: &render::Image,
    background: Option<&render::Image>,
) -> render::Image {
    let (width, height) = (ui_image.width, ui_image.height);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let i = ((y * width + x) * 4) as usize;
            let bg = if let Some(background) = background {
                let sx = (x * background.width / width).min(background.width - 1);
                let sy = (y * background.height / height).min(background.height - 1);
                let j = ((sy * background.width + sx) * 4) as usize;
                [
                    background.rgba[j],
                    background.rgba[j + 1],
                    background.rgba[j + 2],
                ]
            } else {
                [18, 20, 22]
            };
            let alpha = u32::from(ui_image.rgba[i + 3]);
            for (channel, background_channel) in bg.iter().enumerate() {
                let blended = (u32::from(ui_image.rgba[i + channel]) * alpha
                    + u32::from(*background_channel) * (255 - alpha))
                    / 255;
                rgba.push(blended as u8);
            }
            rgba.push(255);
        }
    }
    render::Image {
        width,
        height,
        rgba,
    }
}

/// Renders captured runtime UI sessions at 1920x1080 with the software path.
pub(super) fn run_ui_sessions(args: &Args) -> Result<(), String> {
    let mut ui = ui::UiAssets::discover()?.ok_or("game UI assets not found (assets/game)")?;
    let runtime = load_ui_runtime(args)?;
    // The joined dump references sprite PNGs that are not in the curated atlas
    // (toolbar icons, play/pause, ruler, ...). Decode them before rendering.
    let extra = runtime.load_sprite_textures(&mut ui)?;
    if extra > 0 {
        eprintln!("ui-session: decoded {extra} runtime sprite texture(s)");
    }
    if runtime.native {
        match load_native_sprite_manifest(&mut ui) {
            Ok(loaded) if loaded > 0 => {
                eprintln!("ui-session: resolved {loaded} native sprite manifest entries");
            }
            Ok(_) => {}
            Err(error) => eprintln!("ui-session: sprite manifest: {error}"),
        }
    }
    // Native toolbar icon sprites (button_theme dump): these are missing from
    // the sharedassets extraction, so register them under their sprite names.
    let theme_sprites =
        ui.resolve("assets/game/reference/functional_ui_native/in_world/button_theme/sprites");
    let mut theme_loaded = 0_usize;
    if theme_sprites.is_dir()
        && let Ok(read) = std::fs::read_dir(&theme_sprites)
    {
        for entry in read.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("png") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if ui.add_texture_alias(stem, &path).is_ok() {
                theme_loaded += 1;
            }
        }
    }
    if theme_loaded > 0 {
        eprintln!("ui-session: loaded {theme_loaded} native button-theme sprite(s)");
    }
    let mut fonts = ui::FontSet::load(&ui)?;
    let text_mode = match args.ui_text.as_deref() {
        Some("ttf") => ui::TextMode::Ttf,
        Some("sdf") => ui::TextMode::Sdf,
        _ => ui::TextMode::Auto,
    };
    fonts.set_text_mode(text_mode);
    let background = args
        .ui_background
        .as_deref()
        .map(load_ui_background)
        .transpose()?;
    let (width, height) = (1920_u32, 1080_u32);
    let names = runtime.session_names();
    let base_path = args
        .screenshot
        .clone()
        .unwrap_or_else(|| PathBuf::from("target").join("ui-session.png"));
    let mut rendered = 0_usize;
    for session in &args.ui_session {
        if !names.iter().any(|name| name == session) {
            eprintln!(
                "ui-session: unknown session {session} (run --ui-session-list for {} names)",
                names.len()
            );
            continue;
        }
        let frame = if session.starts_with("main_menu") {
            runtime.build_menu_like_session_frame(
                session,
                &ui,
                width as f32,
                height as f32,
                fonts.sdf(),
            )
        } else if let Some(metrics) = fonts.sdf() {
            runtime.build_named_session_frame_with_metrics(
                session,
                &ui,
                width as f32,
                height as f32,
                metrics,
            )
        } else {
            runtime.build_named_session_frame(session, &ui, width as f32, height as f32)
        };
        let Some(mut frame) = frame else {
            eprintln!("ui-session: could not build frame for {session}");
            continue;
        };
        if session.contains("world") || session.contains("inspector") {
            append_ruler_draws(&mut frame, width as f32, height as f32);
        }
        if args.ui_only {
            // Captured sessions include their full-screen canvas backdrop; a
            // mask comparison must contain only the UI draw list.
            frame
                .draws
                .retain(|draw| !is_full_screen_ui_draw(draw, width as f32, height as f32));
        }
        let overlay = render::UiOverlay {
            assets: &ui,
            frame: &frame,
            fonts: &mut fonts,
        };
        let ui_image = render::render_ui_only(width, height, 2, Some(overlay));
        let image = if args.ui_only {
            ui_image
        } else {
            compose_ui_over_background(&ui_image, background.as_ref())
        };
        let path = ui_session_path(&base_path, session, args.ui_session.len());
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        }
        image
            .write_png(&path)
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        println!(
            "ui-session: {session} -> {} ({}x{}, {})",
            path.display(),
            width,
            height,
            if args.ui_only {
                "transparent UI overlay"
            } else {
                "composed over background"
            }
        );
        rendered += 1;
    }
    if rendered == 0 {
        return Err("no UI sessions rendered".to_owned());
    }
    Ok(())
}

/// Derives the output path for one session render.
/// Whether a UI draw covers the whole screen (captured session backdrop).
pub(super) fn is_full_screen_ui_draw(draw: &ui::UiDraw, width: f32, height: f32) -> bool {
    let size = match draw {
        ui::UiDraw::Rect { size, .. }
        | ui::UiDraw::Image { size, .. }
        | ui::UiDraw::ImageTurned { size, .. }
        | ui::UiDraw::ImageRegion { size, .. }
        | ui::UiDraw::Pixels { size, .. }
        | ui::UiDraw::PixelsRegion { size, .. }
        | ui::UiDraw::NineSlice { size, .. } => *size,
        ui::UiDraw::Text { .. } | ui::UiDraw::Clip(_) => return false,
    };
    size.x >= width * 0.95 && size.y >= height * 0.95
}

/// Synthesizes the game's procedural 100u ruler for standalone session frames.
///
/// The live HUD draws the bracket/ticks from the current camera zoom; captured
/// session frames have no world/app, so the native 1920 reference geometry is
/// used (bottom-right bracket + "100u" label).
pub(super) fn append_ruler_draws(_frame: &mut ui::UiFrame, _width: f32, _height: f32) {
    let left = 1770.0;
    let right = 1904.0;
    let top = 1059.0;
    let bottom = 1064.0;
    let tick_width = 5.0;
    let tick_top = 1049.0;
    let white = [255, 255, 255, 255];
    let mut rect = |x: f32, y: f32, w: f32, h: f32, color: [u8; 4]| {
        _frame.draws.push(ui::UiDraw::Rect {
            pos: Vec2::new(x, y),
            size: Vec2::new(w, h),
            color,
        });
    };
    rect(left, top, right - left, bottom - top, white);
    rect(left, tick_top, tick_width, bottom - tick_top, white);
    rect(
        right - tick_width,
        tick_top,
        tick_width,
        bottom - tick_top,
        white,
    );
    // Native label A/B: a plain grey NoOutline glyph (no bright synthetic
    // outline) is the closest measured match (ruler MAE 115.7 vs 119.8 with the
    // material outline; native label AA cannot be reproduced with one glyph).
    _frame.draws.push(ui::UiDraw::Text {
        text: "100u".to_owned(),
        pos: Vec2::new((left + right) * 0.5 - 23.0, 1031.0),
        px: 24.0,
        color: [120, 120, 120, 255],
        role: ui::FontRole::Bold,
        font: Some("Roboto-Bold SDF NoOutline".to_owned()),
    });
}

pub(super) fn ui_session_path(base: &Path, session: &str, total: usize) -> PathBuf {
    if total <= 1 {
        return base.to_path_buf();
    }
    let stem = base
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("ui-session");
    let extension = base
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("png");
    base.with_file_name(format!("{stem}-{session}.{extension}"))
}

/// `--editor-brain "tab;click 700,500;space 600,400;type tanh;enter"` (headless): steps on the Bibite Editor's Brain tab, through the
/// routines the window's pointer and keys use. `tab` shows the Brain tab, `click X,Y` a left click at a window point, `rightdrag
/// X,Y X,Y` a pan, `wheel X,Y N` the wheel, `space X,Y` Space with the pointer there, `type TEXT` typed characters, `enter` Enter,
/// `info` the help, `values` the eye, `hover X,Y` the pointer resting at a point, `connect` the node panel's outgoing connection, `edit
/// bias|act|weight` a slider's typed-value field, `dropdown X,Y,W,H` the activation function dropdown hanging under that rectangle.
pub(super) fn run_editor_brain_script(app: &mut App, script: &str) {
    let point = |text: &str| -> Vec2 {
        let mut parts = text
            .split(',')
            .map(|part| part.trim().parse::<f32>().unwrap_or(0.0));
        Vec2::new(parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0))
    };
    for step in script
        .split(';')
        .map(str::trim)
        .filter(|step| !step.is_empty())
    {
        let (word, rest) = step.split_once(' ').unwrap_or((step, ""));
        match word {
            "tab" => {
                if let Some(session) = app.bibite_editor.as_mut() {
                    session.view.tab = template_editor_ui::Tab::Brain;
                }
            }
            "click" => {
                let at = point(rest);
                app.cursor = at;
                app.editor_brain_press(at, false);
                app.editor_brain_release(at);
            }
            "rightdrag" => {
                let mut ends = rest.split_whitespace();
                let (from, to) = (
                    point(ends.next().unwrap_or("0,0")),
                    point(ends.next().unwrap_or("0,0")),
                );
                app.editor_brain_press(from, true);
                app.editor_brain_drag_to(to);
                app.editor_brain_release(to);
            }
            "wheel" => {
                let mut parts = rest.split_whitespace();
                let at = point(parts.next().unwrap_or("0,0"));
                let notches = parts
                    .next()
                    .and_then(|text| text.parse().ok())
                    .unwrap_or(0.0);
                app.cursor = at;
                app.editor_brain_wheel(at, notches);
            }
            "space" => {
                let at = point(rest);
                app.cursor = at;
                app.editor_brain_frame(&FrameInput {
                    cursor: at,
                    toggle_pause: true,
                    ..FrameInput::default()
                });
            }
            "type" => {
                app.typed = rest.to_owned();
                app.editor_brain_type(&FrameInput::default());
            }
            "enter" => {
                app.editor_brain_frame(&FrameInput {
                    enter: true,
                    ..FrameInput::default()
                });
            }
            "info" => app.editor_brain_action(brain_editor_ui::BrainAction::ShowInfo),
            "values" => app.prefs.show_node_values = true,
            "hover" => app.cursor = point(rest),
            "connect" => {
                app.editor_brain_action(brain_editor_ui::BrainAction::AddConnection(true));
            }
            "edit" => {
                let field = match rest {
                    "act" => dyn_panel::FieldRef::BrainAct,
                    "weight" => dyn_panel::FieldRef::BrainWeight,
                    _ => dyn_panel::FieldRef::BrainBias,
                };
                app.apply_ui_actions(&[ui::UiAction::DynEditValue(field)]);
            }
            "dropdown" => {
                let mut parts = rest
                    .split(',')
                    .map(|part| part.trim().parse::<f32>().unwrap_or(0.0));
                app.click_rect = [
                    parts.next().unwrap_or(0.0),
                    parts.next().unwrap_or(0.0),
                    parts.next().unwrap_or(0.0),
                    parts.next().unwrap_or(0.0),
                ];
                app.apply_ui_actions(&[ui::UiAction::DropdownOpen(
                    ui::DropdownTarget::NodeFunction,
                )]);
            }
            other => eprintln!("--editor-brain: unknown step {other:?}"),
        }
    }
}

/// `--expanded-brain "settings;graph;start;run 2;bfs 40;wheel 960,540 -3"` (headless): the Expanded Brain View of the selected bibite
/// opens and takes steps, through the routines the window's pointer and clock use. `settings` the settings panel, `graph` the other graph
/// type, `start` / `stop` the force simulation, `run SECONDS` the simulation's frames (a sixtieth of a second each), `bfs NODE` a click on
/// that node of the brain, `clear` a click on the background, `wheel X,Y N` the wheel, `pan X,Y` the canvas moved to that place (canvas
/// units), `disabled` the toggle for disabled synapses, `drag N X,Y` the Nth neuron dragged to a window point, `hover X,Y` the pointer
/// resting at a point, `edit N` the typed-value field of the Nth setting.
pub(super) fn run_expanded_brain_script(app: &mut App, script: &str) {
    let point = |text: &str| -> Vec2 {
        let mut parts = text
            .split(',')
            .map(|part| part.trim().parse::<f32>().unwrap_or(0.0));
        Vec2::new(parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0))
    };
    for step in script
        .split(';')
        .map(str::trim)
        .filter(|step| !step.is_empty())
    {
        let (word, rest) = step.split_once(' ').unwrap_or((step, ""));
        match word {
            "settings" => app.apply_expanded_action(expanded_brain_ui::ExAction::Settings),
            "graph" => app.apply_expanded_action(expanded_brain_ui::ExAction::ToggleGraph),
            "start" => app.apply_expanded_action(expanded_brain_ui::ExAction::Start),
            "stop" => app.apply_expanded_action(expanded_brain_ui::ExAction::Stop),
            "disabled" => app.apply_expanded_action(expanded_brain_ui::ExAction::ToggleDisabled),
            "run" => {
                let seconds: f32 = rest.trim().parse().unwrap_or(1.0);
                let frames = (seconds * 60.0).round() as usize;
                for _ in 0..frames {
                    app.expanded_brain_frame(1.0 / 60.0);
                }
            }
            "bfs" => {
                if let (Ok(node), Some(session)) =
                    (rest.trim().parse::<usize>(), app.expanded_brain.as_mut())
                {
                    session.model.bfs(node);
                }
            }
            "clear" => {
                if let Some(session) = app.expanded_brain.as_mut() {
                    session.model.reset_highlight();
                }
            }
            "wheel" => {
                let mut parts = rest.split_whitespace();
                let at = point(parts.next().unwrap_or("0,0"));
                let notches = parts
                    .next()
                    .and_then(|text| text.parse().ok())
                    .unwrap_or(0.0);
                app.cursor = at;
                app.expanded_brain_wheel(at, notches);
            }
            "pan" => {
                let to = point(rest);
                app.expanded_brain_pan_to([to.x, to.y]);
            }
            "drag" => {
                let mut parts = rest.split_whitespace();
                let index = parts.next().and_then(|text| text.parse().ok()).unwrap_or(0);
                let to = point(parts.next().unwrap_or("0,0"));
                app.expanded_brain_drag_neuron(index, to);
            }
            "hover" => app.cursor = point(rest),
            "edit" => {
                let index = rest.trim().parse().unwrap_or(0);
                app.apply_ui_actions(&[ui::UiAction::DynEditValue(dyn_panel::FieldRef::Expanded(
                    index,
                ))]);
            }
            other => eprintln!("--expanded-brain: unknown step {other:?}"),
        }
    }
}

pub(super) fn run_screenshot(
    loaded: LoadedWorld,
    challenge_setup: Option<challenge_run::ChallengeSetup>,
    args: &Args,
    path: &Path,
    assets: Option<GameAssets>,
    mut themed: Option<ThemedUi>,
) -> Result<(), String> {
    let viewport = Vec2::new(args.width as f32, args.height as f32);
    // `RUSTIBITES_EFFECT_TIME=<seconds>`: the clock of the animated shaders in this picture (default 0).
    if let Some(seconds) = std::env::var("RUSTIBITES_EFFECT_TIME")
        .ok()
        .and_then(|value| value.parse::<f32>().ok())
    {
        render::set_effect_time(seconds);
    }
    let mut app = App::new(loaded, viewport, assets);
    apply_user_settings(&mut app, &load_user_settings());
    apply_stored_toggles(&mut app);
    apply_view_options(&mut app, args);
    if let Some(setup) = challenge_setup {
        app.begin_challenge(setup);
        // The seconds the challenge ran: the world's ticks and the once-a-second checks.
        let fixed_dt = app.world.settings.fixed_dt();
        let ticks = (args.challenge_seconds / fixed_dt).round() as u64;
        for _ in 0..ticks {
            app.world.tick();
            app.update_challenge(fixed_dt);
        }
        if args.open_tracker {
            app.panels.open(ui::PanelKind::ChallengeTracker);
        }
    }
    if let Some(ortho) = args.ortho_size {
        app.set_ortho_size(ortho, args.height as f32);
    }
    if args.select_first {
        app.select_first();
    }
    if args.show_targets {
        app.show_targets = true;
    }
    if args.bibite_editor {
        if app.selected.is_some() {
            app.open_template_editor_for_selection();
        } else {
            // The Library's Create New button.
            app.open_editor_from_library(None, false);
        }
        if let (Some(rows), Some(session)) = (args.editor_scroll, app.bibite_editor.as_mut()) {
            session.view.scroll_rows = rows.min(template_editor_ui::max_scroll_rows(
                app.camera.screen.x,
                app.camera.screen.y,
            ));
        }
        if let (true, Some(session)) = (args.editor_info, app.bibite_editor.as_mut()) {
            session.view.info_open = true;
        }
        if let Some(script) = args.editor_brain.as_deref() {
            run_editor_brain_script(&mut app, script);
        }
    }
    if let Some(script) = args.expanded_brain.as_deref() {
        app.open_expanded_brain();
        run_expanded_brain_script(&mut app, script);
    }
    if let Some(id) = args.achievement.as_deref() {
        app.trigger_achievement(id);
    }
    if let Some(name) = args.save_panel.as_deref() {
        // `--saves-dir` is a data folder with a `Savefiles` folder in it (the panel lists its saves).
        if let Some(root) = args.saves_dir.as_ref() {
            app.storage = bibites_io::storage::StoragePaths::new(root.clone());
        }
        app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::OpenEscapeMenu)]);
        app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::OpenSavePanel)]);
        if let Some(row) = name
            .strip_prefix("row:")
            .and_then(|row| row.parse::<u16>().ok())
        {
            app.apply_ui_actions(&[ui::UiAction::SavePanel(save_panel::SaveAction::Row(row))]);
        } else if name != "-"
            && let Some(panel) = app.save_panel.as_mut()
        {
            panel.name = name.to_owned();
        }
    }
    if let Some(gene) = args.genes_gene {
        app.graphs_gene = gene.min(bibites_core::genome::N_GENES - 1);
    }
    if let Some(time) = args.genes_time {
        app.graphs_gene_time = time;
    }
    if let Some(tab) = args.tab {
        app.inspector_tab = tab;
        app.inspector_open = true;
    }
    if args.center_on_selected {
        app.center_on_selected();
    }
    if args.only_layer.is_some() {
        // Layer diagnostics: hide HUD/scene layers so only the requested
        // bibite layer is visible (headless only).
        app.show_hud = false;
        app.scene_options.grid = false;
        app.scene_options.zones = false;
        app.scene_options.pellets = false;
        app.scene_options.pheromones = false;
    }
    apply_lineage_flags(&mut app, args);
    // Deterministic HUD click for headless UI verification (button/toggle/tab
    // hit-testing goes through the same UI-first routing the window uses).
    if let (Some(first), Some(themed)) = (args.click, themed.as_ref()) {
        for point in std::iter::once(first).chain(args.extra_clicks.iter().copied()) {
            let frame = build_ui_frame(&app, themed, args.width as f32, args.height as f32);
            let actions = frame.interact(point, true, true, &mut ui::UiInteraction::default());
            remember_click_rect(&mut app, &frame, point, &actions);
            app.apply_ui_actions(&actions);
        }
    }

    // A left-button drag on the world through the same input path as the window: press, hold past the
    // click time, release (unless `--drag-hold`).
    if let Some([x0, y0, x1, y1]) = args.drag {
        let (start, end) = (Vec2::new(x0, y0), Vec2::new(x1, y1));
        let frame = |cursor: Vec2, pressed: bool, down: bool, released: bool, dt: f32| FrameInput {
            cursor,
            primary_pressed: pressed,
            primary_down: down,
            primary_released: released,
            dt,
            ..FrameInput::default()
        };
        app.handle_input(&frame(start, true, true, false, 0.016));
        app.handle_input(&frame(end, false, true, false, 0.3));
        if !args.drag_hold {
            app.handle_input(&frame(end, false, false, true, 0.016));
        }
    }

    // Print a few entity positions: handy for composing `--center`/`--zoom`
    // demo shots without opening the window.
    let mut previewed = 0;
    for (_, record, motion) in app.world.bibites.iter_with_motion() {
        if record.is_corpse {
            continue;
        }
        eprintln!(
            "  bibite {} pos ({:.1}, {:.1}) d1 {:.2}",
            record.id, motion.pos.x, motion.pos.y, record.body.geometry.d1_size,
        );
        previewed += 1;
        if previewed >= 5 {
            break;
        }
    }
    for zone in &app.world.zones.zones {
        eprintln!(
            "  zone '{}' centre ({:.1}, {:.1}) radius {:.1} rect={} ring={}",
            zone.config.name, zone.pos.x, zone.pos.y, zone.radius, zone.is_rect, zone.is_ring,
        );
    }

    if args.select_tool {
        app.select_last_tool();
    }
    if args.save_dialog {
        app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::SaveSelected)]);
    }
    if let Some(name) = args.scenario_saver.as_ref() {
        app.apply_ui_actions(&[ui::UiAction::DynSaveScenario]);
        if let Some(saver) = app.scenario_saver.as_mut() {
            saver.name.clone_from(name);
            saver.description = "Oases that dry out in winter.".to_owned();
        }
    }
    if let Some(index) = args.select_zone {
        app.select_zone(index);
    }
    if args.zone_preview {
        app.zone_preview_open = true;
    }
    if args.warning_popup {
        // Only shown: a screenshot run never answers it, so nothing is deleted.
        app.confirm_dialog = Some(app::ConfirmKind::DeleteSave(PathBuf::from("example.zip")));
    }
    if let Some(tab) = args.dyn_tab {
        app.panels.open(ui::PanelKind::WorldDynamics);
        app.dyn_panel.tab = tab.min(4);
        app.dyn_panel.scroll = args.dyn_scroll;
        for group in &args.dyn_open {
            app.dyn_panel.toggle_sub(*group);
        }
    }
    for _ in 0..args.add_zone_groups {
        app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::AddZoneGroup)]);
    }
    for preset in &args.add_animators {
        app.apply_ui_actions(&[ui::UiAction::Invoke(
            ui::ControlCommand::OpenAnimatorCreator,
        )]);
        app.animator.creator.preset = animators::Preset::ALL[(*preset).min(2)];
        app.apply_ui_actions(&[ui::UiAction::Invoke(
            ui::ControlCommand::SubmitAnimatorCreator,
        )]);
    }
    for slot in 0..args.animator_bases {
        let _ = slot;
        let _ = app.animator_dropdown_pick(ui::DropdownTarget::AnimatorBase(0), 1 + slot * 7);
    }
    if let Some(point) = args.animator_point {
        app.animator.point = Some((0, point));
    }
    if let Some(preset) = args.animator_creator {
        app.apply_ui_actions(&[ui::UiAction::Invoke(
            ui::ControlCommand::OpenAnimatorCreator,
        )]);
        app.animator.creator.preset = animators::Preset::ALL[preset.min(2)];
    }
    if let Some((key, text)) = &args.dyn_edit
        && let Some((index, _)) = dyn_panel::ui_of(key)
    {
        app.apply_ui_actions(&[ui::UiAction::DynEditValue(dyn_panel::FieldRef::Setting(
            index as u16,
        ))]);
        if let Some(edit) = app.value_edit.as_mut() {
            edit.paste(text);
        }
    }
    if let Some(template) = &args.placer_template {
        app.start_bibite_placer(template);
        if let Some(tagging) = args.placer_tagging.as_deref() {
            app.placer_options.tagging = match tagging {
                "species" => bibites_core::settings::Tagging::SpeciesTagging,
                "random" => bibites_core::settings::Tagging::RandomTagging,
                "custom" => bibites_core::settings::Tagging::CustomTagging,
                _ => bibites_core::settings::Tagging::NoTagging,
            };
        }
    }
    for _ in 0..args.frames {
        app.advance(1.0 / 60.0);
    }
    // `RUSTIBITES_TIME_FRAMES=N`: times N more frames of the window's CPU work (the simulation steps of
    // `advance`, then the scene build; the GPU draw calls of the window are not part of it) and prints the means.
    if let Some(count) = std::env::var("RUSTIBITES_TIME_FRAMES")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|count| *count > 0)
    {
        let (mut advance, mut build) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        let ticks_before = app.sim_ticks;
        for _ in 0..count {
            let start = std::time::Instant::now();
            app.advance(1.0 / 60.0);
            advance += start.elapsed();
            let start = std::time::Instant::now();
            app.rebuild_scene();
            build += start.elapsed();
        }
        let ms = |total: std::time::Duration| total.as_secs_f64() * 1000.0 / f64::from(count);
        eprintln!(
            "frame timing over {count} frames: advance {:.3} ms ({} ticks), scene build {:.3} ms, {} primitives + {} dots, {} pellets, {} bibites",
            ms(advance),
            app.sim_ticks - ticks_before,
            ms(build),
            app.scene.primitives.len(),
            app.scene.dots.len(),
            app.world.pellets.len(),
            app.world.bibites.len(),
        );
    }
    app.refresh_overlay(0.0);
    app.rebuild_scene();
    // The pointer rests on a control or a pellet until its tooltip is fully shown.
    if let (Some(point), Some(themed)) = (args.hover, themed.as_ref()) {
        app.cursor = point;
        // The Graphs panel's legend opens while the pointer rests on its "?" button.
        app.graphs_legend_open = app.panels.is_open(ui::PanelKind::Graphs)
            && hud::graphs_legend_hovered(
                &app,
                point,
                false,
                args.width as f32,
                args.height as f32,
            );
        let frame = build_ui_frame(&app, themed, args.width as f32, args.height as f32);
        let over_ui = frame.widget_at(point).is_some();
        app.update_tooltip(&frame, point, over_ui, 1.0);
        app.update_tooltip(&frame, point, over_ui, 1.0);
        app.update_bar_hover(Vec2::new(args.width as f32, args.height as f32), 1.0);
        app.update_bar_hover(Vec2::new(args.width as f32, args.height as f32), 1.0);
    }
    if args.dump_layer_bbox {
        dump_layer_bboxes(&app);
    }

    let atlases: &[assets::Atlas] = app
        .assets
        .as_ref()
        .map_or(&[], |assets| assets.atlases.as_slice());
    // `H`/`--only-layer` diagnostics disable the HUD: do not build a UI overlay
    // in that case (otherwise layer-only captures are polluted by bright HUD
    // text/sprites even though show_hud is false).
    let hud_frame = if app.show_hud {
        themed
            .as_ref()
            .map(|themed| build_ui_frame(&app, themed, args.width as f32, args.height as f32))
    } else {
        None
    };
    let overlay = match (themed.as_mut(), hud_frame.as_ref()) {
        (Some(themed), Some(frame)) => Some(render::UiOverlay {
            assets: &themed.ui,
            frame,
            fonts: &mut themed.fonts,
        }),
        _ => None,
    };
    let image = if args.ui_only {
        if overlay.is_none() {
            return Err(
                "--ui-only requires the themed UI atlas and fonts (not --simple-hud)".to_owned(),
            );
        }
        render::render_ui_only(args.width, args.height, 1, overlay)
    } else {
        render::render_scene_with_ui(
            &app.scene,
            &app.camera,
            args.width,
            args.height,
            2,
            atlases,
            overlay,
        )
    };
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    image
        .write_png(path)
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    let bytes = std::fs::metadata(path)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let ImageStats {
        width,
        height,
        non_background,
        distinct_colors,
        green,
        red,
        bright,
        mean_luma,
    } = image.stats();

    println!("screenshot: {}", path.display());
    if args.ui_only {
        println!("  mode:   UI-only alpha overlay (transparent background, HUD A/B)");
    }
    let render_note = if args.ui_only {
        "PNG, UI-only alpha, 1x"
    } else {
        "PNG, 2x supersampled"
    };
    println!("  image:  {width}x{height}, {bytes} bytes ({render_note})");
    println!(
        "  world:  {} | headless software renderer | sim {:.2}s / tick {} | pop {}",
        app.label,
        app.simulated_time(),
        app.world_tick(),
        app.hud.population,
    );
    println!(
        "  scene:  {} primitives | non-background {:.1}% | colors {} | green {} | red {} | bright {} | luma {:.1}",
        app.scene.len(),
        non_background as f64 / f64::from(width * height) * 100.0,
        distinct_colors,
        green,
        red,
        bright,
        mean_luma,
    );
    if let Some(reference_path) = &args.compare_ref {
        let reference = load_reference(reference_path)?;
        let composed = side_by_side(&image, &reference, 8);
        let compare_path = comparison_path(path);
        composed
            .write_png(&compare_path)
            .map_err(|error| format!("could not write {}: {error}", compare_path.display()))?;
        println!(
            "  compare: {} (left = RUSTibites, right = game reference {})",
            compare_path.display(),
            reference_path.display(),
        );
    }
    println!(
        "  camera: center ({:.1}, {:.1}) | zoom {:.3} px/u | fit {}",
        app.camera.center.x,
        app.camera.center.y,
        app.camera.zoom,
        match args.fit {
            FitMode::Bibites => "bibites",
            FitMode::World => "world",
        },
    );
    Ok(())
}
