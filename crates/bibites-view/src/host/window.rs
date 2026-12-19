//! Interactive macroquad window loop, UI frame caching, input routing and overlays.

use super::button_guard::ButtonGuard;
use super::*;

// ---------------------------------------------------------------------------
// Window mode
// ---------------------------------------------------------------------------

/// Loaded themed UI (atlas + fonts + optional runtime exact-layout data) used
/// by both the macroquad window and the headless screenshot backend.
pub(super) struct ThemedUi {
    pub(super) ui: ui::UiAssets,
    pub(super) fonts: ui::FontSet,
    /// Committed game runtime UI hierarchy (exact layout), when available.
    pub(super) runtime: Option<ui_runtime::RuntimeUi>,
}

/// Loads the game-asset UI atlas + fonts when available and enabled.
pub(super) fn load_themed_ui(args: &Args) -> Option<ThemedUi> {
    if args.simple_hud {
        eprintln!("ui: simple HUD requested (--simple-hud)");
        return None;
    }
    let t0 = std::time::Instant::now();
    match ui::UiAssets::discover() {
        Ok(Some(mut atlas)) => {
            eprintln!("timing: ui assets discovered {:?}", t0.elapsed());
            match ui::FontSet::load(&atlas) {
                Ok(mut fonts) => {
                    let text_mode = match args.ui_text.as_deref() {
                        Some("ttf") => ui::TextMode::Ttf,
                        Some("sdf") => ui::TextMode::Sdf,
                        _ => ui::TextMode::Auto,
                    };
                    fonts.set_text_mode(text_mode);
                    eprintln!(
                        "ui: {} textures, fonts loaded (text {text_mode:?}, sdf {})",
                        atlas.texture_count(),
                        fonts.using_sdf(),
                    );
                    eprintln!("timing: fonts {:?}", t0.elapsed());
                    let native = {
                        let from_atlas = atlas.resolve(NATIVE_ATLAS);
                        if from_atlas.is_file() {
                            from_atlas
                        } else {
                            ui::resolve_repo_path(NATIVE_ATLAS)
                        }
                    };
                    let use_runtime = args.runtime_ui || native.is_file();
                    let runtime = if use_runtime {
                        let (mut runtime, loaded) = if native.is_file() {
                            match ui_runtime::RuntimeUi::load_native(&native) {
                                Ok(runtime) => (runtime, true),
                                Err(error) => {
                                    eprintln!("ui: native runtime atlas failed ({error})");
                                    return None;
                                }
                            }
                        } else {
                            match ui_runtime::RuntimeUi::discover() {
                                Ok(Some(runtime)) => (runtime, false),
                                Ok(None) => return None,
                                Err(error) => {
                                    eprintln!("ui: runtime atlas failed ({error})");
                                    return None;
                                }
                            }
                        };
                        eprintln!("timing: runtime layout {:?}", t0.elapsed());
                        if loaded {
                            runtime.adopt_native_fixed_sessions();
                            eprintln!(
                                "ui: native runtime atlas {} ({} sessions; menu/HUD composition native)",
                                runtime.source.display(),
                                runtime.extra_sessions.len() + 7
                            );
                        }
                        if loaded {
                            let background = atlas.resolve(
                                "assets/game/reference/functional_ui_native/menu_background/menu_background_title_1920x1080.png",
                            );
                            if background.is_file() {
                                match atlas.add_texture_alias("menu_background", &background) {
                                    Ok(_) => eprintln!("ui: native menu background loaded"),
                                    Err(error) => {
                                        eprintln!("ui: native menu background failed: {error}")
                                    }
                                }
                            }
                            eprintln!("timing: background {:?}", t0.elapsed());
                            match load_native_sprite_manifest(&mut atlas) {
                                Ok(count) => {
                                    eprintln!("ui: native sprite manifest {count} entries resolved")
                                }
                                Err(error) => eprintln!("ui: native sprite manifest: {error}"),
                            }
                        }
                        eprintln!("timing: sprite manifest {:?}", t0.elapsed());
                        Some(runtime)
                    } else {
                        None
                    };
                    if let Some(runtime) = runtime.as_ref() {
                        let stats = runtime.stats();
                        let panels = runtime.core_panels();
                        let inspector_nodes = runtime
                            .inspector_session
                            .as_ref()
                            .map_or(0, |session| session.node_count);
                        eprintln!(
                            "ui: layout {} ({} nodes, {} core panels; capture {} core nodes, {} inspector nodes)",
                            runtime.source.display(),
                            stats.nodes,
                            panels.len(),
                            runtime.session.core_panel_count,
                            inspector_nodes,
                        );
                    }
                    Some(ThemedUi {
                        ui: atlas,
                        fonts,
                        runtime,
                    })
                }
                Err(error) => {
                    eprintln!("warning: UI fonts unusable ({error}); using simple HUD");
                    None
                }
            }
        }
        Ok(None) => None,
        Err(error) => {
            eprintln!("warning: UI atlas unusable ({error}); using simple HUD");
            None
        }
    }
}

/// Builds the themed UI frame for the current app state.
///
/// Runtime exact-layout HUD when the committed dump is loaded (with the curated
/// live inspector panel overlaid); otherwise the curated P0 HUD.
/// Prints each sprite layer's analytic screen-space alpha bbox for the
/// selected (or first live) bibite. Source atlas alpha pixels are mapped
/// UV -> pivot -> flip -> rotation -> size -> anchor -> camera so art bbox
/// mismatches can be compared against game layer captures.
pub(super) fn dump_layer_bboxes(app: &App) {
    let Some(assets) = app.assets.as_ref() else {
        eprintln!("dump-layer-bbox: no game assets loaded");
        return;
    };
    let id = app.selected.or_else(|| {
        app.world
            .bibites
            .iter()
            .find(|(_, record)| !record.is_corpse)
            .map(|(id, _)| id)
    });
    let Some(id) = id else {
        eprintln!("dump-layer-bbox: no live bibite");
        return;
    };
    let Some(record) = app.world.bibites.get(id) else {
        eprintln!("dump-layer-bbox: missing record");
        return;
    };
    eprintln!(
        "dump-layer-bbox bibite {} pos ({:.3}, {:.3}) rot {:.3}",
        id, record.pos.x, record.pos.y, record.rot,
    );
    for (index, sprite) in sprites::bibite_sprites(assets, record, None)
        .iter()
        .enumerate()
    {
        let Some(atlas) = assets.atlases.get(sprite.sprite.atlas as usize) else {
            continue;
        };
        let [rx, ry, rw, rh] = sprite.sprite.rect;
        if rw == 0 || rh == 0 {
            continue;
        }
        let anchor_screen = app.camera.world_to_screen(sprite.anchor);
        let size_screen = sprite.size * app.camera.zoom;
        let angle = -sprite.rotation;
        let (sin, cos) = angle.sin_cos();
        let mut bbox: Option<(f32, f32, f32, f32)> = None;
        for y in 0..rh {
            for x in 0..rw {
                let offset = (((ry + y) * atlas.width + rx + x) * 4) as usize;
                let Some(pixel) = atlas.rgba.get(offset..offset + 4) else {
                    continue;
                };
                if pixel[3] < 16 {
                    continue;
                }
                let mut u = (x as f32 + 0.5) / rw as f32;
                let mut v = (y as f32 + 0.5) / rh as f32;
                if sprite.flip_x {
                    u = 1.0 - u;
                }
                if sprite.flip_y {
                    v = 1.0 - v;
                }
                let local_x = (u - sprite.pivot.x) * size_screen.x;
                let local_y = (v - sprite.pivot.y) * size_screen.y;
                let dx = cos * local_x - sin * local_y;
                let dy = sin * local_x + cos * local_y;
                let sx = anchor_screen.x + dx;
                let sy = anchor_screen.y + dy;
                bbox = Some(match bbox {
                    Some((min_x, min_y, max_x, max_y)) => {
                        (min_x.min(sx), min_y.min(sy), max_x.max(sx), max_y.max(sy))
                    }
                    None => (sx, sy, sx, sy),
                });
            }
        }
        if let Some((min_x, min_y, max_x, max_y)) = bbox {
            eprintln!(
                "  layer {index}: atlas={} rect=[{rx},{ry},{rw},{rh}] pivot=({:.3},{:.3}) flip=({},{}) rot={:.3} size=({:.2},{:.2}) anchor=({:.3},{:.3}) bbox=({:.1},{:.1})-({:.1},{:.1}) px={:.1}x{:.1}",
                atlas.name,
                sprite.pivot.x,
                sprite.pivot.y,
                sprite.flip_x,
                sprite.flip_y,
                sprite.rotation,
                sprite.size.x,
                sprite.size.y,
                sprite.anchor.x,
                sprite.anchor.y,
                min_x,
                min_y,
                max_x,
                max_y,
                max_x - min_x,
                max_y - min_y,
            );
        }
    }
}

pub(super) fn build_ui_frame(app: &App, themed: &ThemedUi, width: f32, height: f32) -> ui::UiFrame {
    match &themed.runtime {
        Some(runtime) => {
            let use_runtime_inspector = runtime.uses_inspector_session(app);
            // `UserControl.Update`: H deactivates the whole `MainUI` canvas, so nothing is drawn
            // or clickable (the confirmation popups are not part of it).
            let mut frame = if app.show_hud {
                runtime.build_frame_with_fonts(app, &themed.ui, themed.fonts.sdf(), width, height)
            } else {
                ui::UiFrame::new(ui::UiFrame::scaler(width, height))
            };
            if app.show_hud {
                if !use_runtime_inspector {
                    // The expanded Stats panel comes from the runtime inspector
                    // session; other tabs still use the live curated panel.
                    hud::draw_selection_panel(&mut frame, app, &themed.ui, width, height);
                }
                hud::draw_extra_panels(
                    &mut frame,
                    app,
                    &themed.ui,
                    themed.fonts.sdf(),
                    width,
                    height,
                    true,
                );
            }
            // The scenario saver (a form over the whole screen); the overwrite question goes over it.
            runtime.emit_scenario_saver(
                &mut frame,
                app,
                &themed.ui,
                themed.fonts.sdf(),
                width,
                height,
            );
            // The confirmation popup (game wording and look) goes over everything.
            runtime.emit_confirm_dialog(
                &mut frame,
                app,
                &themed.ui,
                themed.fonts.sdf(),
                width,
                height,
            );
            error_popup::emit_world(
                &mut frame,
                app,
                &themed.ui,
                themed.fonts.sdf(),
                width,
                height,
            );
            // The Zones tab's Preview panel hangs left of the dynamic panel.
            zone_preview::emit(
                &mut frame,
                app,
                &themed.ui,
                themed.fonts.sdf(),
                width,
                height,
            );
            // An open dropdown list hangs over the panels (its blocker covers the screen).
            if let Some(open) = app.dropdown_open.as_ref() {
                dropdown::emit(
                    &mut frame,
                    &themed.ui,
                    themed.fonts.sdf(),
                    open,
                    Vec2::new(width, height),
                    app.cursor,
                );
            }
            // The tooltip canvas is on top of all of it.
            tooltip::emit(
                &mut frame,
                app,
                &themed.ui,
                themed.fonts.sdf(),
                width,
                height,
            );
            frame
        }
        None => hud::build(app, &themed.ui, width, height),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct UiFrameCacheKey {
    width: u32,
    height: u32,
    /// SPEC-045 D1: `ui_scale_settings()` (automatic detection, resolution factor, UI scale).
    scale: (bool, u32, u32),
    cursor_x: u32,
    cursor_y: u32,
    time_text: String,
    hud_text: u64,
    speed: u32,
    flags: u32,
    seed: u64,
}

pub(super) struct CachedUiFrame {
    key: UiFrameCacheKey,
    frame: Arc<ui::UiFrame>,
}

/// Key the themed base HUD by the text and controls it actually shows. Panels,
/// pointer interaction and hover tooltips use the ordinary per-frame builder.
pub(super) fn ui_frame_cache_key(
    app: &App,
    themed: &ThemedUi,
    width: f32,
    height: f32,
    input: FrameInput,
) -> Option<UiFrameCacheKey> {
    let idle_world_hud = themed.runtime.is_some()
        && app.panels.top().is_none()
        && !app.inspector_visible()
        && app.selection.is_none()
        && app.selected.is_none()
        && app.selected_egg.is_none()
        && app.selected_tool.is_none()
        && app.selected_zone.is_none()
        && !app.selected_autopan
        && app.expanded_brain.is_none()
        && app.dropdown_open.is_none()
        && app.dropdown.is_none()
        && app.scenario_saver.is_none()
        && app.save_dialog.is_none()
        && app.save_panel.is_none()
        && app.confirm_dialog.is_none()
        && app.error_popups.is_empty()
        && !app.zone_preview_open
        && !app.tool_panel_open
        && !app.lineage_gate_popup
        && app.challenge.is_none()
        && !app.challenge_end_shown
        && app.achievements.popup.is_none()
        && app.placer.is_none()
        && app.toolbar.iter().all(|panel| !panel.open)
        && app.tool == ui::ToolKind::Inspect
        && app.interaction.active.is_none()
        && !input.primary_down
        && !input.primary_pressed
        && !input.primary_released
        && input.wheel == 0.0
        && app.tooltip.shown().is_none();
    if !idle_world_hud {
        return None;
    }

    let mut hud = std::collections::hash_map::DefaultHasher::new();
    app.hud.population.hash(&mut hud);
    app.hud.corpses.hash(&mut hud);
    app.hud.eggs.hash(&mut hud);
    app.hud.species.hash(&mut hud);
    app.hud.generation_mean.to_bits().hash(&mut hud);
    app.hud.age_mean_hours.to_bits().hash(&mut hud);
    app.hud.plant_pellets.hash(&mut hud);
    app.hud.meat_pellets.hash(&mut hud);
    app.hud.plant_biomass.to_bits().hash(&mut hud);
    app.hud.meat_biomass.to_bits().hash(&mut hud);
    for entry in &app.hud.species_legend {
        entry.id.hash(&mut hud);
        entry.name.hash(&mut hud);
        entry.count.hash(&mut hud);
        entry.color.hash(&mut hud);
    }

    let mut flags = 0_u32;
    for (index, enabled) in [
        app.show_hud,
        app.paused,
        app.scene_options.zones,
        app.scene_options.pellets,
        app.scene_options.pheromones,
        app.scene_options.grid,
        app.scene_options.fov,
        app.scene_options.targets,
        app.show_ruler,
        app.show_status_bars,
        app.show_targets,
        app.show_brain_differences,
    ]
    .into_iter()
    .enumerate()
    {
        flags |= u32::from(enabled) << index;
    }
    Some(UiFrameCacheKey {
        width: width.to_bits(),
        height: height.to_bits(),
        scale: {
            let (automatic, resolution, scale) = ui::ui_scale_settings();
            (automatic, resolution.to_bits(), scale.to_bits())
        },
        cursor_x: app.cursor.x.to_bits(),
        cursor_y: app.cursor.y.to_bits(),
        time_text: time_keeper::time_panel_text(app.simulated_time(), &app.time_keeper),
        hud_text: hud.finish(),
        speed: app.speed.to_bits(),
        flags,
        seed: app.seed,
    })
}

pub(super) fn ui_frame_cacheable_at_pointer(frame: &ui::UiFrame, cursor: Vec2) -> bool {
    !frame.over(cursor) && !frame.tips.iter().any(|tip| tip.contains(cursor))
}

pub(super) fn build_or_reuse_ui_frame(
    cache: &mut Option<CachedUiFrame>,
    app: &App,
    themed: &ThemedUi,
    width: f32,
    height: f32,
    input: FrameInput,
) -> Arc<ui::UiFrame> {
    let Some(key) = ui_frame_cache_key(app, themed, width, height, input) else {
        *cache = None;
        return Arc::new(build_ui_frame(app, themed, width, height));
    };
    if let Some(cached) = cache.as_ref()
        && cached.key == key
        && ui_frame_cacheable_at_pointer(&cached.frame, app.cursor)
    {
        return Arc::clone(&cached.frame);
    }

    let frame = Arc::new(build_ui_frame(app, themed, width, height));
    if ui_frame_cacheable_at_pointer(&frame, app.cursor) {
        *cache = Some(CachedUiFrame {
            key,
            frame: Arc::clone(&frame),
        });
    } else {
        *cache = None;
    }
    frame
}

/// The Bibite Editor alone (the title menu has no world HUD): its screen and its tooltips.
pub(super) fn build_editor_frame(
    app: &App,
    themed: &ThemedUi,
    width: f32,
    height: f32,
) -> ui::UiFrame {
    let mut frame = ui::UiFrame::new(ui::UiFrame::scaler(width, height));
    template_editor_ui::draw(
        &mut frame,
        app,
        &themed.ui,
        themed.fonts.sdf(),
        width,
        height,
    );
    // An open dropdown list (the node panel's Activation Function) hangs over the editor.
    if let Some(open) = app.dropdown_open.as_ref() {
        dropdown::emit(
            &mut frame,
            &themed.ui,
            themed.fonts.sdf(),
            open,
            Vec2::new(width, height),
            app.cursor,
        );
    }
    tooltip::emit(
        &mut frame,
        app,
        &themed.ui,
        themed.fonts.sdf(),
        width,
        height,
    );
    frame
}

/// A frame of the Bibite Editor opened from the title menu's Library: the pointer and the keyboard are its (the menu waits behind
/// it), through the same routing as the world's panels.
pub(super) fn host_editor_frame(app: &mut App, themed: &ThemedUi) {
    let (width, height) = (screen_width(), screen_height());
    app.set_viewport(width, height);
    let raw_input = gather_input();
    let frame = build_editor_frame(app, themed, width, height);
    let input = route_ui_frame(app, &frame, raw_input, None, width, height);
    while let Some(character) = get_char_pressed() {
        if !character.is_control() {
            app.typed.push(character);
        }
    }
    if input.paste_tag {
        app.clipboard_in = miniquad::window::clipboard_get();
    }
    app.handle_input(&input);
    if let Some(text) = app.clipboard_out.take() {
        miniquad::window::clipboard_set(&text);
    }
}

/// The largest the menus are rendered at: they are painted in software, and a 4K window should not
/// make every hover repaint eight million pixels.
pub(super) const MENU_MAX_PIXELS: (f32, f32) = (2560.0, 1440.0);

/// The pixel size the menus are rendered at for a window of `width` x `height` logical pixels on a
/// display scaled by `dpi`: the window's own pixels, so their text is not stretched (a menu drawn at
/// the launch size and stretched to a maximised or fullscreen window is soft all over), capped at
/// [`MENU_MAX_PIXELS`]. `None` while the window is too small to draw in (minimised).
pub(super) fn menu_pixels_for(width: f32, height: f32, dpi: f32) -> Option<(u32, u32)> {
    let (mut w, mut h) = (width * dpi, height * dpi);
    if !(w >= 160.0 && h >= 90.0) {
        return None;
    }
    let shrink = (MENU_MAX_PIXELS.0 / w).min(MENU_MAX_PIXELS.1 / h).min(1.0);
    w *= shrink;
    h *= shrink;
    Some((w.round() as u32, h.round() as u32))
}

/// Software-renders the current menu screen and uploads it as a GPU texture.
/// The window path intentionally reuses the deterministic software text/UI
/// rasteriser so menu screenshots and the window show the same pixels.
pub(super) fn build_menu_texture(
    menu: &mut menu::MenuState,
    themed: &mut ThemedUi,
    args: &Args,
    assets: Option<&GameAssets>,
    previews: &preview::PreviewCache,
) -> Option<(Texture2D, Vec<tooltip::TipRect>)> {
    menu.refresh_library_picture(
        assets,
        previews,
        ui::UiFrame::scaler(args.width as f32, args.height as f32),
    );
    let frame = menu.build_frame(
        &themed.ui,
        &mut themed.fonts,
        args.width as f32,
        args.height as f32,
        themed.runtime.as_ref(),
    );
    let tips = frame.tips.clone();
    let overlay = menu::menu_overlay(&themed.ui, &frame, &mut themed.fonts);
    let image = render::render_ui_only(args.width, args.height, 1, Some(overlay));
    Some((
        Texture2D::from_rgba8(image.width as u16, image.height as u16, &image.rgba),
        tips,
    ))
}

/// The title menu's tooltip (`TooltipTrigger`): `tips` are in the menu's own pixel space (the size of
/// `args`), the pointer and the box in screen pixels; the box is drawn over the menu texture.
pub(super) fn draw_menu_tooltip(
    state: &mut tooltip::State,
    tips: &[tooltip::TipRect],
    themed: &ThemedUi,
    gpu: &ui::UiGpu,
    args: &Args,
) {
    let (mouse_x, mouse_y) = mouse_position();
    let screen = Vec2::new(screen_width(), screen_height());
    let point = Vec2::new(
        mouse_x * args.width as f32 / screen.x,
        mouse_y * args.height as f32 / screen.y,
    );
    let target = tips
        .iter()
        .rev()
        .find(|rect| rect.contains(point))
        .and_then(|rect| rect.tip.ui.then_some(tooltip::Target::Control(rect.tip)));
    state.update(target, get_frame_time());
    if let Some((tooltip::Target::Control(tip), alpha)) = state.shown() {
        let mut frame = ui::UiFrame::new(ui::UiFrame::scaler(screen.x, screen.y));
        tooltip::draw(
            &mut frame,
            &themed.ui,
            &tooltip::control_body(&tip),
            alpha,
            Vec2::new(mouse_x, mouse_y),
            screen,
            &tooltip::measurer(themed.fonts.sdf()),
        );
        ui::draw_frame_macroquad(&frame, gpu);
    }
}

pub(super) fn run_window(
    loaded: LoadedWorld,
    args: Args,
    assets: Option<GameAssets>,
    themed: Option<ThemedUi>,
    mut menu: Option<menu::MenuState>,
) {
    let mut conf = Conf {
        window_title: if menu.is_some() {
            "RUSTibites".to_owned()
        } else {
            format!("RUSTibites viewer - {}", loaded.label)
        },
        window_width: args.width as i32,
        window_height: args.height as i32,
        high_dpi: true,
        ..Default::default()
    };
    if let Some(icon) = load_window_icon() {
        conf.icon = Some(icon);
    }

    macroquad::Window::from_config(conf, async move {
        let mut themed = themed;
        // The menus are painted at `args` size: it follows the window's pixels (below).
        let mut args = args;
        let mut app = App::new(loaded, Vec2::new(screen_width(), screen_height()), assets);
        eprintln!("{}", threads_line(&app.world));
        start_sim_thread_if_asked(&mut app, &args, themed.as_ref());
        eprintln!(
            "{}",
            build_line(cfg!(debug_assertions), app.overlap_ticks, app.sim.is_some())
        );
        use_game_storage(&mut app);
        app.source_scenario = args.input.clone().filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        });
        apply_user_settings(&mut app, &load_user_settings());
        apply_stored_toggles(&mut app);
        apply_view_options(&mut app, &args);
        apply_game_camera(&mut app, &args, screen_height());
        if let Some(ortho) = args.ortho_size {
            app.set_ortho_size(ortho, screen_height());
        }
        // The scene options of the screenshot path that make sense in a window too (the real-window captures compare with the headless ones).
        if args.select_first {
            app.select_first();
        }
        if args.follow_first
            && app.select_first()
            && let Some(id) = app.selected
        {
            app.select_bibite(id);
        }
        if args.show_targets {
            app.show_targets = true;
        }
        if let Some(tab) = args.tab {
            app.inspector_tab = tab;
            app.inspector_open = true;
        }
        if args.center_on_selected {
            app.center_on_selected();
        }
        apply_lineage_flags(&mut app, &args);
        // `--click` in the window: the scripted presses of the headless path, applied a few frames in (the window may still change size at
        // start: a fullscreen setting switches it to the monitor's, and the UI is laid out for the size the click lands on); the real-window
        // captures of `tools/window_capture.ps1` then show a panel in the state those clicks leave it in. Points are window pixels.
        let mut scripted_clicks: Vec<Vec2> = if menu.is_none() {
            args.click
                .into_iter()
                .chain(args.extra_clicks.iter().copied())
                .collect()
        } else {
            Vec::new()
        };
        let mut world_frames = 0usize;
        let self_shot = self_shot_request();
        let textures = render::upload_atlases(app.assets.as_ref());
        let hue_material = if args.gpu_hue_shader
            && machine_calibration::calibrator()
                .graphics()
                .is_none_or(|graphics| graphics.prefers_gpu_shader())
        {
            let skin_params = app
                .assets
                .as_ref()
                .map_or_else(skin::SkinParams::default, |assets| {
                    skin::SkinParams::from(&assets.parameters)
                });
            match render::GpuHueMaterial::load(skin_params) {
                Ok(material) => {
                    eprintln!("renderer: GPU hue-match shader enabled");
                    Some(material)
                }
                Err(error) => {
                    eprintln!(
                        "warning: {error}; the window recolours the bibites' sprites on the processor instead (the same colours, slower with many \
                         bibites; --screenshot is not affected)"
                    );
                    None
                }
            }
        } else {
            eprintln!(
                "renderer: GPU hue-match shader off (--no-gpu-hue-shader, or the calibration found the processor's way faster here): the bibites' sprites are recoloured on the processor (the same colours)"
            );
            None
        };
        // The zones' fill on the GPU (the software fallback is the picture a quarter of the window's size).
        let zone_material = match render::GpuZoneMaterial::load() {
            Ok(material) => Some(material),
            Err(error) => {
                eprintln!(
                    "warning: {error}; the zones are drawn by the software rasteriser at a quarter of the resolution"
                );
                None
            }
        };
        let gpu_ui = themed.as_ref().and_then(|themed| {
            match ui::upload_macroquad(&themed.ui, themed.fonts.sdf_handle()) {
                Ok(gpu) => Some(gpu),
                Err(error) => {
                    eprintln!("warning: UI upload failed ({error}); using simple HUD");
                    None
                }
            }
        });
        eprintln!(
            "renderer: {} ({} atlas textures)",
            if app.assets.is_some() {
                "game sprites"
            } else {
                "procedural fallback"
            },
            textures.len(),
        );
        let mut menu_texture: Option<Texture2D> = None;
        // The tooltips of the title menu's controls and their hover timer.
        let mut menu_tips: Vec<tooltip::TipRect> = Vec::new();
        let mut menu_tooltip = tooltip::State::default();
        let mut menu_dirty = true;
        let mut loading_waited = false;
        type WorldLoadRx = std::sync::mpsc::Receiver<
            Result<(LoadedWorld, Option<challenge_run::ChallengeSetup>), String>,
        >;
        // The world the Loading screen is waiting for: it is read on a thread of its own so that the window keeps answering.
        let mut world_loader: Option<WorldLoadRx> = None;
        let mut capture_window = false;
        // The title screen's animated background (the game's looping `showOff.webm`).
        let mut menu_video: Option<menu_video::MenuVideo> = None;
        let mut video_texture: Option<Texture2D> = None;
        let mut video_seen = 0_u64;
        let mut video_tried = false;
        // Whether the title screen's video was stopped for the calibration test (it starts again when the test is over).
        let mut video_paused_for_test = false;
        // In-game Settings / Library / Achievements / Tools / Credits panels replay the
        // title-menu screens (live data) over the dimmed world.
        let mut overlay_menu: Option<menu::MenuState> = None;
        let mut overlay_texture: Option<Texture2D> = None;
        let mut overlay_dirty = true;
        let mut frame_log = FrameLog::from_env();
        let mut ui_frame_cache: Option<CachedUiFrame> = None;
        let mut pool_switches_logged = 0_u32;
        // What the Calibration page said when it was last painted (it is painted again when this changes).
        let mut calibration_line = String::new();
        // The window opens as the stored `Fullscreen` setting says (the game's default is fullscreen; `Screen.fullScreen = val` at start-up).
        if load_user_settings().flag("Fullscreen") {
            miniquad::window::set_fullscreen(true);
        }
        let mut frame_clock = crate::pacing::FrameClock::default();
        loop {
            // SPEC-051: every iteration (menus too) is timed on the monotonic clock, not on macroquad's wall-clock difference.
            let lap_dt = frame_clock.lap() as f32;
            // The text keys' presses of this frame, with the system's auto-repeat.
            key_repeat::begin_frame();
            // The ticks of the last frame ran beside its drawing (`tick_overlap`): the world is home before anything reads it.
            app.join_overlapped_ticks();
            log_pool_switches(&mut app.world, &mut pool_switches_logged);
            app.begin_frame();
            handle_dropped_files(
                macroquad::input::get_dropped_files(),
                &mut app,
                &mut menu,
                &mut overlay_menu,
                &mut menu_dirty,
                &mut overlay_dirty,
            );
            // The machine's calibration (Settings > Calibration): a new result, or the check box, reaches the world that is open, and the test of the graphics
            // follows the processor's part of the test.
            let world_running = menu.is_none() && !app.paused;
            calibration_frame(
                &mut app,
                &args,
                world_running,
                &textures,
                hue_material.as_ref(),
                zone_material.as_ref(),
            );
            // The title screen's background video is decoded by a process of its own: it stops while the test runs (the cores it takes would be measured) and starts again after.
            if machine_calibration::calibrator().running() {
                if menu_video.take().is_some() {
                    video_paused_for_test = true;
                    video_texture = None;
                }
            } else if std::mem::take(&mut video_paused_for_test) {
                video_tried = false;
            }
            // The Fullscreen setting (Settings screens, title menu or world): `Screen.fullScreen = val`.
            if let Some(on) = user_settings::take_fullscreen_change() {
                miniquad::window::set_fullscreen(on);
            }
            // A maximised, fullscreen or scaled window gets menus painted at its own size.
            if let Some((width, height)) = menu_pixels_for(
                screen_width(),
                screen_height(),
                miniquad::window::dpi_scale(),
            ) && (width, height) != (args.width, args.height)
            {
                args.width = width;
                args.height = height;
                menu_dirty = true;
                overlay_dirty = true;
            }
            if menu.is_none() && (menu_video.is_some() || video_tried) {
                // In a world: the decoder stops, the next visit to the title restarts it.
                menu_video = None;
                video_texture = None;
                video_seen = 0;
                video_tried = false;
            }
            if let Some(state) = menu.as_mut() {
                use menu::MenuView;
                if !video_tried && themed.is_some() && !state.overlay() {
                    video_tried = true;
                    menu_video = menu_video::MenuVideo::start(args.width, args.height);
                }
                if let Some(video) = menu_video.as_mut() {
                    if !video.alive() {
                        menu_video = None;
                        video_texture = None;
                        state.set_video_background(false);
                        menu_dirty = true;
                    } else if let Some((counter, frame)) = video.poll(video_seen) {
                        let (width, height) = video.size();
                        match video_texture.as_ref() {
                            Some(texture) => texture.update_from_bytes(width, height, &frame),
                            None => {
                                let texture =
                                    Texture2D::from_rgba8(width as u16, height as u16, &frame);
                                texture.set_filter(FilterMode::Linear);
                                video_texture = Some(texture);
                            }
                        }
                        video_seen = counter;
                        if !state.video_background() {
                            // The first frame arrived: the screens drop their static background.
                            state.set_video_background(true);
                            menu_dirty = true;
                        }
                    }
                }
                // What the background check of the Load list's saves has found (the popups of the unreadable ones).
                if state.poll_background() {
                    menu_dirty = true;
                }
                // The world is read on a thread of its own: a big save takes seconds (7,800 bibites: 4 s) to minutes (the autosaves of a run that
                // had grown to 200,000), and a window that does not take its messages for five seconds is "not responding". The Loading screen
                // goes on being drawn, and the window answers, until the thread has the world.
                if world_loader.is_some() && state.view() != MenuView::Loading {
                    // The player left the Loading screen: the world, when it comes, is not wanted.
                    world_loader = None;
                }
                let mut loading = None;
                if state.view() == MenuView::Loading && loading_waited {
                    if world_loader.is_none() {
                        let path = state.pending().map(Path::to_path_buf).unwrap_or_default();
                        // `StartChallenge`: the scenario with the champion's row in it, and the challenge to run on it.
                        let challenge = state.pending_challenge().cloned();
                        let (seed, bibites, threads) = (args.seed, args.bibites, args.threads);
                        let (sender, receiver) = std::sync::mpsc::channel();
                        let spawned = std::thread::Builder::new()
                            .name("world-loader".to_owned())
                            .spawn(move || {
                                let started = std::time::Instant::now();
                                let loaded = match challenge {
                                    Some(start) => {
                                        LoadedWorld::load_challenge_start(&start, seed, threads)
                                    }
                                    None => LoadedWorld::load(Some(&path), seed, bibites, threads)
                                        .map(|loaded| (loaded, None)),
                                };
                                eprintln!(
                                    "load: {} took {:.1} s",
                                    path.display(),
                                    started.elapsed().as_secs_f32()
                                );
                                let _ = sender.send(loaded);
                            });
                        match spawned {
                            Ok(_) => world_loader = Some(receiver),
                            Err(error) => {
                                loading = Some(Err(format!(
                                    "could not start a thread to load the world: {error}"
                                )))
                            }
                        }
                    }
                    if let Some(receiver) = world_loader.as_ref() {
                        match receiver.try_recv() {
                            Ok(result) => {
                                world_loader = None;
                                loading = Some(result);
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => {}
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                world_loader = None;
                                loading =
                                    Some(Err("the loading thread stopped before it had the world"
                                        .to_owned()));
                            }
                        }
                    }
                }
                if let Some(loading) = loading {
                    let path = state.pending().map(Path::to_path_buf).unwrap_or_default();
                    match loading {
                        Ok((mut loaded, challenge_setup)) => {
                            let opening = std::time::Instant::now();
                            if let Some(template) = state.pending_template() {
                                let template_path = template.to_string_lossy().to_string();
                                if let Err(error) = loaded.world.spawn_bibite_by_template_path(
                                    &template_path,
                                    bibites_core::settings::GrowthAtSpawn::Adult,
                                    bibites_core::settings::Tagging::NoTagging,
                                    "",
                                    Vec2::ZERO,
                                ) {
                                    eprintln!("library template spawn failed: {error}");
                                }
                            }
                            let app_assets = app.assets.take();
                            let menu_settings = state.settings();
                            let menu_scene = state.scene_options();
                            let menu_hud = state.show_hud();
                            let user_settings = state.user_settings().clone();
                            let loaded_save = state.pending_is_save();
                            app = App::new(
                                loaded,
                                Vec2::new(screen_width(), screen_height()),
                                app_assets,
                            );
                            start_sim_thread_if_asked(&mut app, &args, themed.as_ref());
                            use_game_storage(&mut app);
                            app.source_scenario = Some(path.clone());
                            // `ChallengeManager.Start`: the run of the challenge (a scenario that is only started as one has none).
                            if let Some(setup) = challenge_setup {
                                app.begin_challenge(setup);
                            }
                            apply_view_options(&mut app, &args);
                            apply_game_camera(&mut app, &args, screen_height());
                            if let Some(ortho) = args.ortho_size {
                                app.set_ortho_size(ortho, screen_height());
                            }
                            // Apply the title-menu options to the newly opened world.
                            app.scene_options = menu_scene;
                            app.show_hud = menu_hud;
                            let _ = menu_settings;
                            apply_user_settings(&mut app, &user_settings);
                            // `SimulationManager.Start`: a loaded game (not a new scenario) starts paused with *Pause After Load*.
                            if loaded_save && user_settings.flag("Pause After Load") {
                                app.paused = true;
                            }
                            eprintln!(
                                "load: the world is open after {:.1} s more on the window's own thread",
                                opening.elapsed().as_secs_f32()
                            );
                            menu = None;
                            menu_texture = None;
                            continue;
                        }
                        Err(error) => {
                            state.fail(format!("Could not load {}: {error}", path.display()));
                            menu_dirty = true;
                            menu_texture = None;
                            loading_waited = false;
                        }
                    }
                }
                // The Bibite Editor opened from the Library is over the title menu's panels: the window's pointer and keyboard are
                // its until it closes (the menu waits behind it), and the Library behind it fills its lists again.
                let hosted = app.bibite_editor.is_some() && themed.is_some() && gpu_ui.is_some();
                if hosted && let Some(themed) = themed.as_ref() {
                    host_editor_frame(&mut app, themed);
                }
                if let Some(saved) = app.library_refill.take() {
                    state.refill_library(saved.as_deref());
                    menu_dirty = true;
                }
                let live = !hosted;
                let mut action = menu::MenuAction::None;
                if live && state.color_picker_open() {
                    let mut picker = menu_text::ColorPickerTarget {
                        state,
                        changed: false,
                    };
                    menu_text::apply_edits(&mut picker, &key_repeat::frame_edits(), false);
                    if picker.changed {
                        menu_dirty = true;
                    }
                }
                if live && is_key_pressed(KeyCode::Up) {
                    if state.is_native_view() {
                        state.native_move(-1);
                    } else {
                        state.move_selection(-1);
                    }
                    menu_dirty = true;
                }
                if live && is_key_pressed(KeyCode::Down) {
                    if state.is_native_view() {
                        state.native_move(1);
                    } else {
                        state.move_selection(1);
                    }
                    menu_dirty = true;
                }
                if live && is_key_pressed(KeyCode::Escape) {
                    if state.view() == MenuView::Main {
                        miniquad::window::request_quit();
                        break;
                    }
                    state.back();
                    menu_dirty = true;
                }
                if live && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)) {
                    action = if state.is_native_view() {
                        state.native_enter()
                    } else {
                        state.activate()
                    };
                    menu_dirty = true;
                }
                if live
                    && matches!(
                        state.view(),
                        menu::MenuView::NewGame
                            | menu::MenuView::LoadGame
                            | menu::MenuView::Settings
                            | menu::MenuView::Library
                            | menu::MenuView::Tools
                            | menu::MenuView::Credits
                            | menu::MenuView::ScenarioEditor
                    )
                {
                    let wheel = wheel_notches();
                    if wheel != 0.0 {
                        state.scroll_list(-wheel.signum() * state.wheel_step());
                        menu_dirty = true;
                    }
                    let before = state.list_scroll();
                    state.spring(get_frame_time());
                    if state.list_scroll() != before {
                        menu_dirty = true;
                    }
                }
                // An open dropdown list lights the row under the pointer.
                {
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    if state.set_cursor(point) {
                        menu_dirty = true;
                    }
                }
                if is_mouse_button_pressed(MouseButton::Left) {
                    // A press while a slider is still held: its release happened outside the window (SPEC-012, D2).
                    state.release_stale_sliders();
                }
                if input_log() && is_mouse_button_pressed(MouseButton::Left) {
                    let (mouse_x, mouse_y) = mouse_position();
                    eprintln!(
                        "press: view {:?}, live {live}, mouse ({mouse_x:.1}, {mouse_y:.1}) of {:.1} x {:.1}, menu picture {} x {}",
                        state.view(),
                        screen_width(),
                        screen_height(),
                        args.width,
                        args.height
                    );
                }
                if live
                    && is_mouse_button_pressed(MouseButton::Left)
                    && !matches!(state.view(), menu::MenuView::Main | menu::MenuView::Loading)
                    && let Some(themed) = themed.as_mut()
                {
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    state.ctrl_down =
                        is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
                    state.shift_down =
                        is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
                    if let Some(result) = state.click_native(
                        &themed.ui,
                        &mut themed.fonts,
                        args.width as f32,
                        args.height as f32,
                        themed.runtime.as_ref(),
                        point,
                    ) {
                        action = result;
                    }
                    menu_dirty = true;
                } else if live && is_mouse_button_pressed(MouseButton::Left) {
                    let (mouse_x, mouse_y) = mouse_position();
                    // The title menu's picture is painted at `args` (the window's physical pixels, capped), then stretched to the window: the
                    // click is tested in the picture's own space, like every other menu screen (testing it in logical window pixels against
                    // buttons laid out for the window's size went wrong whenever the two layouts differed: a UI scale, a resolution setting, a
                    // display scaling or a resize left the buttons where they were not drawn).
                    let point = menu::picture_point(
                        Vec2::new(mouse_x, mouse_y),
                        Vec2::new(screen_width(), screen_height()),
                        Vec2::new(args.width as f32, args.height as f32),
                    );
                    let row = state.hit_row(
                        point.x,
                        point.y,
                        args.width as f32,
                        args.height as f32,
                        themed.as_ref().and_then(|themed| themed.runtime.as_ref()),
                    );
                    if input_log() {
                        // `RUSTIBITES_INPUT_LOG=1`: what the window thinks the pointer and the screen are at a click on the title screen
                        // (a tester's buttons did not react in fullscreen on a 2560 x 1440 monitor).
                        let (framebuffer_w, framebuffer_h) = miniquad::window::screen_size();
                        eprintln!(
                            "click: mouse ({mouse_x:.1}, {mouse_y:.1}) of screen {:.1} x {:.1} (framebuffer {framebuffer_w} x {framebuffer_h}, dpi scale {:.3}), menu picture {} x {}, row {row:?}, button rects {:?}",
                            screen_width(),
                            screen_height(),
                            miniquad::window::dpi_scale(),
                            args.width,
                            args.height,
                            themed
                                .as_ref()
                                .and_then(|themed| themed.runtime.as_ref())
                                .map(|runtime| runtime
                                    .menu_button_rects(args.width as f32, args.height as f32))
                        );
                    }
                    if let Some(row) = row {
                        state.select(row);
                        action = state.activate();
                        menu_dirty = true;
                    }
                }
                if live && state.slider_dragging() {
                    // A slider of the Settings pages or of the TPS panel follows the held mouse, wherever it goes.
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    if is_mouse_button_down(MouseButton::Left) && state.slider_drag_move(point) {
                        menu_dirty = true;
                    }
                    if is_mouse_button_released(MouseButton::Left)
                        || !is_mouse_button_down(MouseButton::Left)
                    {
                        state.slider_release();
                    }
                }
                if live && (state.bar_dragging() || state.list_bar().is_some()) {
                    // A list's scrollbar follows the held mouse.
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    if is_mouse_button_down(MouseButton::Left)
                        && state.bar_drag_move(point, args.width as f32, args.height as f32)
                    {
                        menu_dirty = true;
                    }
                    if is_mouse_button_released(MouseButton::Left) {
                        state.bar_release();
                        menu_dirty = true;
                    }
                }
                if live && state.view() == menu::MenuView::ScenarioEditor {
                    // Sliders follow the held mouse; the save form takes typed text.
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    if is_mouse_button_down(MouseButton::Left)
                        && state.editor_drag(point, args.width as f32, args.height as f32)
                    {
                        menu_dirty = true;
                    }
                    if is_mouse_button_released(MouseButton::Left) {
                        state.editor_release();
                    }
                    if state.editor_typing() {
                        let shift =
                            is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
                        let ctrl =
                            is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
                        // Every typed character and key repeat of the frame, in arrival order (SPEC-040, D2).
                        if menu_repaint::editor_text_frame(
                            state,
                            &key_repeat::frame_edits(),
                            shift,
                            get_frame_time(),
                        ) {
                            menu_dirty = true;
                        }
                        if ctrl && is_key_pressed(KeyCode::V) {
                            if let Some(text) = miniquad::window::clipboard_get() {
                                state.editor_paste(&text);
                                menu_dirty = true;
                            }
                        }
                        if ctrl && is_key_pressed(KeyCode::A) {
                            state.editor_caret_key(
                                Some(value_edit::CaretKey::SelectAll),
                                false,
                                shift,
                            );
                            menu_dirty = true;
                        }
                        if is_key_pressed(KeyCode::Tab) {
                            state.editor_next_field();
                            menu_dirty = true;
                        }
                    }
                }
                if action == menu::MenuAction::Quit {
                    miniquad::window::request_quit();
                    break;
                }
                // The Library's Edit Bibite, Edit and Create New buttons: the Bibite Editor opens over the title menu.
                if let menu::MenuAction::EditTemplate { path, submit } = &action {
                    app.open_editor_from_library(path.as_deref(), *submit);
                }
                // The Calibration page's check box reaches the calibrator at once (the title menu hands its settings to a world only when one opens).
                if state.view() == menu::MenuView::Settings {
                    machine_calibration::calibrator()
                        .set_use(state.user_settings().flag(machine_calibration::LABEL_USE));
                }
                // The Calibration page is painted again when what it says changes by itself (the test's progress, the hardware answering).
                if state.view() == menu::MenuView::Settings
                    && state.settings_tab() == settings_pages::CALIBRATION_TAB
                {
                    let line = machine_calibration::page_signature();
                    if line != calibration_line {
                        calibration_line = line;
                        menu_dirty = true;
                    }
                }
                if menu_dirty || menu_texture.is_none() {
                    let build_started = std::time::Instant::now();
                    if let Some(themed) = themed.as_mut() {
                        (menu_texture, menu_tips) = match build_menu_texture(
                            state,
                            themed,
                            &args,
                            app.assets.as_ref(),
                            &app.previews,
                        ) {
                            Some((texture, tips)) => (Some(texture), tips),
                            None => (None, Vec::new()),
                        };
                    }
                    frame_log.note_menu_build(build_started.elapsed());
                    menu_dirty = false;
                }
                clear_background(BLACK);
                if state.shows_video()
                    && let Some(video) = video_texture.as_ref()
                {
                    // Navy base, then the video inset by (2, 1) of 1920x1080 like the game's
                    // `VideoTexture` RawImage.
                    clear_background(macroquad::prelude::Color::new(0.0, 0.0, 0.1216, 1.0));
                    let (sx, sy) = (screen_width() / 1920.0, screen_height() / 1080.0);
                    draw_texture_ex(
                        video,
                        2.0 * sx,
                        1.0 * sy,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(macroquad::prelude::vec2(1916.0 * sx, 1078.0 * sy)),
                            ..Default::default()
                        },
                    );
                }
                if let Some(texture) = menu_texture.as_ref() {
                    draw_texture_ex(
                        texture,
                        0.0,
                        0.0,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(macroquad::prelude::vec2(
                                screen_width(),
                                screen_height(),
                            )),
                            ..Default::default()
                        },
                    );
                }
                if let (Some(themed), Some(gpu)) = (themed.as_ref(), gpu_ui.as_ref()) {
                    draw_menu_tooltip(&mut menu_tooltip, &menu_tips, themed, gpu, &args);
                    // The Bibite Editor, over everything.
                    if app.bibite_editor.is_some() {
                        let frame =
                            build_editor_frame(&app, themed, screen_width(), screen_height());
                        ui::draw_frame_macroquad(&frame, gpu);
                    }
                }
                if state.view() == MenuView::Loading {
                    loading_waited = true;
                }
                if is_key_pressed(KeyCode::F12) {
                    save_window_capture();
                }
                next_frame().await;
                continue;
            }
            let frame_dt = lap_dt;
            world_frames += 1;
            // The animated shaders (a radiation tower's area) run on the game's `Time.time`: the window's clock.
            render::set_effect_time(get_time() as f32);
            if self_shot
                .as_ref()
                .is_some_and(|(frame, _)| *frame == world_frames)
            {
                capture_window = true;
            }
            if world_frames >= 8
                && !scripted_clicks.is_empty()
                && let Some(themed) = themed.as_ref()
            {
                for point in std::mem::take(&mut scripted_clicks) {
                    let frame = build_ui_frame(&app, themed, screen_width(), screen_height());
                    let actions =
                        frame.interact(point, true, true, &mut ui::UiInteraction::default());
                    eprintln!(
                        "window: scripted click {point:?} on {}x{}: {} action(s)",
                        screen_width(),
                        screen_height(),
                        actions.len()
                    );
                    remember_click_rect(&mut app, &frame, point, &actions);
                    app.apply_ui_actions(&actions);
                }
                overlay_dirty = true;
            }
            app.set_viewport(screen_width(), screen_height());
            // Hotkey rebinding: capture the next key press globally.
            let mut rebound_this_frame = false;
            if app.hotkey_listening.is_some()
                && let Some(key) = get_last_key_pressed()
            {
                rebound_this_frame = true;
                if key == KeyCode::Escape {
                    app.hotkey_listening = None;
                } else {
                    let label = format!("{key:?}");
                    if let Some(index) = app.hotkey_listening {
                        app.assign_hotkey(index, &label);
                    }
                }
            }
            let overlay_view = overlay_view_of(app.panels.top());
            let overlay_active = overlay_view.is_some() && themed.is_some() && gpu_ui.is_some();
            // The menu behind an in-game panel (its lists of saves and bibites, its copy of the settings, a slider it holds) is made when the panel opens and is dropped when the
            // panel is gone from the stack. Escape closes a panel without the menu going back to its main view (only the Back button does), and the menu left behind listed the
            // saves and bibites of the panel's first opening, answered with the settings of then (and put them back into the running world at every click), and kept a held
            // slider armed. (A panel under another one, the Bibite Editor over the Library, is still on the stack: its menu stays.)
            if overlay_menu.is_some() && !overlay_panel_open(&app) {
                overlay_menu = None;
                overlay_texture = None;
                overlay_dirty = true;
            }
            // A template pick whose Library overlay is gone (Escape closed it) is over: the
            // placer's pause ends with the selector (`onCancelAction`).
            // (The Bibite Editor over the Library keeps the pick: `onCancelAction` only runs when the selector is left.)
            if app.template_pick.is_some()
                && !(overlay_active && overlay_view == Some(menu::MenuView::Library))
                && !(app.bibite_editor.is_some() && app.panels.is_open(ui::PanelKind::Library))
            {
                app.cancel_template_pick();
            }
            let mut start_loading = false;
            let mut overlay_swallow_escape = false;
            if !overlay_active {
                overlay_dirty = true;
            }
            if overlay_active {
                let view = overlay_view.unwrap_or(menu::MenuView::Settings);
                let state = overlay_menu.get_or_insert_with(|| {
                    let mut state = make_menu(&args);
                    state.set_overlay(true);
                    state
                });
                // The popups of the unreadable saves the background check has found (the Load list's "Include autosaves" starts one).
                if state.poll_background() {
                    overlay_dirty = true;
                }
                if state.view() != view {
                    state.open_view_for_capture(view);
                    overlay_dirty = true;
                }
                // The Bibite Editor closed over this Library: it fills its lists again (`AfterEditorClose`, `AfterEditorSubmit`).
                if view == menu::MenuView::Library
                    && let Some(saved) = app.library_refill.take()
                {
                    state.refill_library(saved.as_deref());
                    overlay_dirty = true;
                }
                // The Default Bibites `+` or the Placer's `LoadBibite` opened the Library to pick a
                // template.
                if let Some(purpose) = app.template_pick
                    && view == menu::MenuView::Library
                    && state.pick().is_none()
                {
                    state.begin_pick(match purpose {
                        app::TemplateUse::DefaultBibite => menu::TemplatePick::DefaultBibite,
                        app::TemplateUse::PlaceBibite => menu::TemplatePick::PlaceBibite,
                    });
                    overlay_dirty = true;
                }
                if state.color_picker_open() {
                    let mut picker = menu_text::ColorPickerTarget {
                        state,
                        changed: false,
                    };
                    menu_text::apply_edits(&mut picker, &key_repeat::frame_edits(), false);
                    if picker.changed {
                        overlay_dirty = true;
                    }
                    if is_key_pressed(KeyCode::Escape) {
                        state.color_picker_cancel();
                        overlay_swallow_escape = true;
                        overlay_dirty = true;
                    }
                    if (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter))
                        && state.color_picker_submit()
                    {
                        apply_user_settings(&mut app, state.user_settings());
                        overlay_dirty = true;
                    }
                }
                {
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    if state.set_cursor(point) {
                        overlay_dirty = true;
                    }
                }
                // A press on a screen that scrolls waits for its release: a drag moves the list, a still press is the click.
                let mut release_click: Option<Vec2> = None;
                if is_mouse_button_pressed(MouseButton::Left) {
                    state.release_stale_sliders();
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    // A press on a slider is the slider's (`Slider.OnPointerDown`): it is not held back for a drag of the page.
                    let on_slider = themed.as_mut().is_some_and(|themed| {
                        state.slider_under(
                            &themed.ui,
                            &mut themed.fonts,
                            args.width as f32,
                            args.height as f32,
                            themed.runtime.as_ref(),
                            point,
                        )
                    });
                    if !on_slider
                        && !state.color_picker_open()
                        && state.press_hold(point, args.width as f32, args.height as f32)
                    {
                        overlay_dirty = true;
                    }
                }
                if is_mouse_button_down(MouseButton::Left) {
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    if state.content_drag_move(
                        point,
                        args.width as f32,
                        args.height as f32,
                        get_frame_time(),
                    ) {
                        overlay_dirty = true;
                    }
                }
                if is_mouse_button_released(MouseButton::Left) {
                    release_click = state.content_release(args.width as f32, args.height as f32);
                }
                if (is_mouse_button_pressed(MouseButton::Left) && !state.content_dragging()
                    || release_click.is_some())
                    && let Some(themed) = themed.as_mut()
                {
                    // The panel is rendered by the software rasteriser at the window's
                    // creation size (like the title menu) and stretched to the window.
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = release_click.unwrap_or_else(|| {
                        Vec2::new(
                            mouse_x * args.width as f32 / screen_width(),
                            mouse_y * args.height as f32 / screen_height(),
                        )
                    });
                    overlay_dirty = true;
                    let result = state.click_native(
                        &themed.ui,
                        &mut themed.fonts,
                        args.width as f32,
                        args.height as f32,
                        themed.runtime.as_ref(),
                        point,
                    );
                    // Changed settings take effect in the running world.
                    apply_user_settings(&mut app, state.user_settings());
                    if matches!(result, Some(menu::MenuAction::Start(_))) {
                        // Load Game picked a save: the title menu's loading flow takes over.
                        start_loading = true;
                    }
                    if let Some(menu::MenuAction::PickedTemplate(path)) = &result {
                        // "Select Bibite": the template becomes a default bibite of the world, or
                        // the one the placer places.
                        match app.template_pick.take() {
                            Some(app::TemplateUse::PlaceBibite) => app.start_bibite_placer(path),
                            _ => app.add_default_bibite(path),
                        }
                    }
                    // "Edit Bibite", the Edit button and Create New: the Bibite Editor opens over the Library.
                    if let Some(menu::MenuAction::EditTemplate { path, submit }) = &result {
                        app.open_editor_from_library(path.as_deref(), *submit);
                    }
                }
                if state.slider_dragging() {
                    // A slider of the Settings pages follows the held mouse, wherever it goes, and the running world takes each value.
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    if is_mouse_button_down(MouseButton::Left) && state.slider_drag_move(point) {
                        apply_user_settings(&mut app, state.user_settings());
                        overlay_dirty = true;
                    }
                    if is_mouse_button_released(MouseButton::Left)
                        || !is_mouse_button_down(MouseButton::Left)
                    {
                        state.slider_release();
                    }
                }
                if state.bar_dragging() || state.list_bar().is_some() {
                    // A list's scrollbar follows the held mouse.
                    let (mouse_x, mouse_y) = mouse_position();
                    let point = Vec2::new(
                        mouse_x * args.width as f32 / screen_width(),
                        mouse_y * args.height as f32 / screen_height(),
                    );
                    if is_mouse_button_down(MouseButton::Left)
                        && state.bar_drag_move(point, args.width as f32, args.height as f32)
                    {
                        overlay_dirty = true;
                    }
                    if is_mouse_button_released(MouseButton::Left) {
                        state.bar_release();
                        overlay_dirty = true;
                    }
                }
                let wheel = wheel_notches();
                if wheel != 0.0 {
                    state.scroll_list(-wheel.signum() * state.wheel_step());
                    overlay_dirty = true;
                }
                let before = state.list_scroll();
                state.spring(get_frame_time());
                if state.list_scroll() != before {
                    overlay_dirty = true;
                }
                if state.view() == menu::MenuView::Main {
                    // "Back" (the close button) left the screen: close the panel.
                    app.panels.close_top();
                    app.cancel_template_pick();
                    overlay_menu = None;
                    overlay_texture = None;
                }
            }
            if start_loading && let Some(mut state) = overlay_menu.take() {
                state.set_overlay(false);
                menu = Some(state);
                menu_texture = None;
                menu_dirty = true;
                loading_waited = false;
                app.panels.close_top();
                continue;
            }
            let raw_input = gather_input();
            // Where the world is for this frame (see `sim_thread`): on its own thread while the window only watches.
            app.frame_world(&raw_input);
            let input = if overlay_active {
                // The panel swallows the mouse; only Escape (close) gets through unless a modal inside it consumed Escape.
                FrameInput {
                    quit: raw_input.quit && !overlay_swallow_escape,
                    ..FrameInput::default()
                }
            } else if let Some(themed) = themed.as_ref() {
                let frame = build_or_reuse_ui_frame(
                    &mut ui_frame_cache,
                    &app,
                    themed,
                    screen_width(),
                    screen_height(),
                    raw_input,
                );
                route_ui_frame(
                    &mut app,
                    &frame,
                    raw_input,
                    themed.runtime.as_ref(),
                    screen_width(),
                    screen_height(),
                )
            } else {
                raw_input
            };
            let ticks_before = app.sim_ticks;
            let input = if rebound_this_frame {
                // The captured key (or Escape cancelling the rebind) is consumed.
                FrameInput {
                    cursor: input.cursor,
                    primary_down: input.primary_down,
                    primary_pressed: input.primary_pressed,
                    primary_released: input.primary_released,
                    wheel: input.wheel,
                    ..FrameInput::default()
                }
            } else {
                input
            };
            // The clipboard and typed characters travel through the app (it has no window).
            while let Some(character) = get_char_pressed() {
                if !character.is_control() {
                    app.typed.push(character);
                }
            }
            if input.paste_tag {
                app.clipboard_in = miniquad::window::clipboard_get();
            }
            app.handle_input(&input);
            app.settle_world();
            if let Some(text) = app.clipboard_out.take() {
                miniquad::window::clipboard_set(&text);
            }
            if let Some(url) = app.pending_url.take() {
                open_in_browser(&url);
            }
            if app.quit {
                miniquad::window::request_quit();
                break;
            }
            if app.return_to_menu {
                // `EscapePanel` "Back to Menu".
                app.return_to_menu = false;
                menu = Some(make_menu(&args));
                menu_texture = None;
                menu_dirty = true;
                loading_waited = false;
                continue;
            }
            // The ticks of a frame run beside its drawing only when the frame hands them over after its UI is built (`dispatch_overlapped_ticks`, below). The simple HUD (no
            // themed UI, or its upload to the GPU failed) reads the world while it draws, and has no UI frame to hand them over after: its frames run their ticks in `advance`.
            // (Without this the owed ticks waited for a dispatch that never came, and the world stood still from the second frame on.)
            app.overlap_ticks = args.overlap_ticks && themed.is_some() && gpu_ui.is_some();
            let section = std::time::Instant::now();
            app.advance(frame_dt);
            frame_log.advance += section.elapsed();
            // `RunChallenge` runs on scaled game time: feed the simulated
            // seconds actually stepped (zero while paused).
            let stepped = (app.sim_ticks.saturating_sub(ticks_before)
                + u64::from(app.take_joined_ticks())) as f32;
            frame_log.ticks += stepped as u64;
            frame_log.note_frame(frame_dt, stepped as u64);
            app.update_challenge(stepped * app.world.settings.fixed_dt());
            app.update_autosave(frame_dt, stepped * app.world.settings.fixed_dt());
            if let Some(timing) = app.take_autosave_timing() {
                frame_log.note_autosave(timing);
            }

            // F12: write the current frame as a timestamped PNG (software path,
            // so the file matches the deterministic headless screenshot mode).
            if is_key_pressed(KeyCode::F12) {
                // What the window shows, UI included (the alpha's bug reports): `screenshots/rustibites-<time>.png`.
                capture_window = true;
            }

            let section = std::time::Instant::now();
            app.rebuild_scene();
            frame_log.scene += section.elapsed();
            // The UI is built from the world too. Once it is built nothing reads the world until the next frame, so the ticks this
            // frame owes run on the helper thread beside the drawing and the wait for the display (`tick_overlap`); the world is
            // home again right after `next_frame`.
            let section = std::time::Instant::now();
            let ui_frame = match (&themed, &gpu_ui) {
                (Some(themed), Some(_)) => {
                    let mut frame = build_or_reuse_ui_frame(
                        &mut ui_frame_cache,
                        &app,
                        themed,
                        screen_width(),
                        screen_height(),
                        raw_input,
                    );
                    // A button held down is drawn in its pressed colour, one under the pointer in its highlighted one.
                    let (x, y) = mouse_position();
                    if let Some(id) = app.interaction.active
                        && is_mouse_button_down(MouseButton::Left)
                    {
                        Arc::make_mut(&mut frame).tint_pressed(id, Vec2::new(x, y));
                    } else if !is_mouse_button_down(MouseButton::Left) {
                        Arc::make_mut(&mut frame).tint_hovered(Vec2::new(x, y));
                    }
                    Some(frame)
                }
                _ => None,
            };
            frame_log.ui += section.elapsed();
            app.note_ui_time(section.elapsed().as_secs_f64());
            if ui_frame.is_some() {
                app.dispatch_overlapped_ticks();
            }
            let section = std::time::Instant::now();
            render::draw_scene(
                app.drawn_scene(),
                &app.camera,
                &textures,
                hue_material.as_ref(),
                zone_material.as_ref(),
                app.assets
                    .as_ref()
                    .map_or(&[][..], |assets| &assets.atlases[..]),
            );
            frame_log.draw_scene += section.elapsed();
            let section = std::time::Instant::now();
            match (&ui_frame, &gpu_ui) {
                (Some(frame), Some(gpu)) => ui::draw_frame_macroquad(frame, gpu),
                // The curated HUD reads the world: no ticks are out in this frame.
                _ => draw_overlay(&app),
            }
            frame_log.ui += section.elapsed();
            // Settings / Library / Achievements / Tools / Credits / Load Game replay the
            // title-menu screens. (The generic "replay a whole captured session" path was
            // removed: the captures are cumulative click-throughs that leaked stale panels.)
            if overlay_active
                && let (Some(themed), Some(state)) = (themed.as_mut(), overlay_menu.as_mut())
            {
                // The Calibration page is painted again when what it says changes by itself.
                if state.view() == menu::MenuView::Settings
                    && state.settings_tab() == settings_pages::CALIBRATION_TAB
                {
                    let line = machine_calibration::page_signature();
                    if line != calibration_line {
                        calibration_line = line;
                        overlay_dirty = true;
                    }
                }
                if overlay_dirty || overlay_texture.is_none() {
                    let build_started = std::time::Instant::now();
                    overlay_texture = build_menu_texture(
                        state,
                        themed,
                        &args,
                        app.assets.as_ref(),
                        &app.previews,
                    )
                    .map(|(texture, _)| texture);
                    frame_log.note_menu_build(build_started.elapsed());
                    overlay_dirty = false;
                }
                if let Some(texture) = overlay_texture.as_ref() {
                    draw_texture_ex(
                        texture,
                        0.0,
                        0.0,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(macroquad::prelude::vec2(
                                screen_width(),
                                screen_height(),
                            )),
                            ..Default::default()
                        },
                    );
                }
            }
            if std::mem::take(&mut capture_window) {
                if let Some((_, path)) = self_shot.as_ref() {
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    macroquad::prelude::get_screen_data().export_png(&path.to_string_lossy());
                    eprintln!("window: framebuffer saved to {}", path.display());
                    std::process::exit(0);
                }
                save_window_capture();
            }
            let section = std::time::Instant::now();
            // `RUSTIBITES_FRAME_PAD_MS`: the display takes longer to show every frame (a model of a slow one, to look at the frame pacing).
            if let Some(pad) = app::frame_pad() {
                std::thread::sleep(pad);
            }
            next_frame().await;
            frame_log.present += section.elapsed();
            let section = std::time::Instant::now();
            app.join_overlapped_ticks();
            frame_log.join += section.elapsed();
            let (pellets, bibites) = app.frame_counts();
            let route = if app.sim.is_some() {
                "sim-thread"
            } else if app.overlap_ticks {
                "overlap"
            } else {
                "loop"
            };
            frame_log.note_keys(key_repeat::frame_counts());
            frame_log.report(app.drawn_scene(), pellets, bibites, &app.time_keeper, route);
        }
    });
}

/// `Application.OpenURL`: hands the address to the system's default browser.
pub(super) fn open_in_browser(url: &str) {
    #[cfg(windows)]
    let result = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(error) = result {
        eprintln!("could not open {url}: {error}");
    }
}

/// The title-menu screen an in-game panel replays (live-bound), if any.
pub(super) fn overlay_view_of(panel: Option<ui::PanelKind>) -> Option<menu::MenuView> {
    match panel? {
        ui::PanelKind::Settings => Some(menu::MenuView::Settings),
        ui::PanelKind::Library => Some(menu::MenuView::Library),
        ui::PanelKind::Achievements => Some(menu::MenuView::Achievements),
        ui::PanelKind::Tools => Some(menu::MenuView::Tools),
        ui::PanelKind::Credits => Some(menu::MenuView::Credits),
        ui::PanelKind::LoadGame => Some(menu::MenuView::LoadGame),
        _ => None,
    }
}

/// The panels that replay a title-menu screen (see [`overlay_view_of`]).
pub(super) const OVERLAY_PANELS: [ui::PanelKind; 6] = [
    ui::PanelKind::Settings,
    ui::PanelKind::Library,
    ui::PanelKind::Achievements,
    ui::PanelKind::Tools,
    ui::PanelKind::Credits,
    ui::PanelKind::LoadGame,
];

/// Whether one of them is anywhere on the Escape stack (not only on top of it: the Bibite Editor opens over the Library, which stays).
pub(super) fn overlay_panel_open(app: &App) -> bool {
    OVERLAY_PANELS
        .iter()
        .any(|panel| app.panels.is_open(*panel))
}

/// Fallback dispatch for audited controls that have no concrete `UiAction`.
pub(super) fn dispatch_runtime_control(control: &ui_runtime::RuntimeControl) -> Vec<ui::UiAction> {
    let key =
        format!("{} {} {}", control.session, control.path, control.label).to_ascii_lowercase();
    if key.contains("workshop") {
        if key.contains("refresh") {
            return vec![ui::UiAction::Invoke(ui::ControlCommand::WorkshopRefresh)];
        }
        if key.contains("export") {
            return vec![ui::UiAction::Invoke(ui::ControlCommand::WorkshopExport)];
        }
        if key.contains("delete") {
            return vec![ui::UiAction::Invoke(ui::ControlCommand::WorkshopDelete)];
        }
        return vec![ui::UiAction::Invoke(ui::ControlCommand::OpenWorkshop)];
    }
    if key.contains("challenge picker")
        || key.contains("challenge selector")
        || key.contains("champion selection")
    {
        return vec![ui::UiAction::Invoke(
            ui::ControlCommand::OpenChallengePicker,
        )];
    }
    if key.contains("challenge parameters") || key.contains("stardescription") {
        return vec![ui::UiAction::Invoke(
            ui::ControlCommand::OpenChallengePicker,
        )];
    }
    let challenge_control = control.label.to_ascii_lowercase().contains("challenge")
        || control.name.to_ascii_lowercase().contains("challenge")
        || control.label.to_ascii_lowercase().contains("start");
    if key.contains("challenge") && challenge_control {
        if key.contains("restart") || key.contains("retry") {
            return vec![ui::UiAction::Invoke(ui::ControlCommand::ChallengeRestart)];
        }
        if key.contains("continue") {
            return vec![ui::UiAction::Invoke(ui::ControlCommand::ChallengeContinue)];
        }
        return vec![ui::UiAction::Invoke(ui::ControlCommand::StartChallenge)];
    }
    if key.contains("dynamic parameters") || key.contains("dynamicparameters") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::WorldDynamics)];
    }
    if key.contains("world settings") || key.contains("worldsettings") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::WorldSettings)];
    }
    if key.contains("gene editor") || key.contains("genes tab") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::OpenGeneEditor)];
    }
    if key.contains("brain editor") || key.contains("brain tab") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::OpenBrainEditor)];
    }
    if key.contains("scenario editor") || key.contains("scenarioeditor") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::OpenScenarioEditor)];
    }
    if key.contains("apply") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::EditorApply)];
    }
    if key.contains("save scenario") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::EditorSave)];
    }
    if key.contains("add zone") || key.contains("zones/add") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::EditorAddZone)];
    }
    if key.contains("remove zone") || key.contains("zones/remove") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::EditorRemoveZone)];
    }
    if key.contains("settings") || key.contains("options") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::Settings)];
    }
    if key.contains("place pellets") || key.contains("placepellets") || key.contains("placer") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::SelectTool(
            ui::ToolKind::Pellet,
        ))];
    }
    if key.contains("phero") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::SelectTool(
            ui::ToolKind::PheroTower,
        ))];
    }
    if key.contains("colorselector") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::SelectTool(
            ui::ToolKind::Killer,
        ))];
    }
    if key.contains("tower") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::SelectTool(
            ui::ToolKind::Tower,
        ))];
    }
    if key.contains("kill half") || key.contains("killhalf") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::RequestKillHalf)];
    }
    if key.contains("removepellets") || key.contains("remove pellets") {
        return vec![ui::UiAction::Invoke(
            ui::ControlCommand::RequestRemoveHalfPellets,
        )];
    }
    if key.contains("grid") {
        return vec![ui::UiAction::ToggleOverlay(ui::OverlayKind::Grid)];
    }
    if key.contains("pheromone") && key.contains("toggle") {
        return vec![ui::UiAction::ToggleOverlay(ui::OverlayKind::Pheromones)];
    }
    if key.contains("lineage") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::Lineage)];
    }
    if key.contains("library") || key.contains("editor") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::Library)];
    }
    if key.contains("achievement") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::Achievements)];
    }
    if key.contains("tool") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::Tools)];
    }
    if key.contains("credit") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::Credits)];
    }
    if key.contains("close") || key.contains("back") {
        return vec![ui::UiAction::ClosePanel];
    }
    if key.contains("kill") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::KillSelected)];
    }
    if key.contains("revive") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::ReviveSelected)];
    }
    if key.contains("lay") || key.contains("egg") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::LayEggs)];
    }
    if key.contains("edit") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::EditSelected)];
    }
    if key.contains("save") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::SaveSelected)];
    }
    if key.contains("load") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::OpenLoadPanel)];
    }
    if key.contains("open folder") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::OpenFolder)];
    }
    if key.contains("scroll view") || key.contains("scrollview") {
        return vec![ui::UiAction::Invoke(ui::ControlCommand::ScrollList)];
    }
    if key.contains("info") || key.contains("help") {
        return vec![ui::UiAction::OpenPanel(ui::PanelKind::Help)];
    }
    // Hard functional requirement: never leave an active control as a silent
    // no-op. Unmapped controls surface an explicit unsupported status.
    vec![ui::UiAction::Invoke(ui::ControlCommand::UnsupportedControl)]
}

/// The startup log line about the worker threads of the tick (`logs/last_run.log` of a tester says whether the pool runs).
pub(super) fn threads_line(world: &bibites_core::world::World) -> String {
    let threads = world.threads();
    if threads <= 1 {
        "threads: 1 (the serial tick; --threads 0 uses every core)".to_owned()
    } else {
        let gates = world.parallel_gates();
        let how = if gates == bibites_core::sim::ParallelGates::SCALED {
            "the world times its own ticks, inline and on them at several levels of eagerness, and keeps the fastest (a small world ticks on one thread)"
        } else if gates == bibites_core::sim::ParallelGates::FIXED {
            "the pool from a fixed world size, no measuring (RUSTIBITES_GATES=fixed)"
        } else if gates == bibites_core::sim::ParallelGates::ALWAYS {
            "every stage of the tick runs on them, whatever the size of the world (RUSTIBITES_GATES=always)"
        } else {
            "the stages' chunk sizes are those of RUSTIBITES_GATES"
        };
        format!("threads: {threads} workers, {how}")
    }
}

/// The startup log line about the build and the way the frames run their ticks (SPEC-042): a `debug` build ticks several
/// times slower than `release`, so a tester's `logs/last_run.log` must say which one measured. Reads nothing of the world.
pub(super) fn build_line(debug: bool, overlap_ticks: bool, sim_thread: bool) -> String {
    let profile = if debug {
        "build: DEBUG (opt-level 1, debug assertions on) - WARNING: not for measuring or playing, tps is several times lower; \
         use `cargo run --release -p bibites-view` (docs/PROFILING.md, \"Standard run\")"
    } else {
        "build: optimised (release or perf profile)"
    };
    let ticks = if sim_thread {
        "ticks: simulation thread (--sim-thread)"
    } else if overlap_ticks {
        "ticks: overlapped with drawing"
    } else {
        "ticks: on the window's thread before drawing"
    };
    format!("{profile}; {ticks}")
}

/// The log line for a change of the way a world's ticks run (the world times them every way and keeps the fastest).
pub(super) fn pool_switch_line(switch: &bibites_core::pool_tuner::PoolSwitch) -> String {
    format!(
        "pool: ticks now run {} (it was {}; tick {}, world size {}: {:.2} ms a tick now, {:.2} ms before)",
        switch.to.label(),
        switch.from.label(),
        switch.tick,
        switch.size,
        switch.to_ns / 1e6,
        switch.from_ns / 1e6
    )
}

/// Changes of the way the ticks run that a run logs at most (a world whose answer keeps changing must not fill the log).
pub(super) const MAX_LOGGED_POOL_SWITCHES: u32 = 40;

/// The machine's calibration, once a frame (see `machine_calibration`): tells it whether a world is running in the window (a test would measure the world as much as
/// the machine), gives the simulation a new result (or the check box's new state) and, when the processor's part of the test has just finished, runs the test of the
/// graphics (a few frames' worth of drawing into a picture of its own, a second at most).
pub(super) fn calibration_frame(
    app: &mut App,
    args: &Args,
    world_running: bool,
    textures: &[Texture2D],
    hue: Option<&render::GpuHueMaterial>,
    zone: Option<&render::GpuZoneMaterial>,
) {
    let calibrator = machine_calibration::calibrator();
    calibrator.set_world_running(world_running);
    if calibrator.take_changed() {
        machine_calibration::apply(calibrator);
        // (A world that was given a number of threads by hand keeps it; a world that lives on the simulation thread has its own: it takes the profile when it is next made.)
        if app.sim.is_none() {
            app.world.apply_machine_profile(args.threads == 0);
        }
    }
    if calibrator.take_graphics_due() {
        if let Some(found) =
            machine_calibration::graphics_test(textures, hue, zone, app.assets.as_ref())
        {
            eprintln!("calibration: graphics {found:?}");
            calibrator.set_graphics(found, &machine_calibration::default_root());
        }
    }
    // (`RUSTIBITES_CALIBRATE=tiny|quick|full`: the test runs by itself, its lines are printed and the program ends.)
    if machine_calibration::autorun_finished() {
        std::process::exit(0);
    }
}

/// Logs the changes of the way the world's ticks run since the last call (for the tester's `logs/last_run.log`: which way the machine
/// found faster, and at what size of world).
pub(super) fn log_pool_switches(world: &mut bibites_core::world::World, logged: &mut u32) {
    for switch in world.take_pool_switches() {
        if *logged < MAX_LOGGED_POOL_SWITCHES {
            *logged += 1;
            eprintln!("{}", pool_switch_line(&switch));
            if *logged == MAX_LOGGED_POOL_SWITCHES {
                eprintln!("pool: {MAX_LOGGED_POOL_SWITCHES} changes logged, the rest are not");
            }
        }
    }
}

/// Starts the simulation thread (`--sim-thread`) when the window draws the game's runtime UI: the curated HUD that stands in
/// without it reads the world's content in every frame, which the thread mode leaves behind.
pub(super) fn start_sim_thread_if_asked(app: &mut App, args: &Args, themed: Option<&ThemedUi>) {
    // The window's frames run their ticks beside the drawing (see `tick_overlap`).
    app.overlap_ticks = args.overlap_ticks;
    apply_cli_time(app, args);
    if !args.sim_thread {
        return;
    }
    if themed.is_some_and(|themed| themed.runtime.is_some()) {
        app.enable_sim_thread();
    } else {
        eprintln!(
            "--sim-thread needs the game's runtime UI (assets/game); the world stays on the window's thread"
        );
    }
}

/// A dropdown that was clicked hangs its list under the control the pointer is on: remembers that
/// control's rectangle (reference px) for [`App::open_dropdown_list`].
pub(super) fn remember_click_rect(
    app: &mut App,
    frame: &ui::UiFrame,
    cursor: Vec2,
    actions: &[ui::UiAction],
) {
    if !actions
        .iter()
        .any(|action| matches!(action, ui::UiAction::DropdownOpen(_)))
    {
        return;
    }
    if let Some(id) = frame.widget_at(cursor)
        && let Some((_, pos, size)) = frame.hits.iter().find(|hit| hit.0 == id)
    {
        let scale = frame.scale.max(f32::EPSILON);
        app.click_rect = [pos.x / scale, pos.y / scale, size.x / scale, size.y / scale];
    }
}

/// Routes a frame's pointer press/release through the themed HUD before
/// simulation controls (camera drag/zoom/selection). Returns the input with
/// mouse fields suppressed when the UI captured the pointer.
pub fn route_ui_frame(
    app: &mut App,
    frame: &ui::UiFrame,
    mut input: FrameInput,
    runtime: Option<&ui_runtime::RuntimeUi>,
    width: f32,
    height: f32,
) -> FrameInput {
    let over_ui = frame.widget_at(input.cursor).is_some();
    app.lineage_raw = app.panels.is_open(ui::PanelKind::Lineage).then_some(input);
    // The Bibite Editor takes the wheel (it scrolls the genes list, zooms the brain canvas) and keeps the camera from zooming.
    if app.bibite_editor.is_some() && input.wheel != 0.0 && app.dropdown_open.is_none() {
        app.editor_wheel(input.cursor, input.wheel);
        input.wheel = 0.0;
    }
    // The Save Game panel takes the wheel (it scrolls its list) and keeps the camera from zooming; its scrollbar follows the pointer.
    if app.panels.is_open(ui::PanelKind::SaveGame) {
        // A press on a row of the list waits for its release: a drag moves the list (with inertia), a click selects the row.
        let scale = ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
        if input.primary_pressed
            && let Some(ui::UiAction::SavePanel(action @ save_panel::SaveAction::Row(_))) =
                frame.action_at(input.cursor)
        {
            let at = input.cursor / scale;
            let list = save_panel::layout(app.camera.screen.x / scale).view;
            if at.x >= list[0]
                && at.x < list[0] + list[2]
                && at.y >= list[1]
                && at.y < list[1] + list[3]
            {
                app.save_panel_hold_press(input.cursor, action);
                input.primary_pressed = false;
            }
        }
        if let Some(action) = app.save_panel_pointer(
            input.cursor,
            input.primary_pressed,
            input.primary_down,
            input.dt,
        ) {
            app.apply_ui_actions(&[ui::UiAction::SavePanel(action)]);
        }
        if input.wheel != 0.0 {
            app.save_panel_wheel(input.cursor, input.wheel);
            input.wheel = 0.0;
        }
    }
    // The Expanded Brain View takes the wheel (it zooms its canvas) and the right button (it pans it).
    if app.expanded_brain.is_some() && input.wheel != 0.0 && app.dropdown_open.is_none() {
        app.expanded_brain_wheel(input.cursor, input.wheel);
        input.wheel = 0.0;
    }
    let expanded_secondary = app.expanded_brain.is_some() && input.secondary_down;
    if app.expanded_brain.is_some() {
        input.secondary_down = false;
    }
    // The right button belongs to the editor (the Brain tab pans its canvas with it): the camera behind it does not pan.
    let editor_secondary = app.bibite_editor.is_some() && input.secondary_down;
    if app.bibite_editor.is_some() {
        input.secondary_down = false;
    }
    // A custom dropdown's list (the Graphs panel's) closes when the pointer leaves it.
    app.close_dropdown_on_leave(input.cursor, Vec2::new(width, height), frame.scale);
    // An open dropdown list takes the wheel (it scrolls); its blocker takes the clicks.
    if let Some(open) = app.dropdown_open.as_mut()
        && input.wheel != 0.0
    {
        open.wheel(input.wheel);
        input.wheel = 0.0;
    }
    // Tooltips: the pointer resting on a control with a `TooltipTrigger` or on a pellet.
    app.update_tooltip(frame, input.cursor, over_ui, input.dt);
    app.update_bar_hover(Vec2::new(width, height), input.dt);
    persist_view_toggles(app);
    // The bottom-left toolbar panels open and close with the pointer (`OnHoverShow`).
    if let Some(runtime) = runtime {
        // A hidden UI (H) has no buttons to rest on.
        let zones = if app.show_hud {
            runtime.toolbar_zones(app, width, height)
        } else {
            [None; 3]
        };
        app.update_toolbar_hover(&zones, input.cursor, input.dt);
    }
    // Time-speed slider: a held slider follows the cursor.
    if input.primary_pressed
        && let Some(ui::UiAction::SpeedSlide(x0, x1)) = frame.action_at(input.cursor)
    {
        app.speed_drag = Some((x0, x1));
        // A press on the handle keeps the handle where the pointer found it; the speed moves only when the pointer does.
        app.begin_slider_hold(
            app.speed_slider_grab((f32::from(x0), f32::from(x1)), input.cursor.x),
            input.cursor.x,
        );
    }
    if let Some((x0, x1)) = app.speed_drag {
        if input.primary_down || input.primary_released {
            app.speed_slide((f32::from(x0), f32::from(x1)), input.cursor.x);
        }
        if input.primary_released || !input.primary_down {
            app.speed_drag = None;
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // The selected tower's panel: a held slider follows the cursor.
    if input.primary_pressed
        && let Some(ui::UiAction::ToolSlide(field, x0, x1)) = frame.action_at(input.cursor)
    {
        app.tool_drag = Some((field, x0, x1));
        let track = (f32::from(x0), f32::from(x1));
        app.press_slider(app.tool_slider_fraction(field), track, input.cursor.x);
    }
    if let Some((field, x0, x1)) = app.tool_drag {
        if input.primary_down || input.primary_released {
            app.tool_slide(field, (f32::from(x0), f32::from(x1)), input.cursor.x);
        }
        if input.primary_released || !input.primary_down {
            app.tool_drag = None;
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // A neuron of the species Brain tab follows the cursor while it is held (`UINeuron.OnDrag`).
    if input.primary_pressed
        && let Some(ui::UiAction::BrainNode(node)) = frame.action_at(input.cursor)
    {
        app.brain_press_node(usize::from(node), input.cursor);
    }
    if app.brain_drag.is_some() {
        if input.primary_down || input.primary_released {
            app.brain_drag_to(input.cursor, input.shift_down);
        }
        if input.primary_released || !input.primary_down {
            app.brain_drag = None;
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // The same for a neuron of the inspector's Brain tab.
    if input.primary_pressed
        && let Some(ui::UiAction::InspectorBrainNode(node)) = frame.action_at(input.cursor)
    {
        app.inspector_brain_press_node(usize::from(node), input.cursor);
    }
    if app.inspector_brain_drag.is_some() {
        if input.primary_down || input.primary_released {
            app.inspector_brain_drag_to(input.cursor, input.shift_down);
        }
        if input.primary_released || !input.primary_down {
            app.inspector_brain_drag = None;
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // The species Position tab's time slider follows the cursor the same way.
    if input.primary_pressed
        && let Some(
            action @ (ui::UiAction::PositionSlide(x0, x1)
            | ui::UiAction::PositionSlideHandle(x0, x1)),
        ) = frame.action_at(input.cursor)
    {
        let on_handle = matches!(action, ui::UiAction::PositionSlideHandle(..));
        app.position_press(on_handle, (f32::from(x0), f32::from(x1)), input.cursor.x);
    }
    if app.position_drag.is_some() {
        if input.primary_down || input.primary_released {
            app.position_slide(input.cursor.x);
        }
        if input.primary_released || !input.primary_down {
            app.position_drag = None;
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // The Gene Analysis page's time slider follows the cursor the same way.
    if input.primary_pressed
        && let Some(
            action @ (ui::UiAction::GenesTimeSlide(x0, x1)
            | ui::UiAction::GenesTimeSlideHandle(x0, x1)),
        ) = frame.action_at(input.cursor)
    {
        let on_handle = matches!(action, ui::UiAction::GenesTimeSlideHandle(..));
        app.graphs_gene_press(on_handle, (f32::from(x0), f32::from(x1)), input.cursor.x);
    }
    if app.graphs_gene_drag.is_some() {
        if input.primary_down || input.primary_released {
            app.graphs_gene_slide(input.cursor.x);
        }
        if input.primary_released || !input.primary_down {
            app.graphs_gene_drag = None;
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // The Expanded Brain View's canvas, neurons and sliders follow the pointer while it is held.
    if app.expanded_brain.is_some()
        && app.route_expanded_pointer(frame, &mut input, expanded_secondary)
    {
        return input;
    }
    // The Brain tab's canvas, scroll bars and sliders follow the pointer while it is held.
    if app.bibite_editor.is_some()
        && app.dropdown_open.is_none()
        && app.route_brain_pointer(frame, &mut input, editor_secondary)
    {
        return input;
    }
    // The Bibite Editor's gene sliders follow the cursor the same way.
    if input.primary_pressed
        && let Some(ui::UiAction::Editor(template_editor_ui::EditorAction::GeneSlide(gene, x0, x1))) =
            frame.action_at(input.cursor)
    {
        app.editor_gene_press(gene, (f32::from(x0), f32::from(x1)), input.cursor.x);
    }
    if app.editor_gene_dragging() {
        if input.primary_down || input.primary_released {
            app.editor_gene_slide(input.cursor.x);
        }
        if input.primary_released || !input.primary_down {
            app.editor_gene_release();
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // The pellet placer's sliders follow the cursor the same way.
    if input.primary_pressed
        && let Some(ui::UiAction::PelletSlide(field, x0, x1)) = frame.action_at(input.cursor)
    {
        app.pellet_drag = Some((field, x0, x1));
        let track = (f32::from(x0), f32::from(x1));
        app.press_slider(app.pellet_slider_fraction(field), track, input.cursor.x);
    }
    if let Some((field, x0, x1)) = app.pellet_drag {
        if input.primary_down || input.primary_released {
            app.pellet_slide(field, (f32::from(x0), f32::from(x1)), input.cursor.x);
        }
        if input.primary_released || !input.primary_down {
            app.pellet_drag = None;
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // The Information panel's tags list: a held scroll bar handle follows the cursor (`Scrollbar.OnDrag`); a press on
    // the track pages towards it.
    if input.primary_pressed
        && let Some(ui::UiAction::InformationScroll(handle)) = frame.action_at(input.cursor)
    {
        app.information.press_bar(handle, input.cursor);
    }
    if app.information.bar_dragging() {
        if input.primary_down {
            app.information.drag_bar(input.cursor);
        }
        if input.primary_released || !input.primary_down {
            app.information.release_bar();
        }
        input.primary_pressed = false;
        input.primary_released = false;
        input.primary_down = false;
        input.wheel = 0.0;
        return input;
    }
    // The Lineage panel's Settings panel: its sliders are the dynamic panel's rows and follow the cursor the same way.
    if app.panels.is_open(ui::PanelKind::Lineage) && app.lineage_settings_open {
        if input.primary_pressed
            && let Some(ui::UiAction::DynSlide(index, x0, x1)) = frame.action_at(input.cursor)
        {
            app.dyn_panel.drag = Some((index, x0, x1));
            // A press on the handle keeps the handle where the pointer found it; the setting moves only when the pointer does.
            app.begin_slider_hold(
                app.dyn_slider_grab(
                    usize::from(index),
                    (f32::from(x0), f32::from(x1)),
                    input.cursor.x,
                ),
                input.cursor.x,
            );
        }
        if let Some((index, x0, x1)) = app.dyn_panel.drag {
            if input.primary_down || input.primary_released {
                app.dyn_slide(
                    usize::from(index),
                    (f32::from(x0), f32::from(x1)),
                    input.cursor.x,
                );
            }
            if input.primary_released || !input.primary_down {
                app.dyn_panel.drag = None;
            }
            input.primary_pressed = false;
            input.primary_released = false;
            input.primary_down = false;
            input.wheel = 0.0;
            return input;
        }
    }
    // Dynamic settings panel: a held slider follows the cursor; the wheel scrolls the rows.
    if app.panels.is_open(ui::PanelKind::WorldDynamics) {
        if input.primary_pressed
            && let Some(ui::UiAction::DynSlide(index, x0, x1)) = frame.action_at(input.cursor)
        {
            app.dyn_panel.drag = Some((index, x0, x1));
            // A press on the handle keeps the handle where the pointer found it; the setting moves only when the pointer does.
            app.begin_slider_hold(
                app.dyn_slider_grab(
                    usize::from(index),
                    (f32::from(x0), f32::from(x1)),
                    input.cursor.x,
                ),
                input.cursor.x,
            );
        }
        if let Some((index, x0, x1)) = app.dyn_panel.drag {
            if input.primary_down || input.primary_released {
                app.dyn_slide(
                    usize::from(index),
                    (f32::from(x0), f32::from(x1)),
                    input.cursor.x,
                );
            }
            if input.primary_released || !input.primary_down {
                app.dyn_panel.drag = None;
            }
            input.primary_pressed = false;
            input.primary_released = false;
            input.primary_down = false;
            input.wheel = 0.0;
            return input;
        }
        // A default bibite's slider follows the cursor the same way.
        if input.primary_pressed
            && let Some(ui::UiAction::BibiteSlide(index, field, x0, x1)) =
                frame.action_at(input.cursor)
        {
            app.dyn_panel.bibite_drag = Some((index, field, x0, x1));
            let track = (f32::from(x0), f32::from(x1));
            app.press_slider(
                app.bibite_slider_fraction(usize::from(index), field),
                track,
                input.cursor.x,
            );
        }
        if let Some((index, field, x0, x1)) = app.dyn_panel.bibite_drag {
            if input.primary_down || input.primary_released {
                app.bibite_slide(
                    usize::from(index),
                    field,
                    (f32::from(x0), f32::from(x1)),
                    input.cursor.x,
                );
            }
            if input.primary_released || !input.primary_down {
                app.dyn_panel.bibite_drag = None;
            }
            input.primary_pressed = false;
            input.primary_released = false;
            input.primary_down = false;
            input.wheel = 0.0;
            return input;
        }
        // The graph of a settings animator: a press picks a point (with Ctrl adds or removes one) and drags it.
        if input.primary_pressed
            && let Some(ui::UiAction::AnimGraph(changer, x0, y0, x1, y1)) =
                frame.action_at(input.cursor)
        {
            app.animator_graph_press(
                usize::from(changer),
                [f32::from(x0), f32::from(y0), f32::from(x1), f32::from(y1)],
                input.cursor,
                input.ctrl_down,
            );
        }
        if app.animator.drag.is_some() {
            if input.primary_down || input.primary_released {
                app.animator_graph_drag(input.cursor);
            }
            if input.primary_released || !input.primary_down {
                app.animator_graph_release();
            }
            input.primary_pressed = false;
            input.primary_released = false;
            input.primary_down = false;
            input.wheel = 0.0;
            return input;
        }
        // So does a slider of a zone's item on the Zones tab.
        if input.primary_pressed
            && let Some(ui::UiAction::ZoneSlide(index, field, x0, x1)) =
                frame.action_at(input.cursor)
        {
            app.dyn_panel.zone_drag = Some((index, field, x0, x1));
            let track = (f32::from(x0), f32::from(x1));
            app.press_slider(
                app.zone_slider_fraction(index, field),
                track,
                input.cursor.x,
            );
        }
        if let Some((index, field, x0, x1)) = app.dyn_panel.zone_drag {
            if input.primary_down || input.primary_released {
                app.zone_slide(
                    usize::from(index),
                    field,
                    (f32::from(x0), f32::from(x1)),
                    input.cursor.x,
                );
            }
            if input.primary_released || !input.primary_down {
                app.dyn_panel.zone_drag = None;
            }
            input.primary_pressed = false;
            input.primary_released = false;
            input.primary_down = false;
            input.wheel = 0.0;
            return input;
        }
        // And a slider of a material block on the Energy tab.
        if input.primary_pressed
            && let Some(ui::UiAction::MaterialSlide(kind, field, x0, x1)) =
                frame.action_at(input.cursor)
        {
            app.dyn_panel.material_drag = Some((kind, field, x0, x1));
            let track = (f32::from(x0), f32::from(x1));
            app.press_slider(
                app.material_slider_fraction(kind, field),
                track,
                input.cursor.x,
            );
        }
        if let Some((kind, field, x0, x1)) = app.dyn_panel.material_drag {
            if input.primary_down || input.primary_released {
                app.material_slide(kind, field, (f32::from(x0), f32::from(x1)), input.cursor.x);
            }
            if input.primary_released || !input.primary_down {
                app.dyn_panel.material_drag = None;
            }
            input.primary_pressed = false;
            input.primary_released = false;
            input.primary_down = false;
            input.wheel = 0.0;
            return input;
        }
        if input.wheel != 0.0 && over_ui {
            app.dyn_panel.scroll = (app.dyn_panel.scroll - input.wheel * 120.0)
                .clamp(0.0, app.dyn_panel.max_scroll.get());
        }
    }
    // The Information panel's tags list scrolls with the wheel (`ScrollRect`); the camera does not zoom then.
    // (Not while the HUD is hidden, H: nothing of the panel is drawn then, and the rectangle of its list is the one it had when it was.)
    if input.wheel != 0.0
        && app.show_hud
        && app.panels.is_open(ui::PanelKind::Information)
        && !app.quick_stats_hidden()
        && app.information.wheel(input.cursor, input.wheel)
    {
        input.wheel = 0.0;
    }
    let captured = app.interaction.active.is_some();
    let mut actions = frame.interact(
        input.cursor,
        input.primary_pressed,
        input.primary_released,
        &mut app.interaction,
    );
    // Resolve generic runtime-control activations to concrete actions.
    if let Some(runtime) = runtime {
        let controls = runtime.controls(width, height);
        let mut resolved = Vec::with_capacity(actions.len());
        for action in actions.drain(..) {
            if let ui::UiAction::ActivateControl(id) = action {
                let Some(control) = controls.iter().find(|control| control.id == id) else {
                    continue;
                };
                if let Some(mapped) = control.action {
                    resolved.push(mapped);
                } else if control.kind == ui_runtime::ControlKind::Dropdown
                    && !control.option_labels().is_empty()
                {
                    app.open_dropdown(control, frame.scale);
                } else if let Some(proposed) = control.proposed_value(input.cursor) {
                    if let ui::UiAction::SetValue(value) = proposed {
                        app.apply_control_value(control, value);
                    } else {
                        resolved.push(proposed);
                    }
                } else {
                    resolved.extend(dispatch_runtime_control(control));
                }
            } else {
                resolved.push(action);
            }
        }
        actions = resolved;
    }
    remember_click_rect(app, frame, input.cursor, &actions);
    // `Input.GetKey(LeftControl)` at the click (a species or tag row repeats its pick with it).
    app.ctrl_held = input.ctrl_down;
    app.shift_held = input.shift_down;
    app.apply_ui_actions(&actions);
    if over_ui || captured || app.interaction.active.is_some() {
        // A press that began on the world keeps seeing the button until it is released, even when
        // the cursor ends over a panel (`UserControl` polls `GetMouseButtonUp` globally).
        if app.drag.is_none() {
            input.primary_pressed = false;
            input.primary_released = false;
            input.primary_down = false;
        }
        if over_ui {
            // Only `MouseScroll` asks `IsPointerOverGameObject`: the right button still drags the
            // camera (and deselects) over a panel.
            input.wheel = 0.0;
        }
    }
    input
}

/// Reads one frame of input from macroquad into the app's backend-agnostic
/// [`FrameInput`].
pub(super) fn gather_input() -> FrameInput {
    thread_local! {
        static GUARD: std::cell::Cell<ButtonGuard> = std::cell::Cell::new(ButtonGuard::default());
    }
    let mut input = read_input();
    let mut guard = GUARD.get();
    input = guard.filter(input);
    GUARD.set(guard);
    input
}

/// The raw frame, as macroquad reports it.
fn read_input() -> FrameInput {
    let (mouse_x, mouse_y) = mouse_position();
    // `GUIManager.Update`: the only digit hotkeys are 1-4 (the inspector panels).
    let mut digit = None;
    for (index, key) in [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4]
        .into_iter()
        .enumerate()
    {
        if is_key_pressed(key) {
            digit = Some(index as u32 + 1);
        }
    }
    FrameInput {
        cursor: Vec2::new(mouse_x, mouse_y),
        primary_down: is_mouse_button_down(MouseButton::Left),
        primary_pressed: is_mouse_button_pressed(MouseButton::Left),
        primary_released: is_mouse_button_released(MouseButton::Left),
        wheel: wheel_notches(),
        digit1_down: is_key_down(KeyCode::Key1),
        toggle_pause: is_key_pressed(KeyCode::Space),
        // The arrow keys move the camera (`CameraManager.ArrowsMove`). The game has no key for
        // stepping, fitting the view or toggling layers (the Visibility panel has those), so
        // none is bound; `UserControl.Update` has R random bibite, G highest generation,
        // O oldest, E random egg.
        step: false,
        fit: false,
        fit_bibites: false,
        reset_view: false,
        digit,
        toggle_grid: false,
        toggle_zones: false,
        toggle_pellets: false,
        toggle_pheromones: false,
        toggle_hud: is_key_pressed(KeyCode::H),
        quit: is_key_pressed(KeyCode::Escape),
        select_random_bibite: is_key_pressed(KeyCode::R),
        select_high_generation: is_key_pressed(KeyCode::G),
        select_oldest: is_key_pressed(KeyCode::O),
        select_random_egg: is_key_pressed(KeyCode::E),
        // `Input.GetKeyDown(KeyCode.Z)` has no modifier check: Ctrl + Z also picks a zone.
        select_random_zone: is_key_pressed(KeyCode::Z),
        // `UserControl.Update`: K makes the auto-panner the target.
        select_autopanner: is_key_pressed(KeyCode::K),
        quick_save: is_key_pressed(KeyCode::F5),
        // `BrainPanelCommon.UpdatePanel`: F1 sorts the brain diagram once, F3 six times, F4 eight times, F2 held
        // steps the hidden nodes' physics (with the right Control key held at a scalar of 0).
        brain_sort_keys: [
            is_key_pressed(KeyCode::F1),
            is_key_pressed(KeyCode::F3),
            is_key_pressed(KeyCode::F4),
        ],
        brain_hidden_down: is_key_down(KeyCode::F2),
        right_ctrl_down: is_key_down(KeyCode::RightControl),
        lay_egg: is_key_pressed(KeyCode::Insert),
        kill_target: is_key_pressed(KeyCode::Delete),
        camera_home: is_key_pressed(KeyCode::Home),
        secondary_down: is_mouse_button_down(MouseButton::Right),
        // `Input.GetKey(KeyCode.LeftControl)` (306): the right control key does nothing here.
        ctrl_down: is_key_down(KeyCode::LeftControl),
        shift_down: is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift),
        // `UINavigationManager.Update`: Ctrl + Z reverts the last setting change, with Shift redoes.
        undo: is_key_down(KeyCode::LeftControl)
            && !is_key_down(KeyCode::LeftShift)
            && is_key_pressed(KeyCode::Z),
        redo: is_key_down(KeyCode::LeftControl)
            && is_key_down(KeyCode::LeftShift)
            && is_key_pressed(KeyCode::Z),
        // `GUIManager.Update`: Ctrl + C copies the target's species tag, Ctrl + V tags with it.
        copy_tag: is_key_down(KeyCode::LeftControl) && is_key_pressed(KeyCode::C),
        paste_tag: is_key_down(KeyCode::LeftControl) && is_key_pressed(KeyCode::V),
        backspace: key_repeat::key_pressed(KeyCode::Backspace),
        key_left: key_repeat::key_pressed(KeyCode::Left),
        key_right: key_repeat::key_pressed(KeyCode::Right),
        key_home: key_repeat::key_pressed(KeyCode::Home),
        key_end: key_repeat::key_pressed(KeyCode::End),
        key_delete: key_repeat::key_pressed(KeyCode::Delete),
        select_all_key: is_key_down(KeyCode::LeftControl) && is_key_pressed(KeyCode::A),
        enter: is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter),
        middle_down: is_mouse_button_down(MouseButton::Middle),
        middle_pressed: is_mouse_button_pressed(MouseButton::Middle),
        move_axis: {
            let axis = |plus: &[KeyCode], minus: &[KeyCode]| {
                let down = |keys: &[KeyCode]| keys.iter().any(|key| is_key_down(*key));
                f32::from(u8::from(down(plus))) - f32::from(u8::from(down(minus)))
            };
            Vec2::new(
                axis(&[KeyCode::Right, KeyCode::D], &[KeyCode::Left, KeyCode::A]),
                axis(&[KeyCode::Up, KeyCode::W], &[KeyCode::Down, KeyCode::S]),
            )
        },
        // `CameraManager.Update`: PageUp / PageDown / keypad minus rescale the camera speed.
        speed_scale_step: if is_key_pressed(KeyCode::PageUp) {
            1
        } else if is_key_pressed(KeyCode::PageDown) || is_key_pressed(KeyCode::KpSubtract) {
            -1
        } else {
            0
        },
        dt: get_frame_time(),
        zoom_key: if is_key_pressed(KeyCode::Equal) || is_key_pressed(KeyCode::KpAdd) {
            0.25
        } else if is_key_pressed(KeyCode::Minus) || is_key_pressed(KeyCode::KpSubtract) {
            -0.2
        } else {
            0.0
        },
    }
}

/// Draws the HUD overlay: world/playback information, species legend, controls
/// help and the selected-bibite panel.
pub(super) fn draw_overlay(app: &App) {
    const TEXT: Color = Color::new(0.90, 0.93, 0.96, 1.0);
    const DIM: Color = Color::new(0.62, 0.68, 0.75, 1.0);
    const ACCENT: Color = Color::new(1.0, 0.72, 0.32, 1.0);
    let panel = Color::new(0.02, 0.03, 0.05, 0.78);
    let screen_w = screen_width();
    let screen_h = screen_height();

    if app.show_hud {
        // Top-left: world + playback HUD.
        draw_rectangle(12.0, 12.0, 740.0, 152.0, panel);
        draw_text(
            format!("RUSTibites viewer - {}", app.label),
            24.0,
            38.0,
            22.0,
            TEXT,
        );
        if app.selection.is_some() {
            draw_text("click empty space to deselect", 24.0, 60.0, 16.0, DIM);
        } else {
            draw_text("click a bibite to inspect it", 24.0, 60.0, 16.0, DIM);
        }
        let state = if app.paused { "PAUSED" } else { "running" };
        draw_text(
            format!(
                "sim {}   tick {}   {:.0} TPS (sim/real x{:.2})   {}x speed   {}",
                format_clock(app.simulated_time()),
                app.world_tick(),
                app.time_keeper.tps(),
                app.time_keeper.sim_seconds_per_second(),
                app.speed,
                state,
            ),
            24.0,
            84.0,
            18.0,
            TEXT,
        );
        let hud = &app.hud;
        draw_text(
            format!(
                "pop {}  (+{} corpses)   eggs {}   species {}   gen mean {:.1}   age mean {:.2} h   seed {}",
                hud.population,
                hud.corpses,
                hud.eggs,
                hud.species,
                hud.generation_mean,
                hud.age_mean_hours,
                app.seed,
            ),
            24.0,
            108.0,
            18.0,
            TEXT,
        );
        draw_text(
            format!(
                "plants {} ({:.0} E)   meat {} ({:.0} E)   fps {}   zoom {:.2} px/u",
                hud.plant_pellets,
                hud.plant_biomass,
                hud.meat_pellets,
                hud.meat_biomass,
                app.fps,
                app.camera.zoom,
            ),
            24.0,
            132.0,
            18.0,
            TEXT,
        );
        draw_text(
            format!(
                "view {}   grid {}   zones {}   pellets {}   phero {}   threads {}",
                view_mode_label(app.view_mode),
                on_off(app.scene_options.grid),
                on_off(app.scene_options.zones),
                on_off(app.scene_options.pellets),
                on_off(app.scene_options.pheromones),
                app.world.threads(),
            ),
            24.0,
            156.0,
            15.0,
            DIM,
        );

        draw_species_legend(app);

        // Bottom: two-line controls help.
        draw_rectangle(
            12.0,
            screen_h - 58.0,
            (screen_w - 24.0).max(10.0),
            46.0,
            panel,
        );
        draw_text(
            "drag pan | wheel zoom | space pause | . step | 1-8 speed | \
             click select | Esc deselect/close",
            24.0,
            screen_h - 38.0,
            16.0,
            DIM,
        );
        draw_text(
            "F fit world | B fit bibites | R reset | G grid | Z zones | P pellets | \
             O pheromones | H hud | F12 screenshot",
            24.0,
            screen_h - 18.0,
            16.0,
            DIM,
        );

        if app.paused {
            let label = "PAUSED";
            let size = 34.0;
            let dimensions = measure_text(label, None, size as u16, 1.0);
            draw_text(
                label,
                (screen_w - dimensions.width) * 0.5,
                54.0,
                size,
                ACCENT,
            );
        }

        draw_selection_panel(app);
    } else {
        draw_text("HUD hidden - press H to show", 24.0, 34.0, 18.0, DIM);
        if app.paused {
            draw_text("PAUSED", 24.0, 62.0, 22.0, ACCENT);
        }
        draw_selection_panel(app);
    }
}

/// Species legend: a colour chip + name + live count per active species.
pub(super) fn draw_species_legend(app: &App) {
    const TEXT: Color = Color::new(0.90, 0.93, 0.96, 1.0);
    const DIM: Color = Color::new(0.62, 0.68, 0.75, 1.0);
    const PANEL: Color = Color::new(0.02, 0.03, 0.05, 0.75);

    let legend = &app.hud.species_legend;
    if legend.is_empty() {
        return;
    }
    let row_height = 20.0;
    let height = 34.0 + legend.len() as f32 * row_height;
    draw_rectangle(12.0, 176.0, 380.0, height, PANEL);
    draw_text("species legend", 24.0, 198.0, 16.0, DIM);
    for (index, entry) in legend.iter().enumerate() {
        let baseline = 198.0 + row_height * (index as f32 + 1.0);
        draw_rectangle(
            24.0,
            baseline - 12.0,
            12.0,
            12.0,
            to_color([
                f32::from(entry.color[0]) / 255.0,
                f32::from(entry.color[1]) / 255.0,
                f32::from(entry.color[2]) / 255.0,
                1.0,
            ]),
        );
        draw_text(
            format!("#{} {}", entry.id, entry.name),
            44.0,
            baseline,
            15.0,
            TEXT,
        );
        draw_text(format!("{}", entry.count), 344.0, baseline, 15.0, DIM);
    }
}

pub(super) fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

pub(super) fn view_mode_label(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::Bibites => "bibites",
        ViewMode::World => "world",
        ViewMode::Manual => "manual",
    }
}

/// Draws the selected-bibite info panel (top-right).
pub(super) fn draw_selection_panel(app: &App) {
    const TEXT: Color = Color::new(0.90, 0.93, 0.96, 1.0);
    const DIM: Color = Color::new(0.62, 0.68, 0.75, 1.0);
    const PANEL: Color = Color::new(0.02, 0.03, 0.05, 0.82);

    let width = 360.0;
    let x = screen_width() - width - 12.0;
    let y = 12.0;
    let Some(panel) = &app.selection else {
        draw_rectangle(x, y, width, 48.0, PANEL);
        draw_text("no selection", x + 14.0, y + 30.0, 17.0, DIM);
        return;
    };

    let species = match panel.species_id {
        Some(id) => format!("#{id} {}", panel.species_name),
        None => panel.species_name.clone(),
    };
    let color = to_color([panel.color[0], panel.color[1], panel.color[2], 1.0]);
    let outputs = &panel.brain_outputs;
    let rows: [(&str, String); 15] = [
        ("id", format!("{}", panel.target)),
        ("species", species),
        ("generation", format!("{}", panel.generation)),
        (
            "age",
            format!(
                "{:.0} min ({:.2} h)",
                panel.age_seconds / 60.0,
                panel.age_seconds / 3600.0
            ),
        ),
        (
            "energy",
            format!(
                "{:.0} / {:.0} E ({:.0}%)",
                panel.energy,
                panel.max_energy,
                ratio(panel.energy, panel.max_energy) * 100.0,
            ),
        ),
        (
            "health",
            format!(
                "{:.0} / {:.0} HP ({:.0}%)",
                panel.health,
                panel.max_health,
                ratio(panel.health, panel.max_health) * 100.0,
            ),
        ),
        (
            "stomach",
            format!("{:.1} / {:.1} u^2", panel.stomach, panel.stomach_capacity),
        ),
        (
            "fat",
            format!(
                "{:.1} / {:.1} u^2 (inflate {:.0}%)",
                panel.fat,
                panel.fat_max,
                panel.fat_inflate * 100.0,
            ),
        ),
        (
            "eggs",
            format!("{:.2} / {} ready", panel.egg_progress, panel.egg_capacity),
        ),
        ("diet", format!("{:.2} (0 herb / 1 carn)", panel.diet)),
        (
            "body",
            format!(
                "d1 {:.2} (gene {:.2}) | speed gene {:.2}",
                panel.size, panel.size_gene, panel.speed_gene
            ),
        ),
        (
            "brain",
            format!(
                "{} nodes | {} synapses",
                panel.brain_nodes, panel.brain_synapses
            ),
        ),
        (
            "outputs",
            format!(
                "accel {:+.2} | rot {:+.2}",
                outputs[BrainOutput::Accelerate.index()],
                outputs[BrainOutput::Rotate.index()],
            ),
        ),
        (
            "outputs",
            format!(
                "eat {:+.2} | bite {:+.2} | lay {:+.2}",
                outputs[BrainOutput::Want2Eat.index()],
                outputs[BrainOutput::Want2Attack.index()],
                outputs[BrainOutput::Want2Lay.index()],
            ),
        ),
        (
            "flags",
            match (panel.is_corpse, panel.is_mutant) {
                (true, _) => "corpse".to_owned(),
                (false, true) => "mutant outlier".to_owned(),
                (false, false) => "-".to_owned(),
            },
        ),
    ];
    let row_height = 21.0;
    let height = 30.0 + rows.len() as f32 * row_height;
    draw_rectangle(x, y, width, height, PANEL);
    let mut baseline = y + 30.0;
    draw_text("selected bibite", x + 14.0, baseline, 19.0, TEXT);
    for (label, value) in rows {
        baseline += row_height;
        draw_text(label, x + 14.0, baseline, 15.0, DIM);
        draw_text(&value, x + 108.0, baseline, 16.0, TEXT);
    }
    // Skin swatch.
    draw_rectangle(x + width - 38.0, y + 14.0, 24.0, 24.0, color);
}

/// `a / b`, or 0 when `b` is not positive.
pub(super) fn ratio(a: f32, b: f32) -> f32 {
    if b > 0.0 {
        (a / b).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Converts four `0..=1` channels to a macroquad colour.
pub(super) fn to_color([r, g, b, a]: [f32; 4]) -> Color {
    Color::new(
        r.clamp(0.0, 1.0),
        g.clamp(0.0, 1.0),
        b.clamp(0.0, 1.0),
        a.clamp(0.0, 1.0),
    )
}

/// Formats seconds as `HH:MM:SS.s` (simulation clock).
pub fn format_clock(seconds: f64) -> String {
    let total = seconds.max(0.0);
    let hours = (total / 3600.0).floor() as u64;
    let minutes = ((total - hours as f64 * 3600.0) / 60.0).floor() as u64;
    let residual = total - (hours * 3600 + minutes * 60) as f64;
    format!(
        "{hours:02}:{minutes:02}:{remaining:04.1}",
        remaining = residual
    )
}
