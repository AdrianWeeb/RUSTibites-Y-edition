//! SPEC-045: the «UI Scale» setting reaches the screen (the cached world HUD included).

use super::*;

const SCALE_ROW: &str = "UI Scale";

/// The committed native runtime UI plus the local fonts; `None` when the fonts are not extracted.
fn themed() -> Option<ThemedUi> {
    let atlas = ui::UiAssets::discover().ok().flatten()?;
    let fonts = ui::FontSet::load(&atlas).ok()?;
    let native = ui::resolve_repo_path(NATIVE_ATLAS);
    let mut runtime =
        ui_runtime::RuntimeUi::load_native(&native).expect("the committed native runtime capture");
    runtime.adopt_native_fixed_sessions();
    Some(ThemedUi {
        ui: atlas,
        fonts,
        runtime: Some(runtime),
    })
}

/// The committed interface capture, as the window uses it (no extracted art needed).
fn native_runtime() -> ui_runtime::RuntimeUi {
    let mut runtime = ui_runtime::RuntimeUi::load_native(&ui::resolve_repo_path(NATIVE_ATLAS))
        .expect("the committed native runtime capture");
    runtime.adopt_native_fixed_sessions();
    runtime
}

fn idle_app() -> App {
    App::new(
        LoadedWorld::load(None, 45, 4, 1).expect("fallback world"),
        Vec2::new(1920.0, 1080.0),
        None,
    )
}

fn rect_area(frame: &ui::UiFrame) -> f32 {
    frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            ui::UiDraw::Rect { size, .. } => Some(size.x * size.y),
            _ => None,
        })
        .sum()
}

fn reuse(cache: &mut Option<CachedUiFrame>, app: &App, themed: &ThemedUi) -> Arc<ui::UiFrame> {
    build_or_reuse_ui_frame(cache, app, themed, 1920.0, 1080.0, FrameInput::default())
}

#[test]
fn an_idle_hud_is_rebuilt_when_the_ui_scale_changes() {
    let Some(themed) = themed() else {
        return; // fonts are local-only
    };
    let app = idle_app();
    let mut cache = None;
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let normal = reuse(&mut cache, &app, &themed);
    assert!(cache.is_some(), "the idle HUD is cacheable");
    assert!(Arc::ptr_eq(&normal, &reuse(&mut cache, &app, &themed)));

    ui::set_ui_scale_settings(true, 1.0, 0.5);
    let small = reuse(&mut cache, &app, &themed);
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    assert!(!Arc::ptr_eq(&normal, &small), "the old frame was reused");
    assert!((small.scale - 0.5).abs() < 1e-6, "{}", small.scale);
    assert!(
        rect_area(&small) < rect_area(&normal),
        "{} vs {}",
        rect_area(&small),
        rect_area(&normal)
    );
}

#[test]
fn the_screen_resolution_settings_also_rebuild_the_idle_hud() {
    let Some(themed) = themed() else {
        return;
    };
    let app = idle_app();
    let mut cache = None;
    ui::set_ui_scale_settings(false, 1.0, 1.0);
    let manual = reuse(&mut cache, &app, &themed);
    ui::set_ui_scale_settings(false, 2.0, 1.0);
    let doubled = reuse(&mut cache, &app, &themed);
    assert!(!Arc::ptr_eq(&manual, &doubled));
    assert!((doubled.scale - 2.0).abs() < 1e-6);
    // «Automatically Detect» on: 1920x1080 resolves to 1.0 whatever the manual factor says.
    ui::set_ui_scale_settings(true, 2.0, 1.0);
    let automatic = reuse(&mut cache, &app, &themed);
    assert!(!Arc::ptr_eq(&doubled, &automatic));
    assert!((automatic.scale - 1.0).abs() < 1e-6);
    ui::set_ui_scale_settings(false, 2.0, 1.0);
    let manual_again = reuse(&mut cache, &app, &themed);
    assert!(!Arc::ptr_eq(&automatic, &manual_again));
    assert!((manual_again.scale - 2.0).abs() < 1e-6);
    ui::set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn picking_ui_scale_in_the_settings_list_reaches_the_world_hud() {
    use crate::ui::DropdownTarget as Target;
    let dir = std::env::temp_dir().join(format!("rustibites-uiscale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu = menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    let row = user_settings::index_of(SCALE_ROW).expect("the setting");
    let mut app = idle_app();

    ui::set_ui_scale_settings(true, 1.0, 1.0);
    menu.open_dropdown_list(Target::Setting(row as u16), [900.0, 300.0, 200.0, 40.0]);
    menu.pick_dropdown_list(0); // Smaller (0.5)
    apply_user_settings(&mut app, menu.user_settings());
    assert_eq!(ui::ui_scale_settings().2, 0.5);
    menu.open_dropdown_list(Target::Setting(row as u16), [900.0, 300.0, 200.0, 40.0]);
    menu.pick_dropdown_list(4); // Larger (1.25)
    apply_user_settings(&mut app, menu.user_settings());
    assert_eq!(ui::ui_scale_settings().2, 1.25);

    if let Some(themed) = themed() {
        let mut cache = None;
        let large = reuse(&mut cache, &app, &themed);
        assert!((large.scale - 1.25).abs() < 1e-6);
        menu.open_dropdown_list(Target::Setting(row as u16), [900.0, 300.0, 200.0, 40.0]);
        menu.pick_dropdown_list(0);
        apply_user_settings(&mut app, menu.user_settings());
        let small = reuse(&mut cache, &app, &themed);
        assert!(
            (small.scale - 0.5).abs() < 1e-6,
            "next frame after the pick"
        );
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_default_scale_keeps_the_same_idle_hud_frame() {
    let Some(themed) = themed() else {
        return;
    };
    let app = idle_app();
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let mut cache = None;
    let cached = reuse(&mut cache, &app, &themed);
    let fresh = build_ui_frame(&app, &themed, 1920.0, 1080.0);
    assert_eq!(cached.scale.to_bits(), fresh.scale.to_bits());
    assert_eq!(format!("{:?}", cached.draws), format!("{:?}", fresh.draws));
    assert!(Arc::ptr_eq(&cached, &reuse(&mut cache, &app, &themed)));
}

/// SPEC-064 A (D1): no world is open; the pick is the scale of the next frame of the title menu, and the buttons answer where that frame has them.
#[test]
fn a_scale_picked_in_the_title_menu_applies_without_opening_a_world() {
    use crate::ui::DropdownTarget as Target;
    let dir = std::env::temp_dir().join(format!("rustibites-titlescale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu = menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    let index = |label: &str| user_settings::index_of(label).expect("the setting");
    let runtime = native_runtime();
    let anchor = [900.0, 300.0, 200.0, 40.0];
    // The player's own preferences may hold any scale: start from the game's defaults.
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    for label in [
        "Automatically Detect Screen Resolution",
        "Screen Resolution",
        SCALE_ROW,
    ] {
        menu.menu_command(ui::MenuCommand::SettingReset(index(label) as u16));
    }
    title_settings_frame(&menu);
    assert!(!title_settings_frame(&menu), "nothing changed: no repaint");
    let (width, height) = (1920.0, 1057.0);
    let own = height / 1080.0;

    for (pick, scale) in [0.5, 0.75, 1.0, 1.15, 1.25].into_iter().enumerate().rev() {
        menu.open_dropdown_list(Target::Setting(index(SCALE_ROW) as u16), anchor);
        menu.pick_dropdown_list(pick);
        assert!(title_settings_frame(&menu), "UI Scale {scale}: no repaint");
        assert!(!title_settings_frame(&menu), "one repaint per change");
        let got = ui::UiFrame::scaler(width, height);
        assert!((got - own * scale).abs() < 1e-5, "{scale}: {got}");
        let buttons = runtime.menu_button_rects(width, height);
        assert_eq!(buttons.len(), 9);
        for (row, (pos, size)) in buttons.into_iter().enumerate() {
            let centre = pos + size * 0.5;
            assert_eq!(
                menu.hit_row(centre.x, centre.y, width, height, Some(&runtime)),
                Some(row),
                "UI Scale {scale}"
            );
        }
    }

    // Screen Resolution, then the check box back on.
    menu.open_dropdown_list(Target::Setting(index(SCALE_ROW) as u16), anchor);
    menu.pick_dropdown_list(2);
    title_settings_frame(&menu);
    menu.open_dropdown_list(Target::Setting(index("Screen Resolution") as u16), anchor);
    menu.pick_dropdown_list(4);
    assert!(title_settings_frame(&menu), "Screen Resolution: no repaint");
    assert!((ui::UiFrame::scaler(width, height) - 1.333).abs() < 1e-5);
    let automatic = index("Automatically Detect Screen Resolution") as u16;
    menu.menu_command(ui::MenuCommand::SettingToggle(automatic));
    assert!(title_settings_frame(&menu), "the check box: no repaint");
    assert!((ui::UiFrame::scaler(width, height) - own).abs() < 1e-5);
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let _ = std::fs::remove_dir_all(dir);
}

/// SPEC-064 B (D2): a picked Screen Resolution applies at once and stays; the check box gives the window's own factor back.
#[test]
fn a_picked_screen_resolution_wins_over_the_automatic_detection() {
    let mut settings = user_settings::UserSettings::load(None);
    let automatic = user_settings::index_of("Automatically Detect Screen Resolution").expect("it");
    let resolution = user_settings::index_of("Screen Resolution").expect("it");
    settings.reset(user_settings::index_of(SCALE_ROW).expect("it"));
    let sizes = [
        (1920.0_f32, 1057.0_f32),
        (2560.0, 1080.0),
        (1280.0, 720.0),
        (1920.0, 1080.0),
    ];
    for (pick, factor) in [0.667_f32, 0.711, 0.833, 1.0, 1.333, 2.0]
        .into_iter()
        .enumerate()
    {
        settings.set(automatic, user_settings::Value::Bool(true));
        settings.pick_choice(resolution, pick);
        apply_ui_scale(&settings);
        assert!(!settings.flag("Automatically Detect Screen Resolution"));
        for (width, height) in sizes {
            // The pick does not follow the window: a resize keeps it.
            assert_eq!(ui::UiFrame::scaler(width, height), factor);
        }
        settings.toggle(automatic);
        apply_ui_scale(&settings);
        for (width, height) in sizes {
            let own = (height / 1080.0).min(width / 1920.0);
            assert_eq!(ui::UiFrame::scaler(width, height), own);
        }
        assert_eq!(settings.current_choice(resolution), Some(pick));
    }
    // A choice that is not in the list, and the pick of another list, leave the check box alone.
    settings.pick_choice(resolution, 99);
    settings.pick_choice(user_settings::index_of(SCALE_ROW).expect("it"), 1);
    assert!(settings.flag("Automatically Detect Screen Resolution"));
    ui::set_ui_scale_settings(true, 1.0, 1.0);
}

/// SPEC-064 D2: a picked resolution lasts, so the largest one in a small window must leave the way back within reach: the Settings button of the title and
/// of the pause menu, and, scrolling the page, the check box and the list.
#[test]
fn the_largest_resolution_leaves_the_way_back_on_the_screen() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    let dir = std::env::temp_dir().join(format!("rustibites-wayback-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let row = |label: &str| user_settings::index_of(label).expect("the setting") as u16;
    let wanted = [
        ui::UiAction::Menu(ui::MenuCommand::SettingToggle(row(
            "Automatically Detect Screen Resolution",
        ))),
        ui::UiAction::DropdownOpen(ui::DropdownTarget::Setting(row("Screen Resolution"))),
        ui::UiAction::Menu(ui::MenuCommand::Back),
    ];
    for (width, height) in [(1920.0_f32, 1057.0_f32), (1366.0, 768.0), (1280.0, 720.0)] {
        ui::set_ui_scale_settings(false, 2.0, 1.25);
        let on_screen = |frame: &ui::UiFrame| -> Vec<ui::UiAction> {
            frame
                .hits
                .iter()
                .map(|(_, pos, size)| *pos + *size * 0.5)
                .filter(|at| at.x > 0.0 && at.y > 0.0 && at.x < width && at.y < height)
                .filter_map(|at| frame.action_at(at))
                .collect()
        };
        let (pos, size) = runtime.menu_button_rects(width, height)[4];
        let settings = pos + size * 0.5;
        assert!(
            settings.y > 0.0 && settings.y < height && settings.x < width,
            "the title's Settings button at {settings:?} of {width} x {height}"
        );

        let mut menu = menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
        menu.open_view_for_capture(menu::MenuView::Settings);
        let mut seen = Vec::new();
        for _ in 0..60 {
            let frame = runtime
                .build_menu_view_frame(&menu, &assets, width, height, None)
                .expect("the settings page");
            seen.extend(on_screen(&frame));
            menu.scroll_list(40.0);
        }
        for action in wanted {
            assert!(seen.contains(&action), "{action:?} at {width} x {height}");
        }

        let mut app = App::new(
            LoadedWorld::load(None, 45, 4, 1).expect("fallback world"),
            Vec2::new(width, height),
            None,
        );
        app.refresh_overlay(0.0);
        app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::OpenEscapeMenu)]);
        let frame = window::build_ui_frame_from(&app, Some(&runtime), &assets, None, width, height);
        let actions = on_screen(&frame);
        assert!(
            actions
                .iter()
                .any(|action| format!("{action:?}").contains("Settings")),
            "the pause menu at {width} x {height}: {actions:?}"
        );
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let _ = std::fs::remove_dir_all(dir);
}

/// The texts of `frame` with the rectangle each takes (an estimated width, the one the layout uses without the fonts): `[x0, y0, x1, y1]`.
fn texts(frame: &ui::UiFrame) -> Vec<(&str, [f32; 4])> {
    frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            ui::UiDraw::Text { text, pos, px, .. } => Some((
                text.as_str(),
                [
                    pos.x,
                    pos.y,
                    pos.x + text.chars().count() as f32 * px * 0.52,
                    pos.y + px,
                ],
            )),
            _ => None,
        })
        .collect()
}

/// No art, but the sprites these tests look for the place of.
fn blank_sprites() -> ui::UiAssets {
    let mut assets = ui::UiAssets::empty();
    for name in ["base_icon", "gray_panel", "InputFieldBackground"] {
        assets.add_blank_alias(name);
    }
    assets
}

/// Where the flat rectangles and the sprites of `frame` are: `[x, y, w, h]`.
fn rects(frame: &ui::UiFrame) -> Vec<[f32; 4]> {
    frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            ui::UiDraw::Rect { pos, size, .. }
            | ui::UiDraw::NineSlice { pos, size, .. }
            | ui::UiDraw::Image { pos, size, .. } => Some([pos.x, pos.y, size.x, size.y]),
            _ => None,
        })
        .collect()
}

fn same_rect(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1.5)
}

/// SPEC-064 E (D5): the settings panel is as high on the Animator tab as on the Simulation tab at any scale.
#[test]
fn the_animator_tabs_panel_has_the_rectangle_of_the_simulation_tabs() {
    let runtime = native_runtime();
    let assets = blank_sprites();
    for (scale, w, h) in [
        (0.75_f32, 1920.0_f32, 1057.0_f32),
        (0.5, 1920.0, 1080.0),
        (1.0, 1920.0, 1080.0),
    ] {
        ui::set_ui_scale_settings(true, 1.0, scale);
        let factor = ui::UiFrame::scaler(w, h);
        // The boxes of the right hand column, back to front: the backdrop and the tab's own panel.
        let panels = |tab: u8| -> Vec<[f32; 4]> {
            let mut app = idle_app();
            app.panels.open(ui::PanelKind::WorldDynamics);
            app.dyn_panel.tab = tab;
            let frame = build_ui_frame_from(&app, Some(&runtime), &assets, None, w, h);
            rects(&frame)
                .into_iter()
                .filter(|rect| rect[0] > w * 0.4 && rect[2] > 980.0 * factor)
                .collect()
        };
        let (simulation, animator) = (panels(0), panels(4));
        ui::set_ui_scale_settings(true, 1.0, 1.0);
        assert_eq!(simulation.len(), 2, "scale {scale}: {simulation:?}");
        assert!(
            simulation.len() == animator.len()
                && simulation
                    .iter()
                    .zip(&animator)
                    .all(|(a, b)| same_rect(*a, *b)),
            "scale {scale}: Simulation {simulation:?}, Animator {animator:?}"
        );
    }
}

/// SPEC-064 F (D6): the scenario saver's form is centred in the canvas and each click area lies on the control drawn for it, in a world and in the title's
/// scenario editor.
#[test]
fn the_save_form_is_centred_and_answers_clicks_where_it_is_drawn() {
    let runtime = native_runtime();
    let assets = blank_sprites();
    let mut problems = Vec::new();
    for (scale, w, h) in [
        (1.0_f32, 1920.0_f32, 1080.0_f32),
        (0.5, 1920.0, 1080.0),
        (0.75, 1920.0, 1057.0),
        (1.25, 1920.0, 1080.0),
        (1.0, 1600.0, 1200.0),
        (1.0, 2560.0, 1080.0),
        (1.0, 1366.0, 768.0),
        (1.0, 1000.0, 1000.0),
    ] {
        ui::set_ui_scale_settings(true, 1.0, scale);
        let factor = ui::UiFrame::scaler(w, h);
        let mut app = idle_app();
        app.panels.open(ui::PanelKind::WorldDynamics);
        app.apply_ui_actions(&[ui::UiAction::DynSaveScenario]);
        let saver = app.scenario_saver.as_mut().expect("the form is open");
        saver.name = "My desert".to_owned();
        saver.description = "Dry".to_owned();
        let mut world = ui::UiFrame::new(factor);
        runtime.emit_scenario_saver(&mut world, &app, &assets, None, w, h);
        let menu = menu::MenuState::blank_save_form_for_test(std::path::Path::new("no-saves"));
        let title = runtime
            .build_menu_view_frame(&menu, &assets, w, h, None)
            .expect("the scenario editor");
        for (place, frame, first) in [("world", &world, 45_010), ("title", &title, 43_300)] {
            let at = format!("{place}, scale {scale}, {w} x {h}");
            let drawn = rects(frame);
            // The framed panel under the buttons is 1100 x 478; with them the form is 558 high.
            let Some(panel) = drawn.iter().find(|rect| {
                (rect[2] - 1100.0 * factor).abs() < 2.0 && (rect[3] - 478.1 * factor).abs() < 2.0
            }) else {
                problems.push(format!("{at}: the panel is not drawn"));
                continue;
            };
            let centre = [
                panel[0] + panel[2] / 2.0,
                panel[1] + panel[3] - 558.1 * factor / 2.0,
            ];
            if (centre[0] - w / 2.0).abs() > 2.0 || (centre[1] - h / 2.0).abs() > 24.0 * factor {
                problems.push(format!("{at}: the form is centred on {centre:?}"));
            }
            // Name, description, Save (the title's nameless scenario cannot be saved), back, refresh.
            for (id, what) in [
                (0, "the name"),
                (1, "the description"),
                (2, "Save"),
                (3, "Back"),
                (4, "the refresh"),
            ] {
                let Some((_, pos, size)) = frame.hits.iter().find(|hit| hit.0 == first + id) else {
                    if place == "world" || id != 2 {
                        problems.push(format!("{at}: {what} has no click area"));
                    }
                    continue;
                };
                let area = [pos.x, pos.y, size.x, size.y];
                if !drawn.iter().any(|rect| same_rect(*rect, area)) {
                    problems.push(format!(
                        "{at}: {what} answers at {area:?}, nothing is there"
                    ));
                }
            }
        }
        // What is typed is drawn in its field.
        for (wanted, id) in [("My desert", 45_010), ("Dry", 45_011)] {
            let (_, pos, size) = world.hits.iter().find(|hit| hit.0 == id).expect("a field");
            let inside = texts(&world).iter().any(|(text, [x, y, ..])| {
                text.starts_with(wanted)
                    && *x >= pos.x
                    && *x <= pos.x + size.x
                    && *y >= pos.y - 2.0
                    && *y <= pos.y + size.y
            });
            if !inside {
                problems.push(format!(
                    "scale {scale}, {w} x {h}: {wanted:?} is not in its field"
                ));
            }
        }
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    assert!(problems.is_empty(), "{problems:#?}");
}

/// SPEC-079 A (D1, D2): the form has the places of the original's. The numbers were measured in a 1536 x 864 picture of the game with the name of a
/// shipped scenario typed, whose warning makes the form taller.
#[test]
fn the_save_form_has_the_places_of_the_original() {
    let runtime = native_runtime();
    let assets = blank_sprites();
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let (w, h) = (1536.0_f32, 864.0_f32);
    let mut app = idle_app();
    app.apply_ui_actions(&[ui::UiAction::DynSaveScenario]);
    let build = |app: &App| {
        let mut frame = ui::UiFrame::new(ui::UiFrame::scaler(w, h));
        runtime.emit_scenario_saver(&mut frame, app, &assets, None, w, h);
        frame
    };
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= 1.5);
    let area = |frame: &ui::UiFrame, id: ui::UiId| {
        frame
            .hits
            .iter()
            .find(|hit| hit.0 == id)
            .map(|(_, pos, size)| [pos.x, pos.y, size.x, size.y])
    };
    // Measured (x, y, width, height). The buttons are 72 high, the last 8 under the panel.
    let back = [344.0, 183.0, 72.0, 72.0];
    let save = [1120.0, 183.0, 72.0, 72.0];
    let panel = [328.0, 247.0, 880.0, 399.0];

    let saver = app.scenario_saver.as_mut().expect("the form");
    saver.name = "Default".to_owned();
    saver.official = vec!["default".to_owned()];
    let frame = build(&app);
    let drawn = rects(&frame);
    for (what, wanted) in [
        ("Cancel", back),
        ("Save", save),
        ("the panel", panel),
        ("the refresh", [873.6, 295.6, 28.0, 28.0]),
        ("the description", [348.0, 378.0, 480.0, 249.0]),
    ] {
        assert!(
            drawn.iter().any(|rect| near(*rect, wanted)),
            "{what} is not at {wanted:?}: {drawn:?}"
        );
    }
    assert!(near(area(&frame, 45_013).expect("Cancel answers"), back));
    assert_eq!(area(&frame, 45_012), None, "Save is disabled");

    // A free name: the form is shorter around the same centre, and Save answers on the right.
    app.scenario_saver.as_mut().expect("the form").name = "My desert".to_owned();
    let frame = build(&app);
    let save_at = area(&frame, 45_012).expect("Save answers");
    let back_at = area(&frame, 45_013).expect("Cancel answers");
    assert!(near(save_at, [1120.0, 191.6, 72.0, 72.0]), "{save_at:?}");
    assert!(near(back_at, [344.0, 191.6, 72.0, 72.0]), "{back_at:?}");
}

/// SPEC-064 G (D7): the HUD's time panel is as wide as its text and grows to the left.
#[test]
fn the_time_panel_grows_to_the_left_with_its_text() {
    let runtime = native_runtime();
    let assets = blank_sprites();
    for (scale, w, h) in [(0.75_f32, 1920.0_f32, 1057.0_f32), (1.0, 1920.0, 1080.0)] {
        ui::set_ui_scale_settings(true, 1.0, scale);
        let factor = ui::UiFrame::scaler(w, h);
        // `(the panel, its first line)` with `seconds` simulated.
        let shown = |seconds: f64, wanted: &str| -> ([f32; 4], [f32; 4]) {
            let mut app = idle_app();
            app.world.set_simulated_time(seconds);
            let frame = build_ui_frame_from(&app, Some(&runtime), &assets, None, w, h);
            let line = texts(&frame)
                .iter()
                .find(|(text, _)| *text == wanted)
                .unwrap_or_else(|| panic!("{wanted} is not drawn"))
                .1;
            let panel = rects(&frame)
                .into_iter()
                .filter(|rect| {
                    (rect[3] - 60.0 * factor).abs() < 1.0
                        && rect[2] > 100.0 * factor
                        && rect[0] <= line[0]
                        && rect[0] + rect[2] > line[0]
                })
                .min_by(|a, b| a[2].total_cmp(&b[2]))
                .expect("the time panel is drawn");
            (panel, line)
        };
        let (short, _) = shown(20.0, "Time: 00:00:20");
        let (long, line) = shown(1023.0 * 3600.0 + 11.0 * 60.0 + 21.0, "Time: 1023:11:21");
        ui::set_ui_scale_settings(true, 1.0, 1.0);
        let edges = |rect: [f32; 4]| (rect[0], rect[0] + rect[2]);
        assert!(
            (edges(long).1 - edges(short).1).abs() < 0.5,
            "scale {scale}: the right edge moved ({short:?}, {long:?})"
        );
        assert!(
            line[0] >= edges(long).0 + 19.0 * factor && line[2] <= edges(long).1 - 9.0 * factor,
            "scale {scale}: {line:?} is not inside {long:?}"
        );
    }
}

/// SPEC-064 H (D8): at 1920 x 1080 and scale 1 the time panel of a world that starts is where the capture has it.
#[test]
fn a_time_that_fits_leaves_the_time_panel_where_the_capture_has_it() {
    let Some(themed) = themed() else {
        return; // fonts are local-only
    };
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let frame = build_ui_frame(&idle_app(), &themed, 1920.0, 1080.0);
    let line = texts(&frame)
        .into_iter()
        .find(|(text, _)| *text == "Time: 00:00:00")
        .expect("the time is drawn")
        .1;
    assert!((line[0] - 1533.84).abs() < 0.01, "{line:?}");
}

/// SPEC-064 G (D7): the values of the Load card end at the right edge of its column and no text of a line runs over another.
#[test]
fn the_load_cards_lines_make_room_for_their_values() {
    let runtime = native_runtime();
    let assets = blank_sprites();
    let dir = std::env::temp_dir().join(format!("rustibites-loadcard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut app = idle_app();
    app.world.settings.independents.simulation_size = 15_000.0;
    app.storage = bibites_io::storage::StoragePaths::new(dir.clone());
    app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::OpenSavePanel)]);
    app.save_named("a world");
    let mut menu = menu::MenuState::new(None, &dir.join("Savefiles"))
        .with_private_settings(&dir.join("s.json"));
    menu.open_view_for_capture(menu::MenuView::LoadGame);
    menu.reload_saves();
    menu.menu_command(ui::MenuCommand::SelectSave(0));
    let mut problems = Vec::new();
    for (scale, w, h) in [
        (1.0_f32, 1920.0_f32, 1080.0_f32),
        (0.75, 1920.0, 1057.0),
        (0.5, 1920.0, 1080.0),
        (1.25, 1920.0, 1080.0),
    ] {
        ui::set_ui_scale_settings(true, 1.0, scale);
        let frame = runtime
            .build_menu_view_frame(&menu, &assets, w, h, None)
            .expect("the load screen");
        let all = texts(&frame);
        let find = |wanted: &str| {
            all.iter()
                .find(|(text, _)| text.trim() == wanted)
                .unwrap_or_else(|| panic!("scale {scale}: {wanted} is not drawn"))
                .1
        };
        let pellets = app.world.pellets.len().to_string();
        let (size, edge) = (find("15.000 ku"), find(&pellets)[2]);
        if (size[2] - edge).abs() > 2.0 {
            problems.push(format!(
                "scale {scale}: 15.000 ku ends at {}, the column at {edge}",
                size[2]
            ));
        }
        // The texts of the card's lines (the title's own texts are under the panel).
        let labels = [
            "Version:",
            "Last edit:",
            "Sim Time:",
            "Sim Size:",
            "Number of Bibites:",
            "Number of Pellets:",
        ];
        let card: Vec<_> = all
            .iter()
            .filter(|(text, rect)| {
                labels.contains(&text.trim())
                    || labels.iter().any(|label| {
                        (find(label)[1] - rect[1]).abs() < 1.0 && rect[0] > find("Version:")[0]
                    })
            })
            .collect();
        for (index, (a, ra)) in card.iter().enumerate() {
            for (b, rb) in &card[index + 1..] {
                let over = |i: usize| ra[i + 2].min(rb[i + 2]) - ra[i].max(rb[i]);
                if over(0) > 2.0 && over(1) > 2.0 {
                    problems.push(format!(
                        "scale {scale}: {a:?} {ra:?} runs over {b:?} {rb:?}"
                    ));
                }
            }
        }
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(problems.is_empty(), "{problems:#?}");
}
