//! SPEC-065: what a screen covers does not answer clicks.
//!
//! The interface capture is in the repository, so these tests need neither extracted art nor `testdata/`: without the art the sprites fall back to flat
//! rectangles at the same places.

use super::*;
use crate::menu::{MenuState, MenuView};
use crate::ui::{ControlCommand, InspectorTab, MenuCommand, PanelKind, ToolKind, UiAction, UiDraw};

const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);

fn native_runtime() -> ui_runtime::RuntimeUi {
    let mut runtime = ui_runtime::RuntimeUi::load_native(&ui::resolve_repo_path(NATIVE_ATLAS))
        .expect("the committed native runtime capture");
    runtime.adopt_native_fixed_sessions();
    runtime
}

/// A scenario written by the test: the scenario editor opens on one.
fn scenario_in(dir: &std::path::Path) -> std::path::PathBuf {
    let settings = bibites_core::settings::SimSettings::game_defaults();
    let file = bibites_io::ScenarioSettingsFile {
        scenario: settings.scenario.clone(),
        independents: None,
        recommended: Some(settings.independents.clone()),
        materials: settings.materials,
        zones: Vec::new(),
        zone_groups: Vec::new(),
        spawns: Vec::new(),
        changers: Vec::new(),
        challenge: None,
        extra: Default::default(),
        scalar_extras: Default::default(),
        material_extras: Default::default(),
        zone_extras: Vec::new(),
        clamped_fields: Vec::new(),
    };
    let path = dir.join("Default.zip");
    bibites_io::storage::create_scenario(&path, "Default", "", &file, Default::default())
        .expect("a scenario");
    path
}

fn menu_at(view: MenuView, name: &str) -> MenuState {
    let dir = std::env::temp_dir().join(format!("rustibites-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let scenario = (view == MenuView::ScenarioEditor).then(|| scenario_in(&dir));
    let mut menu = MenuState::new(scenario, &dir).with_private_settings(&dir.join("s.json"));
    menu.open_view_for_capture(view);
    menu
}

/// The screens that hide the title's buttons while the capture still holds them.
const COVERING: [MenuView; 5] = [
    MenuView::Settings,
    MenuView::Library,
    MenuView::Achievements,
    MenuView::Tools,
    MenuView::Credits,
];

/// The rectangle of what covers everything under it: an opaque picture. Panels are drawn from alpha 225 up; the dimming veils stop at 170.
fn opaque(draw: &UiDraw) -> Option<(Vec2, Vec2)> {
    match draw {
        UiDraw::Rect { pos, size, color } if color[3] > 200 => Some((*pos, *size)),
        UiDraw::NineSlice {
            pos, size, tint, ..
        } if tint[3] > 200 => Some((*pos, *size)),
        _ => None,
    }
}

/// The controls of `frame` that take a click at their centre although something opaque, clearly larger than them, was drawn over them.
fn covered_controls(frame: &ui::UiFrame) -> Vec<String> {
    assert_eq!(
        frame.hits.len(),
        frame.hit_draws.len(),
        "a click area was added behind `UiFrame::hit` and `append`"
    );
    let mut found = Vec::new();
    for ((id, pos, size), drawn) in frame.hits.iter().zip(&frame.hit_draws) {
        let centre = *pos + *size * 0.5;
        if frame.widget_at(centre) != Some(*id) {
            continue;
        }
        let Some(action) = frame.action_at(centre) else {
            continue;
        };
        if action == UiAction::Consume {
            continue;
        }
        let cover = frame
            .draws
            .iter()
            .skip(*drawn)
            .filter_map(opaque)
            .find(|(p, s)| {
                p.x <= pos.x + 0.5
                    && p.y <= pos.y + 0.5
                    && p.x + s.x >= pos.x + size.x - 0.5
                    && p.y + s.y >= pos.y + size.y - 0.5
                    && s.x * s.y > 1.6 * size.x * size.y
            });
        if let Some(cover) = cover {
            found.push(format!("{action:?} at {pos:?} {size:?} under {cover:?}"));
        }
    }
    found
}

/// The opaque panels of `frame` (from 150 x 60 pixels up) with a point where a click goes through to the world.
fn leaking_panels(frame: &ui::UiFrame) -> Vec<String> {
    const GRID: usize = 12;
    let mut found = Vec::new();
    for (pos, size) in frame.draws.iter().filter_map(opaque) {
        if size.x < 150.0 || size.y < 60.0 {
            continue;
        }
        let through = (0..GRID * GRID)
            .map(|cell| {
                let part = |index: usize| (index as f32 + 0.5) / GRID as f32;
                Vec2::new(
                    pos.x + size.x * part(cell % GRID),
                    pos.y + size.y * part(cell / GRID),
                )
            })
            .filter(|at| at.x >= 0.0 && at.y >= 0.0 && at.x < SCREEN.x && at.y < SCREEN.y)
            .find(|at| frame.widget_at(*at).is_none());
        if let Some(at) = through {
            found.push(format!("{pos:?} {size:?} at {at:?}"));
        }
    }
    found
}

#[test]
fn the_screens_that_cover_the_title_take_no_click_for_its_buttons() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    for view in COVERING {
        let mut menu = menu_at(view, "covered-title");
        let tabs = if view == MenuView::Settings { 5 } else { 1 };
        for tab in 0..tabs {
            if view == MenuView::Settings {
                menu.menu_command(MenuCommand::SettingsTab(tab));
            }
            for scale in [0.5, 0.75, 1.0, 1.25] {
                ui::set_ui_scale_settings(true, 1.0, scale);
                let frame = runtime
                    .build_menu_view_frame(&menu, &assets, SCREEN.x, SCREEN.y, None)
                    .expect("the screen");
                let title: Vec<_> = frame
                    .actions
                    .iter()
                    .filter(|(_, action)| format!("{action:?}").contains("MainButton"))
                    .collect();
                assert!(
                    title.is_empty(),
                    "{view:?} tab {tab} scale {scale}: {title:?}"
                );
            }
        }
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn the_screens_that_cover_the_title_keep_their_own_controls() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    for view in COVERING {
        let menu = menu_at(view, "own-controls");
        let frame = runtime
            .build_menu_view_frame(&menu, &assets, SCREEN.x, SCREEN.y, None)
            .expect("the screen");
        let mut wanted = vec![MenuCommand::Back];
        match view {
            MenuView::Settings => wanted.extend((0..5).map(MenuCommand::SettingsTab)),
            MenuView::Library => wanted.extend([
                MenuCommand::LibraryTab(0),
                MenuCommand::LibraryTab(1),
                MenuCommand::LibraryReload,
                MenuCommand::NewTemplate,
            ]),
            MenuView::Tools => {
                wanted.extend([MenuCommand::OpenUrl(0), MenuCommand::OpenUrl(1)]);
            }
            _ => {}
        }
        for command in wanted {
            let action = UiAction::Menu(command);
            let answers = frame
                .hits
                .iter()
                .any(|(_, pos, size)| frame.action_at(*pos + *size * 0.5) == Some(action));
            assert!(answers, "{view:?}: {command:?} is lost");
        }
    }
}

#[test]
fn no_panel_of_the_world_lets_a_click_through() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let new_app = || {
        let mut app = App::new(
            LoadedWorld::load(None, 45, 4, 1).expect("fallback world"),
            SCREEN,
            None,
        );
        app.refresh_overlay(0.0);
        app
    };
    let mut problems = Vec::new();
    let mut lists = 0;
    let mut check = |label: &str, app: &mut App| {
        let build = |app: &App| {
            window::build_ui_frame_from(app, Some(&runtime), &assets, None, SCREEN.x, SCREEN.y)
        };
        let mut audit = |label: &str, frame: &ui::UiFrame| {
            for found in covered_controls(frame) {
                problems.push(format!("{label}: covered but answers: {found}"));
            }
            for found in leaking_panels(frame) {
                problems.push(format!("{label}: lets a click through: {found}"));
            }
        };
        let frame = build(app);
        audit(label, &frame);
        for (_, action) in &frame.actions {
            if !matches!(action, UiAction::DropdownOpen(_)) {
                continue;
            }
            app.apply_ui_actions(std::slice::from_ref(action));
            if app.dropdown_open.is_some() {
                lists += 1;
                audit(&format!("{label}, {action:?}"), &build(app));
                app.dropdown_open = None;
                app.dropdown = None;
            }
        }
        frame.hits.len()
    };
    let hud = check("the HUD", &mut new_app());

    let mut app = new_app();
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenEscapeMenu)]);
    assert!(check("the pause menu", &mut app) > hud);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenSavePanel)]);
    check("Save Game", &mut app);

    for tab in InspectorTab::ALL {
        let mut app = new_app();
        assert!(app.select_first());
        app.inspector_tab = tab;
        app.inspector_open = true;
        app.refresh_overlay(1.0);
        assert!(check(&format!("the inspector's {tab:?}"), &mut app) > hud);
        match tab {
            InspectorTab::Stats => {
                app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SaveSelected)]);
                check("the save dialog", &mut app);
            }
            InspectorTab::Brain => {
                app.open_expanded_brain();
                check("the Expanded Brain View", &mut app);
            }
            _ => {}
        }
    }

    let mut app = new_app();
    assert!(app.select_first());
    app.open_template_editor_for_selection();
    assert!(app.bibite_editor.is_some());
    for tab in [
        template_editor_ui::Tab::Genes,
        template_editor_ui::Tab::Brain,
    ] {
        app.bibite_editor.as_mut().expect("the editor").view.tab = tab;
        check("the Bibite Editor", &mut app);
    }

    for tab in 0..5 {
        let mut app = new_app();
        app.panels.open(PanelKind::WorldDynamics);
        app.dyn_panel.tab = tab;
        assert!(check(&format!("the settings' tab {tab}"), &mut app) > hud);
    }

    for kind in [PanelKind::Graphs, PanelKind::Information] {
        let mut app = new_app();
        app.panels.open(kind);
        check(&format!("{kind:?}"), &mut app);
    }

    // A species with a template, so that the species panel has one to show and a bibite to place.
    let mut app = new_app();
    let (genome, brain) = {
        let (_, record) = app.world.bibites.iter().next().expect("a bibite");
        (record.genome.clone(), record.brain.clone())
    };
    app.world
        .species
        .add_template_species("Zzroot zzspecies", "notes", &genome, &brain);
    // The panel opens once the species log has five records (`SpeciesPanel.OpenPanel`).
    app.world.species.set_n_records(5);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenLineage)]);
    app.select_species(0);
    assert!(
        app.species_info_entry().is_some(),
        "no species panel: {} species, shown {:?}, last {}",
        app.lineage_species.len(),
        app.species_info,
        app.last_action
    );
    // Info, Genes, Brain and Position.
    for tab in 0..4 {
        app.apply_ui_actions(&[UiAction::SetLineageTab(tab)]);
        check(&format!("the species panel's tab {tab}"), &mut app);
    }

    // The placer of bibites, from the species panel's Place button.
    app.species_place();
    assert!(app.placer.is_some(), "no bibite placer");
    app.panels.close(PanelKind::Lineage);
    assert!(check("the bibite placer", &mut app) > hud);

    // The Graphs panel's Gene Analysis page has a list of its own.
    let mut app = new_app();
    app.panels.open(PanelKind::Graphs);
    app.apply_ui_actions(&[UiAction::GraphsPage(true)]);
    check("Gene Analysis", &mut app);

    // The placer of pellets, and a selected tower and colour killer.
    let mut app = new_app();
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SelectTool(
        ToolKind::Pellet,
    ))]);
    assert!(check("the pellet placer", &mut app) > hud);
    for tool in [ToolKind::Tower, ToolKind::PheroTower, ToolKind::Killer] {
        let mut app = new_app();
        app.tool = tool;
        app.apply_tool(Vec2::ZERO);
        assert!(app.select_last_tool());
        assert!(check(&format!("{tool:?}"), &mut app) > hud);
    }

    // The toolbar's three submenus, the multi-selection panel of a dragged rectangle and the scenario saver.
    for which in 0..3 {
        let mut app = new_app();
        app.apply_ui_actions(&[UiAction::ShowToolbar(which)]);
        check(&format!("the toolbar's submenu {which}"), &mut app);
    }
    let mut app = new_app();
    app.multi = Some(crate::selection::select_in_rectangle(
        &app.world,
        |point| app.camera.world_to_screen(point),
        app.camera.screen,
        Vec2::ZERO,
        SCREEN,
    ));
    assert!(
        !app.multi.as_ref().expect("picked").is_empty(),
        "nothing picked"
    );
    assert!(check("the multi-selection panel", &mut app) > hud);
    let mut app = new_app();
    app.panels.open(PanelKind::WorldDynamics);
    app.apply_ui_actions(&[UiAction::DynSaveScenario]);
    assert!(app.scenario_saver.is_some(), "no scenario saver");
    check("the scenario saver", &mut app);

    let mut app = new_app();
    app.confirm_dialog = Some(app::ConfirmKind::KillHalf);
    check("a confirmation", &mut app);

    assert!(lists > 0, "no dropdown list was opened");
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn no_title_screen_answers_under_what_it_draws() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    for view in COVERING.into_iter().chain([
        MenuView::NewGame,
        MenuView::LoadGame,
        MenuView::ScenarioEditor,
    ]) {
        let mut menu = menu_at(view, "title-audit");
        if view == MenuView::ScenarioEditor {
            menu.reload_scenarios();
            menu.open_editor_for_capture();
        }
        let frame = runtime
            .build_menu_view_frame(&menu, &assets, SCREEN.x, SCREEN.y, None)
            .unwrap_or_else(|| panic!("{view:?}: no screen ({})", menu.status()));
        let found = covered_controls(&frame);
        assert!(found.is_empty(), "{view:?}: {found:#?}");
    }
}

/// SPEC-079 C (D4): a press and a release on the Save button that is drawn write the scenario, in windows of several shapes and with the Zones tab's
/// Preview panel open behind the form.
#[test]
fn a_click_on_save_writes_the_scenario_through_the_window() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    let dir = std::env::temp_dir().join(format!("rustibites-saver-click-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (index, (scale, w, h)) in [
        (1.0_f32, 1920.0_f32, 1080.0_f32),
        (0.75, 1920.0, 1057.0),
        (1.36, 1206.0, 703.0),
        (1.0, 2560.0, 1080.0),
    ]
    .into_iter()
    .enumerate()
    {
        ui::set_ui_scale_settings(true, 1.0, scale);
        let mut app = App::new(
            LoadedWorld::load(None, 45, 4, 1).expect("fallback world"),
            Vec2::new(w, h),
            None,
        );
        app.storage = bibites_io::storage::StoragePaths::new(dir.clone());
        app.refresh_overlay(0.0);
        app.panels.open(PanelKind::WorldDynamics);
        app.dyn_panel.tab = 1;
        app.zone_preview_open = true;
        app.apply_ui_actions(&[UiAction::DynSaveScenario]);
        let name = format!("click {index}");
        app.scenario_saver.as_mut().expect("the form").name = name.clone();
        let build =
            |app: &App| window::build_ui_frame_from(app, Some(&runtime), &assets, None, w, h);
        let frame = build(&app);
        for id in 45_010..=45_014 {
            let (_, pos, size) = frame
                .hits
                .iter()
                .find(|hit| hit.0 == id)
                .expect("a control");
            for part in [0.1, 0.5, 0.9] {
                assert_eq!(
                    frame.widget_at(*pos + *size * part),
                    Some(id),
                    "scale {scale}, {w} x {h}: control {id} is covered"
                );
            }
        }
        let (_, pos, size) = *frame.hits.iter().find(|hit| hit.0 == 45_012).expect("Save");
        for (pressed, down, released) in [(true, true, false), (false, false, true)] {
            let input = FrameInput {
                cursor: pos + size * 0.5,
                primary_pressed: pressed,
                primary_down: down,
                primary_released: released,
                dt: 0.016,
                ..FrameInput::default()
            };
            let frame = build(&app);
            let routed = route_ui_frame(&mut app, &frame, input, Some(&runtime), w, h);
            app.handle_input(&routed);
        }
        assert!(
            app.scenario_saver.is_none()
                && dir.join("Scenarios").join(format!("{name}.zip")).is_file(),
            "scale {scale}, {w} x {h}: {}",
            app.last_action
        );
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let _ = std::fs::remove_dir_all(dir);
}
