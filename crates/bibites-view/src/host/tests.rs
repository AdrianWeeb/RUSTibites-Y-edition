use super::*;

#[test]
fn the_menus_are_painted_at_the_windows_own_pixel_size_up_to_a_cap() {
    // The launch size, a maximised / fullscreen window and an odd-shaped one: the window's own.
    assert_eq!(menu_pixels_for(1280.0, 720.0, 1.0), Some((1280, 720)));
    assert_eq!(menu_pixels_for(1920.0, 1080.0, 1.0), Some((1920, 1080)));
    assert_eq!(menu_pixels_for(1000.0, 800.0, 1.0), Some((1000, 800)));
    // A scaled display has more pixels than logical points.
    assert_eq!(menu_pixels_for(1280.0, 720.0, 1.5), Some((1920, 1080)));
    // A 4K window is painted at the cap, keeping its shape.
    assert_eq!(menu_pixels_for(3840.0, 2160.0, 1.0), Some((2560, 1440)));
    assert_eq!(menu_pixels_for(1920.0, 1080.0, 2.0), Some((2560, 1440)));
    let (w, h) = menu_pixels_for(3440.0, 1440.0, 1.0).expect("ultrawide");
    assert!(w <= 2560 && h <= 1440 && (w as f32 / h as f32 - 3440.0 / 1440.0).abs() < 0.01);
    // Minimised: nothing to paint into.
    assert_eq!(menu_pixels_for(0.0, 0.0, 1.0), None);
    assert_eq!(menu_pixels_for(120.0, 60.0, 1.0), None);
}

#[test]
fn the_startup_line_and_the_switch_line_tell_how_the_ticks_run() {
    use bibites_core::pool_tuner::{Arm, PoolSwitch};
    let mut loaded = LoadedWorld::load(None, 12_345, 4, 1).expect("fallback world");
    assert!(threads_line(&loaded.world).contains("serial tick"));
    loaded.world.set_threads(4);
    let line = threads_line(&loaded.world);
    assert!(
        line.starts_with("threads: 4 workers") && line.contains("times its own ticks"),
        "{line}"
    );
    loaded
        .world
        .set_parallel_gates(bibites_core::sim::ParallelGates::ALWAYS);
    assert!(threads_line(&loaded.world).contains("RUSTIBITES_GATES=always"));
    let switch = PoolSwitch {
        from: Arm::Inline,
        to: Arm::Pooled(1),
        tick: 4_000,
        size: 1_500,
        from_ns: 1_300_000.0,
        to_ns: 1_100_000.0,
    };
    assert_eq!(
        pool_switch_line(&switch),
        "pool: ticks now run on the pool (level 1) (it was inline; tick 4000, world size 1500: 1.10 ms a tick now, 1.30 ms before)"
    );
    let back = PoolSwitch {
        from: Arm::Pooled(1),
        to: Arm::Inline,
        ..switch
    };
    assert!(
        pool_switch_line(&back)
            .starts_with("pool: ticks now run inline (it was on the pool (level 1);")
    );
    // A world with nothing to report logs nothing, and the counter stays.
    let mut logged = 0;
    log_pool_switches(&mut loaded.world, &mut logged);
    assert_eq!(logged, 0);
}

#[test]
fn the_build_line_names_the_profile_warns_on_debug_and_tells_the_tick_mode() {
    let debug = build_line(true, true, false);
    assert!(
        debug.contains("DEBUG") && debug.contains("WARNING"),
        "{debug}"
    );
    assert!(debug.contains("--release") && debug.contains("overlapped with drawing"));
    let fast = build_line(false, false, false);
    assert!(
        fast.starts_with("build: optimised") && !fast.contains("WARNING"),
        "{fast}"
    );
    assert!(fast.contains("window's thread"));
    assert!(build_line(false, true, true).contains("simulation thread"));
    // What this very binary says is what it was built as.
    assert_eq!(
        build_line(cfg!(debug_assertions), false, false).contains("DEBUG"),
        cfg!(debug_assertions)
    );
}

#[test]
fn ui_first_click_routes_to_hud_action_and_suppresses_simulation() {
    use bibites_core::math::Vec2 as CoreVec2;
    let loaded = LoadedWorld::load(None, 12_345, 4, 1).expect("fallback world");
    let mut app = App::new(loaded, CoreVec2::new(640.0, 360.0), None);
    let mut frame = ui::UiFrame::new(1.0);
    frame.hit(
        7,
        CoreVec2::new(0.0, 0.0),
        CoreVec2::new(100.0, 40.0),
        ui::UiAction::TogglePause,
    );
    let press = FrameInput {
        cursor: CoreVec2::new(20.0, 20.0),
        primary_pressed: true,
        ..FrameInput::default()
    };
    let routed = route_ui_frame(&mut app, &frame, press, None, 1280.0, 720.0);
    assert!(!routed.primary_pressed);
    let release = FrameInput {
        cursor: CoreVec2::new(20.0, 20.0),
        primary_released: true,
        ..FrameInput::default()
    };
    let routed = route_ui_frame(&mut app, &frame, release, None, 1280.0, 720.0);
    assert!(!routed.primary_released);
    assert!(app.paused, "UI pause action was not applied");
}

#[test]
fn the_bibite_editor_works_through_the_windows_pointer_routing() {
    use bibites_core::math::Vec2 as CoreVec2;
    let loaded = LoadedWorld::load(None, 31, 8, 1).expect("starter world");
    let mut app = App::new(loaded, CoreVec2::new(1920.0, 1080.0), None);
    let dir = std::env::temp_dir().join(format!("rustibites_editor_route_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.storage = bibites_io::storage::StoragePaths::new(dir.clone());
    app.select_first();
    app.open_template_editor_for_selection();
    let build = |app: &App| {
        let mut frame = ui::UiFrame::new(1.0);
        hud::draw_extra_panels(
            &mut frame,
            app,
            &ui::UiAssets::empty(),
            None,
            1920.0,
            1080.0,
            false,
        );
        frame
    };
    let centre_of = |frame: &ui::UiFrame, action: ui::UiAction| -> CoreVec2 {
        let id = frame
            .actions
            .iter()
            .find(|(_, candidate)| *candidate == action)
            .map(|(id, _)| *id)
            .expect("the control is drawn");
        let (_, pos, size) = frame
            .hits
            .iter()
            .find(|(candidate, _, _)| *candidate == id)
            .expect("its hit area");
        CoreVec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0)
    };
    let route = |app: &mut App, input: FrameInput| {
        let frame = build(app);
        route_ui_frame(app, &frame, input, None, 1920.0, 1080.0)
    };
    let diet = bibites_core::genome::GENE_DEFS
        .iter()
        .position(|def| def.name == "Diet")
        .expect("the Diet gene") as u8;
    let gene =
        |app: &App| app.bibite_editor.as_ref().expect("open").model.genes()[usize::from(diet)];
    // The slider's knob is pressed and dragged: the press does not reach the world, the value follows the cursor while the
    // button is held and stays where it was let go.
    let slide = ui::UiAction::Editor(template_editor_ui::EditorAction::GeneSlide(diet, 856, 1236));
    let knob = centre_of(&build(&app), slide);
    let routed = route(
        &mut app,
        FrameInput {
            cursor: knob,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(!routed.primary_pressed && app.editor_gene_dragging());
    let routed = route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(856.0 + 380.0 * 0.6, knob.y),
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(
        !routed.primary_down,
        "the held slider keeps the pointer from the world"
    );
    assert!((gene(&app) - 0.6).abs() < 1e-3, "{}", gene(&app));
    route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(856.0 + 380.0 * 0.6, knob.y),
            primary_released: true,
            ..FrameInput::default()
        },
    );
    assert!(!app.editor_gene_dragging());
    assert!((gene(&app) - 0.6).abs() < 1e-3);
    // A click on the row's reset button goes back to the default.
    let reset = centre_of(
        &build(&app),
        ui::UiAction::Editor(template_editor_ui::EditorAction::GeneReset(diet)),
    );
    for input in [
        FrameInput {
            cursor: reset,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
        FrameInput {
            cursor: reset,
            primary_released: true,
            ..FrameInput::default()
        },
    ] {
        route(&mut app, input);
    }
    assert_eq!(
        gene(&app),
        bibites_core::genome::GENE_DEFS[usize::from(diet)].default
    );
    // The wheel scrolls the list a row a notch and does not zoom the camera.
    let zoom = app.camera.zoom;
    let routed = route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(600.0, 500.0),
            wheel: -1.0,
            ..FrameInput::default()
        },
    );
    assert_eq!(routed.wheel, 0.0);
    assert_eq!(app.bibite_editor.as_ref().unwrap().view.scroll_rows, 1);
    assert_eq!(app.camera.zoom, zoom);
    // The close button closes it.
    let back = centre_of(
        &build(&app),
        ui::UiAction::Editor(template_editor_ui::EditorAction::Back),
    );
    for input in [
        FrameInput {
            cursor: back,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
        FrameInput {
            cursor: back,
            primary_released: true,
            ..FrameInput::default()
        },
    ] {
        route(&mut app, input);
    }
    assert!(app.bibite_editor.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_brain_tab_works_through_the_windows_pointer_routing() {
    use bibites_core::math::Vec2 as CoreVec2;
    use brain_editor_ui::{BrainAction, Canvas, Picked, Slider};
    let loaded = LoadedWorld::load(None, 31, 8, 1).expect("starter world");
    let mut app = App::new(loaded, CoreVec2::new(1920.0, 1080.0), None);
    let dir = std::env::temp_dir().join(format!("rustibites_brain_route_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.storage = bibites_io::storage::StoragePaths::new(dir.clone());
    app.select_first();
    app.open_template_editor_for_selection();
    app.bibite_editor.as_mut().expect("open").view.tab = template_editor_ui::Tab::Brain;
    let build = |app: &App| {
        let mut frame = ui::UiFrame::new(1.0);
        hud::draw_extra_panels(
            &mut frame,
            app,
            &ui::UiAssets::empty(),
            None,
            1920.0,
            1080.0,
            false,
        );
        frame
    };
    let route = |app: &mut App, input: FrameInput| {
        let frame = build(app);
        route_ui_frame(app, &frame, input, None, 1920.0, 1080.0)
    };
    let brain = |app: &App| app.bibite_editor.as_ref().expect("open").brain.clone();
    let view = |app: &App| app.bibite_editor.as_ref().expect("open").view.brain.clone();
    // The wheel zooms the canvas about the cursor and does not zoom the camera.
    let camera_zoom = app.camera.zoom;
    let routed = route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(600.0, 600.0),
            wheel: 1.0,
            ..FrameInput::default()
        },
    );
    assert_eq!(routed.wheel, 0.0);
    assert!((view(&app).zoom - 1.1).abs() < 1e-5);
    assert_eq!(app.camera.zoom, camera_zoom);
    // A node on the screen that nothing covers: pressed and let go it is selected, and its panel opens.
    let canvas = Canvas::new(brain(&app).content, view(&app).zoom, view(&app).pan);
    let (key, at) = brain(&app)
        .nodes
        .iter()
        .filter_map(|node| {
            let at = canvas.to_screen(node.pos);
            (canvas.contains(at)
                && brain_editor_ui::pick(&brain(&app), &canvas, at) == Some(Picked::Node(node.key)))
            .then_some((node.key, at))
        })
        .next()
        .expect("a node shows");
    let point = CoreVec2::new(at[0], at[1]);
    for input in [
        FrameInput {
            cursor: point,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
        FrameInput {
            cursor: point,
            primary_released: true,
            ..FrameInput::default()
        },
    ] {
        let routed = route(&mut app, input);
        assert!(!routed.primary_pressed && !routed.primary_released);
    }
    assert_eq!(
        brain(&app).selected,
        Some(brain_editor::Selected::Node(key))
    );
    // The panel's slider is pressed and dragged: its value follows the cursor.
    let frame = build(&app);
    let (slider, x0, x1, centre) =
        frame
            .actions
            .iter()
            .find_map(|(id, action)| match action {
                ui::UiAction::Editor(template_editor_ui::EditorAction::Brain(
                    BrainAction::Slide(slider, x0, x1),
                )) => {
                    let (_, pos, size) = frame.hits.iter().find(|hit| hit.0 == *id)?;
                    Some((
                        *slider,
                        *x0,
                        *x1,
                        CoreVec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0),
                    ))
                }
                _ => None,
            })
            .expect("the open node has a slider");
    route(
        &mut app,
        FrameInput {
            cursor: centre,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.editor_brain_dragging(), Some(false));
    let target = f32::from(x0) + (f32::from(x1) - f32::from(x0)) * 0.75;
    let routed = route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(target, centre.y),
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(
        !routed.primary_down,
        "the held slider keeps the pointer from the world"
    );
    let node = brain(&app).node(key).expect("node").clone();
    let (low, high, _) = brain_editor_ui::slider_range(slider, Some(&node));
    let expected = low + (high - low) * 0.75;
    let value = match slider {
        Slider::Bias => node.bias,
        Slider::Act => node.value,
        Slider::Weight => unreachable!("a node's panel"),
    };
    assert!(
        (value - expected).abs() < 0.05 * (high - low).max(1.0),
        "{value} vs {expected}"
    );
    route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(target, centre.y),
            primary_released: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.editor_brain_dragging(), None);
    // The right button pans the canvas and never the world's camera behind it.
    let canvas = Canvas::new(brain(&app).content, view(&app).zoom, view(&app).pan);
    let start = CoreVec2::new(canvas.viewport[0] + 8.0, canvas.viewport[1] + 8.0);
    let before = view(&app).pan;
    let camera_centre = app.camera.center;
    let routed = route(
        &mut app,
        FrameInput {
            cursor: start,
            secondary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(
        !routed.secondary_down,
        "the camera does not pan under the editor"
    );
    for step in [20.0, 60.0] {
        route(
            &mut app,
            FrameInput {
                cursor: CoreVec2::new(start.x + step, start.y + step / 2.0),
                secondary_down: true,
                ..FrameInput::default()
            },
        );
    }
    route(&mut app, FrameInput::default());
    assert_ne!(view(&app).pan, before, "the canvas moved");
    assert_eq!(app.camera.center, camera_centre);
    assert!(
        brain(&app).selected.is_none(),
        "moving the content takes the selection away"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_brain_tabs_panels_edit_through_the_windows_pointer_routing() {
    use bibites_core::brain::NodeType;
    use bibites_core::math::Vec2 as CoreVec2;
    use brain_editor_ui::{BrainAction, Canvas};
    let loaded = LoadedWorld::load(None, 31, 8, 1).expect("starter world");
    let mut app = App::new(loaded, CoreVec2::new(1920.0, 1080.0), None);
    let dir = std::env::temp_dir().join(format!("rustibites_brain_panels_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.storage = bibites_io::storage::StoragePaths::new(dir.clone());
    app.open_editor_from_library(None, false);
    app.bibite_editor.as_mut().expect("open").view.tab = template_editor_ui::Tab::Brain;
    let build = |app: &App| {
        let mut frame = ui::UiFrame::new(1.0);
        hud::draw_extra_panels(
            &mut frame,
            app,
            &ui::UiAssets::empty(),
            None,
            1920.0,
            1080.0,
            false,
        );
        if let Some(open) = app.dropdown_open.as_ref() {
            dropdown::emit(
                &mut frame,
                &ui::UiAssets::empty(),
                None,
                open,
                CoreVec2::new(1920.0, 1080.0),
                app.cursor,
            );
        }
        frame
    };
    let centre_of = |frame: &ui::UiFrame, wanted: &dyn Fn(&ui::UiAction) -> bool| -> CoreVec2 {
        let id = frame
            .actions
            .iter()
            .find(|(_, action)| wanted(action))
            .map(|(id, _)| *id)
            .expect("the control is drawn");
        let (_, pos, size) = frame
            .hits
            .iter()
            .find(|(candidate, _, _)| *candidate == id)
            .expect("its hit area");
        CoreVec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0)
    };
    let click = |app: &mut App, at: CoreVec2| {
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
            let frame = build(app);
            let routed = route_ui_frame(app, &frame, input, None, 1920.0, 1080.0);
            app.handle_input(&routed);
        }
    };
    let brain = |app: &App| app.bibite_editor.as_ref().expect("open").brain.clone();
    // A hidden sigmoid node on the canvas, selected, with its panel open.
    let canvas = {
        let session = app.bibite_editor.as_ref().expect("open");
        Canvas::new(session.brain.content, 1.0, [0.0, 0.0])
    };
    let place = canvas.to_place([500.0, 450.0]);
    {
        let session = app.bibite_editor.as_mut().expect("open");
        session.brain.request_add_node(place);
        session.brain.add_node(
            NodeType::Sigmoid as usize,
            bibites_brainsort::Archetype::Hidden,
        );
        session.view.brain.panel_at = brain_editor_ui::to_editor_space([500.0, 450.0]);
    }
    let Some(brain_editor::Selected::Node(key)) = brain(&app).selected else {
        panic!("the node is selected");
    };
    // The Activation Function dropdown opens its list under the control and a pick changes the node's function.
    let open = centre_of(&build(&app), &|action| {
        *action == ui::UiAction::DropdownOpen(ui::DropdownTarget::NodeFunction)
    });
    click(&mut app, open);
    assert!(app.dropdown_open.is_some(), "the list is open");
    let tanh = brain_editor_ui::FUNCTION_CHOICES
        .iter()
        .position(|(kind, _)| *kind == NodeType::TanH)
        .expect("TanH is a choice") as u16;
    let row = centre_of(&build(&app), &|action| {
        *action == ui::UiAction::DropdownPick(tanh)
    });
    click(&mut app, row);
    assert!(app.dropdown_open.is_none());
    assert_eq!(brain(&app).node(key).expect("node").kind, NodeType::TanH);
    // The bias' value text opens its edit field; a typed number and Enter set the bias.
    let value = centre_of(&build(&app), &|action| {
        *action == ui::UiAction::DynEditValue(dyn_panel::FieldRef::BrainBias)
    });
    click(&mut app, value);
    assert!(app.value_edit.is_some(), "the edit field is open");
    app.typed = "2.5".to_owned();
    app.handle_input(&FrameInput::default());
    app.handle_input(&FrameInput {
        enter: true,
        ..FrameInput::default()
    });
    assert!(app.value_edit.is_none());
    assert_eq!(brain(&app).node(key).expect("node").bias, 2.5);
    // The panel's "add outgoing connection" button starts a connection that an output node's click ends.
    let out = centre_of(&build(&app), &|action| {
        *action
            == ui::UiAction::Editor(template_editor_ui::EditorAction::Brain(
                BrainAction::AddConnection(true),
            ))
    });
    click(&mut app, out);
    assert!(brain(&app).connecting, "the connection waits for its end");
    let target = brain(&app)
        .nodes
        .iter()
        .find(|node| node.archetype() == bibites_brainsort::Archetype::Output)
        .map(|node| (node.key, canvas.to_screen(node.pos)))
        .expect("an output");
    // The new template's outputs are in the middle of the canvas, on the screen.
    assert!(canvas.contains(target.1), "the output shows");
    click(&mut app, CoreVec2::new(target.1[0], target.1[1]));
    let edit = brain(&app);
    assert!(!edit.connecting);
    assert_eq!(edit.edges.len(), 1, "the connection is made");
    assert!(edit.selected.is_none(), "and not selected");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_gene_analysis_page_works_through_the_windows_pointer_routing() {
    use bibites_core::math::Vec2 as CoreVec2;
    let loaded = LoadedWorld::load(None, 31, 8, 1).expect("starter world");
    let mut app = App::new(loaded, CoreVec2::new(1920.0, 1080.0), None);
    for hour in 1..=3 {
        let genes = vec![bibites_core::genome::Genome::defaults().genes; 5 * hour];
        app.world
            .data_logger
            .genes
            .push(bibites_core::genes_log::GenesBuckets::from_genes(&genes));
    }
    app.apply_ui_actions(&[ui::UiAction::OpenPanel(ui::PanelKind::Graphs)]);
    let build = |app: &App| {
        let mut frame = ui::UiFrame::new(1.0);
        hud::draw_extra_panels(
            &mut frame,
            app,
            &ui::UiAssets::empty(),
            None,
            1920.0,
            1080.0,
            false,
        );
        // The open list is drawn over everything by the window's frame builder.
        if let Some(open) = app.dropdown_open.as_ref() {
            dropdown::emit(
                &mut frame,
                &ui::UiAssets::empty(),
                None,
                open,
                CoreVec2::new(1920.0, 1080.0),
                app.cursor,
            );
        }
        frame
    };
    let centre_of = |frame: &ui::UiFrame, action: ui::UiAction| -> CoreVec2 {
        let id = frame
            .actions
            .iter()
            .find(|(_, candidate)| *candidate == action)
            .map(|(id, _)| *id)
            .expect("the control is drawn");
        let (_, pos, size) = frame
            .hits
            .iter()
            .find(|(candidate, _, _)| *candidate == id)
            .expect("its hit area");
        CoreVec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0)
    };
    let route = |app: &mut App, input: FrameInput| {
        let frame = build(app);
        route_ui_frame(app, &frame, input, None, 1920.0, 1080.0)
    };
    let click = |app: &mut App, at: CoreVec2| {
        route(
            app,
            FrameInput {
                cursor: at,
                primary_pressed: true,
                primary_down: true,
                ..FrameInput::default()
            },
        );
        route(
            app,
            FrameInput {
                cursor: at,
                primary_released: true,
                ..FrameInput::default()
            },
        );
    };
    // "Go To Gene Analysis" opens the page.
    let to_genes = centre_of(&build(&app), ui::UiAction::GraphsPage(true));
    click(&mut app, to_genes);
    assert!(app.graphs_genes);
    // The gene box opens its list; a row picks a gene.
    let gene_box = centre_of(
        &build(&app),
        ui::UiAction::DropdownOpen(ui::DropdownTarget::GraphsGene),
    );
    click(&mut app, gene_box);
    assert!(app.dropdown_open.is_some());
    let row = centre_of(&build(&app), ui::UiAction::DropdownPick(4));
    app.cursor = row;
    click(&mut app, row);
    assert!(app.dropdown_open.is_none());
    assert_eq!(app.graphs_gene, 4);
    // The slider's handle (at "Now", the right end) is pressed and dragged left: the press does not reach the world, the drag
    // goes back in time while it is held and the value stays where it was let go.
    let handle = centre_of(&build(&app), ui::UiAction::GenesTimeSlideHandle(250, 1670));
    let routed = route(
        &mut app,
        FrameInput {
            cursor: handle,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(!routed.primary_pressed && app.graphs_gene_drag.is_some());
    let routed = route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(250.0, handle.y),
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(
        !routed.primary_down,
        "the held slider keeps the pointer from the world"
    );
    assert_eq!(app.graphs_gene_time_value(), 2);
    route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(250.0, handle.y),
            primary_released: true,
            ..FrameInput::default()
        },
    );
    assert!(app.graphs_gene_drag.is_none());
    assert_eq!(app.graphs_gene_time_value(), 2);
    // A press on the track jumps there.
    let track_right = CoreVec2::new(1600.0, handle.y);
    click(&mut app, track_right);
    assert_eq!(app.graphs_gene_time_value(), -1);
    // And "Go To Data Graphs" is the way back.
    let back = centre_of(&build(&app), ui::UiAction::GraphsPage(false));
    click(&mut app, back);
    assert!(!app.graphs_genes);
}

#[test]
fn the_wheel_is_the_cameras_where_the_information_panel_was_while_the_hud_is_hidden() {
    use bibites_core::math::Vec2 as CoreVec2;
    let loaded = LoadedWorld::load(None, 43, 10, 1).expect("starter world");
    let mut app = App::new(loaded, CoreVec2::new(1920.0, 1080.0), None);
    // One species and a tag of their own for every bibite, as the panel's own test does.
    let ids: Vec<_> = app.world.bibites.iter().map(|(id, _)| id).collect();
    let (genome, brain) = {
        let (_, record) = app.world.bibites.iter().next().expect("a bibite");
        (record.genome.clone(), record.brain.clone())
    };
    let species = app
        .world
        .species
        .add_template_species("Zzone zzspecies", "", &genome, &brain);
    for (index, id) in ids.iter().enumerate() {
        let record = app.world.bibites.get_mut(*id).expect("record");
        record.meta.species = Some(species);
        record.meta.species_tag = Some(format!("tag {index}"));
    }
    app.apply_ui_actions(&[ui::UiAction::OpenPanel(ui::PanelKind::Information)]);
    let mut frame = ui::UiFrame::new(1.0);
    hud::draw_extra_panels(
        &mut frame,
        &app,
        &ui::UiAssets::empty(),
        None,
        1920.0,
        1080.0,
        false,
    );
    let list = {
        let id = frame
            .actions
            .iter()
            .find(|(_, action)| {
                *action == ui::UiAction::Invoke(ui::ControlCommand::InformationSelectTag(1))
            })
            .map(|(id, _)| *id)
            .expect("a tag row is drawn");
        let (_, pos, size) = frame
            .hits
            .iter()
            .find(|hit| hit.0 == id)
            .expect("its hit area");
        CoreVec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0)
    };
    let wheel_at = |app: &mut App, frame: &ui::UiFrame| {
        let input = FrameInput {
            cursor: list,
            wheel: -1.0,
            ..FrameInput::default()
        };
        route_ui_frame(app, frame, input, None, 1920.0, 1080.0).wheel
    };
    assert_eq!(
        wheel_at(&mut app, &frame),
        0.0,
        "over the list the wheel scrolls it"
    );
    // H hides the whole HUD: the window's frame is empty, nothing of the panel is there, and the camera zooms over the place where its list was.
    app.show_hud = false;
    assert_eq!(wheel_at(&mut app, &ui::UiFrame::new(1.0)), -1.0);
}

#[test]
fn the_menu_behind_an_in_game_panel_lives_while_the_panel_is_on_the_stack() {
    use bibites_core::math::Vec2 as CoreVec2;
    let loaded = LoadedWorld::load(None, 51, 4, 1).expect("starter world");
    let mut app = App::new(loaded, CoreVec2::new(1920.0, 1080.0), None);
    assert!(!overlay_panel_open(&app));
    for panel in OVERLAY_PANELS {
        assert!(
            overlay_view_of(Some(panel)).is_some(),
            "{panel:?} replays a title-menu screen"
        );
        app.panels.open(panel);
        assert!(overlay_panel_open(&app), "{panel:?}");
        assert!(overlay_view_of(app.panels.top()).is_some());
        // Under another panel (the Bibite Editor opens over the Library) it is still on the stack, and its menu is kept.
        app.panels.open(ui::PanelKind::BibiteEditor);
        assert!(overlay_panel_open(&app), "{panel:?} under another panel");
        assert!(overlay_view_of(app.panels.top()).is_none());
        app.panels.close(ui::PanelKind::BibiteEditor);
        // Escape closes it: no panel of the kind is left, and the menu that served it goes.
        assert_eq!(app.panels.pop_escape(), Some(panel));
        assert!(!overlay_panel_open(&app), "{panel:?} closed");
    }
}

#[test]
fn the_information_panel_takes_the_wheel_the_scroll_bar_and_ctrl_clicks() {
    use bibites_core::math::Vec2 as CoreVec2;
    let loaded = LoadedWorld::load(None, 41, 10, 1).expect("starter world");
    let mut app = App::new(loaded, CoreVec2::new(1920.0, 1080.0), None);
    // One species and a tag of their own for every bibite: ten tags and the untagged ones.
    let ids: Vec<_> = app.world.bibites.iter().map(|(id, _)| id).collect();
    let (genome, brain) = {
        let (_, record) = app.world.bibites.iter().next().expect("a bibite");
        (record.genome.clone(), record.brain.clone())
    };
    let species = app
        .world
        .species
        .add_template_species("Zzone zzspecies", "", &genome, &brain);
    for (index, id) in ids.iter().enumerate() {
        let record = app.world.bibites.get_mut(*id).expect("record");
        record.meta.species = Some(species);
        record.meta.species_tag = Some(format!("tag {index}"));
    }
    app.apply_ui_actions(&[ui::UiAction::OpenPanel(ui::PanelKind::Information)]);
    let build = |app: &App| {
        let mut frame = ui::UiFrame::new(1.0);
        hud::draw_extra_panels(
            &mut frame,
            app,
            &ui::UiAssets::empty(),
            None,
            1920.0,
            1080.0,
            false,
        );
        frame
    };
    let centre_of = |frame: &ui::UiFrame, action: ui::UiAction| -> CoreVec2 {
        let id = frame
            .actions
            .iter()
            .find(|(_, candidate)| *candidate == action)
            .map(|(id, _)| *id)
            .expect("the control is drawn");
        let (_, pos, size) = frame
            .hits
            .iter()
            .find(|(candidate, _, _)| *candidate == id)
            .expect("its hit area");
        CoreVec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0)
    };
    let route = |app: &mut App, input: FrameInput| {
        let frame = build(app);
        route_ui_frame(app, &frame, input, None, 1920.0, 1080.0)
    };

    // The wheel over the tags list scrolls it, and the camera does not zoom.
    let frame = build(&app);
    let row = centre_of(
        &frame,
        ui::UiAction::Invoke(ui::ControlCommand::InformationSelectTag(1)),
    );
    let routed = route(
        &mut app,
        FrameInput {
            cursor: row,
            wheel: -1.0,
            ..FrameInput::default()
        },
    );
    assert_eq!(routed.wheel, 0.0);
    assert!(
        (app.information.scroll() - 35.0).abs() < 1e-3,
        "{}",
        app.information.scroll()
    );
    // Over the world it is the camera's.
    let routed = route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(300.0, 500.0),
            wheel: 1.0,
            ..FrameInput::default()
        },
    );
    assert_eq!(routed.wheel, 1.0);

    // The handle follows the cursor while it is held, and nothing under it is pressed.
    let frame = build(&app);
    let handle = centre_of(&frame, ui::UiAction::InformationScroll(true));
    let routed = route(
        &mut app,
        FrameInput {
            cursor: handle,
            primary_pressed: true,
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(app.information.bar_dragging());
    assert!(!routed.primary_pressed && !routed.primary_down);
    let before = app.information.scroll();
    route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(handle.x, handle.y + 30.0),
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(app.information.scroll() > before, "the handle moved down");
    route(
        &mut app,
        FrameInput {
            cursor: CoreVec2::new(handle.x, handle.y + 30.0),
            primary_released: true,
            ..FrameInput::default()
        },
    );
    assert!(!app.information.bar_dragging());

    // Ctrl held on a species row: the pick repeats once its target is gone.
    let frame = build(&app);
    let row = centre_of(
        &frame,
        ui::UiAction::Invoke(ui::ControlCommand::InformationSelectSpecies(0)),
    );
    for (pressed, released) in [(true, false), (false, true)] {
        route(
            &mut app,
            FrameInput {
                cursor: row,
                primary_pressed: pressed,
                primary_down: pressed,
                primary_released: released,
                ctrl_down: true,
                ..FrameInput::default()
            },
        );
    }
    assert!(
        app.selected.is_some(),
        "a member of the species is selected"
    );
    assert_eq!(app.reselect, Some(app::Reselect::Species(species)));
}

#[test]
fn gpu_hue_shader_flag_is_on_by_default_and_can_be_switched_off() {
    // Without the material the window recolours the sprites on the processor (it once multiplied the blue art with the colour: "the basic bibite looks blue").
    let default = parse_args(std::iter::empty()).expect("default args");
    assert!(default.gpu_hue_shader);
    let flagged = parse_args(["--gpu-hue-shader".to_owned()].into_iter()).expect("flagged args");
    assert!(flagged.gpu_hue_shader);
    let off = parse_args(["--no-gpu-hue-shader".to_owned()].into_iter()).expect("off args");
    assert!(!off.gpu_hue_shader);
}

#[test]
fn screenshot_hash_is_unchanged_by_gpu_hue_flag() {
    // `--gpu-hue-shader` is a window-only material; screenshots must always
    // use the deterministic software rasteriser. Render the same fallback
    // world twice (flag off/on) and require byte-identical PNGs.
    let dir = std::env::temp_dir().join(format!("rustibites-gpu-hue-flag-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let mut hashes = Vec::new();
    for (enabled, name) in [(false, "off.png"), (true, "on.png")] {
        let mut args = Args {
            no_assets: true,
            simple_hud: true,
            gpu_hue_shader: enabled,
            width: 160,
            height: 120,
            frames: 0,
            bibites: 4,
            seed: 12_345,
            threads: 1,
            ..Args::default()
        };
        let path = dir.join(name);
        args.screenshot = Some(path.clone());
        let loaded =
            LoadedWorld::load(args.input.as_deref(), args.seed, args.bibites, args.threads)
                .expect("load fallback world");
        let assets = load_assets(&args);
        let themed = load_themed_ui(&args);
        run_screenshot(loaded, None, &args, &path, assets, themed).expect("screenshot");
        sprites::set_procedural_size(preview::ProceduralSize::Both);
        let bytes = std::fs::read(&path).expect("read screenshot");
        hashes.push(bytes);
    }
    assert_eq!(hashes[0], hashes[1], "GPU flag changed screenshot bytes");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ui_session_args_parse_repeatable_and_comma_lists() {
    let args = parse_args(
        [
            "--ui-session",
            "workshop_panel,challenge_selector",
            "--ui-session",
            "lineage_species_info",
            "--ui-session-list",
            "--ui-only",
        ]
        .into_iter()
        .map(str::to_owned),
    )
    .expect("parse");
    assert_eq!(
        args.ui_session,
        vec![
            "workshop_panel".to_owned(),
            "challenge_selector".to_owned(),
            "lineage_species_info".to_owned()
        ]
    );
    assert!(args.ui_session_list);
    assert!(args.ui_only);
}

#[test]
fn ui_only_session_render_is_transparent_and_1920x1080() {
    let Ok(Some(ui)) = ui::UiAssets::discover() else {
        return; // extracted game assets are local-only
    };
    let Ok(Some(runtime)) = ui_runtime::RuntimeUi::discover() else {
        return;
    };
    let names = runtime.session_names();
    let Some(name) = names
        .iter()
        .find(|name| name.contains("workshop_panel"))
        .or_else(|| names.first())
    else {
        return;
    };
    let path = std::env::temp_dir().join(format!(
        "rustibites-ui-session-{}-{name}.png",
        std::process::id()
    ));
    let args = Args {
        ui_session: vec![name.clone()],
        ui_only: true,
        screenshot: Some(path.clone()),
        ..Args::default()
    };
    let _ = ui;
    run_ui_sessions(&args).expect("ui session render");
    let image = load_reference(&path).expect("load render");
    assert_eq!((image.width, image.height), (1920, 1080));
    let alpha = |x: u32, y: u32| image.rgba[((y * image.width + x) * 4 + 3) as usize];
    assert_eq!(alpha(0, 0), 0, "corner should be transparent for UI-only");
    assert_eq!(
        alpha(1919, 1079),
        0,
        "corner should be transparent for UI-only"
    );
    assert!(
        image.rgba.chunks_exact(4).any(|pixel| pixel[3] > 0),
        "overlay has no visible UI"
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn full_screen_backdrop_detection() {
    use ui::UiDraw;
    let backdrop = UiDraw::Rect {
        pos: Vec2::ZERO,
        size: Vec2::new(1920.0, 1080.0),
        color: [0, 0, 0, 255],
    };
    assert!(is_full_screen_ui_draw(&backdrop, 1920.0, 1080.0));
    let panel = UiDraw::Rect {
        pos: Vec2::ZERO,
        size: Vec2::new(800.0, 600.0),
        color: [0, 0, 0, 255],
    };
    assert!(!is_full_screen_ui_draw(&panel, 1920.0, 1080.0));
}

#[test]
fn native_menu_hit_rects_and_deterministic_hash() {
    let mut image = render::Image {
        width: 2,
        height: 1,
        rgba: vec![1, 2, 3, 4, 5, 6, 7, 8],
    };
    assert_eq!(menu_image_hash(&image), menu_image_hash(&image));
    image.rgba[0] = 9;
    assert_ne!(
        menu_image_hash(&image),
        menu_image_hash(&render::Image {
            width: 2,
            height: 1,
            rgba: vec![1, 2, 3, 4, 5, 6, 7, 8],
        })
    );
    let Ok(mut runtime) = ui_runtime::RuntimeUi::load_native(Path::new(NATIVE_ATLAS)) else {
        return; // native dump is local-only
    };
    runtime.adopt_native_fixed_sessions();
    let rows = runtime.menu_button_rects(1920.0, 1080.0);
    assert_eq!(rows.len(), 9, "native title rows");
    let (pos, size) = rows[1];
    assert!(
        pos.x > 1200.0,
        "native title panel is right-aligned: {pos:?}"
    );
    let point = Vec2::new(pos.x + size.x * 0.5, pos.y + size.y * 0.5);
    let hit = rows.iter().position(|(pos, size)| {
        point.x >= pos.x && point.y >= pos.y && point.x < pos.x + size.x && point.y < pos.y + size.y
    });
    assert_eq!(hit, Some(1));
}

#[test]
fn a_slider_held_when_the_button_is_let_go_outside_the_window_is_released_on_the_next_press() {
    // SPEC-012 test 3: macroquad never reports a release outside the window, so the button still counts as held. The press that
    // comes back lets the slider go (without moving it) and then runs as an ordinary press.
    use super::button_guard::ButtonGuard;
    use bibites_core::math::Vec2 as CoreVec2;
    let loaded = LoadedWorld::load(None, 12_345, 4, 1).expect("fallback world");
    let mut app = App::new(loaded, CoreVec2::new(1920.0, 1080.0), None);
    let mut frame = ui::UiFrame::new(1.0);
    frame.hit(
        7,
        CoreVec2::new(100.0, 0.0),
        CoreVec2::new(500.0, 40.0),
        ui::UiAction::SpeedSlide(100, 500),
    );
    frame.hit(
        8,
        CoreVec2::new(600.0, 0.0),
        CoreVec2::new(700.0, 40.0),
        ui::UiAction::TogglePause,
    );
    let mut guard = ButtonGuard::default();
    let mut step = |app: &mut App, x: f32, pressed: bool, down: bool, released: bool| {
        let input = guard.filter(FrameInput {
            cursor: CoreVec2::new(x, 20.0),
            primary_pressed: pressed,
            primary_down: down,
            primary_released: released,
            ..FrameInput::default()
        });
        route_ui_frame(app, &frame, input, None, 1920.0, 1080.0)
    };
    step(&mut app, 300.0, true, true, false);
    assert!(app.speed_drag.is_some(), "the press holds the slider");
    step(&mut app, 400.0, false, true, false);
    assert!(
        app.speed_drag.is_some(),
        "still held while the button is down"
    );
    // The button is let go outside the window: no release arrives. The pointer comes back and presses the pause button.
    let speed = app.speed;
    step(&mut app, 650.0, true, true, false);
    assert!(app.speed_drag.is_none(), "the slider is released");
    assert_eq!(app.speed, speed, "releasing does not move it");
    assert!(!app.paused, "the press itself waits one frame");
    step(&mut app, 650.0, false, true, false);
    step(&mut app, 650.0, false, false, true);
    assert!(app.paused, "then it runs as an ordinary press");
}

#[test]
fn the_button_guard_leaves_ordinary_clicks_alone() {
    use super::button_guard::ButtonGuard;
    let mut guard = ButtonGuard::default();
    let frame = |pressed, down, released| FrameInput {
        primary_pressed: pressed,
        primary_down: down,
        primary_released: released,
        ..FrameInput::default()
    };
    for _ in 0..3 {
        let press = guard.filter(frame(true, true, false));
        assert!(press.primary_pressed && press.primary_down);
        let hold = guard.filter(frame(false, true, false));
        assert!(hold.primary_down && !hold.primary_pressed);
        let release = guard.filter(frame(false, false, true));
        assert!(release.primary_released);
    }
    // A click that fits in one frame (press and release together) does not leave the button held.
    let click = guard.filter(frame(true, true, true));
    assert!(click.primary_pressed && click.primary_released);
    let next = guard.filter(frame(true, true, false));
    assert!(
        next.primary_pressed,
        "a new press right after a click is not a lost release"
    );
    // The button still counts as held (`next`), so another press is a lost release; a release in the following frame survives.
    let first = guard.filter(frame(true, true, false));
    assert!(!first.primary_pressed && !first.primary_down);
    let second = guard.filter(frame(false, false, true));
    assert!(second.primary_pressed && second.primary_released);
    let after = guard.filter(frame(true, true, false));
    assert!(after.primary_pressed, "the button is no longer held");
}

#[test]
fn load_native_sprite_manifest_resolves_against_ui_root() {
    let dir = std::env::temp_dir().join(format!(
        "rustibites_spec030_manifest_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let manifest_dir = dir.join("assets/game/reference/functional_ui_native");
    let sprites_dir = manifest_dir.join("sprites");
    std::fs::create_dir_all(&sprites_dir).expect("create sprites dir");

    // Minimal valid 1x1 RGBA PNG.
    let png_path = sprites_dir.join("exit_icon.png");
    {
        let file = std::fs::File::create(&png_path).expect("create png");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .expect("png header")
            .write_image_data(&[255, 0, 0, 255])
            .expect("png data");
    }

    std::fs::write(
        manifest_dir.join("sprite_manifest.json"),
        r#"{"sprites":{"exit_icon":{"file":"assets/game/reference/functional_ui_native/sprites/exit_icon.png"}}}"#,
    )
    .expect("write sprite_manifest.json");

    let mut ui = ui::UiAssets::empty();
    ui.root = dir.clone();
    let loaded = load_native_sprite_manifest(&mut ui).expect("load manifest");
    assert_eq!(loaded, 1, "sprite should load relative to ui.root");
    assert!(
        ui.texture_of_alias("exit_icon").is_some(),
        "exit_icon alias must be registered even when CWD != ui.root"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// SPEC-035 D6: `--slow-motion constant|vanilla` is parsed, and it wins over the check box of the Simulation page for the whole launch.
#[test]
fn slow_motion_comes_from_the_check_box_unless_the_command_line_names_it() {
    let parse =
        |value: &str| parse_args(["--slow-motion".to_owned(), value.to_owned()].into_iter());
    assert_eq!(
        parse("vanilla").expect("vanilla").slow_motion,
        Some(SlowMotionMode::Vanilla)
    );
    assert_eq!(
        parse("Constant").expect("constant").slow_motion,
        Some(SlowMotionMode::Constant)
    );
    assert!(parse("fast").is_err());
    assert_eq!(
        parse_args(std::iter::empty()).expect("default").slow_motion,
        None
    );

    let dir = std::env::temp_dir().join(format!("rustibites-slowmotion-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut settings = user_settings::UserSettings::load(Some(dir.join("s.json")));
    let index = user_settings::index_of(crate::settings_pages::LABEL_VANILLA_SLOW_MOTION)
        .expect("the setting");
    let mut app = App::new(
        LoadedWorld::load(None, 9_040, 8, 1).expect("world"),
        Vec2::new(800.0, 600.0),
        None,
    );
    apply_user_settings(&mut app, &settings);
    assert_eq!(app.slow_motion, SlowMotionMode::Constant, "off by default");
    settings.toggle(index);
    apply_user_settings(&mut app, &settings);
    assert_eq!(app.slow_motion, SlowMotionMode::Vanilla);
    let args = parse("constant").expect("constant");
    apply_cli_time(&mut app, &args);
    assert_eq!(app.slow_motion, SlowMotionMode::Constant);
    apply_user_settings(&mut app, &settings);
    assert_eq!(
        app.slow_motion,
        SlowMotionMode::Constant,
        "the command line wins for the whole launch"
    );
    let _ = std::fs::remove_dir_all(dir);
}
