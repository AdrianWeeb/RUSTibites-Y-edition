use super::*;
use bibites_core::sim::state_fingerprint;

fn synthetic(seed: u64, count: usize) -> LoadedWorld {
    LoadedWorld::load(None, seed, count, 1).expect("starter world")
}
// -----------------------------------------------------------------------
// The simulation thread (`--sim-thread`)
// -----------------------------------------------------------------------

/// One 60 Hz frame.
const FRAME: f32 = 1.0 / 60.0;

/// Waits (twenty seconds at the most) until `done` holds.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let started = std::time::Instant::now();
    while !done() {
        assert!(
            started.elapsed().as_secs() < 20,
            "timed out waiting for {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// An app on a small generated world with a simulation thread that is ready, at ten times the speed so that the thread
/// has ticks to show for a short wait.
fn threaded_app(seed: u64) -> App {
    let mut app = App::new(synthetic(seed, 24), Vec2::new(1280.0, 800.0), None);
    app.prefs.min_fps = 0;
    app.enable_sim_thread();
    wait_until("the simulation thread to start", || {
        app.sim.as_mut().is_some_and(|sim| sim.is_ready())
    });
    app.set_target_speed(10.0);
    app
}

/// One frame of the window loop, without the UI: where the world is, the input, the simulation, the display list.
fn step_frame(app: &mut App, input: &FrameInput) {
    app.frame_world(input);
    app.handle_input(input);
    app.settle_world();
    app.advance(FRAME);
    app.rebuild_scene();
}

/// Frames that only watch, up to the one that sends the world away.
fn watch_until_away(app: &mut App) {
    watch_until_away_with(app, &FrameInput::default());
}

/// The same with `input` in every frame (the pointer resting somewhere, say).
fn watch_until_away_with(app: &mut App, input: &FrameInput) {
    for frame in 1..=LIGHT_FRAMES_BEFORE_AWAY {
        assert!(!app.world_away(), "away after {} frames", frame - 1);
        step_frame(app, input);
    }
    assert!(
        app.world_away(),
        "still home after {LIGHT_FRAMES_BEFORE_AWAY} frames of watching"
    );
}

fn worker_ticks(app: &App) -> u64 {
    app.sim.as_ref().map_or(0, |sim| sim.ticks())
}

#[test]
fn every_input_is_either_a_camera_input_or_needs_the_world() {
    // Adding a field to `FrameInput` stops this from compiling: decide in `App::light_input` whether the new input can be
    // handled while the world is on the simulation thread (the camera and the toggles of what is drawn can; whatever
    // reads or changes bibites, pellets, panels or the pause cannot), and put it in the right list below.
    let FrameInput {
        cursor: _,
        primary_down: _,
        primary_pressed: _,
        primary_released: _,
        wheel: _,
        toggle_pause: _,
        step: _,
        fit: _,
        fit_bibites: _,
        reset_view: _,
        digit: _,
        digit1_down: _,
        toggle_grid: _,
        toggle_zones: _,
        toggle_pellets: _,
        toggle_pheromones: _,
        toggle_hud: _,
        quit: _,
        select_random_bibite: _,
        select_high_generation: _,
        select_oldest: _,
        select_random_egg: _,
        select_random_zone: _,
        select_autopanner: _,
        quick_save: _,
        brain_sort_keys: _,
        brain_hidden_down: _,
        right_ctrl_down: _,
        lay_egg: _,
        kill_target: _,
        camera_home: _,
        zoom_key: _,
        secondary_down: _,
        ctrl_down: _,
        shift_down: _,
        middle_down: _,
        middle_pressed: _,
        move_axis: _,
        speed_scale_step: _,
        undo: _,
        redo: _,
        copy_tag: _,
        paste_tag: _,
        backspace: _,
        enter: _,
        dt: _,
        key_left: _,
        key_right: _,
        key_home: _,
        key_end: _,
        key_delete: _,
        select_all_key: _,
    } = FrameInput::default();

    let idle = FrameInput::default();
    assert!(App::light_input(&idle));
    let camera = [
        FrameInput {
            cursor: Vec2::new(300.0, 200.0),
            ..idle
        },
        FrameInput { wheel: 1.0, ..idle },
        FrameInput {
            zoom_key: 0.25,
            ..idle
        },
        FrameInput {
            move_axis: Vec2::new(1.0, -1.0),
            ..idle
        },
        FrameInput {
            secondary_down: true,
            ctrl_down: true,
            ..idle
        },
        FrameInput {
            shift_down: true,
            ..idle
        },
        FrameInput {
            middle_down: true,
            middle_pressed: true,
            ..idle
        },
        FrameInput {
            speed_scale_step: 1,
            ..idle
        },
        FrameInput {
            right_ctrl_down: true,
            ..idle
        },
        // Held key 1 only steps the Bibite Editor's brain simulator (the editor is a panel: the world is home then).
        FrameInput {
            digit1_down: true,
            ..idle
        },
        FrameInput {
            toggle_grid: true,
            toggle_zones: true,
            ..idle
        },
        FrameInput {
            toggle_pellets: true,
            toggle_pheromones: true,
            toggle_hud: true,
            ..idle
        },
        FrameInput { dt: FRAME, ..idle },
    ];
    for input in &camera {
        assert!(App::light_input(input), "{input:?} is a camera input");
    }
    let needs_the_world = [
        FrameInput {
            primary_down: true,
            ..idle
        },
        FrameInput {
            primary_pressed: true,
            ..idle
        },
        FrameInput {
            primary_released: true,
            ..idle
        },
        FrameInput {
            toggle_pause: true,
            ..idle
        },
        FrameInput { step: true, ..idle },
        FrameInput { fit: true, ..idle },
        FrameInput {
            fit_bibites: true,
            ..idle
        },
        FrameInput {
            reset_view: true,
            ..idle
        },
        FrameInput {
            digit: Some(1),
            ..idle
        },
        FrameInput { quit: true, ..idle },
        FrameInput {
            select_random_bibite: true,
            ..idle
        },
        FrameInput {
            select_high_generation: true,
            ..idle
        },
        FrameInput {
            select_oldest: true,
            ..idle
        },
        FrameInput {
            select_random_egg: true,
            ..idle
        },
        FrameInput {
            select_random_zone: true,
            ..idle
        },
        FrameInput {
            select_autopanner: true,
            ..idle
        },
        FrameInput {
            quick_save: true,
            ..idle
        },
        FrameInput {
            brain_sort_keys: [true, false, false],
            ..idle
        },
        FrameInput {
            brain_sort_keys: [false, false, true],
            ..idle
        },
        FrameInput {
            brain_hidden_down: true,
            ..idle
        },
        FrameInput {
            lay_egg: true,
            ..idle
        },
        FrameInput {
            kill_target: true,
            ..idle
        },
        FrameInput {
            camera_home: true,
            ..idle
        },
        FrameInput { undo: true, ..idle },
        FrameInput { redo: true, ..idle },
        FrameInput {
            copy_tag: true,
            ..idle
        },
        FrameInput {
            paste_tag: true,
            ..idle
        },
        FrameInput {
            backspace: true,
            ..idle
        },
        FrameInput {
            enter: true,
            ..idle
        },
    ];
    for input in &needs_the_world {
        assert!(!App::light_input(input), "{input:?} needs the world");
    }
}

#[test]
fn a_watching_app_hands_its_world_to_the_thread_after_a_few_frames() {
    let mut app = threaded_app(9_201);
    // The world ticks at a tenth of the speed in these frames, so that the numbers below are those of the hand-over.
    app.set_target_speed(MIN_SPEED);
    let fixed = app.world.settings.fixed_dt();
    let idle = FrameInput::default();
    for frame in 1..LIGHT_FRAMES_BEFORE_AWAY {
        step_frame(&mut app, &idle);
        assert!(!app.world_away(), "away after {frame} frames of watching");
    }
    let (pellets, bibites) = (app.world.pellets.len(), app.world.bibites.len());
    let (time, tick) = (app.world.simulated_time(), app.world.clock.tick());
    assert!(bibites > 0 && pellets > 0);
    app.frame_world(&idle);
    assert!(app.world_away());

    // What stands in for the world has its settings and none of its content.
    assert_eq!(app.world.bibites.len(), 0);
    assert_eq!(app.world.pellets.len(), 0);
    assert_eq!(app.world.settings.fixed_dt(), fixed);
    // Until the thread publishes, the window has the numbers of the world as it left, not the husk's.
    assert_eq!(app.frame_counts(), (pellets, bibites));
    assert_eq!(app.simulated_time(), time);
    assert_eq!(app.world_tick(), tick);
    let snapshot = app.snapshot.as_ref().expect("a first snapshot");
    assert!(std::ptr::eq(app.drawn_scene(), &snapshot.scene));
    assert!(!snapshot.scene.primitives.is_empty());

    // The display list of an app whose world is away is the thread's: the app builds nothing.
    let before = app.scene.primitives.len();
    app.rebuild_scene();
    assert_eq!(app.scene.primitives.len(), before);
}

#[test]
fn the_window_takes_what_the_thread_publishes() {
    let mut app = threaded_app(9_202);
    watch_until_away(&mut app);
    let (time, tick, counted) = (app.simulated_time(), app.world_tick(), app.sim_ticks);
    let idle = FrameInput::default();
    // Frames go on, and the numbers of the world with them.
    wait_until("the thread's snapshots to show a later tick", || {
        step_frame(&mut app, &idle);
        app.world_tick() > tick + 5
    });
    assert!(app.simulated_time() > time);
    let snapshot = app.snapshot.as_ref().expect("a snapshot");
    assert!(snapshot.seq > 0, "the seeded snapshot has been replaced");
    assert!(std::ptr::eq(app.drawn_scene(), &snapshot.scene));
    assert_eq!(app.hud, snapshot.hud);
    assert_eq!(app.frame_counts(), (snapshot.pellets, snapshot.bibites));
    // The ticks the thread ran are counted, for the time panel and the autosave.
    assert!(app.sim_ticks > counted, "{} ticks counted", app.sim_ticks);
}

#[test]
fn a_frame_that_needs_the_world_takes_it_back() {
    for case in [
        "click",
        "hotkey",
        "typed key",
        "pause",
        "panel",
        "selection",
        "toolbar panel",
        "lineage popup",
        "tool",
        "autosave due",
    ] {
        let mut app = threaded_app(9_203);
        let bibite = app
            .world
            .bibites
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("a bibite");
        let bibites = app.world.bibites.len();
        watch_until_away(&mut app);
        wait_until("the thread to tick", || worker_ticks(&app) >= 3);
        let mut input = FrameInput::default();
        match case {
            "click" => input.primary_pressed = true,
            "hotkey" => input.select_random_bibite = true,
            "typed key" => input.enter = true,
            "pause" => app.paused = true,
            "panel" => app.panels.open(crate::ui::PanelKind::Escape),
            "selection" => app.selected = Some(bibite),
            "toolbar panel" => app.toolbar[0].show(),
            "lineage popup" => app.lineage_gate_popup = true,
            "tool" => app.tool = crate::ui::ToolKind::Pellet,
            "autosave due" => app.world_wanted = true,
            other => unreachable!("{other}"),
        }
        app.frame_world(&input);
        assert!(!app.world_away(), "{case}: the world stayed away");
        assert_eq!(app.world.bibites.len(), bibites, "{case}");
        assert!(
            app.world.clock.tick() >= 3,
            "{case}: the world that came back is the one that ticked ({})",
            app.world.clock.tick()
        );
        assert!(app.snapshot.is_none() && !app.world_wanted, "{case}");
        assert!(std::ptr::eq(app.drawn_scene(), &app.scene), "{case}");
    }
}

#[test]
fn something_that_opens_during_the_frame_takes_the_world_back_before_the_frame_is_simulated() {
    let mut app = threaded_app(9_204);
    watch_until_away(&mut app);
    // The hover panel of a toolbar button opens when the pointer has rested on it (the UI routing runs after
    // `frame_world`, before the simulation).
    app.toolbar[1].show();
    app.settle_world();
    assert!(!app.world_away());
    assert!(!app.world.bibites.is_empty());
    // Nothing to settle while the app only watches.
    app.toolbar[1] = HoverPanel::default();
    watch_until_away(&mut app);
    app.settle_world();
    assert!(app.world_away());
}

#[test]
fn a_resize_takes_the_world_back_only_when_the_view_is_fitted_to_it() {
    let mut fitted = threaded_app(9_205);
    assert_eq!(fitted.view_mode, ViewMode::Bibites);
    watch_until_away(&mut fitted);
    fitted.set_viewport(900.0, 700.0);
    assert!(!fitted.world_away(), "fitting the view reads the bibites");
    assert_eq!(fitted.camera.screen, Vec2::new(900.0, 700.0));

    let mut manual = threaded_app(9_205);
    manual.view_mode = ViewMode::Manual;
    watch_until_away(&mut manual);
    manual.set_viewport(900.0, 700.0);
    assert!(
        manual.world_away(),
        "a framing of the player's own needs no bibites"
    );
    assert_eq!(manual.camera.screen, Vec2::new(900.0, 700.0));
}

#[test]
fn a_taller_window_keeps_the_orthographic_size() {
    // `Camera.orthographicSize` is half the window's height in world units and the window's size does not change it: fullscreen (or a resize)
    // shows the same part of the world, bigger. The zoom is pixels per unit, so it follows the height.
    let mut app = threaded_app(9_207);
    app.set_viewport(1280.0, 720.0);
    app.set_ortho_size(30.0, 720.0);
    assert!((app.camera.zoom - 12.0).abs() < 1e-4);
    app.set_viewport(1920.0, 1080.0);
    assert_eq!(app.view_mode, ViewMode::Manual);
    assert!(
        (app.camera.zoom - 18.0).abs() < 1e-4,
        "720 px for 60 units is 12, 1080 px is 18 ({})",
        app.camera.zoom
    );
    assert!(
        (app.camera.screen.y / (2.0 * app.camera.zoom) - 30.0).abs() < 1e-3,
        "still 30 units to the edge"
    );
    // Only the height counts: a wider window shows more to the sides.
    app.set_viewport(2400.0, 1080.0);
    assert!((app.camera.zoom - 18.0).abs() < 1e-4);
}

#[test]
fn a_world_watched_on_the_thread_is_the_world_run_headless() {
    let mut app = threaded_app(9_206);
    let first = app.world.clock.tick();
    watch_until_away(&mut app);
    wait_until("forty ticks on the thread", || worker_ticks(&app) >= 40);
    app.advance(FRAME);
    app.ensure_world_home();
    assert!(!app.world_away());
    let ticks = app.sim_ticks;
    assert!(ticks >= 40);
    assert_eq!(
        app.world.clock.tick(),
        first + ticks,
        "every tick of the world, inline or on the thread, is counted once"
    );
    let mut headless = synthetic(9_206, 24).world;
    headless.run(ticks);
    assert_eq!(
        state_fingerprint(&app.world),
        state_fingerprint(&headless),
        "a world that went to the thread and back diverged from headless execution"
    );
}

#[test]
fn the_autopanner_makes_up_for_the_ticks_the_world_ran_away() {
    let mut app = threaded_app(9_207);
    watch_until_away(&mut app);
    wait_until("forty ticks on the thread", || worker_ticks(&app) >= 40);
    app.ensure_world_home();
    let ticks = app.sim_ticks;

    // An app that made every tick itself.
    let mut plain = App::new(synthetic(9_207, 24), Vec2::new(1280.0, 800.0), None);
    let fixed = plain.world.settings.fixed_dt();
    for _ in 0..ticks {
        plain.world.tick();
        plain.step_autopan(fixed);
    }
    assert_ne!(
        plain.autopan,
        crate::autopanner::AutoPanner::new(crate::autopanner::MIN_WAIT),
        "the auto-panner moved"
    );
    assert_eq!(app.autopan, plain.autopan);
    assert_eq!(app.autopan_rng, plain.autopan_rng);
    assert_eq!(app.autopan_owed, 0);
}

#[test]
fn the_camera_moves_the_same_whether_or_not_the_world_is_away() {
    let mut threaded = threaded_app(9_208);
    let mut plain = App::new(synthetic(9_208, 24), Vec2::new(1280.0, 800.0), None);
    plain.prefs.min_fps = 0;
    plain.set_target_speed(10.0);
    let start = plain.camera;
    for frame in 0..90 {
        let input = FrameInput {
            cursor: Vec2::new(400.0 + frame as f32, 300.0),
            wheel: if frame % 7 == 0 { 1.0 } else { 0.0 },
            zoom_key: if frame % 11 == 0 { -0.2 } else { 0.0 },
            move_axis: Vec2::new(((frame / 10) % 3) as f32 - 1.0, (frame % 2) as f32),
            secondary_down: frame % 13 < 4,
            dt: FRAME,
            ..FrameInput::default()
        };
        step_frame(&mut threaded, &input);
        step_frame(&mut plain, &input);
        assert_eq!(threaded.camera, plain.camera, "frame {frame}");
        assert_eq!(threaded.view_mode, plain.view_mode, "frame {frame}");
    }
    assert!(
        threaded.world_away(),
        "the frames were light, so the world stayed away"
    );
    assert_ne!(threaded.camera, start, "the camera was moved");
}

#[test]
fn what_the_player_toggles_is_drawn_by_the_thread() {
    let mut app = threaded_app(9_209);
    watch_until_away(&mut app);
    let idle = FrameInput::default();
    wait_until("a snapshot of the thread", || {
        step_frame(&mut app, &idle);
        app.snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.seq > 0)
    });
    step_frame(
        &mut app,
        &FrameInput {
            toggle_pellets: true,
            ..idle
        },
    );
    assert!(app.world_away(), "a toggle of what is drawn needs no world");
    assert!(!app.scene_options.pellets);
    // The thread is asked to leave them out (what it draws is checked in `sim_thread`).
    let request = app
        .sim
        .as_ref()
        .and_then(|sim| sim.request())
        .expect("a request");
    assert!(!request.options.pellets);
    assert!(app.world_away());
}

#[test]
fn the_pointer_resting_on_a_pellet_shows_its_tooltip_while_the_world_is_away() {
    use crate::tooltip::Target;
    use bibites_core::pellet::{MaterialKind, PelletSpawn};
    let mut app = threaded_app(9_214);
    // A pellet away from every body.
    let mut spot = app.camera.center + Vec2::new(30.0, 20.0);
    for _ in 0..200 {
        if crate::selection::entity_at(&app.world, spot).is_none() {
            break;
        }
        spot += Vec2::new(25.0, 0.0);
    }
    let id = app
        .world
        .spawn_pellet(PelletSpawn::new(MaterialKind::Plant, 40.0, spot))
        .expect("pellet");
    let body = crate::tooltip::pellet_body(&app.world, id).expect("a box");
    let screen = app.camera.world_to_screen(spot);
    let resting = FrameInput {
        cursor: screen,
        dt: FRAME,
        ..FrameInput::default()
    };
    watch_until_away_with(&mut app, &resting);
    let none = crate::ui::UiFrame::new(1.0);
    // The pointer has to rest for half a second (real time) with no UI under it; the thread answers for the point.
    wait_until("the pellet's tooltip", || {
        step_frame(&mut app, &resting);
        app.update_tooltip(&none, screen, false, 0.1);
        matches!(app.tooltip.shown(), Some((Target::Pellet(shown), _)) if shown == id)
    });
    assert!(
        app.world_away(),
        "a resting pointer is no reason to bring the world back"
    );
    // The box says what the pellet's box says.
    let shown = app.pellet_tooltip_body(id).expect("the thread's text");
    assert_eq!(shown.header, body.header);
    assert_eq!(shown.lines.len(), body.lines.len());
    // Moving off the pellet hides it, as does UI under the pointer.
    app.update_tooltip(&none, screen + Vec2::new(300.0, 0.0), false, 0.1);
    assert!(app.tooltip.shown().is_none());
    step_frame(&mut app, &resting);
    app.update_tooltip(&none, screen, true, 0.1);
    assert!(app.tooltip.shown().is_none());
}

#[test]
fn an_autosave_that_falls_due_while_the_world_is_away_brings_it_back_and_is_written() {
    let dir = std::env::temp_dir().join(format!(
        "rustibites-simthread-autosave-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = threaded_app(9_210);
    app.storage = StoragePaths::new(dir.clone());
    app.prefs.autosave = true;
    app.prefs.autosave_real_time = true;
    app.prefs.autosave_period_minutes = 1;
    app.prefs.autosave_max_files = 5;
    watch_until_away(&mut app);
    wait_until("a tick on the thread", || worker_ticks(&app) >= 1);
    // Due while the world is away: nothing is written yet, the next frame wants the world.
    app.update_autosave(61.0, 0.0);
    assert!(!app.autosave_in_progress());
    assert!(app.world_wanted);
    let idle = FrameInput::default();
    app.frame_world(&idle);
    assert!(!app.world_away() && !app.world_wanted);
    assert!(app.world.clock.tick() >= 1);
    // Home again: the same call writes it.
    app.update_autosave(0.0, 0.0);
    wait_until("the autosave to be written", || {
        app.update_autosave(0.0, 0.0);
        !app.autosave_in_progress()
    });
    assert!(
        app.last_action.starts_with("autosaved"),
        "{}",
        app.last_action
    );
    let written = std::fs::read_dir(app.storage.autosaves_dir())
        .expect("the autosave folder")
        .filter_map(Result::ok)
        .count();
    assert_eq!(written, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_frame_that_needs_the_world_starts_the_count_again() {
    let mut app = threaded_app(9_212);
    let idle = FrameInput::default();
    for _ in 1..LIGHT_FRAMES_BEFORE_AWAY {
        step_frame(&mut app, &idle);
    }
    // `F` in the middle of the watching.
    step_frame(&mut app, &FrameInput { fit: true, ..idle });
    for frame in 1..LIGHT_FRAMES_BEFORE_AWAY {
        step_frame(&mut app, &idle);
        assert!(!app.world_away(), "away after {frame} frames since the key");
    }
    step_frame(&mut app, &idle);
    assert!(app.world_away());
}

#[test]
fn the_speed_the_app_wants_is_the_speed_the_thread_runs_at() {
    let mut app = threaded_app(9_213);
    watch_until_away(&mut app);
    let idle = FrameInput::default();
    let rate = |app: &mut App| {
        let before = worker_ticks(app);
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_millis(300) {
            step_frame(app, &idle);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        (worker_ticks(app) - before) as f64 / started.elapsed().as_secs_f64()
    };
    let fast = rate(&mut app);
    // The minimum-FPS governor slows the engine down to a tenth: the thread follows within a frame.
    app.engine_fraction = 0.1;
    let slow = rate(&mut app);
    assert!(app.world_away());
    assert!(
        slow < fast / 3.0,
        "{slow} ticks a second after the governor slowed the engine, {fast} before"
    );
}

#[test]
fn leaving_the_app_with_the_world_away_ends_the_thread() {
    let mut app = threaded_app(9_211);
    watch_until_away(&mut app);
    wait_until("a tick on the thread", || worker_ticks(&app) >= 1);
    // `Drop` joins the worker; a hang here is a worker that does not look at its stop flag.
    drop(app);
}

#[test]
fn the_saver_takes_the_picture_with_the_world_on_the_thread() {
    let mut app = threaded_app(9_301);
    watch_until_away(&mut app);
    app.apply_ui_actions(&[crate::ui::UiAction::DynSaveScenario]);
    let saver = app.scenario_saver.as_ref().expect("form");
    assert!(
        saver.picture.is_some(),
        "the form shows the world, not the placeholder"
    );
    assert!(saver.picture_png.is_some(), "the save carries the picture");
    assert!(!app.world_away(), "the world comes home to be pictured");
}

#[test]
fn the_refresh_recaptures_the_picture_of_the_world() {
    let mut app = threaded_app(9_302);
    app.apply_ui_actions(&[crate::ui::UiAction::DynSaveScenario]);
    app.scenario_saver.as_mut().expect("form").picture = None;
    app.apply_ui_actions(&[crate::ui::UiAction::ScenarioSaver(
        crate::scenario_saver::ACTION_REFRESH,
    )]);
    assert!(app.scenario_saver.as_ref().expect("form").picture.is_some());
}

/// SPEC-035 D4: the simulation thread runs the window's slow-motion mode at the window's engine speed, and the time panel counts its steps.
#[test]
fn the_simulation_thread_runs_the_windows_slow_motion() {
    let mut app = threaded_app(9_230);
    app.slow_motion = SlowMotionMode::Vanilla;
    app.set_target_speed(0.5);
    watch_until_away(&mut app);
    let start = worker_ticks(&app);
    wait_until("ticks on the thread", || worker_ticks(&app) >= start + 3);
    app.ensure_world_home();
    assert!(!app.world_away());
    assert_eq!(app.world.slow_motion(), SlowMotionMode::Vanilla);
    assert_eq!(app.world.speed(), 0.5);
    assert_eq!(app.world.steps_last_tick(), 2);
    assert!(
        app.sim_steps_seen >= 2 * app.sim_ticks_seen,
        "steps {} for {} ticks",
        app.sim_steps_seen,
        app.sim_ticks_seen
    );
}
