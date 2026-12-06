//! Black-box integration tests exercising `bibites_view`'s public library API.

use bibites_core::math::Vec2;
use bibites_view::app::{App, FrameInput, LoadedWorld};
use bibites_view::render::render_scene;

#[test]
fn starter_world_renders_deterministically_through_library_api() {
    let loaded_a = LoadedWorld::load(None, 12_345, 20, 1).expect("load starter world A");
    let loaded_b = LoadedWorld::load(None, 12_345, 20, 1).expect("load starter world B");

    let mut app_a = App::new(loaded_a, Vec2::new(320.0, 200.0), None);
    let mut app_b = App::new(loaded_b, Vec2::new(320.0, 200.0), None);
    app_a.fit_bibites();
    app_b.fit_bibites();

    let input = FrameInput {
        dt: 1.0 / 30.0,
        ..FrameInput::default()
    };
    for _ in 0..5 {
        app_a.frame_world(&input);
        app_b.frame_world(&input);
    }

    app_a.rebuild_scene();
    app_b.rebuild_scene();

    assert!(!app_a.scene.is_empty());
    assert_eq!(app_a.scene.len(), app_b.scene.len());

    let img_a = render_scene(&app_a.scene, &app_a.camera, 320, 200, 1, &[]);
    let img_b = render_scene(&app_b.scene, &app_b.camera, 320, 200, 1, &[]);
    assert_eq!(img_a.rgba, img_b.rgba);
}

// ---- SPEC-009: real pointer/keyboard sequences through the host's routing ----------------------

mod input {
    use bibites_core::math::Vec2;
    use bibites_view::app::{App, FrameInput};
    use bibites_view::ui::{UiAction, UiAssets, UiFrame};
    use bibites_view::{hud, route_ui_frame};

    pub const W: f32 = 1920.0;
    pub const H: f32 = 1080.0;

    /// One host frame: build the UI the way the window does, route the pointer, then hand the rest to the app.
    pub fn frame(app: &mut App, build: &dyn Fn(&App) -> UiFrame, input: FrameInput) -> FrameInput {
        let ui = build(app);
        let routed = route_ui_frame(app, &ui, input, None, W, H);
        app.handle_input(&routed);
        routed
    }

    /// A press and a release at `at`, as two frames.
    pub fn click(app: &mut App, build: &dyn Fn(&App) -> UiFrame, at: Vec2) {
        for input in [
            FrameInput {
                cursor: at,
                primary_pressed: true,
                primary_down: true,
                ..FrameInput::default()
            },
            FrameInput {
                cursor: at,
                primary_released: true,
                ..FrameInput::default()
            },
        ] {
            frame(app, build, input);
        }
    }

    /// A key tapped over `at` (the key is set by `set`).
    pub fn key(app: &mut App, build: &dyn Fn(&App) -> UiFrame, at: Vec2, set: fn(&mut FrameInput)) {
        let mut input = FrameInput {
            cursor: at,
            ..FrameInput::default()
        };
        set(&mut input);
        frame(app, build, input);
        frame(
            app,
            build,
            FrameInput {
                cursor: at,
                ..FrameInput::default()
            },
        );
    }

    /// The centre of the first control of `ui` whose action satisfies `wanted`.
    pub fn centre_of(ui: &UiFrame, wanted: &dyn Fn(&UiAction) -> bool) -> Option<Vec2> {
        let id = ui
            .actions
            .iter()
            .find(|(_, action)| wanted(action))
            .map(|(id, _)| *id)?;
        let (_, pos, size) = ui.hits.iter().find(|(candidate, _, _)| *candidate == id)?;
        Some(Vec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0))
    }

    pub fn editor_frame(app: &App) -> UiFrame {
        let mut ui = UiFrame::new(1.0);
        hud::draw_extra_panels(&mut ui, app, &UiAssets::empty(), None, W, H, false);
        ui
    }
}

#[test]
fn the_brain_editor_adds_connects_and_deletes_through_real_input() {
    use bibites_brainsort::Archetype;
    use bibites_view::brain_editor::Selected;
    use bibites_view::brain_editor_ui::{BrainAction, Canvas, Picked, pick};
    use bibites_view::template_editor_ui::{EditorAction, Tab};
    use bibites_view::ui::UiAction;
    use input::{click, centre_of, editor_frame, frame, key};

    let loaded = LoadedWorld::load(None, 31, 8, 1).expect("starter world");
    let mut app = App::new(loaded, Vec2::new(input::W, input::H), None);
    let dir = std::env::temp_dir().join(format!("rustibites_spec009_brain_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.storage = bibites_io::storage::StoragePaths::new(dir.clone());
    app.open_editor_from_library(None, false);
    app.bibite_editor.as_mut().expect("editor").view.tab = Tab::Brain;
    let brain = |app: &App| app.bibite_editor.as_ref().expect("editor").brain.clone();
    let canvas = |app: &App| {
        let session = app.bibite_editor.as_ref().expect("editor");
        Canvas::new(
            session.brain.content,
            session.view.brain.zoom,
            session.view.brain.pan,
        )
    };

    // Space over empty canvas opens the add-node panel; a click on an input of the list adds it, selected.
    let empty = Vec2::new(500.0, 450.0);
    let nodes_before = brain(&app).nodes.len();
    key(&mut app, &editor_frame, empty, |i| i.toggle_pause = true);
    assert!(brain(&app).add_mode, "Space opens the add-node panel");
    let item = centre_of(&editor_frame(&app), &|action| {
        matches!(
            action,
            UiAction::Editor(EditorAction::Brain(BrainAction::AddNode(0, _)))
        )
    })
    .expect("the panel lists an input that is not on the canvas");
    click(&mut app, &editor_frame, item);
    let edit = brain(&app);
    assert_eq!(edit.nodes.len(), nodes_before + 1, "the node is added");
    assert!(!edit.add_mode, "the panel closes");
    let Some(Selected::Node(hidden)) = edit.selected else {
        panic!("the new node is selected");
    };

    // Its panel's "add outgoing connection" starts a connection that a click on an output ends.
    let start = centre_of(&editor_frame(&app), &|action| {
        *action == UiAction::Editor(EditorAction::Brain(BrainAction::AddConnection(true)))
    })
    .expect("the node panel has the button");
    click(&mut app, &editor_frame, start);
    assert!(brain(&app).connecting);
    let cv = canvas(&app);
    let (output, at) = brain(&app)
        .nodes
        .iter()
        .filter(|node| node.archetype() == Archetype::Output)
        .map(|node| (node.key, cv.to_screen(node.pos)))
        .find(|(key, at)| {
            cv.contains(*at) && pick(&brain(&app), &cv, *at) == Some(Picked::Node(*key))
        })
        .expect("an output shows");
    click(&mut app, &editor_frame, Vec2::new(at[0], at[1]));
    let edit = brain(&app);
    assert!(!edit.connecting);
    assert_eq!(edit.edges.len(), 1, "the connection is made");
    let edge = edit.edges[0].key;

    // A click on the connection selects it; Delete removes only the connection.
    let (from, to) = {
        let (a, b) = edit.ends_of(edge).expect("ends");
        (cv.to_screen(a.pos), cv.to_screen(b.pos))
    };
    let mid = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
    assert_eq!(pick(&edit, &cv, mid), Some(Picked::Edge(edge)), "its strip");
    click(&mut app, &editor_frame, Vec2::new(mid[0], mid[1]));
    assert_eq!(brain(&app).selected, Some(Selected::Edge(edge)));
    key(&mut app, &editor_frame, empty, |i| i.kill_target = true);
    let edit = brain(&app);
    assert!(edit.edges.is_empty(), "Delete removes the connection");
    assert!(edit.node(hidden).is_some(), "and keeps the nodes");

    // A click on the node selects it; Delete removes it.
    let at = cv.to_screen(edit.node(hidden).expect("node").pos);
    click(&mut app, &editor_frame, Vec2::new(at[0], at[1]));
    assert_eq!(brain(&app).selected, Some(Selected::Node(hidden)));
    key(&mut app, &editor_frame, empty, |i| i.kill_target = true);
    let edit = brain(&app);
    assert!(edit.node(hidden).is_none(), "Delete removes the node");
    assert_eq!(edit.nodes.len(), nodes_before);
    assert!(edit.node(output).is_some(), "the output stays");

    // Escape undoes the newest thing: a selected node is dropped.
    let at = cv.to_screen(edit.node(output).expect("output").pos);
    click(&mut app, &editor_frame, Vec2::new(at[0], at[1]));
    assert_eq!(brain(&app).selected, Some(Selected::Node(output)));
    frame(
        &mut app,
        &editor_frame,
        FrameInput {
            quit: true,
            ..FrameInput::default()
        },
    );
    assert!(brain(&app).selected.is_none(), "Escape drops the selection");
    let _ = std::fs::remove_dir_all(dir);
}
