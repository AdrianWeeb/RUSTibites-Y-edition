use super::*;

fn rect(
    anchor_min: (f32, f32),
    anchor_max: (f32, f32),
    anchored: (f32, f32),
    size_delta: (f32, f32),
    pivot: (f32, f32),
) -> RectTransform {
    RectTransform {
        anchor_min: Fraction {
            x: anchor_min.0,
            y: anchor_min.1,
        },
        anchor_max: Fraction {
            x: anchor_max.0,
            y: anchor_max.1,
        },
        anchored_position: Point {
            x: anchored.0,
            y: anchored.1,
        },
        size_delta: Point {
            x: size_delta.0,
            y: size_delta.1,
        },
        pivot: Fraction {
            x: pivot.0,
            y: pivot.1,
        },
        ..RectTransform::default()
    }
}

#[test]
fn root_canvas_is_screen_centred() {
    let node = Node {
        rect: rect(
            (0.0, 0.0),
            (0.0, 0.0),
            (0.0, 0.0),
            (1920.0, 1080.0),
            (0.5, 0.5),
        ),
        ..Node::default()
    };
    let composed = compose_root(&node, Vec2::new(1920.0, 1080.0), RectSemantics::Local);
    assert!(
        (composed.pos.x - 0.0).abs() < 0.01,
        "x = {}",
        composed.pos.x
    );
    assert!(
        (composed.pos.y - 0.0).abs() < 0.01,
        "y = {}",
        composed.pos.y
    );
    assert_eq!(composed.size.x, 1920.0);
    assert_eq!(composed.size.y, 1080.0);
}

#[test]
fn stretch_child_fills_parent() {
    let child = rect((0.0, 0.0), (1.0, 1.0), (0.0, 0.0), (0.0, 0.0), (0.5, 0.5));
    let (size, topdown) = compose_child(
        &child,
        Vec2::new(1920.0, 1080.0),
        Vec2::new(0.5, 0.5),
        RectSemantics::Local,
    );
    assert_eq!(size, Vec2::new(1920.0, 1080.0));
    assert!(topdown.x.abs() < 0.01 && topdown.y.abs() < 0.01);

    // Stretched anchors must ignore the pivot for the rect position: a
    // pivot-(0,1) full-stretch panel still covers its parent (this was the
    // Layer1/Right-Panels off-screen bug: it shifted by half the screen).
    let stretched = rect((0.0, 0.0), (1.0, 1.0), (0.0, 0.0), (0.0, 0.0), (0.0, 1.0));
    let (size, topdown) = compose_child(
        &stretched,
        Vec2::new(1920.0, 1080.0),
        Vec2::new(0.5, 0.5),
        RectSemantics::Local,
    );
    assert_eq!(size, Vec2::new(1920.0, 1080.0));
    assert!(topdown.x.abs() < 0.01, "x = {}", topdown.x);
    assert!(topdown.y.abs() < 0.01, "y = {}", topdown.y);
}

#[test]
fn bottom_left_panel_matches_runtime_capture() {
    // UICanvas/MainUI/Layer0/UI Buttons/BottomLeft: anchors 0,0 pivot 0,0
    // size 190x70 inside a 1920x1080 parent.
    let bottom_left = rect(
        (0.0, 0.0),
        (0.0, 0.0),
        (0.0, 0.0),
        (190.0, 70.0),
        (0.0, 0.0),
    );
    let (size, topdown) = compose_child(
        &bottom_left,
        Vec2::new(1920.0, 1080.0),
        Vec2::new(0.5, 0.5),
        RectSemantics::Local,
    );
    assert_eq!(size, Vec2::new(190.0, 70.0));
    assert!((topdown.x - 0.0).abs() < 0.01);
    assert!((topdown.y - 1010.0).abs() < 0.01, "y = {}", topdown.y);

    // PlacerButton: anchors (0,1), anchored (35,-35), pivot .5, size 50.
    let placer = rect(
        (0.0, 1.0),
        (0.0, 1.0),
        (35.0, -35.0),
        (50.0, 50.0),
        (0.5, 0.5),
    );
    let (size, local) = compose_child(&placer, size, Vec2::new(0.0, 0.0), RectSemantics::Local);
    assert_eq!(size, Vec2::new(50.0, 50.0));
    assert!((local.x - 10.0).abs() < 0.01, "x = {}", local.x);
    assert!((local.y - 10.0).abs() < 0.01, "y = {}", local.y);
}

#[test]
fn loader_rejects_missing_file() {
    let result = RuntimeUi::load(Path::new("definitely/not/a/runtime-ui-dump.json.gz"));
    assert!(result.is_err());
}

#[test]
fn parses_minimal_session() {
    let json = r#"{
        "schema": "rustibites.assets.ui_runtime_atlas.v1",
        "sessions": {
            "default_world": {
                "screen": {"width": 1920, "height": 1080},
                "node_count": 2,
                "core_panel_count": 1,
                "core_panel_paths": ["UICanvas/MainUI/Layer0/UI Buttons/BottomLeft"],
                "canvases": [
                    {
                        "name": "UICanvas", "path": "UICanvas",
                        "active": true, "active_in_hierarchy": true,
                        "rect": {"anchor_min": {"x":0,"y":0}, "anchor_max": {"x":0,"y":0},
                                 "anchored_position": {"x":0,"y":0}, "size_delta": {"x":1920,"y":1080},
                                 "pivot": {"x":0.5,"y":0.5}, "local_position": {"x":0,"y":0,"z":0},
                                 "local_rotation": {"x":0,"y":0,"z":0,"w":1},
                                 "local_scale": {"x":1,"y":1,"z":1}},
                        "controls": [{"type": "UnityEngine.Canvas", "enabled": true}],
                        "children": [
                            {"name": "Badge", "path": "UICanvas/Badge",
                             "active": true, "active_in_hierarchy": true,
                             "rect": {"anchor_min": {"x":0,"y":1}, "anchor_max": {"x":0,"y":1},
                                      "anchored_position": {"x":20,"y":-20}, "size_delta": {"x":40,"y":20},
                                      "pivot": {"x":0.5,"y":0.5}, "local_position": {"x":20,"y":-20,"z":0},
                                      "local_rotation": {"x":0,"y":0,"z":0,"w":1},
                                      "local_scale": {"x":1,"y":1,"z":1}},
                             "texts": [{"type":"TMPro.TextMeshProUGUI","text":"hello",
                                        "font":{"name":"Roboto-Regular SDF","missing":false},
                                        "font_size":14,"alignment":"Left",
                                        "color":{"r":1,"g":1,"b":1,"a":1}}],
                             "children": []}
                        ]
                    }
                ]
            }
        }
    }"#;
    let runtime = RuntimeUi::from_json(json).expect("parse");
    assert_eq!(runtime.session.canvases.len(), 1);
    assert_eq!(runtime.session.node_count, 2);
    assert_eq!(runtime.session.core_panel_paths.len(), 1);
    let stats = runtime.stats();
    assert_eq!(stats.nodes, 2);
    assert_eq!(stats.active_nodes, 2);
    assert_eq!(stats.active_texts, 1);
    let panels = runtime.core_panels();
    assert!(panels.iter().any(|panel| panel.paths == 1));
}

#[test]
fn committed_dump_composes_active_hud_when_present() {
    let Ok(Some(runtime)) = RuntimeUi::discover() else {
        eprintln!("skipping: committed runtime UI dump absent");
        return;
    };
    assert!(!runtime.session.canvases.is_empty());
    assert!(runtime.session.core_panel_paths.len() >= 100);
    let stats = runtime.stats();
    assert!(stats.nodes > 1000, "nodes = {}", stats.nodes);
    assert!(stats.active_nodes > 0);
    // Walk the active tree and check the known bottom-left button position
    // (10, 1020) in the 1920x1080 reference space: regression for the
    // anchor/pivot composer.
    let compositions = composed_active_nodes(&runtime);
    assert!(!compositions.is_empty());
    let placer = compositions
        .iter()
        .find(|(path, _)| path.ends_with("/BottomLeft/PlacerButton"))
        .map(|(_, rect)| *rect)
        .expect("active PlacerButton in committed dump");
    assert!(
        (placer.pos.x - 10.0).abs() < 0.5,
        "placer x = {}",
        placer.pos.x
    );
    assert!(
        (placer.pos.y - 1020.0).abs() < 0.5,
        "placer y = {}",
        placer.pos.y
    );
    // Time text is top-right; sanity-check it is inside the reference screen.
    assert!(placer.pos.x >= 0.0 && placer.pos.y >= 0.0);
}

fn composed_active_nodes(runtime: &RuntimeUi) -> Vec<(String, ComposedRect)> {
    let mut out = Vec::new();
    for root in active_canvas_roots(&runtime.session) {
        let composed = compose_root(root, runtime.reference(), RectSemantics::Local);
        collect_composed(root, composed, RectSemantics::Local, &mut out);
    }
    out
}

fn collect_composed(
    node: &Node,
    composed: ComposedRect,
    semantics: RectSemantics,
    out: &mut Vec<(String, ComposedRect)>,
) {
    out.push((node.path.clone(), composed));
    let parent_pivot = Vec2::new(node.rect.pivot.x, node.rect.pivot.y);
    for child in &node.children {
        let (size, topdown) = compose_child(&child.rect, composed.size, parent_pivot, semantics);
        let child_rect = ComposedRect {
            pos: Vec2::new(
                composed.pos.x + composed.scale.x * topdown.x,
                composed.pos.y + composed.scale.y * topdown.y,
            ),
            size: Vec2::new(size.x * composed.scale.x, size.y * composed.scale.y),
            scale: Vec2::new(
                composed.scale.x * child.rect.local_scale.x,
                composed.scale.y * child.rect.local_scale.y,
            ),
        };
        if child.active_in_hierarchy {
            collect_composed(child, child_rect, semantics, out);
        }
    }
}

fn workspace_path(relative: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(relative)
}

fn fixture(relative: &str) -> Option<(RuntimeUi, App, UiAssets)> {
    let path = workspace_path(relative);
    if !path.is_file() {
        eprintln!("skipping: {relative} absent");
        return None;
    }
    let Ok(Some(runtime)) = RuntimeUi::discover() else {
        eprintln!("skipping: runtime UI dump absent");
        return None;
    };
    let Ok(Some(atlas)) = UiAssets::discover() else {
        eprintln!("skipping: UI atlas absent");
        return None;
    };
    let Ok(loaded) = crate::app::LoadedWorld::load(Some(&path), 12345, 0, 0) else {
        eprintln!("skipping: {relative} could not be loaded");
        return None;
    };
    let mut app = App::new(loaded, Vec2::new(1280.0, 800.0), None);
    app.refresh_overlay(0.0);
    Some((runtime, app, atlas))
}

/// The viewer's own runtime (the native capture, whose list headers and extras have
/// geometry; `discover()` gives the old dump) with a world and the UI atlas.
#[test]
fn a_label_in_the_bold_style_is_drawn_with_tmps_synthetic_bold_whatever_its_font() {
    let Some((runtime, _, atlas)) = fixture("testdata/parity/default/rust_seed_600.zip") else {
        return;
    };
    let frame = runtime
        .build_menu_frame(false, &atlas, 1920.0, 1080.0, None)
        .expect("the title frame");
    // `VersionText` is `Boston Black SDF` 28 in the Bold style: the game draws it 0.07 em wider per character and heavier.
    let version = frame
        .draws
        .iter()
        .find_map(|draw| match draw {
            UiDraw::Text { text, font, .. } if text.starts_with("The Bibites 0.") => {
                Some(font.clone())
            }
            _ => None,
        })
        .expect("the version label");
    assert_eq!(version.as_deref(), Some("Boston Black SDF +bold"));
}

fn native_fixture() -> Option<(RuntimeUi, App, UiAssets)> {
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let save = workspace_path("testdata/parity/default/rust_seed_600.zip");
    if !native.is_file() || !save.is_file() {
        eprintln!("skipping: the native runtime dump or the test save is absent");
        return None;
    }
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump could not be loaded");
        return None;
    };
    let Ok(Some(atlas)) = UiAssets::discover() else {
        eprintln!("skipping: UI atlas absent");
        return None;
    };
    let Ok(loaded) = crate::app::LoadedWorld::load(Some(&save), 12345, 0, 0) else {
        eprintln!("skipping: the test save could not be loaded");
        return None;
    };
    let mut app = App::new(loaded, Vec2::new(1280.0, 800.0), None);
    app.refresh_overlay(0.0);
    Some((runtime, app, atlas))
}

fn default_fixture() -> Option<(RuntimeUi, App, UiAssets)> {
    fixture("testdata/real/Default.zip")
}

fn save_fixture() -> Option<(RuntimeUi, App, UiAssets)> {
    fixture("testdata/parity/default/rust_seed_600.zip")
}

/// The window builds the UI of a frame in which the app only watches (`--sim-thread`) with a husk of a world in place of
/// the real one: whatever the default frame reads of the world, the husk must give the same answer as the world did.
/// This fails when a part of the default UI starts reading the world's content (as the pellet tooltip did) without the
/// thread mode being told.
#[test]
fn the_runtime_ui_of_an_app_that_only_watches_does_not_read_the_world() {
    let Some((runtime, mut app, atlas)) = default_fixture() else {
        return;
    };
    app.prefs.min_fps = 0;
    app.enable_sim_thread();
    let started = std::time::Instant::now();
    while !app.sim.as_mut().is_some_and(|sim| sim.is_ready()) {
        assert!(started.elapsed().as_secs() < 20, "the thread did not start");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // Fast enough for the world's clock to read something other than the husk's zero by the time the world leaves.
    app.set_target_speed(60.0);
    let idle = crate::app::FrameInput::default();
    for _ in 1..crate::app::LIGHT_FRAMES_BEFORE_AWAY {
        app.frame_world(&idle);
        app.advance(1.0 / 60.0);
    }
    assert!(!app.world_away());
    assert!(
        app.world.simulated_time() >= 5.0,
        "the world ran {} s",
        app.world.simulated_time()
    );
    let home = runtime.build_frame(&app, &atlas, 1280.0, 800.0);
    // The next frame sends the world away; nothing is simulated before the frame is built.
    app.frame_world(&idle);
    assert!(app.world_away());
    assert_eq!(app.world.bibites.len(), 0, "the husk is empty");
    let away = runtime.build_frame(&app, &atlas, 1280.0, 800.0);
    assert_eq!(home.draws.len(), away.draws.len());
    for (index, (a, b)) in home.draws.iter().zip(&away.draws).enumerate() {
        assert_eq!(format!("{a:?}"), format!("{b:?}"), "draw {index}");
    }
    assert_eq!(home.hits, away.hits);
    assert_eq!(home.actions, away.actions);
    assert_eq!(format!("{:?}", home.tips), format!("{:?}", away.tips));
}

#[test]
fn a_slider_rows_edit_field_takes_the_place_of_its_slider_and_reset_button() {
    use crate::dyn_panel::FieldRef;
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    app.panels.open(PanelKind::WorldDynamics);
    // The Zones tab starts with a group of sliders (the Simulation tab's are below the fold).
    app.dyn_panel.tab = 1;
    let acts = |frame: &UiFrame| -> Vec<UiAction> {
        frame.actions.iter().map(|(_, action)| *action).collect()
    };
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let before = acts(&frame);
    // Every slider row's value text is its edit button.
    let (index, field) = before
        .iter()
        .find_map(|action| match action {
            UiAction::DynEditValue(field @ FieldRef::Setting(index)) => Some((*index, *field)),
            _ => None,
        })
        .expect("a slider row");
    assert!(
        before
            .iter()
            .any(|action| matches!(action, UiAction::DynSlide(at, ..) if *at == index))
    );
    assert!(before.contains(&UiAction::DynReset(index)));
    assert!(!before.contains(&UiAction::ValueEditInside));
    // Opened, the slider and the reset button leave the row and the field takes their place.
    app.apply_ui_actions(&[UiAction::DynEditValue(field)]);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let open = acts(&frame);
    assert!(
        !open
            .iter()
            .any(|action| matches!(action, UiAction::DynSlide(at, ..) if *at == index))
    );
    assert!(!open.contains(&UiAction::DynReset(index)));
    assert!(open.contains(&UiAction::ValueEditInside));
    assert!(
        open.contains(&UiAction::DynEditValue(field)),
        "the value text stays the row's edit button"
    );
    // The other rows are as they were.
    assert!(
        open.iter()
            .filter(|a| matches!(a, UiAction::DynSlide(..)))
            .count()
            + 1
            == before
                .iter()
                .filter(|a| matches!(a, UiAction::DynSlide(..)))
                .count()
    );
    // The field is where the row's slider was, at least 300 wide and 34 high, and the
    // selected text is drawn on its highlight.
    let (row_index, row) = crate::dyn_panel::ui_of(match field {
        FieldRef::Setting(at) => crate::setting_ui_data::SETTING_UI[usize::from(at)].field,
        _ => unreachable!(),
    })
    .unwrap();
    assert_eq!(row_index, usize::from(index));
    let edit = app.value_edit.as_ref().expect("open").clone();
    let texts = |frame: &UiFrame| -> Vec<String> {
        frame
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    assert!(texts(&frame).contains(&edit.text), "{:?}", texts(&frame));
    // Typing shows in the field and in the value text (`UpdateValueDuringEdit`).
    app.typed = "7".to_owned();
    app.handle_input(&crate::app::FrameInput {
        dt: 0.016,
        ..crate::app::FrameInput::default()
    });
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let drawn = texts(&frame);
    assert!(drawn.contains(&"7".to_owned()), "{drawn:?}");
    let (mode, _) = crate::dyn_panel::slider_info_or_default(row);
    let rules = crate::dyn_panel::setting_rules(row, mode);
    let preview = crate::dyn_panel::format_of(row).format(rules.preview("7").unwrap());
    assert!(drawn.contains(&preview), "{preview:?} in {drawn:?}");
    // With the text deleted the field shows its placeholder.
    app.handle_input(&crate::app::FrameInput {
        dt: 0.016,
        backspace: true,
        ..crate::app::FrameInput::default()
    });
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(texts(&frame).contains(&"Enter value...".to_owned()));
}

#[test]
fn the_zone_confirmations_use_the_games_wording() {
    use crate::app::ConfirmKind;
    let (title, text, buttons) = confirm_texts(&ConfirmKind::DeleteZone(3), "Zone 3");
    assert_eq!(title, "Delete Zone");
    assert_eq!(
        text,
        "Are you sure you want to delete Zone 3?\nYou will lose all data"
    );
    assert_eq!(buttons, ["Cancel", "YES"]);
    let (title, text, buttons) = confirm_texts(&ConfirmKind::ClearZones, "");
    assert_eq!(title, "Delete All Zones");
    assert_eq!(
        text,
        "Are you sure you want to delete all zones? You will lose all data"
    );
    assert_eq!(buttons, ["Cancel", "YES"]);
}

#[test]
fn the_worlds_delete_save_confirmation_is_the_warning_popup() {
    use crate::app::ConfirmKind;
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    app.confirm_dialog = Some(ConfirmKind::DeleteSave(std::path::PathBuf::new()));
    let scale = UiFrame::scaler(1920.0, 1080.0);
    let mut frame = UiFrame::new(scale);
    runtime.emit_confirm_dialog(&mut frame, &app, &atlas, None, 1920.0, 1080.0);
    let has = |wanted: UiAction| frame.actions.iter().any(|(_, action)| *action == wanted);
    // Cancel, the proceed button and the "do not show again" checkbox, over a blocker.
    assert!(has(UiAction::Invoke(ControlCommand::Cancel)));
    assert!(has(UiAction::Invoke(ControlCommand::Confirm)));
    assert!(has(UiAction::Invoke(ControlCommand::ToggleDoNotShowAgain)));
    assert!(
        has(UiAction::Consume),
        "the screen blocker takes the clicks"
    );
    // The popup is the 400-wide prefab scaled by the world's holder (1.35): 540 px.
    let panel = frame
        .hits
        .iter()
        .filter(|hit| hit.2.x < 1920.0 && hit.2.x > 400.0)
        .map(|hit| hit.2.x)
        .next()
        .expect("the panel's hit area");
    assert!((panel - 540.0 * scale).abs() < 0.5, "{panel}");
    // The title and the text are the game's.
    let words: String = frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("|");
    assert!(words.contains("Deleting Save File"), "{words}");
    // The text wraps at 380 units (without the loaded fonts a character is half an em).
    let flat = words.replace('|', " ");
    assert!(
        flat.contains("Are you sure you want to delete this save file?"),
        "{words}"
    );
    assert!(words.contains("do not show again"), "{words}");
    assert!(words.contains("Cancel") && words.contains("Yes"), "{words}");
    // A choice dialog has no checkbox.
    app.confirm_dialog = Some(ConfirmKind::KillHalf);
    let mut frame = UiFrame::new(scale);
    runtime.emit_confirm_dialog(&mut frame, &app, &atlas, None, 1920.0, 1080.0);
    assert!(
        !frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::Invoke(ControlCommand::ToggleDoNotShowAgain))
    );
}

/// The choice dialogs (kill half the bibites, remove half of all pellets, delete a zone, ...) answer clicks where their buttons are drawn, in any window:
/// the popup is centred in the canvas of the window (a tester in a window that was not 16:9 could not click "Cancel" or "YES" away).
#[test]
fn a_choice_dialogs_buttons_answer_clicks_where_they_are_drawn_in_any_window() {
    use crate::app::ConfirmKind;
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    let text_at = |frame: &UiFrame, wanted: &str| -> Option<Vec2> {
        frame.draws.iter().find_map(|draw| match draw {
            UiDraw::Text { text, pos, .. } if text.trim() == wanted => Some(*pos),
            _ => None,
        })
    };
    let mut problems = Vec::new();
    for kind in [
        ConfirmKind::RemoveHalfPellets,
        ConfirmKind::KillHalf,
        ConfirmKind::ClearZones,
    ] {
        app.confirm_dialog = Some(kind.clone());
        for (width, height) in [
            (1920.0_f32, 1080.0_f32),
            (1900.0, 1000.0),
            (2560.0, 1080.0),
            (1280.0, 720.0),
            (1600.0, 1200.0),
            (1920.0, 1200.0),
            (912.0, 618.0),
            (759.0, 551.0),
            (1366.0, 768.0),
            (1000.0, 1000.0),
        ] {
            let scale = UiFrame::scaler(width, height);
            let mut frame = UiFrame::new(scale);
            runtime.emit_confirm_dialog(&mut frame, &app, &atlas, None, width, height);
            for (label, command) in [
                ("Cancel", ControlCommand::Cancel),
                ("YES", ControlCommand::Confirm),
            ] {
                let Some((pos, size)) = hit_of(&frame, UiAction::Invoke(command)) else {
                    problems.push(format!(
                        "{kind:?} {width} x {height}: no click area for {label}"
                    ));
                    continue;
                };
                let Some(at) = text_at(&frame, label) else {
                    problems.push(format!("{kind:?} {width} x {height}: {label} is not drawn"));
                    continue;
                };
                let inside = at.x >= pos.x
                    && at.x <= pos.x + size.x
                    && at.y >= pos.y - 2.0
                    && at.y <= pos.y + size.y;
                if !inside {
                    problems.push(format!("{kind:?} {width} x {height}: {label} is drawn at {at:?} but its click area is {pos:?} {size:?}"));
                }
                // Both lie inside the window.
                if pos.x < 0.0
                    || pos.y < 0.0
                    || pos.x + size.x > width + 0.5
                    || pos.y + size.y > height + 0.5
                {
                    problems.push(format!("{kind:?} {width} x {height}: the click area of {label} {pos:?} {size:?} is outside the window"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The world's scenario saver answers clicks where its form is drawn, in any window: the typed texts are inside their fields' click areas and the two
/// buttons keep their places against the fields (the form is centred in the canvas of the window).
#[test]
fn the_scenario_saver_answers_clicks_where_its_form_is_drawn_in_any_window() {
    use crate::scenario_saver::{
        ACTION_CLOSE, ACTION_DESCRIPTION, ACTION_NAME, ACTION_SAVE, Field, ScenarioSaver,
    };
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    app.scenario_saver = Some(ScenarioSaver {
        name: "My desert".to_owned(),
        description: "Dry".to_owned(),
        focus: Field::Name,
        caret: crate::text_field::Caret::default(),
        previous_pause: false,
        picture_png: None,
        picture: None,
        official: Vec::new(),
    });
    let text_at = |frame: &UiFrame, wanted: &str| -> Option<Vec2> {
        frame.draws.iter().find_map(|draw| match draw {
            UiDraw::Text { text, pos, .. } if text.trim() == wanted => Some(*pos),
            _ => None,
        })
    };
    let mut problems = Vec::new();
    for (width, height) in [
        (1920.0_f32, 1080.0_f32),
        (1900.0, 1000.0),
        (2560.0, 1080.0),
        (1600.0, 1200.0),
        (1920.0, 1200.0),
        (1280.0, 720.0),
        (1366.0, 768.0),
        (912.0, 618.0),
        (1000.0, 1000.0),
    ] {
        let scale = UiFrame::scaler(width, height);
        let mut frame = UiFrame::new(scale);
        runtime.emit_scenario_saver(&mut frame, &app, &atlas, None, width, height);
        let hit = |action: u8| hit_of(&frame, UiAction::ScenarioSaver(action));
        let (Some(name), Some(description), Some(save), Some(close)) = (
            hit(ACTION_NAME),
            hit(ACTION_DESCRIPTION),
            hit(ACTION_SAVE),
            hit(ACTION_CLOSE),
        ) else {
            problems.push(format!(
                "{width} x {height}: a control of the form has no click area"
            ));
            continue;
        };
        for (label, (pos, size), wanted) in [
            ("the name", name, "My desert|"),
            ("the description", description, "Dry"),
        ] {
            let Some(at) = text_at(&frame, wanted) else {
                problems.push(format!(
                    "{width} x {height}: {label} ({wanted:?}) is not drawn"
                ));
                continue;
            };
            if at.x < pos.x || at.x > pos.x + size.x || at.y < pos.y - 2.0 || at.y > pos.y + size.y
            {
                problems.push(format!("{width} x {height}: {label} is drawn at {at:?}, outside its click area {pos:?} {size:?}"));
            }
        }
        // The panel's left edge is 25 reference px left of the fields' (the Save button is its top-left corner), its right edge 1005 right of them.
        if (name.0.x - save.0.x - 25.0 * scale).abs() > 1.0
            || (close.0.x - name.0.x - 1005.0 * scale).abs() > 1.0
        {
            problems.push(format!("{width} x {height}: the buttons are not where they sit against the name field ({:?} {:?} {:?})", save.0, name.0, close.0));
        }
        for (label, (pos, size)) in [
            ("the name field", name),
            ("Save", save),
            ("the exit button", close),
        ] {
            if pos.x < 0.0
                || pos.y < 0.0
                || pos.x + size.x > width + 0.5
                || pos.y + size.y > height + 0.5
            {
                problems.push(format!(
                    "{width} x {height}: {label} {pos:?} {size:?} is outside the window"
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The Load list's "Include autosaves" check box answers on its 40 x 40 box: the `Toggle` container round it is 463 wide and ran under the import button
/// beside it (a click on the button toggled the box).
#[test]
fn the_load_lists_autosaves_box_does_not_cover_the_import_button() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = window_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-loadtoggle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(2);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::LoadGame);
    let mut problems = Vec::new();
    for (width, height) in [
        (1920.0_f32, 1080.0_f32),
        (1900.0, 1000.0),
        (2560.0, 1080.0),
        (1600.0, 1200.0),
        (1280.0, 720.0),
    ] {
        let frame = runtime
            .build_menu_view_frame(&menu, &atlas, width, height, None)
            .expect("the load game frame");
        let scale = frame.scale;
        let (Some((toggle, size)), Some((button, _))) = (
            hit_of(&frame, UiAction::Menu(MenuCommand::ToggleAutosaves)),
            hit_of(&frame, UiAction::Menu(MenuCommand::OpenSavesFolder)),
        ) else {
            problems.push(format!(
                "{width} x {height}: the check box or the import button has no click area"
            ));
            continue;
        };
        if (size.x - 40.0 * scale).abs() > 1.5 || (size.y - 40.0 * scale).abs() > 1.5 {
            problems.push(format!("{width} x {height}: the check box answers on {toggle:?} {size:?}, not on its {} px box", 40.0 * scale));
        }
        if toggle.x + size.x > button.x + 0.5 {
            problems.push(format!("{width} x {height}: the check box ({toggle:?} {size:?}) reaches the import button ({button:?})"));
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn the_load_games_list_is_made_of_save_item_rows_that_scroll_by_the_prefabs_step() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = window_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-loadrows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    for index in 0..30 {
        std::fs::write(dir.join(format!("save{index:02}.zip")), b"x").expect("save");
    }
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(2);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::LoadGame);
    let frame = runtime
        .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
        .expect("the load game frame");
    // `SaveItem` rows: 805 x 50 at x 90, 55 apart from y 140 (under the "Include autosaves" line).
    let rect_of = |frame: &UiFrame, row: u16| {
        let (id, _) = frame
            .actions
            .iter()
            .find(|(_, action)| *action == UiAction::Menu(MenuCommand::SelectSave(row)))?;
        frame
            .hits
            .iter()
            .find(|hit| hit.0 == *id)
            .map(|(_, pos, size)| (*pos, *size))
    };
    // 30 rows do not fit: the scrollbar is there, and the viewport gives up its 17 (788 wide rows).
    for row in 0..3_u16 {
        let (pos, size) = rect_of(&frame, row).expect("a row");
        assert_eq!((pos.x, pos.y), (90.0, 140.0 + 55.0 * f32::from(row)));
        assert_eq!((size.x, size.y), (788.0, 50.0));
    }
    let count = |frame: &UiFrame, wanted: MenuCommand| {
        frame
            .actions
            .iter()
            .filter(|(_, action)| *action == UiAction::Menu(wanted))
            .count()
    };
    // At the top: the handle and the page under it (the track above it has no room).
    assert_eq!(count(&frame, MenuCommand::ListBarHandle), 1);
    assert_eq!(count(&frame, MenuCommand::ListBarPage(1)), 1);
    assert_eq!(count(&frame, MenuCommand::ListBarPage(-1)), 0);
    // Only the rows that fit entirely are there: 865 high from 140 holds 15 of them.
    assert!(rect_of(&frame, 14).is_some() && rect_of(&frame, 15).is_none());
    // A wheel notch moves a list by the prefab's `ScrollRect.scrollSensitivity` (100), as far as the content goes (30 rows:
    // 15 + 50 + 30 * 55 - 5 + 50 = 1760 in a view 930 high).
    assert_eq!(menu.wheel_step(), 100.0);
    for _ in 0..30 {
        menu.scroll_list(menu.wheel_step());
    }
    menu.settle_scroll();
    assert_eq!(menu.list_scroll(), 830.0);
    let frame = runtime
        .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
        .expect("the load game frame");
    assert!(rect_of(&frame, 0).is_none(), "the first rows scrolled away");
    assert!(rect_of(&frame, 29).is_some(), "and the last one is in view");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_credits_tab_scrolls_under_its_mask_and_its_buttons_are_urlmanagers() {
    use crate::menu::MenuView;
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = window_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-credits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.open_view_for_capture(MenuView::Credits);
    let frame_of = |menu: &crate::menu::MenuState| {
        runtime
            .build_menu_view_frame(menu, &atlas, 1920.0, 1080.0, None)
            .expect("the credits frame")
    };
    // As the game opens it: the end of the credits (the prefab stores the content scrolled), what the mask hides above is not drawn, and the links
    // are not in view.
    let frame = frame_of(&menu);
    let texts = drawn_texts(&frame);
    assert!(texts.iter().any(|text| text == "Special Thanks to"));
    assert!(texts.iter().any(|text| text == "Yuronokage"));
    assert!(
        !texts
            .iter()
            .any(|text| text == "Development Team" || text.contains("Caussan")),
        "{texts:?}"
    );
    for which in [2, 3, 4, 5, 6] {
        assert!(hit_of(&frame, UiAction::Menu(MenuCommand::OpenUrl(which))).is_none());
    }
    // The bar is live: its handle is where the capture had it, and the page above the handle is a hit.
    let handle = hit_of(&frame, UiAction::Menu(MenuCommand::ListBarHandle)).expect("handle");
    assert!((handle.0.y - 467.1).abs() < 0.1 && (handle.1.y - 582.8).abs() < 0.1);
    assert!(hit_of(&frame, UiAction::Menu(MenuCommand::ListBarPage(-1))).is_some());
    // To the top (a notch is 35): the team, the Patreon sentence (its "<3" is TMP's text, not a tag) and the five buttons.
    for _ in 0..20 {
        menu.scroll_list(-menu.wheel_step());
    }
    menu.settle_scroll();
    assert_eq!(menu.list_scroll(), 0.0);
    let frame = frame_of(&menu);
    let texts = drawn_texts(&frame);
    assert!(texts.iter().any(|text| text == "Development Team"));
    assert!(texts.iter().any(|text| text.contains("Caussan")));
    assert!(!texts.iter().any(|text| text == "Special Thanks to"));
    assert!(texts.iter().any(|text| text.ends_with("<3")), "{texts:?}");
    // Left to right on the screen they are Patreon, YouTube, Twitter, BlueSky and Reddit (the order of the layout, not of the buttons' names),
    // 60 x 60, 125 apart, from x 1107.7, 140 down (the capture's 623 less).
    let spot = |which: u8| {
        let (pos, size) =
            hit_of(&frame, UiAction::Menu(MenuCommand::OpenUrl(which))).expect("a social button");
        (pos.x, pos.y, size.x, size.y)
    };
    for (slot, which) in [2_u8, 6, 4, 5, 3].into_iter().enumerate() {
        let (x, y, w, h) = spot(which);
        assert!(
            (x - (1107.7 + 125.0 * slot as f32)).abs() < 0.1,
            "{which}: {x}"
        );
        assert!((y - 139.96).abs() < 0.1, "{which}: {y}");
        assert!(
            (w - 60.0).abs() < 0.01 && (h - 60.0).abs() < 0.01,
            "{which}: {w} x {h}"
        );
    }
    // The Patreon simulation is another scene of the game.
    let (pos, size) = hit_of(&frame, UiAction::Menu(MenuCommand::Unavailable(7)))
        .expect("the Patreon simulation button");
    assert!((pos.x - 1122.0).abs() < 0.1 && (pos.y - 342.66).abs() < 0.1);
    assert!((size.x - 60.0).abs() < 0.01 && (size.y - 60.0).abs() < 0.01);
    // A button under the mask's top answers nothing: a notch down moves the row up 35 (to 104.96, still in view), another one to 69.96 (out).
    menu.scroll_list(menu.wheel_step());
    let frame = frame_of(&menu);
    assert!(hit_of(&frame, UiAction::Menu(MenuCommand::OpenUrl(2))).is_some());
    menu.scroll_list(menu.wheel_step());
    let frame = frame_of(&menu);
    for which in [2, 3, 4, 5, 6] {
        assert!(
            hit_of(&frame, UiAction::Menu(MenuCommand::OpenUrl(which))).is_none(),
            "{which}: cut by the mask"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_tools_tab_wraps_its_paragraphs_and_its_links_answer_on_the_icon_and_the_title() {
    use crate::menu::MenuView;
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = window_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-tools-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.open_view_for_capture(MenuView::Tools);
    let frame_of = |menu: &crate::menu::MenuState| {
        runtime
            .build_menu_view_frame(menu, &atlas, 1920.0, 1080.0, None)
            .expect("the tools frame")
    };
    let frame = frame_of(&menu);
    let texts = drawn_texts(&frame);
    // The intro is a paragraph (`TMP wordWrap`): its lines, put together, are the sentence, and none of them is the sentence.
    let intro = "There are many additional tools available that allow you to expand your understanding of The Bibites or add a few functionalities that are not yet present in-game. Here, I'll try to link you to a few of those.";
    assert!(!texts.iter().any(|text| text == intro));
    let lines: Vec<&str> = texts
        .iter()
        .map(String::as_str)
        .filter(|text| text.len() >= 4 && intro.contains(text))
        .collect();
    assert!(lines.len() >= 2, "{lines:?}");
    assert_eq!(lines.join(" "), intro);
    // The section titles are single lines (their boxes are as wide as they are).
    for title in [
        "The Bibites' Wikipedia",
        "The Bibite Research Conglomerate",
        "The Bibites Patreon Simulation",
        "The Custom Sprite Editor",
    ] {
        assert!(texts.iter().any(|text| text == title), "{title}");
    }
    // The last description is cut by the mask line by line: its first line is there, its last one is not.
    assert!(
        texts
            .iter()
            .any(|text| text.starts_with("As the bibites have procedural")),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|text| text.contains("available to users")));
    // A link answers on its icon and on its title (what is a graphic under its `Button`): the wiki and the research Discord open
    // `URLManager`'s pages, the Patreon simulation and the sprite editor are other scenes of the game.
    let count = |wanted: MenuCommand| {
        frame
            .actions
            .iter()
            .filter(|(_, action)| *action == UiAction::Menu(wanted))
            .count()
    };
    assert_eq!(count(MenuCommand::OpenUrl(0)), 2);
    assert_eq!(count(MenuCommand::OpenUrl(1)), 2);
    assert_eq!(count(MenuCommand::Unavailable(7)), 2);
    assert_eq!(count(MenuCommand::Unavailable(5)), 2);
    let (pos, size) =
        hit_of(&frame, UiAction::Menu(MenuCommand::OpenUrl(0))).expect("the wiki link");
    assert!((pos.x - 954.1).abs() < 0.1 && (pos.y - 271.4).abs() < 0.1);
    assert!((size.x - 60.0).abs() < 0.01 && (size.y - 60.0).abs() < 0.01);
    // To the end (73.32 down): the rows moved up, and the intro's first line went under the mask.
    menu.menu_command(MenuCommand::ListBarPage(1));
    let frame = frame_of(&menu);
    let texts = drawn_texts(&frame);
    assert!(
        !texts
            .iter()
            .any(|text| text.starts_with("There are many additional tools")),
        "{texts:?}"
    );
    assert!(texts.iter().any(|text| text.contains("available to users")));
    let (pos, _) = hit_of(&frame, UiAction::Menu(MenuCommand::OpenUrl(0))).expect("the wiki link");
    assert!((pos.y - (271.4 - 73.32)).abs() < 0.1, "{}", pos.y);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rich_text_strips_the_tags_and_keeps_what_is_not_one() {
    assert_eq!(
        strip_rich_text("<b>bold</b> and <color=#ff0000>red</color>"),
        "bold and red"
    );
    // TMP prints what it does not know as a tag: a heart, a comparison, a lone bracket.
    assert_eq!(strip_rich_text("for all this <3"), "for all this <3");
    assert_eq!(strip_rich_text("a < b > c"), "a < b > c");
    assert_eq!(strip_rich_text("end <"), "end <");
    assert_eq!(strip_rich_text("<sprite=1>x"), "x");
}

#[test]
fn the_title_menus_delete_confirmation_is_the_warning_popup() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-menuwarn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    for file in ["a.zip", "b.zip"] {
        std::fs::write(dir.join(file), b"x").expect("save");
    }
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(2);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::LoadGame);
    menu.menu_command(MenuCommand::SelectSave(0));
    menu.menu_command(MenuCommand::DeleteSave);
    assert!(menu.confirm_delete());
    let frame = runtime
        .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
        .expect("the load game frame");
    let count = |wanted: UiAction| {
        frame
            .actions
            .iter()
            .filter(|(_, action)| *action == wanted)
            .count()
    };
    assert_eq!(count(UiAction::Menu(MenuCommand::ConfirmDelete(true))), 1);
    assert_eq!(count(UiAction::Menu(MenuCommand::ConfirmDelete(false))), 1);
    assert_eq!(count(UiAction::Menu(MenuCommand::ToggleDoNotShowAgain)), 1);
    // The title menu's holder is not scaled: a 400-wide popup.
    let panel = frame
        .hits
        .iter()
        .filter(|hit| (hit.2.x - 400.0).abs() < 0.5)
        .count();
    assert!(panel >= 1, "a 400 px wide panel hit");
    // Without the popup, none of it is there.
    menu.menu_command(MenuCommand::ConfirmDelete(false));
    let frame = runtime
        .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
        .expect("the load game frame");
    assert!(
        !frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::Menu(MenuCommand::ToggleDoNotShowAgain))
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_library_and_settings_screens_fill_the_screen_with_their_opaque_navy_over_a_world_too() {
    use crate::menu::MenuView;
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-navy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    for (row, view, navy) in [
        (3, MenuView::Library, [0, 0, 27, 255]),
        (4, MenuView::Settings, [0, 0, 31, 255]),
    ] {
        // The title scene, and the world with the screen over it: the same opaque root, nothing behind it shows.
        for overlay in [false, true] {
            let mut menu =
                crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
            menu.set_overlay(overlay);
            menu.move_selection(row);
            let _ = menu.activate();
            assert_eq!(menu.view(), view);
            let frame = runtime
                .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
                .expect("the screen's frame");
            assert!(
                matches!(
                    frame.draws.first(),
                    Some(UiDraw::Rect { pos, size, color })
                        if *pos == Vec2::ZERO && *size == Vec2::new(1920.0, 1080.0) && *color == navy
                ),
                "{view:?} (overlay {overlay}): {:?}",
                frame.draws.first()
            );
            // The title video is not drawn behind them either.
            menu.set_video_background(true);
            assert!(!menu.shows_video(), "{view:?}");
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_challenge_list_shows_the_champion_section_instead_of_the_scenario_modifiers() {
    use crate::menu::MenuView;
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let (mut menu, _scenario, champion) = crate::menu::MenuState::for_challenge_tests("frame");
    let actions = |menu: &crate::menu::MenuState| -> Vec<UiAction> {
        runtime
            .build_menu_view_frame(menu, &atlas, 1920.0, 1080.0, None)
            .expect("the New Game frame")
            .actions
            .iter()
            .map(|(_, action)| *action)
            .collect()
    };
    // The scenario list: the modifiers' "Start Simulation", no champion section.
    assert_eq!(menu.view(), MenuView::NewGame);
    let scenarios = actions(&menu);
    assert!(scenarios.contains(&UiAction::Menu(MenuCommand::StartSimulation)));
    assert!(!scenarios.contains(&UiAction::Menu(MenuCommand::SelectChampion)));
    // The challenge list, nothing picked: "Select Champion", the scenario launcher, a start that is not a button; no modifiers.
    menu.menu_command(MenuCommand::ToggleChallenges);
    let empty = actions(&menu);
    assert!(!empty.contains(&UiAction::Menu(MenuCommand::StartSimulation)));
    assert!(empty.contains(&UiAction::Menu(MenuCommand::SelectChampion)));
    assert!(empty.contains(&UiAction::Menu(MenuCommand::StartChallenge(false))));
    assert!(
        !empty.contains(&UiAction::Menu(MenuCommand::StartChallenge(true))),
        "`startChallengeButton.interactable = selectedChampion != null`"
    );
    // A champion picked: its row with "Select Other", and "Start Challenge" works.
    menu.set_champion(champion);
    let picked = actions(&menu);
    assert!(picked.contains(&UiAction::Menu(MenuCommand::StartChallenge(true))));
    assert!(
        picked.contains(&UiAction::Menu(MenuCommand::SelectChampion)),
        "Select Other"
    );
    assert!(!picked.contains(&UiAction::Menu(MenuCommand::StartSimulation)));
}

#[test]
fn the_buttons_beside_the_challenge_list_are_the_challenge_ones() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = window_fixture() else {
        return;
    };
    let (mut menu, _scenario, _champion) = crate::menu::MenuState::for_challenge_tests("buttons");
    let sim = atlas
        .texture_of_alias("simulation_icon")
        .expect("the simulation icon is in the atlas");
    let frame = |menu: &crate::menu::MenuState| {
        runtime
            .build_menu_view_frame(menu, &atlas, 1920.0, 1080.0, None)
            .expect("the New Game frame")
    };
    // 70 x 70 `simulation_icon` pictures: the small "launch as a scenario" button is 80, a scenario's own picture is bigger.
    let launchers = |frame: &UiFrame| {
        frame
            .draws
            .iter()
            .filter(|draw| {
                matches!(draw, UiDraw::Image { texture, size, .. }
                    if *texture == sim && (size.x - 70.0).abs() < 0.5 && (size.y - 70.0).abs() < 0.5)
            })
            .count()
    };
    let titles = |frame: &UiFrame| -> Vec<&'static str> {
        frame.tips.iter().map(|tip| tip.tip.title).collect()
    };
    // The scenario list: "Challenges" and "Create New Scenario" (`showWithScenarios`).
    let scenarios = frame(&menu);
    let scenario_titles = titles(&scenarios);
    for (title, shown) in [
        ("Challenges", true),
        ("Create New Scenario", true),
        ("Scenarios", false),
        ("Create New Challenge", false),
    ] {
        assert_eq!(
            scenario_titles.contains(&title),
            shown,
            "{title}: {scenario_titles:?}"
        );
    }
    // The challenge list: `ScenariosButton` (back to the scenarios, `simulation_icon` over the whole button) and `New Challenge Button`
    // take their places (`showWithChallenges`).
    menu.menu_command(MenuCommand::ToggleChallenges);
    let challenges = frame(&menu);
    let challenge_titles = titles(&challenges);
    for (title, shown) in [
        ("Scenarios", true),
        ("Create New Challenge", true),
        ("Challenges", false),
        ("Create New Scenario", false),
    ] {
        assert_eq!(
            challenge_titles.contains(&title),
            shown,
            "{title}: {challenge_titles:?}"
        );
    }
    assert_eq!(
        launchers(&challenges),
        launchers(&scenarios) + 1,
        "one more 70 x 70 simulation icon: the button back to the scenarios"
    );
    // The tooltip and the picture sit on the same button.
    let back = challenges
        .tips
        .iter()
        .find(|tip| tip.tip.title == "Scenarios")
        .expect("the tooltip of the button back to the scenarios");
    assert!(
        (back.size.x - 70.0).abs() < 0.5 && (back.size.y - 70.0).abs() < 0.5,
        "{:?}",
        back.size
    );
    assert!(
        challenges.draws.iter().any(|draw| matches!(
            draw,
            UiDraw::Image { texture, pos, size, .. }
                if *texture == sim
                    && pos.distance(back.pos) < 0.01
                    && size.distance(back.size) < 0.01
        )),
        "the picture covers the whole button ({:?} {:?}): {:?}",
        back.pos,
        back.size,
        challenges
            .draws
            .iter()
            .filter(|draw| matches!(draw, UiDraw::Image { texture, .. } if *texture == sim))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_challenge_hides_the_hud_buttons_the_manager_lists_and_closes_the_rows_over_them() {
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    let frame = |app: &App| runtime.build_frame(app, &atlas, 1920.0, 1080.0);
    let rect_of = |frame: &UiFrame, wanted: UiAction| {
        let (id, _) = frame.actions.iter().find(|(_, action)| *action == wanted)?;
        frame
            .hits
            .iter()
            .find(|hit| hit.0 == *id)
            .map(|(_, pos, size)| (*pos, *size))
    };
    let plain = frame(&app);
    let pen = UiAction::OpenPanel(PanelKind::WorldDynamics);
    let (placer, actions, view) = (
        UiAction::ShowToolbar(0),
        UiAction::ShowToolbar(1),
        UiAction::ShowToolbar(2),
    );
    for action in [pen, placer, actions, view] {
        assert!(
            rect_of(&plain, action).is_some(),
            "{action:?} is a control of the HUD"
        );
    }
    let plain_view = rect_of(&plain, view).expect("view button");
    // The bar-chart button (`InformationPanelButton`) is left of the pen in the top-right row.
    let chart = UiAction::Invoke(ControlCommand::OpenGraphs);
    let plain_chart = rect_of(&plain, chart).expect("the chart button");
    // A challenge begins (its restrictions are what `challenge_is_running` says).
    app.challenge_params = Some(bibites_core::settings::ChallengeParameters::game_defaults());
    let hidden = frame(&app);
    for action in [pen, placer, actions] {
        assert!(
            rect_of(&hidden, action).is_none(),
            "{action:?} is hidden in a challenge"
        );
    }
    // The bottom-left row closes over the two hidden buttons: the view button is where the placer was (x 10).
    let view_now = rect_of(&hidden, view).expect("the view button stays");
    assert!(
        (view_now.0.x - (plain_view.0.x - 120.0)).abs() < 0.5,
        "{view_now:?} {plain_view:?}"
    );
    // The top-right row is right aligned: what was left of the pen moves right by a button and a spacing.
    let chart_now = rect_of(&hidden, chart).expect("the chart button stays");
    assert!(
        (chart_now.0.x - plain_chart.0.x - 65.0).abs() < 0.5,
        "{chart_now:?} {plain_chart:?}"
    );
}

#[test]
fn the_settings_screens_reset_warnings_button_resets_the_warnings() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-resetwarn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(4);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::Settings);
    let frame = runtime
        .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
        .expect("the settings frame");
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::Menu(MenuCommand::ResetWarnings)),
        "the Reset Warnings button resets the warnings (it used to be unavailable)"
    );
    assert!(
        !frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::Menu(MenuCommand::Unavailable(6)))
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_disabled_button_tint_is_unitys_default() {
    // `ColorBlock.disabledColor` = (0.784, 0.784, 0.784, 0.502) over an opaque white image.
    assert_eq!(
        disabled_button_tint([255, 255, 255, 255]),
        [200, 200, 200, 128]
    );
    assert_eq!(disabled_button_tint([0, 0, 0, 0]), [0, 0, 0, 0]);
}

#[test]
fn the_title_menus_dialogs_are_not_scaled_by_the_worlds_popup_holder() {
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let build = |scale: f32| {
        runtime
            .dialog_frame(
                &atlas,
                1920.0,
                1080.0,
                None,
                "Title",
                "Text",
                &["Cancel", "YES"],
                scale,
                100,
            )
            .expect("the dialog")
    };
    let title_px = |frame: &UiFrame| {
        frame.draws.iter().find_map(|draw| match draw {
            UiDraw::Text { text, px, .. } if text == "Title" => Some(*px),
            _ => None,
        })
    };
    // The world's holder scales the popup by 1.35: 108 x 40.5 px buttons, 24 pt titles drawn 32.4 px.
    let (frame, world) = build(1.35);
    assert!((world[0][2] - 108.0).abs() < 1e-3 && (world[0][3] - 40.5).abs() < 1e-3);
    assert!(
        (world[0][0] - 703.5).abs() < 1e-3,
        "Cancel at the inner left edge"
    );
    assert!((title_px(&frame).expect("title") - 32.4).abs() < 0.05);
    // The title menu's holder is not scaled: 80 x 30 buttons inside the 400-wide panel (x 760..1160).
    let (frame, menu) = build(1.0);
    assert!((menu[0][2] - 80.0).abs() < 1e-3 && (menu[0][3] - 30.0).abs() < 1e-3);
    assert!(
        (menu[0][0] - 770.0).abs() < 1e-3,
        "Cancel at the inner left edge"
    );
    assert!(
        (menu[1][0] + menu[1][2] - 1150.0).abs() < 1e-3,
        "YES at the inner right edge"
    );
    assert!((title_px(&frame).expect("title") - 24.0).abs() < 0.05);
}

#[test]
fn the_settings_dropdown_rows_open_their_lists_and_a_click_on_an_option_picks_it() {
    use crate::ui::DropdownTarget;
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let Ok(mut fonts) = crate::ui::FontSet::load(&atlas) else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-setdrop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(4);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::Settings);
    let mut checked = 0;
    for tab in 0..3 {
        menu.menu_command(crate::ui::MenuCommand::SettingsTab(tab));
        let frame = runtime
            .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
            .expect("the settings frame");
        let rows: Vec<(Vec2, Vec2, DropdownTarget)> = frame
            .actions
            .iter()
            .filter_map(|(id, action)| match action {
                UiAction::DropdownOpen(target @ DropdownTarget::Setting(_)) => frame
                    .hits
                    .iter()
                    .find(|hit| hit.0 == *id)
                    .map(|hit| (hit.1, hit.2, *target)),
                _ => None,
            })
            .collect();
        for (pos, size, target) in rows {
            let centre = pos + size * 0.5;
            // A click on the dropdown opens its list under it.
            menu.click_native(&atlas, &mut fonts, 1920.0, 1080.0, Some(&runtime), centre);
            let list = menu.dropdown_list().expect("the click opens the list");
            assert_eq!(list.target, target);
            assert!((list.anchor[0] - pos.x).abs() < 1.0 && (list.anchor[2] - size.x).abs() < 1.0);
            let laid = list.lay_out(Vec2::new(1920.0, 1080.0), 1.0);
            // The list's rows are the topmost hits: a click on the second option picks it.
            let frame = menu.build_frame(&atlas, &mut fonts, 1920.0, 1080.0, Some(&runtime));
            let (row, rect) = laid.rows[1];
            let on_row = Vec2::new(rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5);
            assert_eq!(
                frame.action_at(on_row),
                Some(UiAction::DropdownPick(row as u16)),
                "{target:?}"
            );
            menu.click_native(&atlas, &mut fonts, 1920.0, 1080.0, Some(&runtime), on_row);
            assert!(menu.dropdown_list().is_none(), "the pick closes the list");
            let DropdownTarget::Setting(index) = target else {
                unreachable!()
            };
            assert_eq!(
                menu.user_settings().current_choice(usize::from(index)),
                Some(1),
                "{target:?}"
            );
            // Opening it again and clicking outside closes it without a pick.
            menu.click_native(&atlas, &mut fonts, 1920.0, 1080.0, Some(&runtime), centre);
            assert!(menu.dropdown_list().is_some());
            menu.click_native(
                &atlas,
                &mut fonts,
                1920.0,
                1080.0,
                Some(&runtime),
                Vec2::new(5.0, 5.0),
            );
            assert!(
                menu.dropdown_list().is_none(),
                "a click elsewhere closes it"
            );
            checked += 1;
        }
    }
    assert!(
        checked >= 2,
        "the Settings screens have dropdown rows: {checked}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_new_game_modifiers_open_a_list_instead_of_toggling_a_hand_drawn_one() {
    use crate::ui::DropdownTarget;
    let Some((_, _, _)) = native_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-ngdrop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.open_view_for_capture(crate::menu::MenuView::NewGame);
    let dropdown = |path: &str| Node {
        name: "Dropdown".to_owned(),
        path: path.to_owned(),
        ..Node::default()
    };
    let base = "UI/NewGameScenarios/ScenarioSelector/Holder/RightPanels/RightGroup/ParametersPanel/Content/Options";
    // The five modifiers are `basicDropdown`, `basicDropdown (1)` ... `basicDropdown (4)`.
    for (suffix, index) in [
        ("", 0_u8),
        (" (1)", 1),
        (" (2)", 2),
        (" (3)", 3),
        (" (4)", 4),
    ] {
        let action = menu_hit_action(
            &menu,
            &dropdown(&format!(
                "{base}/left options/basicDropdown{suffix}/Dropdown"
            )),
        );
        assert_eq!(
            action,
            Some(UiAction::DropdownOpen(DropdownTarget::Modifier(index))),
            "basicDropdown{suffix}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_settings_screens_rows_carry_their_help_texts() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-settips-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(4);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::Settings);
    // The three tabs together list the rows' tips: title = the setting's name, text = its help.
    let mut shown: Vec<(&str, &str)> = Vec::new();
    for tab in 0..3 {
        menu.menu_command(MenuCommand::SettingsTab(tab));
        let frame = runtime
            .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
            .expect("the settings frame");
        shown.extend(
            frame
                .tips
                .iter()
                .map(|rect| (rect.tip.title, rect.tip.content)),
        );
    }
    let content_of = |title: &str| {
        shown
            .iter()
            .find(|(shown_title, _)| *shown_title == title)
            .map(|(_, content)| *content)
    };
    assert!(shown.len() >= 10, "{} row tips: {shown:?}", shown.len());
    assert_eq!(
        content_of("Show Grid"),
        Some("If enabled, a grid will be displayed at regular intervals")
    );
    assert_eq!(
        content_of("Autosave"),
        Some(
            "This enables autosaves at regular intervals. It's cumbersome, but it allows you to restore the simulation in the event of a crash."
        )
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_librarys_buttons_are_live_and_the_saved_tab_has_its_own_list() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let root = crate::menu::throwaway_library("frame-library");
    let mut menu = crate::menu::MenuState::new(None, &root)
        .with_private_settings(&root.join("s.json"))
        .with_library_root(&root);
    menu.move_selection(3);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::Library);
    let build = |menu: &crate::menu::MenuState| {
        runtime
            .build_menu_view_frame(menu, &atlas, 1920.0, 1080.0, None)
            .expect("the library frame")
    };
    let has = |frame: &UiFrame, wanted: MenuCommand| {
        frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::Menu(wanted))
    };
    let titles = |frame: &UiFrame| -> Vec<String> {
        frame
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::Text { text, .. } if text.ends_with(" Bibites") => Some(text.clone()),
                _ => None,
            })
            .collect()
    };

    // The Templates tab lists the two templates; the buttons next to them work.
    let frame = build(&menu);
    for wanted in [
        MenuCommand::LibraryTab(0),
        MenuCommand::LibraryTab(1),
        MenuCommand::LibraryReload,
        MenuCommand::LibraryOpenFolder,
    ] {
        assert!(has(&frame, wanted), "{wanted:?}");
    }
    assert!(has(&frame, MenuCommand::SelectTemplate(0)));
    assert!(has(&frame, MenuCommand::SelectTemplate(1)));
    assert!(
        !has(&frame, MenuCommand::SelectTemplate(2)),
        "that one is a saved bibite"
    );
    assert_eq!(titles(&frame), ["Template Bibites"]);
    // `mine` is selected and can be deleted; the official bibite cannot (its button also gets
    // the Button's disabled tint, see `the_disabled_button_tint_is_unitys_default`).
    assert!(has(&frame, MenuCommand::LibraryDelete));
    menu.menu_command(MenuCommand::SelectTemplate(1));
    let frame = build(&menu);
    assert!(!has(&frame, MenuCommand::LibraryDelete));
    // The editor's buttons: the submit button ("Edit Bibite" in a Library opened without a goal), Edit and Create New.
    assert!(has(&frame, MenuCommand::StartTemplate));
    assert!(has(&frame, MenuCommand::EditTemplate));
    assert!(has(&frame, MenuCommand::NewTemplate));
    let words: Vec<&str> = frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(words.contains(&"Edit Bibite"), "{words:?}");
    assert!(!words.contains(&"Select Bibite"), "{words:?}");

    // The Saved tab lists the saved bibite under its own title.
    menu.menu_command(MenuCommand::LibraryTab(1));
    let frame = build(&menu);
    assert!(has(&frame, MenuCommand::SelectTemplate(2)));
    assert!(!has(&frame, MenuCommand::SelectTemplate(0)));
    assert_eq!(titles(&frame), ["Saved Bibites"]);

    // Delete asks with the file-deletion warning (a popup with its checkbox).
    menu.menu_command(MenuCommand::SelectTemplate(2));
    menu.menu_command(MenuCommand::LibraryDelete);
    assert!(menu.confirm_library_delete());
    let frame = build(&menu);
    assert!(has(&frame, MenuCommand::ConfirmLibraryDelete(true)));
    assert!(has(&frame, MenuCommand::ConfirmLibraryDelete(false)));
    assert!(has(&frame, MenuCommand::ToggleDoNotShowAgain));
    let words: Vec<&str> = frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(words.contains(&"Deleting Bibite File"), "{words:?}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_nodes_half_and_quarter_turns_are_read_from_its_local_rotation() {
    let turned = |z: f32, w: f32| {
        let mut node = Node::default();
        node.rect.local_rotation = Quaternion {
            x: 0.0,
            y: 0.0,
            z,
            w,
        };
        quarter_turns(&node)
    };
    let half = std::f32::consts::FRAC_1_SQRT_2;
    assert_eq!(turned(0.0, 1.0), None, "upright");
    assert_eq!(
        turned(half, half),
        Some(1),
        "+90 degrees (the Library's badges)"
    );
    assert_eq!(
        turned(1.0, 0.0),
        Some(2),
        "half a turn (a closed foldout's arrow)"
    );
    assert_eq!(turned(-1.0, 0.0), Some(2), "-z is the same half turn");
    assert_eq!(turned(-half, half), Some(3), "-90 degrees");
    assert_eq!(
        turned(0.84, 0.54),
        None,
        "a spinner's arbitrary angle is not drawn turned"
    );
}

#[test]
fn the_dynamic_panel_centres_its_labels_on_the_game_fonts_line_boxes() {
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    let Some(fonts) = crate::text_sdf::SdfFonts::discover(std::path::Path::new(".")) else {
        return;
    };
    app.panels.open(PanelKind::WorldDynamics);
    let frame = runtime.build_frame_with_fonts(&app, &atlas, Some(&fonts), 1920.0, 1080.0);
    let label = |wanted: &str| {
        frame.draws.iter().find_map(|draw| match draw {
            UiDraw::Text { text, pos, .. } if text == wanted => Some(*pos),
            _ => None,
        })
    };
    // Captured in the game (the `Name` boxes are 562 x 40 at 228 and 288 from the top; `text_info` of TMP: Roboto-Bold 25 has a line of 29.297,
    // its baseline sits 8.545 under the box's middle, the line box is centred): the line's top is (40 - 29.297) / 2 under the box's.
    let corpses = label("Corpses").expect("the first toggle's label");
    assert!(
        (corpses.y - (228.0 + (40.0 - 29.296_877) / 2.0)).abs() < 0.05,
        "{corpses:?}"
    );
    let mutations = label("Prevent Mutations").expect("the second toggle's label");
    assert!(
        (mutations.y - (288.0 + (40.0 - 29.296_877) / 2.0)).abs() < 0.05,
        "{mutations:?}"
    );
    // The title (Boston Black 36, a 50 high box at 158): a line of 46.8.
    let title = label("Simulation Options").expect("the panel's title");
    assert!(
        (title.y - (158.0 + (50.0 - 46.8) / 2.0)).abs() < 0.05,
        "{title:?}"
    );
}

#[test]
fn the_worlds_zones_tab_lists_the_live_zones_with_the_games_controls() {
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    assert!(!app.world.zones.zones.is_empty());
    app.panels.open(PanelKind::WorldDynamics);
    app.dyn_panel.tab = 1;
    let has = |frame: &UiFrame, wanted: UiAction| {
        frame.actions.iter().any(|(_, action)| *action == wanted)
    };
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    // The corner button shows and hides the Preview panel, and says so when hovered.
    assert!(has(
        &frame,
        UiAction::Invoke(ControlCommand::ToggleZonePreview)
    ));
    assert!(
        frame
            .tips
            .iter()
            .any(|rect| rect.tip.title == "Toggle Preview")
    );
    // The Zones header: `ZonesEditorPanel.AddZone` and `DeleteAllZones`.
    assert!(has(&frame, UiAction::Invoke(ControlCommand::AddZone)));
    assert!(has(
        &frame,
        UiAction::Invoke(ControlCommand::RequestClearZones)
    ));
    // The first zone's item, closed: its open bar, its name field, and no delete button yet.
    assert!(has(&frame, UiAction::ZoneOpen(0, 0)));
    assert!(has(&frame, UiAction::ZoneNameEdit(0)));
    assert!(!has(
        &frame,
        UiAction::Invoke(ControlCommand::DeleteZone(0))
    ));
    assert!(
        !frame
            .actions
            .iter()
            .any(|(_, action)| matches!(action, UiAction::ZoneSlide(0, ..))),
        "a closed item shows no controls"
    );
    // Open, it shows the zone's sliders, toggles and dropdowns and its delete button (which
    // asks first); the rows carry the zone settings' help texts.
    app.dyn_panel.open_items.push((0, 0));
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(
        frame
            .tips
            .iter()
            .any(|rect| rect.tip.title == "Spawn Pellet of Type"
                && rect.tip.content == "What type of pellets should be spawned"),
        "the dropdown row's tooltip"
    );
    assert!(
        frame.tips.iter().any(|rect| rect.tip.title == "Biomass "),
        "the slider row's tooltip"
    );
    assert!(has(&frame, UiAction::Invoke(ControlCommand::DeleteZone(0))));
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| matches!(action, UiAction::ZoneSlide(0, ..))),
        "an open item shows its sliders"
    );
    assert!(
        frame.actions.iter().any(|(_, action)| matches!(
            action,
            UiAction::DropdownOpen(crate::ui::DropdownTarget::Zone(0, _))
        )),
        "an open item shows its dropdowns"
    );
    // The Zone Groups header sits below the zones: scrolled down it is there, with its two buttons.
    app.dyn_panel.scroll = app.dyn_panel.max_scroll.get();
    assert!(
        app.dyn_panel.scroll > 0.0,
        "the zone list is longer than the panel"
    );
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(has(&frame, UiAction::Invoke(ControlCommand::AddZoneGroup)));
}

/// "Make settings animators work on the scenario creation page": the `+` of the editor's Animation tab opened a creator that was never drawn and had
/// no click areas (the world's panel adds it to its build, the editor's build did not), so no animator could be made there. The creator hangs from the
/// tab's header on the left of the editor, its preset list, sliders, Cancel and OK are on top of the tab and answer a click the way the window routes
/// it, OK puts the animator into the draft, and another tab closes the creator (`SettingsChangersEditor.FillPanel`).
#[test]
fn the_scenario_editors_animation_tab_draws_the_creator_and_its_buttons_work() {
    use crate::zone_editor as ze;
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let default = workspace_path("testdata/real/Default.zip");
    if !native.is_file() || !default.is_file() {
        eprintln!("skipping: the native runtime dump or the Default scenario is absent");
        return;
    }
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump could not be loaded");
        return;
    };
    let Ok(Some(atlas)) = UiAssets::discover() else {
        eprintln!("skipping: UI atlas absent");
        return;
    };
    let dir =
        std::env::temp_dir().join(format!("rustibites-editor-creator-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu = crate::menu::MenuState::new(Some(default), &dir);
    menu.reload_scenarios();
    menu.open_editor_for_capture();
    assert!(menu.editor_action(UiAction::DynTab(crate::scenario_editor::TAB_ANIMS)));
    let (width, height) = (1920.0, 1080.0);
    let build = |menu: &crate::menu::MenuState| {
        runtime
            .build_menu_view_frame(menu, &atlas, width, height, None)
            .expect("the editor's frame")
    };
    let has = |frame: &UiFrame, wanted: UiAction| {
        frame.actions.iter().any(|(_, action)| *action == wanted)
    };
    let rect_of = |frame: &UiFrame, wanted: UiAction| -> (Vec2, Vec2) {
        let (id, _) = frame
            .actions
            .iter()
            .find(|(_, action)| *action == wanted)
            .unwrap_or_else(|| panic!("{wanted:?} is not in the frame"));
        let (_, pos, size) = frame
            .hits
            .iter()
            .find(|hit| hit.0 == *id)
            .expect("its rectangle");
        (*pos, *size)
    };
    // One click on the centre of a control, the way the window routes it: what is on top there must be the control, and the editor takes the action.
    let click_on = |menu: &mut crate::menu::MenuState, wanted: UiAction| {
        let frame = build(menu);
        let (pos, size) = rect_of(&frame, wanted);
        let at = pos + size * 0.5;
        assert_eq!(
            frame.action_at(at),
            Some(wanted),
            "{wanted:?} is covered at {at:?}"
        );
        let actions = frame.interact(at, true, true, &mut crate::ui::UiInteraction::default());
        assert!(
            actions.contains(&wanted),
            "the click did not fire {wanted:?}: {actions:?}"
        );
        // The editor's `+` is a menu command, the rest are the editor's own actions (`MenuState::click_native`).
        let taken = match wanted {
            UiAction::Menu(command) => {
                let _ = menu.menu_command(command);
                true
            }
            _ => menu.editor_action(wanted),
        };
        assert!(taken, "the editor did not take {wanted:?}");
    };
    let (open, submit, cancel) = (
        UiAction::Menu(crate::ui::MenuCommand::EditorAdd(3)),
        UiAction::Invoke(ControlCommand::SubmitAnimatorCreator),
        UiAction::Invoke(ControlCommand::CloseAnimatorCreator),
    );
    // Closed, the tab offers the `+` and nothing of the creator.
    let frame = build(&menu);
    assert!(has(&frame, open), "the + is there");
    assert!(
        !has(&frame, submit) && !has(&frame, cancel),
        "no creator while it is closed"
    );
    // The `+` opens it: the panel is drawn, hangs from the header on the left of the editor, and its controls are all there on top.
    click_on(&mut menu, open);
    assert!(
        menu.editor().expect("the editor").animator.creator.open,
        "the + opens the creator"
    );
    let frame = build(&menu);
    let preset = UiAction::DropdownOpen(crate::ui::DropdownTarget::AnimatorPreset);
    assert!(has(&frame, preset) && has(&frame, submit) && has(&frame, cancel));
    for field in crate::animators::creator_fields(crate::animators::Preset::Linear) {
        assert!(
            frame.actions.iter().any(|(_, action)| matches!(action, UiAction::ZoneSlide(ze::CREATOR_REF, f, ..) if f == field)),
            "creator slider {field}"
        );
    }
    let (ok_pos, ok_size) = rect_of(&frame, submit);
    let scale = frame.scale;
    assert!(
        ok_pos.x >= 44.0 * scale && ok_pos.x + ok_size.x <= 650.0 * scale,
        "OK hangs inside the creator, at the left of the editor: {ok_pos:?}"
    );
    assert!(ok_pos.y > 148.0 * scale, "below the header: {ok_pos:?}");
    // The panel swallows a click on its body, so the list under it is not clicked.
    let (cancel_pos, _) = rect_of(&frame, cancel);
    assert_eq!(
        frame.action_at(Vec2::new(cancel_pos.x + 120.0 * scale, cancel_pos.y)),
        Some(UiAction::Consume)
    );
    // Its tooltips are the rows'.
    assert!(!frame.tips.is_empty(), "the creator's rows have tooltips");
    // The preset list and a typed slider reach the creator; Cancel closes it.
    menu.editor_creator_preset_for_capture(1);
    assert_eq!(
        menu.editor().expect("the editor").animator.creator.preset,
        crate::animators::Preset::ALL[1]
    );
    click_on(&mut menu, cancel);
    assert!(
        !menu.editor().expect("the editor").animator.creator.open,
        "Cancel closes the creator"
    );
    assert!(menu.editor().expect("the editor").changers().is_empty());
    assert!(!has(&build(&menu), submit));
    // OK makes the animator and its card opens, over the same draft that Start and Save take.
    click_on(&mut menu, open);
    click_on(&mut menu, submit);
    let editor = menu.editor().expect("the editor");
    assert!(!editor.animator.creator.open, "OK closes the creator");
    assert_eq!(editor.changers().len(), 1, "OK makes the animator");
    assert!(editor.open_items.contains(&(3, 0)));
    assert!(
        has(
            &build(&menu),
            UiAction::Invoke(ControlCommand::DeleteAnimator(0))
        ),
        "its card is in the list"
    );
    // Another tab closes an open creator.
    click_on(&mut menu, open);
    assert!(menu.editor().expect("the editor").animator.creator.open);
    assert!(menu.editor_action(UiAction::DynTab(crate::scenario_editor::TAB_SIM)));
    assert!(
        !menu.editor().expect("the editor").animator.creator.open,
        "a tab switch closes the creator"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_worlds_animation_tab_offers_the_creator_the_cards_and_the_graph() {
    use crate::zone_editor as ze;
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    app.panels.open(PanelKind::WorldDynamics);
    app.dyn_panel.tab = 4;
    let has = |frame: &UiFrame, wanted: UiAction| {
        frame.actions.iter().any(|(_, action)| *action == wanted)
    };
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    // The header: `+` opens the creator; "remove all" is not offered while there are no animators.
    assert!(has(
        &frame,
        UiAction::Invoke(ControlCommand::OpenAnimatorCreator)
    ));
    // A click on the `+` (the way the headless harness and the window route it) opens the creator.
    let actions = frame.interact(
        Vec2::new(970.0, 268.0),
        true,
        true,
        &mut crate::ui::UiInteraction::default(),
    );
    app.apply_ui_actions(&actions);
    assert!(
        app.animator.creator.open,
        "the + opens the creator: {actions:?}"
    );
    app.animator.creator.open = false;
    // The creator: its preset dropdown, its sliders, Cancel and OK.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(has(
        &frame,
        UiAction::DropdownOpen(crate::ui::DropdownTarget::AnimatorPreset)
    ));
    assert!(has(
        &frame,
        UiAction::Invoke(ControlCommand::SubmitAnimatorCreator)
    ));
    assert!(has(
        &frame,
        UiAction::Invoke(ControlCommand::CloseAnimatorCreator)
    ));
    for field in crate::animators::creator_fields(crate::animators::Preset::Linear) {
        assert!(
            frame
                .actions
                .iter()
                .any(|(_, action)| matches!(action, UiAction::ZoneSlide(ze::CREATOR_REF, f, ..) if f == field)),
            "creator slider {field}"
        );
    }
    // OK makes the animator: its card is open with its controls.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SubmitAnimatorCreator)]);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(has(
        &frame,
        UiAction::Invoke(ControlCommand::RequestClearAnimators)
    ));
    assert!(has(
        &frame,
        UiAction::Invoke(ControlCommand::DeleteAnimator(0))
    ));
    assert!(has(&frame, UiAction::ZoneNameEdit(ze::animator_ref(0))));
    assert!(has(
        &frame,
        UiAction::ZoneToggle(ze::animator_ref(0), ze::ANIM_REPEAT)
    ));
    assert!(has(
        &frame,
        UiAction::ZoneReset(ze::animator_ref(0), ze::ANIM_START)
    ));
    assert!(has(
        &frame,
        UiAction::DropdownOpen(crate::ui::DropdownTarget::AnimatorBase(0))
    ));
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| matches!(action, UiAction::ZoneSlide(r, f, ..) if *r == ze::animator_ref(0) && *f == ze::ANIM_START)),
        "the start slider"
    );
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| matches!(action, UiAction::AnimGraph(0, ..))),
        "the graph's plot"
    );
    // A base item and a picked point bring their controls.
    assert!(app.animator_dropdown_pick(crate::ui::DropdownTarget::AnimatorBase(0), 1));
    app.animator.point = Some((0, 1));
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(has(
        &frame,
        UiAction::Invoke(ControlCommand::RemoveAnimatorBase(0, 0))
    ));
    assert!(has(
        &frame,
        UiAction::DropdownOpen(crate::ui::DropdownTarget::AnimatorInterpolation(0))
    ));
    assert!(has(
        &frame,
        UiAction::DynEditValue(crate::dyn_panel::FieldRef::Zone(
            ze::animator_ref(0),
            ze::ANIM_POINT_TIME
        ))
    ));
}

/// SPEC-038 D (SPEC-034 regression): on canvases that are not 16:9 the settings panel is moved by `dyn_panel_offset` and the `PointEditor` of the animator's
/// initial node (`x = 0`, the left edge of the plot) must still fall inside the panel as it is drawn: its time and value fields are on screen and between the
/// panel's edges, not behind the frame.
#[test]
fn point_editor_stays_inside_shifted_panel_on_wide_and_tall_canvases() {
    use crate::zone_editor as ze;
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let Some(atlas) = UiAssets::discover()
        .ok()
        .flatten()
        .filter(|_| native.is_file())
    else {
        eprintln!("skipping: the native runtime dump or the UI atlas is absent");
        return;
    };
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump could not be loaded");
        return;
    };
    let loaded = crate::app::LoadedWorld::load(None, 12_345, 4, 1).expect("synthetic world");
    let mut app = App::new(loaded, Vec2::new(1280.0, 800.0), None);
    app.refresh_overlay(0.0);
    app.panels.open(PanelKind::WorldDynamics);
    app.dyn_panel.tab = 4;
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SubmitAnimatorCreator)]);
    assert_eq!(app.world.settings_changers.len(), 1, "the animator exists");
    // The initial node (slot 0) is the one at `x = 0`, on the plot's left edge.
    app.animator.point = Some((0, 0));
    let reference = ze::animator_ref(0);
    for (width, height) in [(2560.0_f32, 1080.0_f32), (1920.0, 1200.0), (1440.0, 810.0)] {
        let frame = runtime.build_frame(&app, &atlas, width, height);
        let scale = UiFrame::scaler(width, height);
        let dx = dyn_panel_offset(Vec2::new(width / scale, height / scale));
        let [px0, py0, px1, _] = crate::dyn_panel::PANEL;
        for field in [ze::ANIM_POINT_TIME, ze::ANIM_POINT_VALUE] {
            let wanted = UiAction::DynEditValue(crate::dyn_panel::FieldRef::Zone(reference, field));
            let id = frame
                .actions
                .iter()
                .find(|(_, action)| *action == wanted)
                .map(|(id, _)| *id)
                .unwrap_or_else(|| panic!("{width}x{height}: no field {field} in the PointEditor"));
            let (_, pos, size) = *frame
                .hits
                .iter()
                .find(|(hit, _, _)| *hit == id)
                .expect("the field's click area");
            let (left, right) = (pos.x / scale, (pos.x + size.x) / scale);
            assert!(
                left >= px0 + dx - 0.5 && right <= px1 + dx + 0.5,
                "{width}x{height}: the field {field} spans {left}..{right} outside the panel {}..{}",
                px0 + dx,
                px1 + dx
            );
            assert!(
                pos.y / scale >= py0 && (pos.y + size.y) <= height + 0.5,
                "{width}x{height}: the field {field} is at y {}..{} on a canvas {height} px high",
                pos.y,
                pos.y + size.y
            );
        }
    }
}

/// The report "I can't create a settings animator", frame by frame the way the window runs it: a click is a press on one frame and the release on a LATER
/// one, built after the app moved on (`UiFrame::interact` fires only when the same widget is under the pointer at both). The Information panel was open:
/// it stayed over the settings panel and over the creator's OK button, and a click on OK fell on the panel. `DynamicSettingsPanel.onOpen` deactivates
/// `QuickStatsHolder` (the panel and the Info tab), so with the pen pressed nothing of it is left to cover or take a click; and OK creates the
/// animator for every preset, also when the Information panel is dismissed first.
#[test]
fn the_creators_ok_button_creates_the_animator_with_the_information_panel_around() {
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    let (width, height) = (1920.0, 1080.0);
    app.set_viewport(width, height);
    let build = |app: &App| {
        // The window's order: the runtime frame, the extra panels over it, an open dropdown list over those.
        let mut frame = runtime.build_frame_with_fonts(app, &atlas, None, width, height);
        crate::hud::draw_extra_panels(&mut frame, app, &atlas, None, width, height, true);
        if let Some(open) = app.dropdown_open.as_ref() {
            crate::dropdown::emit(
                &mut frame,
                &atlas,
                None,
                open,
                Vec2::new(width, height),
                app.cursor,
            );
        }
        frame
    };
    let has = |frame: &UiFrame, wanted: UiAction| {
        frame.actions.iter().any(|(_, action)| *action == wanted)
    };
    let rect_of = |frame: &UiFrame, wanted: UiAction| -> (Vec2, Vec2) {
        let (id, _) = frame
            .actions
            .iter()
            .find(|(_, action)| *action == wanted)
            .unwrap_or_else(|| panic!("{wanted:?} is not in the frame"));
        let (_, pos, size) = frame
            .hits
            .iter()
            .find(|hit| hit.0 == *id)
            .expect("its rectangle");
        (*pos, *size)
    };
    // One click on the centre of a control: what is on top there must be the control (else the click lands on what covers it).
    let click_on = |app: &mut App, wanted: UiAction| {
        let pressed = build(app);
        let (pos, size) = rect_of(&pressed, wanted);
        let at = pos + size * 0.5;
        assert_eq!(
            pressed.action_at(at),
            Some(wanted),
            "{wanted:?} is covered at {at:?}"
        );
        // `remember_click_rect`: a dropdown's list hangs from the control that was clicked.
        app.click_rect = [
            pos.x / pressed.scale,
            pos.y / pressed.scale,
            size.x / pressed.scale,
            size.y / pressed.scale,
        ];
        pressed.interact(at, true, false, &mut app.interaction);
        app.advance(1.0 / 60.0);
        let actions = build(app).interact(at, false, true, &mut app.interaction);
        assert!(
            actions.contains(&wanted),
            "the release did not fire {wanted:?}: {actions:?}"
        );
        app.apply_ui_actions(&actions);
    };
    let (open_info, close_info) = (
        UiAction::Invoke(ControlCommand::OpenInformation),
        UiAction::Invoke(ControlCommand::InformationClose),
    );
    let pen = UiAction::OpenPanel(PanelKind::WorldDynamics);
    let create = |app: &mut App, preset: usize| {
        click_on(app, UiAction::DynTab(4));
        click_on(app, UiAction::Invoke(ControlCommand::OpenAnimatorCreator));
        assert!(app.animator.creator.open, "the + opens the creator");
        if preset > 0 {
            click_on(
                app,
                UiAction::DropdownOpen(crate::ui::DropdownTarget::AnimatorPreset),
            );
            click_on(app, UiAction::DropdownPick(preset as u16));
            assert_eq!(
                app.animator.creator.preset,
                crate::animators::Preset::ALL[preset],
                "the list's pick is the preset"
            );
        }
        let before = app.world.settings_changers.len();
        click_on(app, UiAction::Invoke(ControlCommand::SubmitAnimatorCreator));
        assert!(!app.animator.creator.open, "OK closes the creator");
        assert_eq!(
            app.world.settings_changers.len(),
            before + 1,
            "OK creates the animator: {}",
            app.last_action
        );
    };
    // The Info tab opens the Information panel; the pen then opens the settings panel, and `QuickStatsHolder` goes inactive with it.
    assert!(has(&build(&app), open_info), "the Info tab is there");
    click_on(&mut app, open_info);
    assert!(
        app.panels.is_open(PanelKind::Information) && has(&build(&app), close_info),
        "the Information panel is up"
    );
    click_on(&mut app, pen);
    assert!(app.panels.is_open(PanelKind::WorldDynamics) && app.quick_stats_hidden());
    let with_pen = build(&app);
    assert!(
        !has(&with_pen, close_info),
        "no Information panel over the settings panel"
    );
    assert!(
        !has(&with_pen, open_info),
        "no Info tab in the corner of the settings panel"
    );
    // The first animator, the Linear preset, with the Information panel still open underneath (it was never dismissed).
    create(&mut app, 0);
    assert!(
        app.panels.is_open(PanelKind::Information),
        "only inactive meanwhile"
    );
    // The settings panel closes (its X): `QuickStatsHolder` is active again, the Information panel is as it was, and is dismissed with its X.
    click_on(&mut app, UiAction::ClosePanel);
    assert!(!app.panels.is_open(PanelKind::WorldDynamics) && !app.quick_stats_hidden());
    let without_pen = build(&app);
    assert!(
        has(&without_pen, close_info) && !has(&without_pen, open_info),
        "the Information panel is back, the Info tab stays hidden"
    );
    click_on(&mut app, close_info);
    assert!(!app.panels.is_open(PanelKind::Information));
    assert!(
        has(&build(&app), open_info),
        "the Info tab is back with the panel closed"
    );
    // The other presets, with the dropdown in between, on the Information-free screen.
    click_on(&mut app, pen);
    create(&mut app, 1);
    create(&mut app, 2);
    assert_eq!(app.world.settings_changers.len(), 3);
}

/// Every click area of the window's frame has an id of its own (the runtime frame, the panels over it, an open dropdown list), in the states of the
/// settings flow: `UiFrame::interact` answers with every action of the id it hit, so a shared id fires a second control's action.
#[test]
fn the_windows_frame_gives_every_click_area_an_id_of_its_own() {
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    let (width, height) = (1920.0, 1080.0);
    app.set_viewport(width, height);
    let build = |app: &App| {
        let mut frame = runtime.build_frame_with_fonts(app, &atlas, None, width, height);
        crate::hud::draw_extra_panels(&mut frame, app, &atlas, None, width, height, true);
        if let Some(open) = app.dropdown_open.as_ref() {
            crate::dropdown::emit(
                &mut frame,
                &atlas,
                None,
                open,
                Vec2::new(width, height),
                app.cursor,
            );
        }
        frame
    };
    let mut problems = Vec::new();
    let mut check = |app: &App, what: &str| {
        let frame = build(app);
        let shared = frame.shared_ids();
        eprintln!(
            "IDS {what}: {} click areas, {} shared ids",
            frame.hits.len(),
            shared.len()
        );
        for id in shared {
            let actions: Vec<String> = frame
                .actions
                .iter()
                .filter(|(other, _)| *other == id)
                .map(|(_, action)| format!("{action:?}"))
                .collect();
            problems.push(format!("{what}: id {id} carries {actions:?}"));
        }
    };
    check(&app, "the world");
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenInformation)]);
    check(&app, "the Information panel");
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::WorldDynamics)]);
    for tab in 0..=4 {
        app.dyn_panel.tab = tab;
        check(&app, &format!("the settings panel, tab {tab}"));
    }
    app.dyn_panel.tab = 4;
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
    check(&app, "the animator creator");
    for preset in 0..3 {
        app.animator.creator.preset = crate::animators::Preset::ALL[preset];
        app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SubmitAnimatorCreator)]);
        app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
    }
    check(&app, "the animator creator over three animators");
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::CloseAnimatorCreator)]);
    check(&app, "three animators");
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::Graphs)]);
    check(&app, "the Graphs page");
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenEscapeMenu)]);
    check(&app, "the pause menu over the Graphs page");
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The settings panel is flush with the right edge of the canvas (the window over the UI scale), which is wider than 1920 reference px in a window that is
/// wider than 16:9. Its click areas were laid out for 1920 x 1080 and stayed where the 16:9 panel has its buttons while the panel moved: in any window that
/// is not 16:9 (a maximised one, 16:10, ultra-wide) the visible tabs, Save, Close and the animator creator's OK and Cancel were somewhere else than where
/// they answered clicks (the sliders' tracks too), and the creator was drawn lower by what the canvas has beyond 1080 reference px in height.
/// The capture's own window (1920 x 1080) is the reference: every click area, and every text of the panel, is where it is there moved right by what the
/// canvas has beyond 1920 reference px (nothing moves down), all of it times the UI scale. (The test atlas has no sprites, so the texts are what shows
/// where the panel is drawn; the pictures of a 1600 x 900 window clicked where the buttons are drawn are in docs/PARITY_REMAINING.md.)
#[test]
fn the_settings_panels_buttons_answer_clicks_where_they_are_drawn_in_any_window() {
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    app.panels.open(PanelKind::WorldDynamics);
    app.dyn_panel.tab = 4;
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
    let build = |app: &mut App, width: f32, height: f32| {
        app.set_viewport(width, height);
        runtime.build_frame_with_fonts(app, &atlas, None, width, height)
    };
    let rect_of = |frame: &UiFrame, wanted: UiAction| -> (Vec2, Vec2) {
        let (id, _) = frame
            .actions
            .iter()
            .find(|(_, action)| *action == wanted)
            .unwrap_or_else(|| panic!("{wanted:?} is not in the frame"));
        let (_, pos, size) = frame
            .hits
            .iter()
            .find(|hit| hit.0 == *id)
            .expect("its rectangle");
        (*pos, *size)
    };
    let text_at = |frame: &UiFrame, wanted: &str| -> Vec2 {
        frame
            .draws
            .iter()
            .find_map(|draw| match draw {
                UiDraw::Text { text, pos, .. } if text.trim() == wanted => Some(*pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the text {wanted:?} is not drawn"))
    };
    let near = |a: Vec2, b: Vec2, tolerance: f32| {
        (a.x - b.x).abs() < tolerance && (a.y - b.y).abs() < tolerance
    };
    let buttons = [
        ("the first tab", UiAction::DynTab(0)),
        ("the Animation tab", UiAction::DynTab(4)),
        ("Save", UiAction::DynSaveScenario),
        ("Close", UiAction::ClosePanel),
        (
            "the creator's OK",
            UiAction::Invoke(ControlCommand::SubmitAnimatorCreator),
        ),
        (
            "the creator's Cancel",
            UiAction::Invoke(ControlCommand::CloseAnimatorCreator),
        ),
    ];
    let labels = [
        "Settings Animator",
        "Animator Presets",
        "Preset",
        "Start Time",
        "OK",
        "Cancel",
    ];
    let reference = build(&mut app, 1920.0, 1080.0);
    assert_eq!(reference.scale, 1.0);
    let button_rects: Vec<(Vec2, Vec2)> = buttons
        .iter()
        .map(|(_, wanted)| rect_of(&reference, *wanted))
        .collect();
    let label_places: Vec<Vec2> = labels
        .iter()
        .map(|label| text_at(&reference, label))
        .collect();
    for (width, height) in [
        (1920.0_f32, 1080.0_f32),
        (1900.0, 1000.0),
        (2560.0, 1080.0),
        (1280.0, 720.0),
        (1600.0, 1200.0),
        (1920.0, 1200.0),
        (1500.0, 900.0),
    ] {
        let frame = build(&mut app, width, height);
        let scale = frame.scale;
        let dx = width / scale - 1920.0;
        let moved = |at: Vec2| Vec2::new((at.x + dx) * scale, at.y * scale);
        for ((label, wanted), (ref_pos, ref_size)) in buttons.iter().zip(&button_rects) {
            let (pos, size) = rect_of(&frame, *wanted);
            assert!(
                near(pos, moved(*ref_pos), 0.75) && near(size, *ref_size * scale, 0.75),
                "{label} answers clicks at {pos:?} ({size:?}) in a {width} x {height} window, not at {:?} ({:?})",
                moved(*ref_pos),
                *ref_size * scale
            );
        }
        // What is drawn moves with it.
        let mut misplaced = Vec::new();
        for (label, ref_at) in labels.iter().zip(&label_places) {
            let at = text_at(&frame, label);
            // The header is centred: its left edge is half its measured width left of the middle, and a text measured at another size is not exactly
            // that width scaled (the advances are laid out per size), so it is looser than the left-aligned texts.
            let tolerance = if *label == "Settings Animator" {
                10.0
            } else {
                6.0
            };
            if !near(at, moved(*ref_at), tolerance) {
                misplaced.push(format!("the text {label:?} is drawn at {at:?} in a {width} x {height} window, not at {:?}", moved(*ref_at)));
            }
        }
        assert!(misplaced.is_empty(), "{misplaced:#?}");
        // The OK and Cancel texts start on their buttons.
        for (label, wanted) in [
            (
                "OK",
                UiAction::Invoke(ControlCommand::SubmitAnimatorCreator),
            ),
            (
                "Cancel",
                UiAction::Invoke(ControlCommand::CloseAnimatorCreator),
            ),
        ] {
            let (pos, size) = rect_of(&frame, wanted);
            let at = text_at(&frame, label);
            assert!(
                at.x >= pos.x && at.x < pos.x + size.x && at.y >= pos.y && at.y < pos.y + size.y,
                "the text {label:?} is drawn at {at:?}, off its button ({pos:?}, {size:?}) in a {width} x {height} window"
            );
        }
        // The creator's sliders carry tracks inside the creator (954 .. 1559 reference px in the capture), moved with the panel.
        let tracks: Vec<(u16, u16)> = frame
            .actions
            .iter()
            .filter_map(|(_, action)| match action {
                UiAction::ZoneSlide(reference, _, x0, x1)
                    if *reference == crate::zone_editor::CREATOR_REF =>
                {
                    Some((*x0, *x1))
                }
                _ => None,
            })
            .collect();
        assert!(!tracks.is_empty(), "the creator has sliders");
        for (x0, x1) in tracks {
            assert!(
                f32::from(x0) >= 954.0 + dx - 1.0 && f32::from(x1) <= 1559.0 + dx + 1.0 && x0 < x1,
                "a creator slider's track {x0}..{x1} is not inside the creator ({} .. {}) in a {width} x {height} window",
                954.0 + dx,
                1559.0 + dx
            );
        }
    }
}

#[test]
fn the_worlds_controls_carry_their_tooltips() {
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let title_of = |frame: &UiFrame, title: &str| {
        frame
            .tips
            .iter()
            .find(|rect| rect.tip.title == title)
            .copied()
            .unwrap_or_else(|| panic!("no tooltip rectangle for {title}"))
    };
    // The pause button: the rectangle is where the button is drawn (top centre).
    let pause = title_of(&frame, "Toggle Pause [SpaceBar]");
    assert!(pause.size.x > 20.0 && pause.size.y > 20.0, "{pause:?}");
    assert!(
        pause.pos.y < 100.0 && pause.pos.x > 600.0 && pause.pos.x < 900.0,
        "{pause:?}"
    );
    // The top-right buttons of the layer-0 canvas.
    assert!(
        title_of(&frame, "Dynamic Settings").pos.x > 1400.0,
        "the dynamic settings button is at the right"
    );
    // A panel's own controls get theirs once the panel is up: the dynamic panel's tabs.
    app.panels.open(PanelKind::WorldDynamics);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let zones_tab = title_of(&frame, "Zone Parameters");
    assert!(zones_tab.pos.x > 900.0, "{zones_tab:?}");
    // The settings rows of the generated tabs show the setting's name and help text when the
    // pointer rests on the label (`SettingSlider.UpdateText(Name, HelperText)`).
    app.dyn_panel.tab = 1;
    let frame_zones = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let biomass = title_of(&frame_zones, "Global Biomass Density");
    assert!(
        biomass
            .tip
            .content
            .starts_with("Defines the default amount of biomass")
    );
    assert!(
        biomass.pos.x > 900.0 && biomass.size.x > 100.0,
        "{biomass:?}"
    );
    app.dyn_panel.tab = 0;
    // Moving the pointer onto it, and resting, shows the box for that control.
    let over = zones_tab.pos + zones_tab.size * 0.5;
    let over_ui = frame.widget_at(over).is_some();
    app.update_tooltip(&frame, over, over_ui, 0.6);
    assert!(
        matches!(app.tooltip.shown(), Some((crate::tooltip::Target::Control(tip), _)) if tip.title == "Zone Parameters")
    );
}

#[test]
fn the_worlds_energy_tab_has_the_four_material_blocks() {
    let Some((runtime, mut app, atlas)) = native_fixture() else {
        return;
    };
    app.panels.open(PanelKind::WorldDynamics);
    app.dyn_panel.tab = 3;
    // The Materials Parameters group is the last one: scroll down to it.
    let _ = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    app.dyn_panel.scroll = app.dyn_panel.max_scroll.get();
    assert!(app.dyn_panel.scroll > 0.0);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let gears: Vec<UiAction> = frame
        .actions
        .iter()
        .filter(|(_, action)| matches!(action, UiAction::DynSub(_)))
        .map(|(_, action)| *action)
        .collect();
    assert_eq!(gears.len(), 4, "one gear per material: {gears:?}");
    assert!(
        !frame
            .actions
            .iter()
            .any(|(_, action)| matches!(action, UiAction::MaterialSlide(..))),
        "closed blocks show no sliders"
    );
    // Opening a block shows its parameter sliders and its decay switch (scrolled to the end
    // again, now that the content is longer).
    app.apply_ui_actions(&[gears[0]]);
    let _ = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    app.dyn_panel.scroll = app.dyn_panel.max_scroll.get();
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| matches!(action, UiAction::MaterialSlide(0, ..))),
        "an open block shows its sliders"
    );
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| matches!(action, UiAction::MaterialToggle(0))),
        "an open block shows its decay switch"
    );
}

#[test]
fn default_runtime_hud_a_b_and_determinism() {
    let Some((runtime, app, mut atlas)) = default_fixture() else {
        return;
    };
    // The runtime dump references a few PNGs the UI atlas skips; the loader
    // must decode them from the sprite manifest before frame building.
    let extra_textures = runtime
        .load_sprite_textures(&mut atlas)
        .expect("decode runtime sprite textures");
    assert!(extra_textures >= 4, "extra textures = {extra_textures}");
    let first = runtime.build_frame(&app, &atlas, 1280.0, 800.0);
    let second = runtime.build_frame(&app, &atlas, 1280.0, 800.0);
    let curated = crate::hud::build(&app, &atlas, 1280.0, 800.0);
    assert!(!first.draws.is_empty(), "runtime frame has no draws");
    assert!(
        !first.hits.is_empty(),
        "runtime frame has no interactive hits"
    );
    // Determinism: two builds from the same state are byte-for-byte equal.
    assert_eq!(
        format!("{:?}", first.draws),
        format!("{:?}", second.draws),
        "runtime draw list is not deterministic"
    );
    assert_eq!(first.hits, second.hits);
    // TMP multi-line labels must become separate single-line draws: the
    // software text path does not handle embedded newlines.
    assert!(
        !first.draws.iter().any(|draw| matches!(
            draw,
            UiDraw::Text { text, .. } if text.contains('\n')
        )),
        "a UiDraw::Text still contains an embedded newline"
    );
    assert!(
        first
            .draws
            .iter()
            .filter(|draw| matches!(draw, UiDraw::Text { .. }))
            .count()
            >= 3,
        "expected the split time block (Time:/fps/sim lines) in the HUD"
    );
    assert!(
        first.draws.iter().any(|draw| matches!(
            draw,
            UiDraw::Text { text, .. } if text.starts_with("Time: ")
        )),
        "expected a live time label"
    );
    // A/B: the runtime layout must differ from the curated HUD layout.
    assert_ne!(
        format!("{:?}", first.draws),
        format!("{:?}", curated.draws),
        "runtime HUD equals curated HUD"
    );
}

#[test]
fn committed_dump_has_save_state_inspector_and_ruler_value() {
    let Ok(Some(runtime)) = RuntimeUi::discover() else {
        eprintln!("skipping: runtime UI dump absent");
        return;
    };
    assert!(
        runtime.inspector_session.is_some(),
        "save-state dump should carry the expanded-inspector session"
    );
    assert!(
        runtime.ruler_value.is_some(),
        "save-state dump should expose the measured ruler value"
    );
    let inspector = runtime.inspector_session.as_ref().unwrap();
    assert!(inspector.node_count > runtime.session.node_count);
    assert!(inspector.core_panel_paths.len() >= runtime.session.core_panel_paths.len());
}

#[test]
fn save_state_ruler_and_expanded_inspector_frames() {
    let Some((runtime, mut app, mut atlas)) = save_fixture() else {
        return;
    };
    runtime
        .load_sprite_textures(&mut atlas)
        .expect("decode runtime sprite textures");
    // Match the game HUD reference camera (fit world, ortho 2080).
    app.set_ortho_size(2080.0, 1080.0);
    let default_frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(!runtime.uses_inspector_session(&app));
    // Procedural ruler: measured value + bracket are drawn even though the
    // dump has no ruler sprites.
    assert!(
        default_frame.draws.iter().any(|draw| matches!(
            draw,
            UiDraw::Text { text, .. } if text == "200"
        )),
        "procedural ruler measurement missing"
    );
    assert!(
        default_frame
            .draws
            .iter()
            .filter(|draw| matches!(
                draw,
                UiDraw::Rect { color, .. } if *color == [255, 255, 255, 255]
            ))
            .count()
            >= 3,
        "ruler bracket should be three white lines"
    );
    // Selecting a bibite on the Stats tab switches to the expanded session.
    app.select_first();
    app.open_bibite_panel(InspectorTab::Stats, true);
    assert!(runtime.uses_inspector_session(&app));
    let inspector_frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(
        inspector_frame.draws.len() > default_frame.draws.len(),
        "expanded-inspector frame should add panel draws"
    );
    assert!(
        inspector_frame
            .draws
            .iter()
            .any(|draw| matches!(draw, UiDraw::Text { text, .. } if text.contains("Species"))),
        "expanded Stats panel text missing"
    );
}

#[test]
fn default_scenario_uses_fresh_spawner() {
    let path = workspace_path("testdata/real/Default.zip");
    if !path.is_file() {
        eprintln!("skipping: testdata/real/Default.zip absent");
        return;
    }
    let Ok(loaded) = crate::app::LoadedWorld::load(Some(&path), 12345, 0, 0) else {
        return;
    };
    // Fresh-scenario semantics: one bibite immediately, `virginSpawnRate`
    // grows the scenario to its minimum (10) over ~9 s.
    assert_eq!(loaded.spawned, 1, "scenario should start with one bibite");
    let mut app = App::new(loaded, Vec2::new(1280.0, 800.0), None);
    app.refresh_overlay(0.0);
    assert_eq!(app.hud.population, 1);
    for _ in 0..1200 {
        app.advance(1.0 / 60.0);
    }
    app.refresh_overlay(0.0);
    assert_eq!(app.world_tick(), 600);
    assert_eq!(app.hud.population, 10, "spawner should reach the minimum");
}

#[test]
fn inspector_tab_sessions_build_distinct_deterministic_frames() {
    let Some((runtime, mut app, mut atlas)) = save_fixture() else {
        return;
    };
    for tab in [
        InspectorTab::Genes,
        InspectorTab::Biology,
        InspectorTab::Brain,
    ] {
        assert!(
            runtime.tab_session(tab).is_some(),
            "missing runtime session for {tab:?}"
        );
    }
    runtime
        .load_sprite_textures(&mut atlas)
        .expect("decode runtime sprite textures");
    app.set_ortho_size(2080.0, 1080.0);
    app.select_first();
    let mut seen = Vec::new();
    for tab in [
        InspectorTab::Genes,
        InspectorTab::Biology,
        InspectorTab::Brain,
    ] {
        app.inspector_tab = tab;
        app.inspector_open = true;
        assert!(runtime.uses_inspector_session(&app));
        let first = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
        let second = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
        assert!(!first.draws.is_empty());
        assert_eq!(format!("{:?}", first.draws), format!("{:?}", second.draws));
        seen.push(format!("{:?}", first.draws));
    }
    assert_ne!(seen[0], seen[1], "Genes and Biology frames are identical");
    assert_ne!(seen[0], seen[2], "Genes and Brain frames are identical");
    assert_ne!(seen[1], seen[2], "Biology and Brain frames are identical");
}

#[test]
fn runtime_control_registry_and_generic_hits_cover_every_active_control() {
    let Some((runtime, mut app, mut atlas)) = save_fixture() else {
        return;
    };
    runtime
        .load_sprite_textures(&mut atlas)
        .expect("decode runtime sprite textures");
    app.set_ortho_size(2080.0, 1080.0);

    let all = runtime.controls(1920.0, 1080.0);
    assert!(!all.is_empty(), "runtime control registry is empty");
    for control in &all {
        assert!(control.id != 0);
        assert!(control.rect.iter().all(|value| value.is_finite()));
    }
    for session in [
        "default_world",
        "default_world_inspector",
        "default_world_genes",
        "default_world_biology",
        "default_world_brain",
        "main_menu_title",
        "main_menu_settings",
    ] {
        assert!(
            all.iter().any(|control| control.session == session),
            "registry is missing active controls for {session}"
        );
    }

    // Registry ids are stable and unique within a session.
    let default_controls: Vec<_> = all
        .iter()
        .filter(|control| control.session == "default_world")
        .cloned()
        .collect();
    let mut ids: Vec<_> = default_controls.iter().map(|control| control.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), default_controls.len());

    // Known controls still map to their concrete actions.
    let pause = default_controls
        .iter()
        .find(|control| control.name == "PauseButton")
        .expect("PauseButton in registry");
    assert_eq!(pause.action, Some(UiAction::TogglePause));
    let play = default_controls
        .iter()
        .find(|control| control.name == "PlayButton")
        .expect("PlayButton in registry");
    assert_eq!(play.action, Some(UiAction::SetSpeedSlider(1.0)));
    let settings = default_controls
        .iter()
        .find(|control| control.name == "SettingsButton")
        .expect("SettingsButton in registry");
    // The gear opens the pause menu (`EscapePanel.OpenPanel`), not a settings screen.
    assert_eq!(
        settings.action,
        Some(UiAction::Invoke(ControlCommand::OpenEscapeMenu))
    );

    // Every active control in each selected-tab session yields a hit rect.
    app.select_first();
    for (tab, session) in [
        (InspectorTab::Stats, "default_world_inspector"),
        (InspectorTab::Genes, "default_world_genes"),
        (InspectorTab::Biology, "default_world_biology"),
        (InspectorTab::Brain, "default_world_brain"),
    ] {
        app.inspector_tab = tab;
        app.inspector_open = true;
        let count = all
            .iter()
            .filter(|control| control.session == session)
            .count();
        assert!(count > 0, "empty active-control session {session}");
        let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
        // The speed slider's draggable panel and its number (the edit button that opens the typed field) are extra, synthetic hits (not controls).
        let control_hits = frame
            .actions
            .iter()
            .filter(|(_, action)| {
                !matches!(
                    action,
                    UiAction::SpeedSlide(..)
                        | UiAction::DynEditValue(crate::dyn_panel::FieldRef::TimeSpeed)
                )
            })
            .count();
        assert_eq!(control_hits, count, "hit coverage mismatch for {tab:?}");
        assert!(
            frame
                .actions
                .iter()
                .any(|(_, action)| matches!(action, UiAction::ActivateControl(_))),
            "unmapped controls should stay exposed as ActivateControl hits for {tab:?}"
        );
    }

    // Menu captures expose every button, including the not-yet-functional
    // rows; counts follow the current atlas rather than a frozen literal.
    let title_controls = runtime
        .session_controls("main_menu_title", 1920.0, 1080.0)
        .len();
    let menu = runtime
        .build_menu_frame(false, &atlas, 1920.0, 1080.0, None)
        .expect("menu title session");
    assert_eq!(menu.hits.len(), title_controls);
    let settings_controls = runtime
        .session_controls("main_menu_settings", 1920.0, 1080.0)
        .len();
    let settings = runtime
        .build_menu_frame(true, &atlas, 1920.0, 1080.0, None)
        .expect("menu settings session");
    assert!(settings.hits.len() >= settings_controls);
}

/// The time-speed slider's press area carries the track of the window it is in: x 845..1075 in the 1920 x 1080 capture, moved with its
/// top-centre panel (half of what the canvas has beyond 1920 reference px). A track left at the capture's x read every click of a window
/// that is not 16:9 at the wrong speed (and the handle was drawn beside the bar).
#[test]
fn the_calibration_page_has_its_check_box_button_and_four_lines_wired_to_the_calibrator() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let dir =
        std::env::temp_dir().join(format!("rustibites-calibrationpage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(4);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::Settings);
    let tab = crate::settings_pages::CALIBRATION_TAB;
    // The column of every page has the Calibration button, and it opens the page.
    for other in 0..3 {
        menu.menu_command(MenuCommand::SettingsTab(other));
        let frame = runtime
            .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
            .expect("the settings frame");
        assert!(
            hit_of(&frame, UiAction::Menu(MenuCommand::SettingsTab(tab))).is_some(),
            "page {other} has the Calibration button"
        );
        assert!(
            drawn_texts(&frame).iter().any(|text| text == "Calibration"),
            "page {other} names it"
        );
    }
    menu.menu_command(MenuCommand::SettingsTab(tab));
    assert_eq!(menu.settings_tab(), tab);
    let frame = runtime
        .build_menu_view_frame(&menu, &atlas, 1920.0, 1080.0, None)
        .expect("the Calibration page");
    let texts: Vec<String> = drawn_texts(&frame)
        .iter()
        .map(|text| text.to_lowercase())
        .collect();
    for wanted in [
        "calibration",
        "use calibration",
        "calibration test",
        "run test",
        "status",
        "machine",
        "multi-core",
        "graphics",
        "not run yet",
        "not measured",
    ] {
        assert!(
            texts
                .iter()
                .any(|text| text == wanted || (wanted == "machine" && text == "machine")),
            "{wanted}: {texts:?}"
        );
    }
    assert!(
        !texts.iter().any(|text| text.contains("autosave")
            || text.contains("easter")
            || text.contains("shuffle")),
        "{texts:?}"
    );
    // The button runs the test; the check box is a setting, on from the start, with its help; the page fits its view.
    assert!(
        hit_of(&frame, UiAction::Menu(MenuCommand::CalibrationRun)).is_some(),
        "the button"
    );
    let index = crate::user_settings::index_of(crate::machine_calibration::LABEL_USE)
        .expect("the setting") as u16;
    assert!(
        menu.user_settings()
            .flag(crate::machine_calibration::LABEL_USE),
        "on from the start"
    );
    assert!(frame.actions.iter().any(|(_, action)| matches!(action, UiAction::Menu(MenuCommand::SettingToggle(row)) if *row == index)), "the check box is bound to its setting");
    assert!(
        frame
            .tips
            .iter()
            .any(|rect| rect.tip.title == crate::machine_calibration::LABEL_USE),
        "it has its help"
    );
    assert!(menu.list_bar().is_none());
    for root in ["UI", "UICanvas/MainUI/TopLayer"] {
        let column = format!("{root}/SettingsPanel/SelectorPanel/List");
        assert_eq!(
            image_multiplier(&format!("{column}/Calibration Button")),
            image_multiplier(&format!("{column}/Controls Button")),
            "{root}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The check boxes of the Settings pages answer on their 40 x 40 box, not on the 350-wide `Toggle` container round it (which ran under the gear beside
/// "Show Grid" and over the Load list's folder button), and a slider's handle sits on its track whatever the window's shape does to the row (the handle
/// was placed from the 1080p capture's numbers and slid off the bar).
#[test]
fn a_settings_check_box_answers_on_its_box_and_a_slider_handle_sits_on_its_track_in_any_window() {
    use crate::ui::MenuCommand;
    let Some((runtime, _, atlas)) = window_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-settingshits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(4);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::Settings);
    let slider_row = crate::user_settings::index_of("Pheromones Strength").expect("the slider row");
    let fraction = menu.user_settings().fraction(slider_row);
    let mut problems = Vec::new();
    for (width, height) in [
        (1920.0_f32, 1080.0_f32),
        (1900.0, 1000.0),
        (2560.0, 1080.0),
        (1600.0, 1200.0),
        (1920.0, 1200.0),
        (1280.0, 720.0),
        (1366.0, 768.0),
        (1000.0, 1000.0),
    ] {
        let frame = runtime
            .build_menu_view_frame(&menu, &atlas, width, height, None)
            .expect("the settings screen");
        let scale = frame.scale;
        let mut boxes = 0;
        for (id, action) in &frame.actions {
            if !matches!(action, UiAction::Menu(MenuCommand::SettingToggle(_))) {
                continue;
            }
            let Some((_, pos, size)) = frame.hits.iter().find(|hit| hit.0 == *id) else {
                continue;
            };
            boxes += 1;
            if (size.x - 40.0 * scale).abs() > 1.5 || (size.y - 40.0 * scale).abs() > 1.5 {
                problems.push(format!("{width} x {height}: a check box answers on {pos:?} {size:?}, not on its {} px box", 40.0 * scale));
            }
        }
        if boxes == 0 {
            problems.push(format!("{width} x {height}: no check box in the frame"));
        }
        // The handle of the slider row: a 30 x 30 picture centred on the track's left edge plus the value's fraction of its width.
        let Some((pos, size)) = frame.actions.iter().find_map(|(id, action)| match action {
            UiAction::Menu(MenuCommand::SettingSlide(row, ..))
                if usize::from(*row) == slider_row =>
            {
                frame
                    .hits
                    .iter()
                    .find(|hit| hit.0 == *id)
                    .map(|(_, pos, size)| (*pos, *size))
            }
            _ => None,
        }) else {
            problems.push(format!(
                "{width} x {height}: the slider row is not in the frame"
            ));
            continue;
        };
        let expected = pos.x + fraction * size.x;
        let middle = pos.y + size.y * 0.5;
        let handles: Vec<f32> = frame
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::Image { pos, size, .. } | UiDraw::NineSlice { pos, size, .. }
                    if (size.x - 30.0 * scale).abs() < 1.5
                        && (size.y - 30.0 * scale).abs() < 1.5
                        && (pos.y + size.y * 0.5 - middle).abs() < 3.0 * scale =>
                {
                    Some(pos.x + size.x * 0.5)
                }
                _ => None,
            })
            .collect();
        if !handles
            .iter()
            .any(|centre| (centre - expected).abs() < 2.0 * scale)
        {
            problems.push(format!("{width} x {height}: the handle should be centred on x {expected} (track {pos:?} {size:?}, fraction {fraction}); handles drawn at {handles:?}"));
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The menu's lists and their scroll bars sit on the scroll view the game's layout gives them in the window's canvas (`MenuState::list_delta`): in a
/// taller window the Graphics page's view (920 high in the capture) holds its whole content, and the game has no bar then; in a wider one the bar is
/// on the view's right edge (the original game's own numbers: `assets/game/reference/layout_gt`).
#[test]
fn the_menus_scroll_bar_follows_the_scroll_view_of_the_window() {
    let Some((runtime, _, atlas)) = native_fixture() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("rustibites-listdelta-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(4);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::Settings);
    let build = |width: f32, height: f32| {
        runtime
            .build_menu_view_frame(&menu, &atlas, width, height, None)
            .expect("the settings screen")
    };
    let _ = build(1920.0, 1080.0);
    assert_eq!(menu.list_delta(), [0.0; 4], "the capture's own canvas");
    assert_eq!(
        menu.list_bar()
            .expect("the page does not fit its view")
            .track,
        [1254.3, 80.0, 20.0, 903.0]
    );
    // 1920 x 1200: the view is 120 higher (the game: 80 .. 1120), the content (1035) fits it, the bar is gone.
    let _ = build(1920.0, 1200.0);
    assert!(
        (menu.list_delta()[3] - 120.0).abs() < 0.5,
        "{:?}",
        menu.list_delta()
    );
    assert!(
        menu.list_bar().is_none(),
        "the game hides the bar of a list that fits"
    );
    // 2560 x 1080: the view is wider (the game: its bar at x 1711.43 .. 1731.43).
    let _ = build(2560.0, 1080.0);
    let bar = menu
        .list_bar()
        .expect("the page does not fit a view of the capture's height");
    assert!((bar.track[0] - 1711.43).abs() < 0.6, "{:?}", bar.track);
    assert!(
        (bar.track[1] - 80.0).abs() < 0.6 && (bar.track[3] - 903.0).abs() < 0.6,
        "{:?}",
        bar.track
    );
    // Back in the capture's canvas everything is where it was.
    let _ = build(1920.0, 1080.0);
    assert_eq!(
        menu.list_bar().expect("bar").track,
        [1254.3, 80.0, 20.0, 903.0]
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// The original game's own rectangles (`assets/game/reference/layout_gt`, captured from the running game at a window of that size) against the ones
/// `ui_layout` solves from the 1080p capture: the screens in a window that is not 16:9.
#[test]
fn the_layout_in_a_window_of_another_shape_is_the_original_games() {
    let Some((runtime, _, _)) = native_fixture() else {
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/game/reference/layout_gt");
    // What the game draws at run time from the state of the world (graph ticks, the bars that follow a bibite, a slider's pointer) and its title screen's
    // own canvas are not part of the captured layout.
    let dynamic = [
        "Title Screen",
        "BackGround",
        "xLine",
        "yLine",
        "stomachContentPellet",
        "Popuholder",
        "defaultvaluepointer",
        "/statusbars",
        "/Ruler",
        "/CreditsTab/Viewport/Content",
    ];
    let mut checked_sizes = 0;
    for size in ["2560x1080", "1920x1200"] {
        let Ok(file) = std::fs::File::open(dir.join(format!("{size}.json.gz"))) else {
            continue;
        };
        let truth: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(file))
            .expect("the ground truth file");
        let (width, height) = {
            let pair = &truth["size"];
            (
                pair[0].as_f64().unwrap_or(0.0) as f32,
                pair[1].as_f64().unwrap_or(0.0) as f32,
            )
        };
        checked_sizes += 1;
        let (mut total, mut within) = (0_usize, 0_usize);
        let mut report = Vec::new();
        for (name, nodes) in truth["sessions"].as_object().expect("sessions") {
            let Some(session) = runtime.session_by_name(name) else {
                continue;
            };
            let roots = active_canvas_roots(session);
            let relaid = crate::ui_layout::relayout(&roots, [width, height]);
            // The nodes of the tree in the order the capture walked them: a path that repeats is told apart by how many came before it.
            fn walk<'a>(
                node: &'a Node,
                seen: &mut std::collections::HashMap<String, usize>,
                out: &mut std::collections::HashMap<(String, usize), &'a Node>,
            ) {
                let count = seen.entry(node.path.clone()).or_insert(0);
                out.insert((node.path.clone(), *count), node);
                *count += 1;
                for child in &node.children {
                    walk(child, seen, out);
                }
            }
            let (mut seen, mut by_key) = (
                std::collections::HashMap::new(),
                std::collections::HashMap::new(),
            );
            for canvas in &session.canvases {
                walk(canvas, &mut seen, &mut by_key);
            }
            let (mut session_total, mut session_within) = (0_usize, 0_usize);
            let mut worst = (0.0_f32, String::new());
            for entry in nodes.as_array().expect("nodes") {
                let path = entry[0].as_str().unwrap_or_default();
                if dynamic.iter().any(|part| path.contains(part)) {
                    continue;
                }
                let key = (path.to_owned(), entry[1].as_u64().unwrap_or(0) as usize);
                let Some(node) = by_key.get(&key) else {
                    continue;
                };
                // Only the nodes that are the same node in the capture the viewer holds and in the run the ground truth comes from (the captures were made on
                // different days: a list the game fills at run time has other items in each).
                let captured: Vec<f32> = (6..10)
                    .map(|index| entry[index].as_f64().unwrap_or(0.0) as f32)
                    .collect();
                if node.native_rect.is_none_or(|rect| {
                    (0..4).any(|index| (rect[index] - captured[index]).abs() > 0.5)
                }) {
                    continue;
                }
                let Some(solved) = relaid.rect_of(node) else {
                    continue;
                };
                let game: Vec<f32> = (2..6)
                    .map(|index| entry[index].as_f64().unwrap_or(0.0) as f32)
                    .collect();
                let error = (0..4)
                    .map(|index| (game[index] - solved[index]).abs())
                    .fold(0.0, f32::max);
                session_total += 1;
                session_within += usize::from(error < 1.5);
                if error > worst.0 {
                    worst = (error, path.to_owned());
                }
            }
            total += session_total;
            within += session_within;
            if session_total > 0 {
                report.push((
                    name.clone(),
                    session_within as f32 / session_total as f32,
                    worst,
                ));
            }
        }
        assert!(total > 2_000, "{size}: only {total} nodes were compared");
        let share = within as f32 / total as f32;
        report.sort_by(|a, b| a.1.total_cmp(&b.1));
        let weakest: Vec<String> = report
            .iter()
            .take(6)
            .map(|(name, share, worst)| {
                format!(
                    "{name} {:.0} % (worst {:.0} at {})",
                    share * 100.0,
                    worst.0,
                    worst.1
                )
            })
            .collect();
        assert!(
            share >= 0.93,
            "{size}: {within} of {total} nodes ({:.1} %) are within 1.5 px of the original game's; the weakest sessions: {weakest:#?}",
            share * 100.0
        );
        // Every screen of the menu is laid out like the game's, not only most of them.
        for (name, share, worst) in report
            .iter()
            .filter(|(name, _, _)| name.starts_with("main_menu"))
        {
            assert!(
                *share >= 0.75,
                "{size}: {name} only {:.0} % (worst {:.0} at {})",
                share * 100.0,
                worst.0,
                worst.1
            );
        }
    }
    assert!(checked_sizes > 0, "no ground truth file found");
}

#[test]
fn the_time_speed_slider_track_moves_with_its_panel_in_a_wider_window() {
    let Some((runtime, app, atlas)) = native_fixture() else {
        return;
    };
    let track_in = |width: f32, height: f32| {
        let frame = runtime.build_frame(&app, &atlas, width, height);
        frame
            .actions
            .iter()
            .find_map(|(_, action)| match action {
                UiAction::SpeedSlide(x0, x1) => Some((*x0, *x1)),
                _ => None,
            })
            .expect("the speed slider answers presses")
    };
    assert_eq!(track_in(1920.0, 1080.0), (845, 1075));
    // 2560 x 1080: the canvas is 2560 reference px wide and the panel hangs from its middle, 320 px to the right.
    assert_eq!(track_in(2560.0, 1080.0), (1165, 1395));
    // A window taller than 16:9 scales by its width: the canvas stays 1920 px wide.
    assert_eq!(track_in(1920.0, 1200.0), (845, 1075));
}

#[test]
fn challenge_workshop_lineage_sessions_register_controls() {
    let Some((runtime, _app, _atlas)) = save_fixture() else {
        return;
    };
    let sessions = [
        "challenge_selector",
        "challenge_scenario_panel",
        "challenge_champion_selection",
        "challenge_parameters_editor",
        "workshop_panel",
        "workshop_edit_shared",
        "lineage_species_panel",
        "lineage_species_tabs",
        "lineage_species_info",
        "lineage_species_genes",
        "lineage_species_brain",
    ];
    for session in sessions {
        let controls = runtime.session_controls(session, 1920.0, 1080.0);
        assert!(!controls.is_empty(), "{session} has no registered controls");
        let mut ids = std::collections::HashSet::new();
        for control in &controls {
            assert_eq!(control.id, control_id(session, &control.path));
            assert!(ids.insert(control.id), "duplicate id in {session}");
            assert!(control.rect[2] >= 0.0 && control.rect[3] >= 0.0);
        }
        let frame = runtime
            .build_named_session_frame(session, &_atlas, 1920.0, 1080.0)
            .unwrap_or_else(|| panic!("missing frame for {session}"));
        assert!(
            frame.hits.len() + 1 >= controls.len(),
            "hit coverage for {session}: {} vs {}",
            frame.hits.len(),
            controls.len()
        );
    }

    let workshop = runtime.session_controls("workshop_panel", 1920.0, 1080.0);
    for name in [
        "EditSharedButon",
        "refreshButton",
        "OpenWorkshopButton",
        "UnsubscribeButton",
        "ShareNewButon",
    ] {
        assert!(
            workshop.iter().any(|control| control.name == name),
            "workshop_panel missing {name}"
        );
    }
    let edit = runtime.session_controls("workshop_edit_shared", 1920.0, 1080.0);
    for name in [
        "DeleteItemButton",
        "UpdateFileButton",
        "Submit Button",
        "ChangePreviewButton",
    ] {
        assert!(
            edit.iter().any(|control| control.name == name),
            "workshop_edit_shared missing {name}"
        );
    }
    let subscribed = "UI/WorkshopItemsPanel/Holder/SubscribedList/body/Scroll View";
    assert_ne!(
        workshop_row_id("workshop_panel", subscribed, 0),
        workshop_row_id("workshop_panel", subscribed, 1)
    );
    assert_eq!(
        workshop_row_id("workshop_panel", subscribed, 0),
        dynamic_row_id("workshop_panel", subscribed, 0)
    );
}

#[test]
fn native_registry_rects_match_screen_bbox_and_representative_actions() {
    use std::collections::HashMap;
    use std::path::Path;
    let Ok(runtime) = RuntimeUi::load_native(Path::new("assets/game/ui_runtime_native.json.gz"))
    else {
        return;
    };
    // The window parses the HUD sessions at start and the others on first use; the audit covers all sixty.
    let controls = runtime.controls_all(1920.0, 1080.0);
    assert!(
        controls.len() >= 1400,
        "unexpected native registry size: {}",
        controls.len()
    );
    assert_eq!(
        runtime.session_names().len(),
        60 + crate::settings_pages::PAGES.len(),
        "the sixty captured sessions and the pages the port adds to the Settings screen"
    );
    assert!(
        controls
            .iter()
            .find(|control| {
                control.session == "main_menu_title"
                    && control.path.ends_with("/ButtonsPanel/Continue")
            })
            .is_some_and(
                |control| control.action == Some(UiAction::Invoke(ControlCommand::QuickLoad))
            )
    );
    assert!(
        controls
            .iter()
            .find(|control| {
                control.session == "main_menu_title" && control.path.ends_with("/ButtonsPanel/Quit")
            })
            .is_some_and(|control| control.action == Some(UiAction::Quit))
    );
    assert!(controls.iter().any(|control| {
        control.session == "main_menu_settings_graphics"
            && control.kind == ControlKind::Slider
            && control
                .value
                .as_ref()
                .is_some_and(|value| value.value.is_some())
    }));
    assert!(controls.iter().any(|control| {
        control.session == "main_menu_settings_graphics"
            && control.kind == ControlKind::Dropdown
            && control
                .value
                .as_ref()
                .is_some_and(|value| !value.options.is_empty())
    }));

    // Every registry rect must equal the node's native v2 screen_bbox, the
    // same geometry consumed by the frame composer and hit rects.
    let mut native_rects: HashMap<String, Vec<[f32; 4]>> = HashMap::new();
    fn walk(node: &Node, out: &mut HashMap<String, Vec<[f32; 4]>>) {
        if !node.active_in_hierarchy {
            return;
        }
        if let Some([x0, y0, x1, y1]) = node.native_rect {
            out.entry(node.path.clone()).or_default().push([
                x0,
                y0,
                (x1 - x0).max(0.0),
                (y1 - y0).max(0.0),
            ]);
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    for name in runtime.session_names() {
        let Some(session) = runtime.session_by_name(&name) else {
            continue;
        };
        for root in active_canvas_roots(session) {
            walk(root, &mut native_rects);
        }
    }
    for control in &controls {
        let Some(rects) = native_rects.get(&control.path) else {
            panic!(
                "control has no native screen_bbox: {}/{}",
                control.session, control.path
            );
        };
        assert!(
            rects.iter().any(|rect| rect
                .iter()
                .zip(control.rect.iter())
                .all(|(a, b)| (a - b).abs() <= 0.1)),
            "hit rect != native screen_bbox: {}/{} {:?} vs {:?}",
            control.session,
            control.path,
            control.rect,
            rects
        );
    }
}

#[test]
fn toolbar_zones_cover_the_buttons_and_grow_with_the_open_panel() {
    let Some((runtime, mut app, _atlas)) = default_fixture() else {
        return;
    };
    let closed = runtime.toolbar_zones(&app, 1920.0, 1080.0);
    for (index, zone) in closed.iter().enumerate() {
        let (pos, size) = zone.expect("a button zone");
        assert!(size.x > 20.0 && size.y > 20.0, "button {index}: {size:?}");
        // The buttons sit in the bottom-left corner.
        assert!(pos.x < 200.0 && pos.y > 900.0, "button {index}: {pos:?}");
    }
    for (index, closed_zone) in closed.iter().enumerate() {
        app.toolbar[index].show();
        let open = runtime.toolbar_zones(&app, 1920.0, 1080.0)[index].expect("zone");
        let closed_zone = closed_zone.expect("zone");
        assert!(
            open.1.x * open.1.y > closed_zone.1.x * closed_zone.1.y,
            "panel {index} must enlarge the zone: {closed_zone:?} -> {open:?}"
        );
        app.toolbar[index] = crate::app::HoverPanel::default();
    }
}

#[test]
fn status_bars_and_view_checkmarks_follow_the_settings() {
    let Some((runtime, mut app, atlas)) = default_fixture() else {
        return;
    };
    app.select_first();
    let is_bar_text = |text: &str| {
        let mut parts = text.split(" / ");
        matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None)
            if a.parse::<f32>().is_ok() && b.parse::<f32>().is_ok())
    };
    let bar_texts = |frame: &UiFrame| {
        frame
            .draws
            .iter()
            .filter(|draw| matches!(draw, UiDraw::Text { text, .. } if is_bar_text(text)))
            .count()
    };
    // The game's default: no status bars over the selected bibite.
    app.show_status_bars = false;
    let hidden = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert_eq!(bar_texts(&hidden), 0);
    app.show_status_bars = true;
    let shown = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert_eq!(bar_texts(&shown), 2, "health and energy");
    // A selected bibite without a chosen panel still shows the four tab buttons.
    assert!(!app.inspector_visible());
    assert!(
        shown
            .actions
            .iter()
            .filter(|(_, action)| matches!(action, UiAction::SetTab(_)))
            .count()
            >= 4
    );
}

#[test]
fn the_info_tab_hides_while_the_information_panel_is_open() {
    let Some((runtime, mut app, atlas)) = default_fixture() else {
        return;
    };
    let open_buttons = |frame: &UiFrame| {
        frame
            .actions
            .iter()
            .filter(|(_, action)| *action == UiAction::Invoke(ControlCommand::OpenInformation))
            .count()
    };
    // `QuickStatsHolder/OpenButtons` is active until `InformationPanel.OpenPanel` (onOpen) turns it off.
    let closed = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert_eq!(open_buttons(&closed), 1, "the Info tab is there");
    app.panels.open(crate::ui::PanelKind::Information);
    let open = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert_eq!(open_buttons(&open), 0, "and gone while the panel is open");
    assert!(open.draws.len() < closed.draws.len());
    app.panels.close(crate::ui::PanelKind::Information);
    let again = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert_eq!(open_buttons(&again), 1, "`onClose` brings it back");
}

/// The captured Stats panel, its nodes by path from `StatsPanel`, and the fonts the layout measures with.
fn stats_fixture(
    runtime: &RuntimeUi,
) -> Option<(
    &Node,
    std::collections::HashMap<String, &Node>,
    crate::text_sdf::SdfFonts,
)> {
    fn find(node: &Node) -> Option<&Node> {
        if node.path.ends_with("/BibitePanels/StatsPanel") {
            return Some(node);
        }
        node.children.iter().find_map(find)
    }
    fn collect<'a>(node: &'a Node, into: &mut std::collections::HashMap<String, &'a Node>) {
        if let Some(rel) = crate::stats_states::StatsLayout::rel_of(&node.path) {
            into.insert(rel.to_owned(), node);
        }
        for child in &node.children {
            collect(child, into);
        }
    }
    let session = runtime.inspector_session.as_ref()?;
    let panel = session.canvases.iter().find_map(find)?;
    let mut captured = std::collections::HashMap::new();
    collect(panel, &mut captured);
    let fonts = crate::text_sdf::SdfFonts::discover(std::path::Path::new("."))?;
    Some((panel, captured, fonts))
}

#[test]
fn the_stats_layout_solver_reproduces_the_captured_inspector() {
    let Some((runtime, _app, _atlas)) = default_fixture() else {
        return;
    };
    let Some((_, captured, fonts)) = stats_fixture(&runtime) else {
        return;
    };
    let solved = crate::unity_layout::solve(
        &crate::stats_layout_data::STATS_PANEL,
        &crate::unity_layout::Request {
            active: &|path: &str, _| captured.get(path).is_some_and(|node| node.active),
            text: &|path: &str, _| {
                captured
                    .get(path)
                    .and_then(|node| node.texts.first())
                    .map(|text| text.text.clone())
            },
            elem: None,
        },
        &crate::stats_states::measure_for_tests(&fonts),
    );
    let mut compared = 0;
    let mut worst = 0.0_f32;
    let mut off = Vec::new();
    for (path, rect) in &solved.rects {
        let Some(node) = captured.get(path.as_str()) else {
            continue;
        };
        let rt = &node.rect;
        // Only the nodes a group places carry the layout (the rest follow their anchors).
        if !solved.placed.contains(path) {
            continue;
        }
        let parent = path
            .rsplit_once('/')
            .and_then(|(parent, _)| solved.rects.get(parent));
        let local = parent.map_or([rect[0], rect[1]], |parent| {
            [rect[0] - parent[0], rect[1] - parent[1]]
        });
        let ap = (
            local[0] + rt.pivot.x * rect[2],
            -(local[1] + (1.0 - rt.pivot.y) * rect[3]),
        );
        let deviation = (rect[2] - rt.size_delta.x)
            .abs()
            .max((rect[3] - rt.size_delta.y).abs())
            .max((ap.0 - rt.anchored_position.x).abs())
            .max((ap.1 - rt.anchored_position.y).abs());
        compared += 1;
        worst = worst.max(deviation);
        if deviation > 0.6 {
            off.push(path.clone());
        }
    }
    assert!(compared > 60, "only {compared} nodes compared");
    // Everything matches to within a pixel, the tag's title included: Roboto-Regular has no pair table (no "Ta" kerning) and TMP's
    // synthetic bold advances every character but the last 0.07 em more, in the Liberation titles ("Total Damages Suffered:") too.
    assert!(off.is_empty(), "off: {off:?}");
    assert!(worst < 0.6, "worst {worst}");
    // The panel itself.
    let panel = solved.rects["StatsPanel"];
    let node = captured["StatsPanel"];
    assert!((panel[2] - node.rect.size_delta.x).abs() < 1.0, "{panel:?}");
    assert!((panel[3] - node.rect.size_delta.y).abs() < 1.0, "{panel:?}");
}

#[test]
fn the_stats_panel_follows_the_state_of_its_target() {
    use crate::stats_states::{StatsLayout, StatsState, StatsTexts};
    let Some((runtime, _app, _atlas)) = default_fixture() else {
        return;
    };
    let Some((panel, captured, fonts)) = stats_fixture(&runtime) else {
        return;
    };
    let texts = StatsTexts {
        species: captured["StatsPanel/MainSection/SpeciesHolder/SpeciesText"].texts[0]
            .text
            .clone(),
        tag: captured["StatsPanel/MainSection/TagHolder/Label Holder/TagLabel"].texts[0]
            .text
            .clone(),
    };
    let layout = |state: StatsState| StatsLayout::new(panel, &state, &texts, Some(&fonts));
    let rect = |layout: &StatsLayout, rel: &str| {
        layout
            .rect_of(rel, &captured[rel].rect)
            .unwrap_or(captured[rel].rect)
    };
    let close = |a: f32, b: f32| (a - b).abs() < 0.05;

    // The captured state is the captured panel.
    let base = layout(StatsState::default());
    for (rel, node) in &captured {
        let moved = rect(&base, rel);
        assert!(
            close(moved.anchored_position.x, node.rect.anchored_position.x)
                && close(moved.anchored_position.y, node.rect.anchored_position.y)
                && close(moved.size_delta.x, node.rect.size_delta.x)
                && close(moved.size_delta.y, node.rect.size_delta.y),
            "{rel} moved in the captured state"
        );
        // The state decides the visibility of the nodes it knows; the rest is the capture's.
        if let Some(shows) = base.shows(rel) {
            assert_eq!(shows, node.active_in_hierarchy, "{rel}");
        }
    }

    // A first parent: the line (24 + 5 spacing) pushes the bibite's rows down.
    let parent = layout(StatsState {
        parent1: true,
        ..StatsState::default()
    });
    assert_eq!(
        parent.shows("StatsPanel/MainSection/Parents Line"),
        Some(true)
    );
    assert_eq!(
        parent.shows("StatsPanel/MainSection/Parents Line/parent1Button"),
        Some(true)
    );
    assert_eq!(
        parent.shows("StatsPanel/MainSection/Parents Line/parent2Button"),
        Some(false)
    );
    let stats = "StatsPanel/MainSection/BibiteStats";
    assert!(close(
        rect(&parent, stats).anchored_position.y,
        captured[stats].rect.anchored_position.y - 29.0
    ));
    let root = "StatsPanel";
    assert!(close(
        rect(&parent, root).size_delta.y,
        captured[root].rect.size_delta.y + 29.0
    ));
    // The line is where the prefab has it: under the tag row, 5 below it.
    let line = rect(&parent, "StatsPanel/MainSection/Parents Line");
    assert!(close(line.size_delta.y, 24.0));
    assert!(
        close(line.anchored_position.y, -82.0),
        "{:?}",
        line.anchored_position
    );
    // A second parent adds its button.
    let both = layout(StatsState {
        parent1: true,
        parent2: true,
        ..StatsState::default()
    });
    assert_eq!(
        both.shows("StatsPanel/MainSection/Parents Line/parent2Button"),
        Some(true)
    );
    let first = rect(&both, "StatsPanel/MainSection/Parents Line/parent1Button");
    let second = rect(&both, "StatsPanel/MainSection/Parents Line/parent2Button");
    assert!(second.anchored_position.x > first.anchored_position.x);

    // A corpse: the traits row (42 + 2) with the DEAD badge, Revive instead of Kill, no Lay and no Edit.
    let dead = layout(StatsState {
        dead: true,
        ..StatsState::default()
    });
    assert_eq!(
        dead.shows("StatsPanel/MainSection/BibiteStats/trait:"),
        Some(true)
    );
    assert_eq!(
        dead.shows("StatsPanel/MainSection/BibiteStats/trait:/Is DEAD"),
        Some(true)
    );
    assert_eq!(
        dead.shows("StatsPanel/MainSection/BibiteStats/trait:/Is RAD"),
        Some(false)
    );
    let generation = "StatsPanel/MainSection/BibiteStats/Generation";
    assert!(close(
        rect(&dead, generation).anchored_position.y,
        captured[generation].rect.anchored_position.y - 44.0
    ));
    assert_eq!(
        dead.shows("StatsPanel/ButtonHolder/KillBibiteButton"),
        Some(false)
    );
    assert_eq!(
        dead.shows("StatsPanel/ButtonHolder/LayBibiteEggButton"),
        Some(false)
    );
    assert_eq!(dead.shows("StatsPanel/ButtonHolder/Edit"), Some(false));
    assert_eq!(
        dead.shows("StatsPanel/ButtonHolder/ReviveCorpseButton"),
        Some(true)
    );
    assert_eq!(dead.shows("StatsPanel/ButtonHolder/Save"), Some(true));
    // Revive takes the first place of the column, Save the second.
    let revive = rect(&dead, "StatsPanel/ButtonHolder/ReviveCorpseButton");
    let save = rect(&dead, "StatsPanel/ButtonHolder/Save");
    assert!(close(
        revive.anchored_position.y,
        captured["StatsPanel/ButtonHolder/KillBibiteButton"]
            .rect
            .anchored_position
            .y
    ));
    assert!(
        close(save.anchored_position.y - revive.anchored_position.y, -90.0),
        "{save:?} {revive:?}"
    );
    // In a challenge a corpse cannot be revived either.
    let challenge = layout(StatsState {
        dead: true,
        challenge: true,
        ..StatsState::default()
    });
    assert_eq!(
        challenge.shows("StatsPanel/ButtonHolder/ReviveCorpseButton"),
        Some(false)
    );

    // An egg: its own section in place of the bibite's, no Lay; the panel is as wide as the prefab says (486.23).
    let egg = layout(StatsState {
        egg: true,
        ..StatsState::default()
    });
    assert_eq!(egg.shows("StatsPanel/MainSection/BibiteStats"), Some(false));
    assert_eq!(
        egg.shows("StatsPanel/MainSection/BibiteStats/Generation"),
        Some(false)
    );
    assert_eq!(egg.shows("StatsPanel/MainSection/EggStats"), Some(true));
    assert_eq!(
        egg.shows("StatsPanel/MainSection/EggStats/Hatch progress/ValueSlider"),
        Some(true)
    );
    assert_eq!(
        egg.shows("StatsPanel/ButtonHolder/LayBibiteEggButton"),
        Some(false)
    );
    assert_eq!(
        egg.shows("StatsPanel/ButtonHolder/KillBibiteButton"),
        Some(true)
    );
    let width = rect(&egg, "StatsPanel").size_delta.x;
    assert!((width - 486.23).abs() < 2.5, "{width}");
    let section = rect(&egg, "StatsPanel/MainSection/EggStats");
    // It starts where the bibite's rows did (70 below the top of the section).
    assert!(
        close(
            section.anchored_position.y,
            -(70.0 + section.size_delta.y / 2.0)
        ),
        "{section:?}"
    );

    // A long species name widens the panel (`SpeciesText` is as wide as its text).
    let long = StatsLayout::new(
        panel,
        &StatsState::default(),
        &StatsTexts {
            species: "Zzzzzzzzzz zzzzzzzzzzzzzzzzzzzz".to_owned(),
            ..texts.clone()
        },
        Some(&fonts),
    );
    assert!(
        rect(&long, "StatsPanel").size_delta.x > captured["StatsPanel"].rect.size_delta.x + 20.0
    );
}

/// The actions of the commands in a frame.
fn commands(frame: &UiFrame) -> Vec<ControlCommand> {
    frame
        .actions
        .iter()
        .filter_map(|(_, action)| match action {
            UiAction::Invoke(command) => Some(*command),
            _ => None,
        })
        .collect()
}

#[test]
fn a_bibite_with_a_parent_shows_the_parents_line_and_its_button_selects_the_parent() {
    let Some((runtime, mut app, atlas)) = fixture("testdata/real/saves/lol.zip") else {
        return;
    };
    // A living bibite of the loaded save whose first parent is still there.
    let (child, parent) = app
        .world
        .bibites
        .iter()
        .filter(|(_, record)| !record.body.dead)
        .find_map(|(id, record)| {
            let parent = record.meta.parent1?;
            app.world.bibites.get(parent).map(|_| (id, parent))
        })
        .expect("a bibite with a parent in the lol save");
    app.select_bibite(child);
    app.open_bibite_panel(InspectorTab::Stats, false);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let shown = commands(&frame);
    assert!(
        shown.contains(&ControlCommand::SelectParent(true)),
        "the first parent's button"
    );
    assert!(
        !shown.contains(&ControlCommand::SelectParent(false)),
        "no second parent"
    );
    // Without a parent the line is not there.
    let orphan = app
        .world
        .bibites
        .iter()
        .find(|(_, record)| !record.body.dead && record.meta.parent1.is_none())
        .map(|(id, _)| id);
    if let Some(orphan) = orphan {
        app.select_bibite(orphan);
        let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
        assert!(!commands(&frame).contains(&ControlCommand::SelectParent(true)));
        app.select_bibite(child);
    }
    // The button selects the parent (`UserControl.SelectTarget(genes.parent1)`).
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SelectParent(true))]);
    assert_eq!(app.selected, Some(parent));
    // A parent that is gone leaves nothing to select.
    let mut app = app;
    let grandchild = child;
    app.select_bibite(grandchild);
    assert!(app.world.bibites.remove(parent).is_some());
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SelectParent(true))]);
    assert_eq!(app.selected, Some(grandchild));
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(!commands(&frame).contains(&ControlCommand::SelectParent(true)));
}

#[test]
fn a_corpse_gets_revive_and_loses_kill_lay_and_edit() {
    let Some((runtime, mut app, atlas)) = fixture("testdata/real/saves/lol.zip") else {
        return;
    };
    let id = app
        .world
        .bibites
        .iter()
        .find(|(_, record)| !record.body.dead)
        .map(|(id, _)| id)
        .expect("a living bibite");
    app.select_bibite(id);
    app.open_bibite_panel(InspectorTab::Stats, false);
    let living = commands(&runtime.build_frame(&app, &atlas, 1920.0, 1080.0));
    for command in [
        ControlCommand::KillSelected,
        ControlCommand::LayEggs,
        ControlCommand::EditSelected,
        ControlCommand::SaveSelected,
    ] {
        assert!(living.contains(&command), "{command:?} for a living bibite");
    }
    assert!(!living.contains(&ControlCommand::ReviveSelected));
    // It dies: Revive instead of Kill, Lay and Edit; Save stays.
    app.world.bibites.get_mut(id).expect("record").body.dead = true;
    app.select_bibite(id);
    let dead = commands(&runtime.build_frame(&app, &atlas, 1920.0, 1080.0));
    assert!(dead.contains(&ControlCommand::ReviveSelected), "{dead:?}");
    assert!(dead.contains(&ControlCommand::SaveSelected));
    for command in [
        ControlCommand::KillSelected,
        ControlCommand::LayEggs,
        ControlCommand::EditSelected,
    ] {
        assert!(!dead.contains(&command), "{command:?} for a corpse");
    }
}

/// What the window composes its HUD from: the native capture with its HUD sessions adopted (`main.rs`) and the native sprite
/// names. The sprite manifest is found from the working directory, so this skips when the tests do not run from the workspace.
fn window_fixture() -> Option<(RuntimeUi, App, UiAssets)> {
    let (mut runtime, app, mut atlas) = native_fixture()?;
    runtime.adopt_native_fixed_sessions();
    if crate::load_native_sprite_manifest(&mut atlas).unwrap_or(0) == 0 {
        eprintln!("skipping: the native sprite manifest is not under the working directory");
        return None;
    }
    Some((runtime, app, atlas))
}

/// The texts a frame draws.
fn drawn_texts(frame: &UiFrame) -> Vec<String> {
    frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// The hit rectangle `(pos, size)` of the first control with `action`.
fn hit_of(frame: &UiFrame, action: UiAction) -> Option<(Vec2, Vec2)> {
    let (id, _) = frame.actions.iter().find(|(_, a)| *a == action)?;
    frame
        .hits
        .iter()
        .find(|(hit, ..)| hit == id)
        .map(|(_, pos, size)| (*pos, *size))
}

/// An egg of `app`'s world (laid by a living bibite), selected, with `tab` open and the numbers of its Stats panel set to known
/// values: 8 s to hatch of which 4 are gone, 12.34 E stored of which 4 x 4 / 8 = 2 are committed to the body, a 0.6 size gene.
fn selected_egg(app: &mut App, tab: InspectorTab) -> bibites_core::ids::EggId {
    let parent = app
        .world
        .live_bibite_ids()
        .into_iter()
        .next()
        .expect("a living bibite");
    assert!(app.world.lay_egg_once(parent) >= 1);
    let egg = app.world.eggs.ids().last().expect("an egg");
    {
        let record = app.world.eggs.get_mut(egg).expect("the egg");
        record.hatch.hatch_time = 8.0;
        record.hatch.hatch_progress = 4.0;
        record.hatch.total_required_energy = 4.0;
        record.hatch.energy = 12.34;
        record.size_gene = 0.6;
    }
    app.select_egg(egg);
    app.open_bibite_panel(tab, false);
    app.refresh_overlay(0.0);
    egg
}

#[test]
fn an_eggs_stats_panel_shows_the_egg_section_in_the_games_formats() {
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    let egg = selected_egg(&mut app, InspectorTab::Stats);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let texts = drawn_texts(&frame);
    // The egg's rows (`FloatValueTextHandle` formats read from the prefab) and not the bibite's.
    for expected in [
        "Egg State:",
        "Total energy:",
        "Hatch progress:",
        "Energy Stored:",
    ] {
        assert!(
            texts.contains(&expected.to_owned()),
            "{expected}: {texts:?}"
        );
    }
    for absent in ["Time Alive:", "Alive Children:", "Distance Traveled:"] {
        assert!(!texts.contains(&absent.to_owned()), "{absent} of a bibite");
    }
    let view = app.world.egg_stats(egg).expect("the egg");
    assert!((view.egg_area - 1.8).abs() < 1e-5, "{}", view.egg_area);
    // 5 x 0.6^2 = 1.8 u2 (decade 0: no prefix); 12.34 E; 4.0 s of 8.0 s; 12.34 - 4 x 4 / 8 = 10.34 E of 12.34 E.
    for expected in [
        "1.80 u\u{b2}".to_owned(),
        crate::stats_values::MASS.format(view.egg_mass),
        "12.34 E".to_owned(),
        "4.0s".to_owned(),
        "8.0s".to_owned(),
        "10.3 E".to_owned(),
        "12.3 E".to_owned(),
    ] {
        assert!(texts.contains(&expected), "{expected:?} in {texts:?}");
    }
    // The generation row of the egg section (the bibite's is hidden).
    assert!(
        texts.contains(&format!("{}", view.generation)),
        "the generation"
    );
    // The bars: a cap of 16 plus the share of the other 184 (200 x 26 bars, `targetppu` 0.5).
    let fills: Vec<(Rgba, f32)> = frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::NineSlice { tint, size, .. }
                if *tint == [255, 52, 52, 255] || *tint == [255, 199, 0, 255] =>
            {
                Some((*tint, size.x))
            }
            _ => None,
        })
        .collect();
    let hatch = fills
        .iter()
        .find(|(tint, _)| *tint == [255, 52, 52, 255])
        .expect("the hatch progress fill");
    assert!((hatch.1 - (16.0 + 0.5 * 184.0)).abs() < 0.1, "{hatch:?}");
    let stored = fills
        .iter()
        .find(|(tint, _)| *tint == [255, 199, 0, 255])
        .expect("the stored energy fill");
    assert!(
        (stored.1 - (16.0 + 10.34 / 12.34 * 184.0)).abs() < 0.1,
        "{stored:?}"
    );
    // Kill, Save and Edit are the egg's buttons; Lay and Revive are not.
    let shown = commands(&frame);
    assert!(shown.contains(&ControlCommand::KillSelected));
    assert!(shown.contains(&ControlCommand::SaveSelected));
    assert!(!shown.contains(&ControlCommand::LayEggs));
    assert!(!shown.contains(&ControlCommand::ReviveSelected));
}

#[test]
fn the_hatch_bar_fills_up_as_the_egg_incubates() {
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    let egg = selected_egg(&mut app, InspectorTab::Stats);
    let fill = |app: &App| -> f32 {
        runtime
            .build_frame(app, &atlas, 1920.0, 1080.0)
            .draws
            .iter()
            .find_map(|draw| match draw {
                UiDraw::NineSlice { tint, size, .. } if *tint == [255, 52, 52, 255] => Some(size.x),
                _ => None,
            })
            .expect("the hatch progress fill")
    };
    let half = fill(&app);
    app.world
        .eggs
        .get_mut(egg)
        .expect("the egg")
        .hatch
        .hatch_progress = 8.0;
    app.refresh_overlay(0.0);
    assert!((fill(&app) - 200.0).abs() < 0.1, "a full bar is 200 wide");
    app.world
        .eggs
        .get_mut(egg)
        .expect("the egg")
        .hatch
        .hatch_progress = 0.0;
    app.refresh_overlay(0.0);
    assert!((fill(&app) - 16.0).abs() < 0.1, "an empty bar is its cap");
    assert!(half > 16.0 && half < 200.0);
}

#[test]
fn an_egg_has_no_biology_button_and_its_brain_button_takes_its_place() {
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    // A bibite has the four tab buttons, 60 wide, 70 apart.
    let id = app
        .world
        .live_bibite_ids()
        .into_iter()
        .next()
        .expect("a living bibite");
    app.select_bibite(id);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let (biology, _) = hit_of(&frame, UiAction::SetTab(InspectorTab::Biology))
        .expect("the Biology button of a bibite");
    let (brain, size) = hit_of(&frame, UiAction::SetTab(InspectorTab::Brain))
        .expect("the Brain button of a bibite");
    assert!((brain.x - biology.x - 70.0).abs() < 0.5, "{brain:?}");
    assert!((size.x - 60.0).abs() < 0.5);
    // An egg has no Biology button; the Brain button sits where Biology was.
    selected_egg(&mut app, InspectorTab::Stats);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    assert!(hit_of(&frame, UiAction::SetTab(InspectorTab::Biology)).is_none());
    let (moved, _) =
        hit_of(&frame, UiAction::SetTab(InspectorTab::Brain)).expect("the Brain button of an egg");
    assert!((moved.x - biology.x).abs() < 0.5, "{moved:?} {biology:?}");
    assert!(hit_of(&frame, UiAction::SetTab(InspectorTab::Genes)).is_some());
    assert!(hit_of(&frame, UiAction::SetTab(InspectorTab::Stats)).is_some());
}

#[test]
fn an_eggs_genes_and_brain_tabs_show_its_own_genes_and_brain() {
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    let egg = selected_egg(&mut app, InspectorTab::Genes);
    // Make the egg's genes recognisable: a value of the first gene row (`LayTime`) no bibite of the world has.
    let genome = &mut app.world.eggs.get_mut(egg).expect("the egg").genome;
    genome.set_gene(bibites_core::genome::Gene::LayTime, 12.3456);
    let lay_time = format!("{:.3}", genome.gene(bibites_core::genome::Gene::LayTime));
    app.refresh_overlay(0.0);
    let texts = drawn_texts(&runtime.build_frame(&app, &atlas, 1920.0, 1080.0));
    assert!(
        texts.contains(&lay_time),
        "the egg's LayTime {lay_time} in the Genes panel: {texts:?}"
    );
    let record = app.world.eggs.get(egg).expect("the egg");
    let species = record
        .meta
        .species
        .and_then(|species| app.world.species.get(species))
        .map(|species| species.name())
        .expect("the egg's species");
    assert!(texts.contains(&species), "{species} in {texts:?}");
    // The Brain tab: the egg's own node and connection counts and its diagram.
    let nodes = record.brain.node_count();
    let synapses = record.brain.synapse_count();
    app.open_bibite_panel(InspectorTab::Brain, false);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let texts = drawn_texts(&frame);
    assert!(texts.contains(&nodes.to_string()), "{nodes} in {texts:?}");
    assert!(texts.contains(&synapses.to_string()), "{synapses}");
    let neurons = frame
        .draws
        .iter()
        .filter(|draw| matches!(draw, UiDraw::Image { .. }))
        .count();
    assert!(neurons > 10, "the egg's brain is drawn ({neurons} images)");
}

/// A living bibite of the fixture selected with the inspector's Brain tab open.
fn selected_bibite_with_brain_tab(app: &mut App) -> bibites_core::ids::BibiteId {
    let id = app
        .world
        .live_bibite_ids()
        .into_iter()
        .next()
        .expect("a living bibite");
    app.select_bibite(id);
    app.open_bibite_panel(InspectorTab::Brain, false);
    app.refresh_overlay(0.0);
    id
}

#[test]
fn the_inspectors_brain_tab_draws_the_laid_out_diagram_and_its_controls_work() {
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    selected_bibite_with_brain_tab(&mut app);
    let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
    let state = app.inspector_brain.as_ref().expect("the tab was filled");
    // A control per node the diagram draws (not the 13 neurons of the capture), each where the layout puts it.
    let nodes: Vec<u16> = frame
        .actions
        .iter()
        .filter_map(|(_, action)| match action {
            UiAction::InspectorBrainNode(node) => Some(*node),
            _ => None,
        })
        .collect();
    assert_eq!(nodes.len(), state.diagram.used.len(), "{nodes:?}");
    let geometry = crate::inspector_brain::Geometry::of(&state.diagram);
    let holder = geometry.holder();
    let &first = state.diagram.used.first().expect("a node");
    let at = state.diagram.position(first).expect("a place");
    let (pos, size) = hit_of(&frame, UiAction::InspectorBrainNode(first as u16))
        .expect("the first node's control");
    assert!(
        (pos.x + size.x / 2.0 - (holder[0] + at[0])).abs() < 0.5
            && (pos.y + size.y / 2.0 - (holder[1] - at[1])).abs() < 0.5,
        "{pos:?} {size:?} {holder:?} {at:?}"
    );
    // A diagram of the captured size leaves the panel as captured: the Sort button where the capture has it
    // (415, 513 to 543 from the bottom, 80 x 30).
    if (geometry.width, geometry.height) == (580.0, 300.0) {
        let (pos, size) = hit_of(&frame, UiAction::InspectorBrainSort).expect("Sort");
        assert!(
            (pos.x - 415.0).abs() < 0.5
                && (pos.y - (1080.0 - 543.0)).abs() < 0.5
                && (size.x - 80.0).abs() < 0.5
                && (size.y - 30.0).abs() < 0.5,
            "{pos:?} {size:?}"
        );
    }
    // The Sort button and the toggle are controls of the panel, under the holder.
    for action in [
        UiAction::InspectorBrainSort,
        UiAction::BrainToggleDifferences,
    ] {
        let (pos, _) = hit_of(&frame, action).unwrap_or_else(|| panic!("{action:?}"));
        assert!(pos.y > holder[1] + holder[3], "{action:?} under the holder");
    }
    // The info row counts what the diagram draws.
    let texts = drawn_texts(&frame);
    assert!(
        texts.contains(&state.diagram.used.len().to_string()),
        "{texts:?}"
    );
    assert!(texts.contains(&state.diagram.graph.synapses.len().to_string()));
    assert!(texts.contains(&"Highlight differences".to_owned()));
    // The check mark of the toggle shows with the setting.
    let checkmarks = |frame: &UiFrame| -> usize {
        frame
            .draws
            .iter()
            .filter(|draw| {
                matches!(draw, UiDraw::Image { size, .. } if (size.x - 25.0).abs() < 0.5 && (size.y - 25.0).abs() < 0.5)
            })
            .count()
    };
    let off = checkmarks(&frame);
    app.apply_ui_actions(&[UiAction::BrainToggleDifferences]);
    let on = checkmarks(&runtime.build_frame(&app, &atlas, 1920.0, 1080.0));
    assert_eq!(on, off + 1, "the check mark appears");
}

#[test]
fn the_brain_panel_grows_with_its_diagram_and_moves_the_bottom_line_down() {
    use bibites_core::brain::NodeType;
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    let id = selected_bibite_with_brain_tab(&mut app);
    let measure = |app: &App| -> (f32, f32, f32) {
        let frame = runtime.build_frame(app, &atlas, 1920.0, 1080.0);
        let state = app.inspector_brain.as_ref().expect("filled");
        let (sort, _) = hit_of(&frame, UiAction::InspectorBrainSort).expect("Sort");
        let panel_bottom = frame
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::NineSlice {
                    pos, size, tint, ..
                } if tint[3] == 225 => Some(pos.y + size.y),
                _ => None,
            })
            .fold(0.0_f32, f32::max);
        (
            crate::inspector_brain::Geometry::of(&state.diagram).height,
            sort.y,
            panel_bottom,
        )
    };
    let (height, sort, bottom) = measure(&app);
    // Many more nodes in the brain: more groups, a taller diagram.
    {
        let brain = &mut app.world.bibites.get_mut(id).expect("record").brain;
        for index in 0..14 {
            let node = brain
                .add_hidden_node(NodeType::Sigmoid, None)
                .expect("a hidden node");
            assert!(
                brain
                    .add_synapse_connection(index, node, 1.0, true)
                    .is_some()
            );
            assert!(
                brain
                    .add_synapse_connection(
                        node,
                        bibites_core::brain::FIRST_OUTPUT + index % 10,
                        1.0,
                        true
                    )
                    .is_some()
            );
        }
    }
    app.inspector_brain = None;
    app.refresh_overlay(0.0);
    let (taller, sort2, bottom2) = measure(&app);
    assert!(taller > height, "{taller} against {height}");
    // The Sort button and the panel's lower edge went down by as much as the holder grew.
    assert!(
        ((sort2 - sort) - (taller - height)).abs() < 0.5,
        "sort {sort} -> {sort2}, holder {height} -> {taller}"
    );
    assert!(
        ((bottom2 - bottom) - (taller - height)).abs() < 0.5,
        "panel bottom {bottom} -> {bottom2}"
    );
}

#[test]
fn a_long_species_name_widens_the_brain_panels_species_row_and_moves_the_distance_and_the_help_button()
 {
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    // The starter bibite of the fixture belongs to a species: rename it, short then long.
    let id = selected_bibite_with_brain_tab(&mut app);
    let species = app
        .world
        .bibites
        .get(id)
        .and_then(|record| record.meta.species)
        .expect("a species");
    // The distance reads "+N%" (`FloatInfoText` between the parentheses); "Help" is the button's label.
    let at = |app: &App, text: &str| -> Option<Vec2> {
        runtime
            .build_frame(app, &atlas, 1920.0, 1080.0)
            .draws
            .iter()
            .find_map(|draw| match draw {
                UiDraw::Text {
                    text: shown, pos, ..
                } if shown == text || (text == "%" && shown.ends_with('%')) => Some(*pos),
                _ => None,
            })
    };
    assert!(app.world.species.rename(species, "Aa bb"));
    app.refresh_overlay(0.0);
    let short_distance = at(&app, "%").expect("the distance text");
    let short_help = at(&app, "Help").expect("the help button");
    assert!(
        app.world
            .species
            .rename(species, "Zzzzzzzzzzzzz zzzzzzzzzzzzzzzzzzzzzz")
    );
    app.refresh_overlay(0.0);
    let long_distance = at(&app, "%").expect("the distance text");
    let long_help = at(&app, "Help").expect("the help button");
    // The name takes more room, so what follows it moves right; the first row stays as wide as the panel.
    assert!(
        long_distance.x > short_distance.x + 100.0,
        "{short_distance:?} -> {long_distance:?}"
    );
    // The captured name is wider than "Aa bb": the distance of the short name is to the left of the captured one.
    assert!(short_distance.x < 230.0, "{short_distance:?}");
    // The help button sits at the right end of the row: it only moves when the panel itself grows.
    assert!(long_help.x >= short_help.x);
}

#[test]
fn the_status_bars_fill_with_the_targets_health_and_energy_and_scale_with_the_zoom() {
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    app.show_status_bars = true;
    let id = app
        .world
        .live_bibite_ids()
        .into_iter()
        .next()
        .expect("a living bibite");
    app.select_bibite(id);
    let health = atlas
        .texture_of_alias("health_filled")
        .expect("health_filled");
    let energy = atlas
        .texture_of_alias("energy_filled")
        .expect("energy_filled");
    type BarRect = Option<(Vec2, Vec2, f32)>;
    // `(pos, size)` of a bar's filled part, and the part of the sprite it shows.
    let bars = |app: &App| -> (BarRect, BarRect) {
        let frame = runtime.build_frame(app, &atlas, 1920.0, 1080.0);
        let find = |slot: u16| {
            frame.draws.iter().find_map(|draw| match draw {
                UiDraw::ImageRegion {
                    texture,
                    region,
                    pos,
                    size,
                    ..
                } if *texture == slot => {
                    let full = atlas.texture(slot).expect("texture").width as f32;
                    Some((*pos, *size, region[2] / full))
                }
                _ => None,
            })
        };
        (find(health), find(energy))
    };
    // Full: the whole sprite (no part cut off: the game's fillAmount 1 draws it as is).
    {
        let record = app.world.bibites.get_mut(id).expect("record");
        record.body.health.amount = record.body.health.max_amount;
        record.body.energy.amount = record.body.energy.max_amount;
    }
    app.refresh_overlay(0.0);
    let (full_health, full_energy) = bars(&app);
    let (full_health, full_energy) = (
        full_health.expect("health bar"),
        full_energy.expect("energy bar"),
    );
    assert!((full_health.2 - 1.0).abs() < 1e-3 && (full_energy.2 - 1.0).abs() < 1e-3);
    // Half the health and a quarter of the energy: the left part of the sprite, as wide.
    {
        let record = app.world.bibites.get_mut(id).expect("record");
        record.body.health.amount = record.body.health.max_amount * 0.5;
        record.body.energy.amount = record.body.energy.max_amount * 0.25;
    }
    app.refresh_overlay(0.0);
    let (half_health, quarter_energy) = bars(&app);
    let (half_health, quarter_energy) = (
        half_health.expect("health bar"),
        quarter_energy.expect("energy bar"),
    );
    assert!((half_health.2 - 0.5).abs() < 1e-3, "{half_health:?}");
    assert!((quarter_energy.2 - 0.25).abs() < 1e-3, "{quarter_energy:?}");
    assert!((half_health.1.x - 0.5 * full_health.1.x).abs() < 0.01);
    assert!((quarter_energy.1.x - 0.25 * full_energy.1.x).abs() < 0.01);
    // The bars begin where they began (the left edge does not move with the fill).
    assert!((half_health.0.x - full_health.0.x).abs() < 0.01);
    // Zooming in doubles the bars (`scale = targetScale x 200 / camSize`) about the bar's pivot at the centre of the screen.
    let before = app.camera.zoom;
    app.camera.zoom = before * 2.0;
    let (zoomed, _) = bars(&app);
    let zoomed = zoomed.expect("health bar");
    assert!(
        (zoomed.1.x - 2.0 * half_health.1.x).abs() < 0.05,
        "{zoomed:?} {half_health:?}"
    );
    assert!((zoomed.1.y - 2.0 * half_health.1.y).abs() < 0.05);
    app.camera.zoom = before;
}

#[test]
fn the_brain_tabs_buttons_and_neurons_work_through_the_windows_pointer_routing() {
    use crate::app::FrameInput;
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    // The window's size is the frame's: the pointer's pixels are the frame's.
    app.camera.screen = Vec2::new(1920.0, 1080.0);
    selected_bibite_with_brain_tab(&mut app);
    let route = |app: &mut App, input: FrameInput| {
        let frame = runtime.build_frame(app, &atlas, 1920.0, 1080.0);
        crate::route_ui_frame(app, &frame, input, Some(&runtime), 1920.0, 1080.0)
    };
    let centre_of = |app: &App, action: UiAction| -> Vec2 {
        let frame = runtime.build_frame(app, &atlas, 1920.0, 1080.0);
        let (pos, size) = hit_of(&frame, action).unwrap_or_else(|| panic!("{action:?}"));
        Vec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0)
    };
    let serial = |app: &App| app.inspector_brain.as_ref().expect("filled").serial();
    // A click on Sort lays the diagram out again.
    let sort = centre_of(&app, UiAction::InspectorBrainSort);
    let before = serial(&app);
    route(
        &mut app,
        FrameInput {
            cursor: sort,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
    );
    let routed = route(
        &mut app,
        FrameInput {
            cursor: sort,
            primary_released: true,
            ..FrameInput::default()
        },
    );
    assert!(!routed.primary_released, "the UI took the click");
    assert_ne!(serial(&app), before, "Sort sorted");
    // A click on the toggle flips the setting.
    let toggle = centre_of(&app, UiAction::BrainToggleDifferences);
    assert!(!app.show_brain_differences);
    route(
        &mut app,
        FrameInput {
            cursor: toggle,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
    );
    route(
        &mut app,
        FrameInput {
            cursor: toggle,
            primary_released: true,
            ..FrameInput::default()
        },
    );
    assert!(app.show_brain_differences);
    // A neuron pressed follows the cursor while it is held and stays where it was let go.
    let node = *app
        .inspector_brain
        .as_ref()
        .expect("filled")
        .diagram
        .used
        .first()
        .expect("a node");
    let at = |app: &App| {
        app.inspector_brain
            .as_ref()
            .unwrap()
            .diagram
            .position(node)
            .unwrap()
    };
    let grab = centre_of(&app, UiAction::InspectorBrainNode(node as u16));
    let start = at(&app);
    let routed = route(
        &mut app,
        FrameInput {
            cursor: grab,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(!routed.primary_pressed && app.inspector_brain_drag.is_some());
    let routed = route(
        &mut app,
        FrameInput {
            cursor: grab + Vec2::new(30.0, 25.0),
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(
        !routed.primary_down,
        "the held neuron keeps the pointer from the world"
    );
    let moved = at(&app);
    assert!(
        (moved[0] - start[0] - 30.0).abs() < 1.0 && (moved[1] - start[1] + 25.0).abs() < 1.0,
        "{start:?} -> {moved:?}"
    );
    route(
        &mut app,
        FrameInput {
            cursor: grab + Vec2::new(30.0, 25.0),
            primary_released: true,
            ..FrameInput::default()
        },
    );
    assert!(app.inspector_brain_drag.is_none());
    assert_eq!(at(&app), moved);
}

#[test]
fn the_brain_tabs_expanded_view_button_opens_the_expanded_view_through_the_windows_routing() {
    use crate::app::FrameInput;
    let Some((runtime, mut app, atlas)) = window_fixture() else {
        return;
    };
    app.camera.screen = Vec2::new(1920.0, 1080.0);
    selected_bibite_with_brain_tab(&mut app);
    let route = |app: &mut App, input: FrameInput| {
        let frame = runtime.build_frame(app, &atlas, 1920.0, 1080.0);
        crate::route_ui_frame(app, &frame, input, Some(&runtime), 1920.0, 1080.0)
    };
    // `ExpandedViewerButton`: `GUIManager.OpenBibitePanel(ExpendedBrainPanel)`.
    let button = {
        let frame = runtime.build_frame(&app, &atlas, 1920.0, 1080.0);
        let (pos, size) = hit_of(&frame, UiAction::Invoke(ControlCommand::OpenExpandedBrain))
            .expect("the Expanded View button is a control of the Brain panel");
        Vec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0)
    };
    assert!(app.expanded_brain.is_none());
    route(
        &mut app,
        FrameInput {
            cursor: button,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
    );
    let routed = route(
        &mut app,
        FrameInput {
            cursor: button,
            primary_released: true,
            ..FrameInput::default()
        },
    );
    assert!(!routed.primary_released, "the UI took the click");
    assert!(
        app.expanded_brain.is_some(),
        "the click opened the Expanded View"
    );
}

#[test]
fn dynamic_row_ids_are_stable_and_distinct() {
    let first = dynamic_row_id("main_menu_load_game", "UI/LoadGamePanel/LoadList", 0);
    let second = dynamic_row_id("main_menu_load_game", "UI/LoadGamePanel/LoadList", 1);
    assert_ne!(first, second);
    assert_eq!(
        first,
        dynamic_row_id("main_menu_load_game", "UI/LoadGamePanel/LoadList", 0)
    );
}

#[test]
fn settings_value_metadata_and_pointer_proposals() {
    let Some((runtime, _app, _atlas)) = save_fixture() else {
        return;
    };
    let controls = runtime.controls(1920.0, 1080.0);
    for session in [
        "main_menu_settings_graphics",
        "main_menu_settings_gameplay",
        "main_menu_settings_hotkeys",
    ] {
        let session_controls: Vec<_> = controls
            .iter()
            .filter(|control| control.session == session)
            .collect();
        assert!(
            session_controls.iter().any(|control| control
                .value
                .as_ref()
                .is_some_and(|value| value.is_on.is_some())),
            "{session} has no captured toggle values"
        );
        let slider = session_controls
            .iter()
            .find(|control| {
                control.kind == ControlKind::Slider
                    && control.value.as_ref().is_some_and(|value| {
                        value.value.is_some()
                            && value.min_value.is_some()
                            && value.max_value.is_some()
                    })
            })
            .unwrap_or_else(|| panic!("{session} has no captured slider value"));
        let meta = slider.value.as_ref().expect("slider meta");
        let min = meta.min_value.expect("min");
        let max = meta.max_value.expect("max");
        assert!(max > min);
        let left = Vec2::new(slider.rect[0], slider.rect[1] + slider.rect[3] * 0.5);
        let right = Vec2::new(
            slider.rect[0] + slider.rect[2],
            slider.rect[1] + slider.rect[3] * 0.5,
        );
        let left_value = slider.proposed_value(left).expect("left proposal");
        let right_value = slider.proposed_value(right).expect("right proposal");
        let extract = |action: UiAction| match action {
            UiAction::SetValue(ControlValue::Float(value)) => value,
            other => panic!("unexpected slider action {other:?}"),
        };
        assert!((extract(left_value) - min).abs() < 1e-3);
        assert!((extract(right_value) - max).abs() < 1e-3);

        let toggle = session_controls
            .iter()
            .find(|control| {
                control.kind == ControlKind::Toggle
                    && control
                        .value
                        .as_ref()
                        .and_then(|value| value.is_on)
                        .is_some()
            })
            .unwrap_or_else(|| panic!("{session} has no captured toggle"));
        let current = toggle.value.as_ref().and_then(|value| value.is_on).unwrap();
        assert_eq!(
            toggle.proposed_value(Vec2::ZERO),
            Some(UiAction::SetValue(ControlValue::Flag(!current)))
        );

        let dropdown = session_controls
            .iter()
            .find(|control| {
                control.kind == ControlKind::Dropdown
                    && control
                        .value
                        .as_ref()
                        .is_some_and(|value| !value.options.is_empty())
            })
            .unwrap_or_else(|| panic!("{session} has no captured dropdown options"));
        assert!(!dropdown.option_labels().is_empty());
        assert_eq!(
            dropdown.value.as_ref().expect("meta").option_rects.len(),
            dropdown.option_labels().len()
        );
        assert_eq!(
            dropdown.proposed_choice(0),
            Some(UiAction::SetValue(ControlValue::Choice(0)))
        );
        assert!(
            dropdown
                .proposed_choice(dropdown.option_labels().len())
                .is_none()
        );
    }
}

#[test]
fn settings_pages_register_all_controls_with_values_and_hotkeys() {
    let Some((runtime, _app, _atlas)) = save_fixture() else {
        return;
    };
    let sessions = [
        "main_menu_settings",
        "main_menu_settings_graphics",
        "main_menu_settings_gameplay",
        "main_menu_settings_hotkeys",
    ];
    let selectors = [
        (
            "GraphicsButton",
            "UI/SettingsPanel/SelectorPanel/List/GraphicsButton",
        ),
        (
            "Gameplay Button",
            "UI/SettingsPanel/SelectorPanel/List/Gameplay Button",
        ),
        (
            "Controls Button",
            "UI/SettingsPanel/SelectorPanel/List/Controls Button",
        ),
        (
            "CloseButton",
            "UI/SettingsPanel/SelectorPanel/List/CloseButton",
        ),
    ];
    for session in sessions {
        let controls = runtime.session_controls(session, 1920.0, 1080.0);
        assert!(!controls.is_empty(), "{session} has no controls");
        let mut ids = std::collections::HashSet::new();
        for control in &controls {
            assert_eq!(
                control.id,
                control_id(session, &control.path),
                "unstable id for {session}/{}",
                control.path
            );
            assert!(ids.insert(control.id), "duplicate id in {session}");
        }
        for (name, path) in selectors {
            let selector = controls
                .iter()
                .find(|control| control.name == name && control.path == path)
                .unwrap_or_else(|| panic!("{session} missing selector {name} at {path}"));
            assert!(selector.rect[2] > 0.0 && selector.rect[3] > 0.0);
        }

        let page_controls: Vec<_> = controls
            .iter()
            .filter(|control| control.path.starts_with("UI/SettingsPanel/PagesPanels/"))
            .collect();
        assert!(
            !page_controls.is_empty(),
            "{session} has no Settings-page controls"
        );
        for control in &page_controls {
            if matches!(
                control.kind,
                ControlKind::Toggle | ControlKind::Slider | ControlKind::Dropdown
            ) {
                let value = control
                    .value
                    .as_ref()
                    .unwrap_or_else(|| panic!("missing value on {session}/{}", control.path));
                match control.kind {
                    ControlKind::Toggle => assert!(value.is_on.is_some()),
                    ControlKind::Slider => {
                        assert!(value.value.is_some());
                        let min = value.min_value.expect("slider min");
                        let max = value.max_value.expect("slider max");
                        assert!(max >= min);
                    }
                    ControlKind::Dropdown => {
                        assert!(!value.options.is_empty());
                        assert_eq!(value.option_rects.len(), value.options.len());
                        assert_eq!(
                            control.proposed_choice(0),
                            Some(UiAction::SetValue(ControlValue::Choice(0)))
                        );
                    }
                    _ => {}
                }
            }
        }

        let expected = controls.len();
        let frame = runtime
            .build_named_session_frame(session, &_atlas, 1920.0, 1080.0)
            .unwrap_or_else(|| panic!("missing frame for {session}"));
        assert!(
            frame.hits.len() >= expected,
            "hit coverage for {session}: {} vs {expected}",
            frame.hits.len()
        );
    }

    let blocks = runtime.hotkey_blocks("main_menu_settings_hotkeys");
    assert!(!blocks.is_empty(), "no captured hotkey blocks");
    assert!(
        blocks
            .iter()
            .all(|block| block.path.contains("/PagesPanels/Hotkeys/"))
    );
    let lines: Vec<&str> = blocks
        .iter()
        .flat_map(|block| block.lines.iter().map(String::as_str))
        .collect();
    assert!(lines.iter().any(|line| line.contains("Camera Controls")));
    assert!(lines.iter().any(|line| line.contains("Selection Hotkeys")));
}

#[test]
fn library_and_newgame_controls_are_hit_testable_with_dropdown_values() {
    let Some((runtime, _app, _atlas)) = save_fixture() else {
        return;
    };
    let controls = runtime.controls(1920.0, 1080.0);
    for (session, names) in [
        (
            "library_selector_flow",
            &["CreateNew", "Templates", "Edit Button"][..],
        ),
        ("main_menu_bibite_library", &["CreateNew", "Templates"][..]),
    ] {
        for name in names {
            assert!(
                controls
                    .iter()
                    .any(|control| control.session == session && control.name == *name),
                "missing {session}/{name}"
            );
        }
        let expected = controls
            .iter()
            .filter(|control| control.session == session)
            .count();
        let expected_hits = expected;
        let frame = runtime
            .build_named_session_frame(session, &_atlas, 1920.0, 1080.0)
            .expect("library frame");
        assert!(
            frame.hits.len() >= expected_hits,
            "hit coverage for {session}: {} vs {}",
            frame.hits.len(),
            expected_hits
        );
    }

    let newgame = controls
        .iter()
        .filter(|control| control.session == "newgame_scenario_options")
        .find(|control| {
            control.kind == ControlKind::Dropdown
                && control
                    .value
                    .as_ref()
                    .is_some_and(|value| !value.options.is_empty())
        })
        .expect("newgame dropdown");
    let meta = newgame.value.as_ref().expect("meta");
    assert!(meta.options.len() >= 5);
    assert!(meta.option_rects.len() == meta.options.len());
    assert_eq!(
        newgame.proposed_choice(1),
        Some(UiAction::SetValue(ControlValue::Choice(1)))
    );
}

#[test]
fn functional_sessions_parse_have_rects_labels_and_known_bindings() {
    let functional = [
        "main_menu_functional_title",
        "main_menu_load_game",
        "main_menu_settings",
        "main_menu_settings_graphics",
        "main_menu_settings_gameplay",
        "main_menu_settings_hotkeys",
        "main_menu_new_game",
        "main_menu_bibite_library",
        "main_menu_bibite_editor_genes",
        "main_menu_bibite_editor_brain",
        "main_menu_achievements",
        "main_menu_additional_tools",
        "main_menu_credits",
        "main_menu_new_panel",
        "main_menu_workshop",
        "main_menu_scenario_editor",
        "main_world_toolbar",
        "main_world_tool_placer",
        "main_world_tool_user_actions",
        "main_world_tool_view",
        "main_world_dynamic_parameters",
        "main_world_lineage",
        "main_world_information",
        "main_world_settings_panel",
    ];
    let Some((runtime, _app, _atlas)) = save_fixture() else {
        return;
    };
    let names = runtime.session_names();
    for name in functional {
        assert!(
            names.iter().any(|candidate| candidate == name),
            "functional session {name} not parsed"
        );
    }
    let controls = runtime.controls(1920.0, 1080.0);
    for name in functional {
        let session_controls: Vec<_> = controls
            .iter()
            .filter(|control| control.session == name)
            .collect();
        assert!(
            !session_controls.is_empty(),
            "functional session {name} has no active controls"
        );
        for control in session_controls {
            assert!(
                !control.label.is_empty(),
                "empty label for {}",
                control.path
            );
            assert!(control.rect.iter().all(|value| value.is_finite()));
        }
    }

    let find = |session: &str, name: &str| {
        controls
            .iter()
            .find(|control| control.session == session && control.name == name)
            .unwrap_or_else(|| panic!("missing {session}/{name}"))
    };
    assert_eq!(
        find("main_menu_functional_title", "Settings").action,
        Some(UiAction::OpenPanel(PanelKind::Settings))
    );
    assert_eq!(
        find("main_menu_functional_title", "Quit").action,
        Some(UiAction::Quit)
    );
    assert_eq!(
        find("main_world_toolbar", "PauseButton").action,
        Some(UiAction::TogglePause)
    );
    assert_eq!(
        find("main_world_toolbar", "SettingsButton").action,
        Some(UiAction::Invoke(ControlCommand::OpenEscapeMenu))
    );
    assert_eq!(
        find("main_world_tool_placer", "PlacePellets").action,
        Some(UiAction::Invoke(ControlCommand::SelectTool(
            ToolKind::Pellet
        )))
    );
    assert_eq!(
        find("main_world_lineage", "AncestralLineageButton").action,
        Some(UiAction::OpenPanel(PanelKind::Lineage))
    );
    assert_eq!(
        find("main_menu_load_game", "LoadButton").action,
        Some(UiAction::Invoke(ControlCommand::LoadSelectedSave))
    );
    assert_eq!(
        find("main_world_tool_view", "GridToggle").action,
        Some(UiAction::ToggleOverlay(OverlayKind::Grid))
    );
    let info_open_genes = controls
        .iter()
        .find(|control| {
            control.session == "main_world_information" && control.path.ends_with("/OpenGenes")
        })
        .unwrap_or_else(|| {
            panic!(
                "missing OpenGenes; info controls: {:?}",
                controls
                    .iter()
                    .filter(|control| control.session == "main_world_information")
                    .map(|control| (&control.name, &control.path))
                    .collect::<Vec<_>>()
            )
        });
    assert_eq!(
        info_open_genes.action,
        Some(UiAction::SetTab(InspectorTab::Genes))
    );
    assert_eq!(
        find("main_world_information", "ExitButton").action,
        Some(UiAction::ClosePanel)
    );
    let _ = find("main_world_information", "InformationPanelButton");

    // Every active control in every functional session gets a hit rect.
    for name in functional {
        let expected = controls
            .iter()
            .filter(|control| control.session == name)
            .count();
        // One captured settings container has a control component but no
        // composed screen hit; keep it in the registry (for introspection)
        // but exclude it from the frame-hit count.
        let expected_hits =
            if name.starts_with("main_menu_settings") || name == "main_menu_bibite_library" {
                expected.saturating_sub(1)
            } else {
                expected
            };
        let frame = runtime
            .build_named_session_frame(name, &_atlas, 1920.0, 1080.0)
            .unwrap_or_else(|| panic!("failed to build frame for {name}"));
        // One world-space capture wrapper has no composed screen hit; allow
        // that single non-composable container while still requiring every
        // other registered control to be hit-testable.
        assert!(
            frame.hits.len() + 1 >= expected_hits,
            "hit coverage for {name}: {} vs {}",
            frame.hits.len(),
            expected_hits
        );
    }
}

/// Settings of the Graphics page for the gear tests: the file is read as the game's `UserSettings` store (format 2, only what changed).
fn gear_menu(tag: &str, stored: &str) -> (crate::menu::MenuState, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("rustibites-gear-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(dir.join("s.json"), stored).expect("settings file");
    let mut menu =
        crate::menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(4);
    let _ = menu.activate();
    assert_eq!(menu.view(), crate::menu::MenuView::Settings);
    (menu, dir)
}

fn gear_runtime() -> Option<RuntimeUi> {
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    if !native.is_file() {
        eprintln!("skipping: the native runtime dump is absent");
        return None;
    }
    RuntimeUi::load_native(&native).ok()
}

fn settings_frame(runtime: &RuntimeUi, menu: &crate::menu::MenuState) -> UiFrame {
    runtime
        .build_menu_view_frame(menu, &UiAssets::empty(), 1920.0, 1080.0, None)
        .expect("the settings frame")
}

fn frame_texts(frame: &UiFrame) -> Vec<String> {
    frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::Text { text, .. } => Some(text.trim().to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_gears_of_show_grid_and_the_experimental_background_open_and_close_their_sub_panels() {
    use crate::ui::MenuCommand;
    let Some(runtime) = gear_runtime() else {
        return;
    };
    let (mut menu, dir) = gear_menu(
        "open",
        r#"{"version":2,"values":{"GridStep1":250,"ShowGrid":true,"ShowTexture":false}}"#,
    );
    let grid = crate::user_settings::index_of("Show Grid").expect("Show Grid") as u16;
    let texture = crate::user_settings::index_of("Show Experimental Background")
        .expect("Show Experimental Background") as u16;
    let closed = settings_frame(&runtime, &menu);
    // Each master row has a gear that answers; the sub-panels are closed, so no header and none of their rows show.
    let gear = |frame: &UiFrame, master: u16| {
        hit_of(frame, UiAction::Menu(MenuCommand::SettingSub(master)))
    };
    assert!(gear(&closed, grid).is_some(), "the gear of Show Grid");
    assert!(
        gear(&closed, texture).is_some(),
        "the gear of Show Experimental Background"
    );
    let closed_texts = frame_texts(&closed);
    assert!(
        !closed_texts
            .iter()
            .any(|t| t == "Grid Options" || t == "Fine Grid Step")
    );
    let below_closed =
        hit_of(&closed, UiAction::Menu(MenuCommand::SettingToggle(texture))).map(|(pos, _)| pos.y);

    // A click on the gear opens the panel: its header, its six rows (live values from the settings file) and its two buttons.
    menu.menu_command(MenuCommand::SettingSub(grid));
    assert_eq!(menu.sub_open(), [grid]);
    let open = settings_frame(&runtime, &menu);
    // The page scrolls (the rows past the view are cut): look at it from the top, the middle and the end.
    let mut texts = frame_texts(&open);
    let mut shifted = None;
    for step in [300.0, 300.0] {
        menu.scroll_list(step);
        let frame = settings_frame(&runtime, &menu);
        texts.extend(frame_texts(&frame));
        if shifted.is_none() {
            shifted = hit_of(&frame, UiAction::Menu(MenuCommand::SettingToggle(texture)))
                .map(|(pos, _)| (pos.y, menu.list_scroll()));
        }
    }
    assert!(
        menu.list_scroll() > 0.0,
        "the opened page is longer than its view"
    );
    menu.scroll_list(-2000.0);
    for wanted in [
        "Grid Options",
        "Fine Grid Color",
        "Fine Grid Step",
        "Fine Grid Line Width",
        "Coarse Grid Color",
        "Coarse Grid Step Factor",
        "Coarse Line Width Factor",
    ] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted} in {texts:?}");
    }
    assert!(
        texts.iter().any(|t| t.starts_with("250")),
        "the stored Fine Grid Step shows: {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "Texture Options"),
        "only the opened panel"
    );
    assert!(hit_of(&open, UiAction::Menu(MenuCommand::SettingSubReset(grid))).is_some());
    // The gear and the close button both answer `SettingSub`.
    let sub_hits = open
        .actions
        .iter()
        .filter(|(_, action)| *action == UiAction::Menu(MenuCommand::SettingSub(grid)))
        .count();
    assert_eq!(sub_hits, 2, "gear and close button");
    // What lies below moves down by the panel's height (the scroll accounts for the rest).
    if let (Some(before), Some((after, scrolled))) = (below_closed, shifted) {
        let height = crate::user_settings::sub_panel_height(6);
        assert!(
            (after + scrolled - before - height).abs() < 1.0,
            "{before} -> {after} (scrolled {scrolled}), panel {height}"
        );
    } else {
        panic!("the row under the panel is in the view: {below_closed:?} {shifted:?}");
    }
    // The settings of the panel are the game's: the stored value is read, and Reset restores the defaults (master included).
    assert!(
        (menu
            .user_settings()
            .get(crate::user_settings::index_of("Fine Grid Step").unwrap())
            == crate::user_settings::Value::Number(250.0))
    );
    menu.menu_command(MenuCommand::SettingSubReset(grid));
    let step = crate::user_settings::index_of("Fine Grid Step").unwrap();
    assert_eq!(
        menu.user_settings().get(step),
        crate::user_settings::DEFS[step].default
    );
    assert!(
        !menu.user_settings().flag("Show Grid"),
        "the master goes back to its default"
    );
    // Resetting the master switched it off, so the panel closes with it.
    assert!(menu.sub_open().is_empty());

    // Opening again, a second click on the gear closes it, and so does switching the master off.
    menu.menu_command(MenuCommand::SettingSub(texture));
    assert_eq!(menu.sub_open(), [texture]);
    // Its panel is at the foot of the page: scroll to it.
    menu.scroll_list(400.0);
    assert!(
        frame_texts(&settings_frame(&runtime, &menu))
            .iter()
            .any(|t| t == "Texture Options")
    );
    menu.scroll_list(-2000.0);
    menu.menu_command(MenuCommand::SettingSub(texture));
    assert!(menu.sub_open().is_empty());
    menu.menu_command(MenuCommand::SettingSub(texture));
    menu.menu_command(MenuCommand::SettingToggle(texture)); // on
    assert_eq!(menu.sub_open(), [texture]);
    menu.menu_command(MenuCommand::SettingToggle(texture)); // off: `OnMasterToggled`
    assert!(menu.sub_open().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_button_under_the_pointer_is_drawn_in_each_state_of_unitys_default_colour_block() {
    use crate::ui::{UiAction, UiDraw, UiFrame};
    // ASSUMPTION (SPEC-013 D2): the captures keep only `transition: ColorTint`, so the states are Unity's default `ColorBlock`.
    const HIGHLIGHTED: u8 = 245;
    const PRESSED: u8 = 200;
    let mut frame = UiFrame::new(1.0);
    let (pos, size) = (Vec2::new(100.0, 50.0), Vec2::new(60.0, 40.0));
    let button = |frame: &mut UiFrame, id, pos: Vec2, action| {
        frame.draws.push(UiDraw::Image {
            texture: 0,
            pos,
            size,
            tint: [255, 255, 255, 255],
        });
        frame.hit(id, pos, size, action);
    };
    button(&mut frame, 1, pos, UiAction::TogglePause);
    button(&mut frame, 2, Vec2::new(300.0, 50.0), UiAction::Consume);
    let tint = |frame: &UiFrame, index: usize| match &frame.draws[index] {
        UiDraw::Image { tint, .. } => *tint,
        _ => panic!("not an image"),
    };
    let inside = Vec2::new(120.0, 70.0);

    let mut rest = frame.clone();
    rest.tint_hovered(Vec2::new(10.0, 10.0));
    assert_eq!(tint(&rest, 0), [255, 255, 255, 255], "normal");

    let mut hovered = frame.clone();
    hovered.tint_hovered(inside);
    assert_eq!(
        tint(&hovered, 0),
        [HIGHLIGHTED, HIGHLIGHTED, HIGHLIGHTED, 255]
    );
    assert_eq!(tint(&hovered, 1), [255, 255, 255, 255], "another button");

    let mut blocker = frame.clone();
    blocker.tint_hovered(Vec2::new(320.0, 70.0));
    assert_eq!(
        tint(&blocker, 1),
        [255, 255, 255, 255],
        "a blocker is no button"
    );

    let mut pressed = frame.clone();
    pressed.tint_pressed(1, inside);
    assert_eq!(
        tint(&pressed, 0),
        [PRESSED, PRESSED, PRESSED, 255],
        "pressed"
    );

    // `disabledColor` (0.784, 0.784, 0.784, 0.502) is the one `disabled_button_tint` applies.
    assert_eq!(
        disabled_button_tint([255, 255, 255, 255]),
        [200, 200, 200, 128]
    );
}

#[test]
fn the_inspector_brain_tab_resolves_the_games_tooltips_without_testdata() {
    let Ok(Some(runtime)) = RuntimeUi::discover() else {
        eprintln!("skipping: runtime UI dump absent");
        return;
    };
    let loaded = crate::app::LoadedWorld::load(None, 31, 8, 1).expect("starter world");
    let mut app = App::new(loaded, Vec2::new(1920.0, 1080.0), None);
    app.world.run(60);
    assert!(app.select_first());
    app.open_bibite_panel(InspectorTab::Brain, false);
    app.advance(0.0);
    app.inspector_tab = InspectorTab::Brain;
    app.inspector_open = true;
    assert!(runtime.uses_inspector_session(&app));
    let frame = runtime.build_frame(&app, &UiAssets::empty(), 1920.0, 1080.0);
    let titles: Vec<&str> = frame.tips.iter().map(|rect| rect.tip.title).collect();
    assert!(titles.contains(&"Sort Nodes"), "{titles:?}");
    assert!(
        titles
            .iter()
            .any(|title| title.to_lowercase().contains("distance")),
        "the species distance: {titles:?}"
    );
}

/// SPEC-015: the scenario editor dropped the tooltips of its generated rows (`list.tips` of `layout_list`), so only the animator creator had any.
/// Every tab's rows show the setting's name and help text over the rectangle of the row's name, on the screen.
#[test]
fn the_scenario_editors_rows_carry_their_tooltips() {
    use crate::scenario_editor as se;
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump is absent");
        return;
    };
    let atlas = UiAssets::empty();
    let dir = std::env::temp_dir().join(format!("rustibites-editor-tips-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    // A plain scenario made from the game's defaults (no `testdata/`).
    let json = bibites_io::serialize_scenario_settings(
        &bibites_core::settings::SimSettings::game_defaults(),
    )
    .expect("settings json");
    let settings = bibites_io::parse_scenario_settings(&json).expect("parse settings");
    let scenario = dir.join("Default.zip");
    bibites_io::storage::create_scenario(
        &scenario,
        "Default",
        "",
        &settings,
        bibites_core::world::ScenarioData::default(),
    )
    .expect("write the scenario");
    let mut menu = crate::menu::MenuState::new(Some(scenario), &dir);
    menu.reload_scenarios();
    menu.open_editor_for_capture();
    assert!(menu.editor().is_some(), "the editor opened");
    let (width, height) = (1920.0, 1080.0);
    for (name, tab) in [
        ("Sim", se::TAB_SIM),
        ("Energy", se::TAB_ENERGY),
        ("Zones", se::TAB_ZONES),
        ("Bibites", se::TAB_BIBITES),
        ("Animations", se::TAB_ANIMS),
    ] {
        // The editor opens on the Sim tab: selecting it again changes nothing.
        let changed = menu.editor_action(UiAction::DynTab(tab));
        assert!(changed || tab == se::TAB_SIM, "{name}");
        let frame = runtime
            .build_menu_view_frame(&menu, &atlas, width, height, None)
            .expect("the editor's frame");
        let rows: Vec<_> = frame
            .tips
            .iter()
            .filter(|rect| rect.tip.path.is_empty())
            .collect();
        if tab == se::TAB_ANIMS {
            // No animator yet: the tab holds only its header buttons (`Add`, `Remove All`), whose tooltips are the scene's.
            assert!(!frame.tips.is_empty(), "{name}: no tooltips");
            continue;
        }
        assert!(!rows.is_empty(), "{name}: no row tooltips");
        for rect in rows {
            assert!(!rect.tip.title.is_empty(), "{name}: {rect:?}");
            assert!(
                rect.size.x > 0.0
                    && rect.size.y > 0.0
                    && rect.pos.x >= 0.0
                    && rect.pos.y >= 0.0
                    && rect.pos.x + rect.size.x <= width
                    && rect.pos.y + rect.size.y <= height,
                "{name}: {rect:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// SPEC-015 inventory: every route of `tooltip_data.rs` is a node of some captured screen (a path with a wrong root or a stray space
/// would never match), and the only routes without a Rust screen are the Workshop's (no Workshop view exists: Steam is out of scope).
#[test]
fn every_tooltip_route_is_a_captured_node_and_only_the_workshop_has_no_screen() {
    fn collect(node: &Node, out: &mut HashSet<String>) {
        out.insert(node.path.clone());
        for child in &node.children {
            collect(child, out);
        }
    }
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump is absent");
        return;
    };
    let mut captured = HashSet::new();
    for name in runtime.session_names() {
        if let Some(session) = runtime.session_by_name(&name) {
            for canvas in &session.canvases {
                collect(canvas, &mut captured);
            }
        }
    }
    let missing: Vec<&str> = crate::tooltip_data::TOOLTIPS
        .iter()
        .map(|tip| tip.path)
        .filter(|path| !captured.contains(*path))
        // The challenge HUD's two buttons are not in any capture: `challenge_tracker` and `challenge_end` draw them (their own tests resolve the route).
        .filter(|path| {
            !path.ends_with("/ChallengeInfo/ResetChallenge")
                && !path.ends_with("/buttonHolder/Continue As Sim")
        })
        .collect();
    assert!(missing.is_empty(), "routes no capture holds: {missing:?}");
    let no_screen: Vec<&str> = crate::tooltip_data::TOOLTIPS
        .iter()
        .map(|tip| tip.path)
        .filter(|path| path.contains("/WorkshopItemsPanel/"))
        .collect();
    assert_eq!(no_screen.len(), 28, "{no_screen:?}");
}

#[test]
fn saver_form_wraps_long_description_within_box() {
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump is absent");
        return;
    };
    let Ok(Some(mut ui)) = UiAssets::discover() else {
        eprintln!("skipping: UI assets are absent");
        return;
    };
    let _ = crate::load_native_sprite_manifest(&mut ui);
    let long_desc = "3 islands, with different conditions, and a vast void separating them will allow rare migration events that get rarer as you increase the simulation size. The southern island will have large pellets and the eastern island normal pellets.";
    let form = SaverForm {
        name: "3 micro-lands",
        description: long_desc,
        focus: 0,
        caret: crate::text_field::Caret::at_end("3 micro-lands"),
        problem: None,
        exists: true,
        picture: None,
        actions: [
            UiAction::Consume,
            UiAction::Consume,
            UiAction::Consume,
            UiAction::Consume,
        ],
        first_hit: 43_300,
        refresh: None,
    };
    crate::ui::set_ui_scale_settings(true, 1.0, 1.0);
    let mut frame = UiFrame::new(1.0);
    runtime.emit_saver_form(&mut frame, &form, &ui, 1920.0, 1080.0, None);
    let desc_lines: Vec<&str> = frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::Text { text, .. }
                if text.contains("islands")
                    || text.contains("migration")
                    || text.contains("southern")
                    || text.contains("pellets") =>
            {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect();
    assert!(
        desc_lines.len() >= 3,
        "long description must wrap into multiple lines, got: {desc_lines:?}"
    );
    for line in &desc_lines {
        assert!(
            line.len() < long_desc.len() / 2,
            "wrapped line is still too long ({} chars): {line:?}",
            line.len()
        );
    }
}

#[test]
fn saver_form_hides_reset_to_preview_when_refresh_is_none() {
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump is absent");
        return;
    };
    let Ok(Some(mut ui)) = UiAssets::discover() else {
        eprintln!("skipping: UI assets are absent");
        return;
    };
    let _ = crate::load_native_sprite_manifest(&mut ui);
    crate::ui::set_ui_scale_settings(true, 1.0, 1.0);
    let make = |refresh| {
        let form = SaverForm {
            name: "test",
            description: "short",
            focus: 0,
            caret: crate::text_field::Caret::at_end("test"),
            problem: None,
            exists: false,
            picture: None,
            actions: [
                UiAction::Consume,
                UiAction::Consume,
                UiAction::Consume,
                UiAction::Consume,
            ],
            first_hit: 43_300,
            refresh,
        };
        let mut frame = UiFrame::new(1.0);
        runtime.emit_saver_form(&mut frame, &form, &ui, 1920.0, 1080.0, None);
        frame
    };
    let without = make(None);
    let with = make(Some(UiAction::Consume));
    assert!(
        with.draws.len() > without.draws.len(),
        "refresh=Some must emit ResetToPreview draws beyond refresh=None ({} vs {})",
        with.draws.len(),
        without.draws.len()
    );
    let small_button_in_without = without.draws.iter().any(|draw| match draw {
        UiDraw::NineSlice { size, .. } | UiDraw::Image { size, .. } => {
            (size.x - 26.0).abs() < 2.0 && (size.y - 26.0).abs() < 2.0
        }
        _ => false,
    });
    assert!(
        !small_button_in_without,
        "ResetToPreview must not be drawn when refresh is None"
    );
}

#[test]
fn saver_form_aligns_preview_pixels_inside_frame_at_ui_scales() {
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump is absent");
        return;
    };
    let Ok(Some(mut ui)) = UiAssets::discover() else {
        eprintln!("skipping: UI assets are absent");
        return;
    };
    let _ = crate::load_native_sprite_manifest(&mut ui);
    let picture = std::sync::Arc::new(crate::ui::UiTexture {
        width: 4,
        height: 4,
        rgba: vec![255; 4 * 4 * 4],
    });
    for (ui_scale, w, h) in [
        (1.0_f32, 1920.0_f32, 1080.0_f32),
        (0.75, 1920.0, 1080.0),
        (0.75, 1920.0, 1055.0),
    ] {
        crate::ui::set_ui_scale_settings(true, 1.0, ui_scale);
        let scale = UiFrame::scaler(w, h);
        let form = SaverForm {
            name: "test",
            description: "short",
            focus: 0,
            caret: crate::text_field::Caret::at_end("test"),
            problem: None,
            exists: false,
            picture: Some(std::sync::Arc::clone(&picture)),
            actions: [
                UiAction::Consume,
                UiAction::Consume,
                UiAction::Consume,
                UiAction::Consume,
            ],
            first_hit: 43_300,
            refresh: None,
        };
        let mut frame = UiFrame::new(scale);
        runtime.emit_saver_form(&mut frame, &form, &ui, w, h, None);
        let preview_box = frame
            .draws
            .iter()
            .rev()
            .find_map(|draw| match draw {
                UiDraw::NineSlice { pos, size, .. }
                    if (size.x - size.y).abs() <= 2.0 * scale && size.x >= 200.0 * scale =>
                {
                    Some((*pos, *size))
                }
                _ => None,
            })
            .expect("preview frame NineSlice");
        let pixels_box = frame
            .draws
            .iter()
            .rev()
            .find_map(|draw| match draw {
                UiDraw::Pixels { pos, size, .. } => Some((*pos, *size)),
                _ => None,
            })
            .expect("preview UiDraw::Pixels");
        let inset = 10.0 * scale;
        assert!(
            (pixels_box.0.x - (preview_box.0.x + inset)).abs() <= 1.5,
            "scale {ui_scale} ({w}x{h}): pixels x={} vs frame x+inset={}",
            pixels_box.0.x,
            preview_box.0.x + inset
        );
        assert!(
            (pixels_box.0.y - (preview_box.0.y + inset)).abs() <= 1.5,
            "scale {ui_scale} ({w}x{h}): pixels y={} vs frame y+inset={}",
            pixels_box.0.y,
            preview_box.0.y + inset
        );
        assert!(
            (pixels_box.1.x - (preview_box.1.x - 2.0 * inset)).abs() <= 1.5
                && (pixels_box.1.y - (preview_box.1.y - 2.0 * inset)).abs() <= 1.5,
            "scale {ui_scale} ({w}x{h}): pixels size={:?} vs frame inner={:?}",
            pixels_box.1,
            preview_box.1 - Vec2::splat(2.0 * inset)
        );
    }
    crate::ui::set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn color_picker_swatch_tints_fill_node_without_orange_residual() {
    let Some((runtime, _app, _atlas)) = default_fixture() else {
        return;
    };
    let Some(mut ui) = crate::ui::UiAssets::discover().ok().flatten() else {
        return;
    };
    let _ = crate::load_native_sprite_manifest(&mut ui);
    let mut menu = crate::menu::MenuState::new(None, std::path::Path::new("."));
    menu.open_view_for_capture(crate::menu::MenuView::Settings);
    let fertility_idx = crate::user_settings::index_of("Fertility Color").expect("Fertility Color");
    let bg_idx = crate::user_settings::index_of("Background Color").expect("Background Color");
    // Reset to exact vanilla defaults (#0B8000FF and #000030FF) so host PlayerPrefs cannot interfere.
    menu.menu_command(crate::ui::MenuCommand::SettingReset(fertility_idx as u16));
    menu.menu_command(crate::ui::MenuCommand::SettingReset(bg_idx as u16));

    let frame = runtime
        .build_menu_view_frame(&menu, &ui, 1920.0, 1080.0, None)
        .expect("settings graphics frame");

    // Swatch fill (`colorImage`) carries the live colours; the captured orange `#E79B00` must not leak through.
    let has_fertility = frame.draws.iter().any(|draw| {
        matches!(
            draw,
            UiDraw::NineSlice {
                tint: [11, 128, 0, 255],
                ..
            }
        )
    });
    let has_bg = frame.draws.iter().any(|draw| {
        matches!(
            draw,
            UiDraw::NineSlice {
                tint: [0, 0, 48, 255],
                ..
            }
        )
    });
    let has_orange_residual = frame.draws.iter().any(|draw| {
        matches!(
            draw,
            UiDraw::NineSlice { tint: [r, g, b, _], .. }
                if *r >= 220 && (145..=165).contains(g) && *b <= 10
        )
    });
    assert!(has_fertility, "Fertility Color swatch fill missing");
    assert!(has_bg, "Background Color swatch fill missing");
    assert!(
        !has_orange_residual,
        "captured orange tint leaked onto colorImage"
    );

    // Clicking `ColorDisplay` must emit `SettingColorOpen`, never `Unavailable(4)`.
    let has_open_hit = frame.hits.iter().any(|(_, pos, size)| {
        matches!(
            frame.action_at(*pos + *size * 0.5),
            Some(UiAction::Menu(crate::ui::MenuCommand::SettingColorOpen(i)))
                if usize::from(i) == fertility_idx
        )
    });
    let has_unavailable = frame.hits.iter().any(|(_, pos, size)| {
        matches!(
            frame.action_at(*pos + *size * 0.5),
            Some(UiAction::Menu(crate::ui::MenuCommand::Unavailable(4)))
        )
    });
    assert!(has_open_hit, "ColorDisplay should emit SettingColorOpen");
    assert!(
        !has_unavailable,
        "Unavailable(4) should be gone for ColorDisplay"
    );
}

/// SPEC-043 T7: at interface scale 0.5 in a maximized window the scenario editor's zones stay in the preview's frame (`BackGround/Zones`), the
/// estimation lines sit under it, and changing the interface scale rebuilds the editor (its cached frame is in window px).
#[test]
fn the_scenario_editor_preview_holds_at_half_interface_scale() {
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump is absent");
        return;
    };
    let Ok(Some(mut ui)) = UiAssets::discover() else {
        eprintln!("skipping: UI assets are absent");
        return;
    };
    let _ = crate::load_native_sprite_manifest(&mut ui);
    let mut menu = crate::menu::MenuState::blank_save_form_for_test(std::path::Path::new("x"));
    menu.menu_command(crate::ui::MenuCommand::EditorAnswer(false));
    // A zone wider than the world: it fills the zones' square edge to edge and no further.
    menu.editor_add_for_capture(0);
    let zone = &mut menu
        .editor_mut_for_test()
        .expect("the editor")
        .scenario
        .zones[0];
    zone.radius_is_relative = true;
    zone.radius_relative = 3.0;
    let mut problems = Vec::new();
    let mut scales = Vec::new();
    for (ui_scale, w, h) in [
        (1.0_f32, 1920.0_f32, 1080.0_f32),
        (0.5, 1920.0, 1009.0),
        (0.5, 2560.0, 1369.0),
        (1.0, 1920.0, 1009.0),
    ] {
        crate::ui::set_ui_scale_settings(true, 1.0, ui_scale);
        let frame = runtime
            .build_menu_view_frame(&menu, &ui, w, h, None)
            .expect("the editor frame");
        let scale = frame.scale;
        scales.push(scale);
        let canvas = Vec2::new(w / scale, h / scale);
        let reflow = runtime.editor_reflow(canvas);
        let [x0, y0, x1, y1] = reflow.zones_square().map(|v| v * scale);
        for draw in &frame.draws {
            if let UiDraw::Pixels { pos, size, .. } = draw
                && (pos.x < x0 - 1.0
                    || pos.y < y0 - 1.0
                    || pos.x + size.x > x1 + 1.0
                    || pos.y + size.y > y1 + 1.0)
            {
                problems.push(format!(
                    "{ui_scale} {w}x{h}: a zone at {pos:?} {size:?} leaves the frame {:?}",
                    [x0, y0, x1, y1]
                ));
            }
        }
        let bottom = reflow.preview_square()[3] * scale;
        match frame.draws.iter().find_map(|draw| match draw {
            UiDraw::Text { text, pos, .. } if text == "Total Biomass:" => Some(*pos),
            _ => None,
        }) {
            Some(pos) if pos.y >= bottom => {}
            other => problems.push(format!(
                "{ui_scale} {w}x{h}: Total Biomass at {other:?}, the preview ends at {bottom}"
            )),
        }
    }
    crate::ui::set_ui_scale_settings(true, 1.0, 1.0);
    assert!(
        (scales[3] - scales[1] * 2.0).abs() < 1e-4,
        "the editor kept the frame of the other interface scale: {scales:?}"
    );
    assert!(problems.is_empty(), "{problems:#?}");
}

/// SPEC-047 B1/B2: the refresh button of the save form is drawn over the picture, whole, and its click area is the rectangle it is drawn in.
#[test]
fn saver_form_draws_reset_to_preview_over_the_picture() {
    let native = workspace_path("assets/game/ui_runtime_native.json.gz");
    let Ok(runtime) = RuntimeUi::load_native(&native) else {
        eprintln!("skipping: the native runtime dump is absent");
        return;
    };
    let Ok(Some(mut ui)) = UiAssets::discover() else {
        eprintln!("skipping: UI assets are absent");
        return;
    };
    let _ = crate::load_native_sprite_manifest(&mut ui);
    let picture = std::sync::Arc::new(crate::ui::UiTexture {
        width: 4,
        height: 4,
        rgba: vec![255; 4 * 4 * 4],
    });
    for (ui_scale, w, h) in [
        (1.0_f32, 1920.0_f32, 1080.0_f32),
        (0.75, 1920.0, 1080.0),
        (1.0, 1600.0, 1200.0),
    ] {
        crate::ui::set_ui_scale_settings(true, 1.0, ui_scale);
        let scale = UiFrame::scaler(w, h);
        let form = SaverForm {
            name: "test",
            description: "short",
            focus: 0,
            caret: crate::text_field::Caret::at_end("test"),
            problem: None,
            exists: false,
            picture: Some(std::sync::Arc::clone(&picture)),
            actions: [UiAction::Consume; 4],
            first_hit: 43_300,
            refresh: Some(UiAction::Consume),
        };
        let mut frame = UiFrame::new(scale);
        runtime.emit_saver_form(&mut frame, &form, &ui, w, h, None);
        let pixels_at = frame
            .draws
            .iter()
            .rposition(|draw| matches!(draw, UiDraw::Pixels { .. }))
            .expect("the picture");
        let UiDraw::Pixels { pos, size, .. } = &frame.draws[pixels_at] else {
            unreachable!()
        };
        let picture_rect = (*pos, *size);
        // The button's draws: small squares (26 reference px) drawn after the picture.
        let after: Vec<_> = frame.draws[pixels_at + 1..]
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::NineSlice { pos, size, .. } | UiDraw::Image { pos, size, .. }
                    if (size.x - 26.0 * scale).abs() <= 2.0 * scale
                        && (size.y - 26.0 * scale).abs() <= 2.0 * scale =>
                {
                    Some((*pos, *size))
                }
                _ => None,
            })
            .collect();
        assert!(
            !after.is_empty(),
            "scale {ui_scale} ({w}x{h}): the button is not drawn over the picture"
        );
        for (bpos, bsize) in &after {
            assert!(
                bpos.x >= picture_rect.0.x - 1.0
                    && bpos.y >= picture_rect.0.y - 1.0
                    && bpos.x + bsize.x <= picture_rect.0.x + picture_rect.1.x + 1.0
                    && bpos.y + bsize.y <= picture_rect.0.y + picture_rect.1.y + 1.0,
                "scale {ui_scale} ({w}x{h}): the button is not whole inside the picture's frame"
            );
        }
        // B2: the click area is where the button is drawn.
        let (_, hit_pos, hit_size) = *frame
            .hits
            .iter()
            .find(|hit| hit.0 == 43_304)
            .expect("the refresh hit");
        let (bpos, bsize) = after[0];
        assert!(
            (hit_pos.x - bpos.x).abs() <= 2.0 * scale
                && (hit_pos.y - bpos.y).abs() <= 2.0 * scale
                && (hit_size.x - bsize.x).abs() <= 2.0 * scale,
            "scale {ui_scale} ({w}x{h}): the click area is not the drawn rectangle"
        );
    }
}
