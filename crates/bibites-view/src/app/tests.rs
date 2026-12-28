use super::*;
use bibites_core::sim::state_fingerprint;

fn synthetic(seed: u64, count: usize) -> LoadedWorld {
    LoadedWorld::load(None, seed, count, 1).expect("starter world")
}

#[test]
fn hud_population_means_follow_incremental_store_summaries() {
    let mut loaded = synthetic(9_000, 3);
    let ids: Vec<_> = loaded.world.bibites.iter().map(|(id, _)| id).collect();
    for (id, generation, age, corpse) in [
        (ids[0], 99, 99.0 * 3600.0, true),
        (ids[1], 2, 2.0 * 3600.0, false),
        (ids[2], 4, 3.0 * 3600.0, false),
    ] {
        let record = loaded.world.bibites.get_mut(id).expect("record");
        record.meta.generation = generation;
        record.clock.time_alive = age;
        record.is_corpse = corpse;
    }

    let hud = HudInfo::collect(&mut loaded.world);
    assert_eq!((hud.population, hud.corpses), (2, 1));
    assert_eq!(hud.generation_mean, 3.0);
    assert_eq!(hud.age_mean_hours, 2.5);

    loaded.world.bibites.remove(ids[1]).expect("removed bibite");
    let hud = HudInfo::collect(&mut loaded.world);
    assert_eq!((hud.population, hud.corpses), (1, 1));
    assert_eq!(hud.generation_mean, 4.0);
    assert_eq!(hud.age_mean_hours, 3.0);
}

#[test]
fn app_playback_matches_headless_execution() {
    // Two identical worlds: one driven through the viewer's accumulator, the
    // other ticked directly. Bit-identical fingerprints prove the viewer
    // never perturbs the simulation (no RNG use, no dt changes).
    let mut app = App::new(synthetic(9_001, 24), Vec2::new(1280.0, 800.0), None);
    app.speed = 3.0;
    for _ in 0..120 {
        app.advance(1.0 / 60.0);
    }
    let ticks = app.sim_ticks;
    assert!(ticks > 0, "the viewer must have simulated something");

    let loaded = synthetic(9_001, 24);
    let mut headless = loaded.world;
    headless.run(ticks);

    assert_eq!(app.simulated_time(), headless.simulated_time());
    assert_eq!(
        state_fingerprint(&app.world),
        state_fingerprint(&headless),
        "viewer playback diverged from headless execution"
    );
}

#[test]
fn selecting_a_bibite_and_opening_its_panels_leaves_the_simulation_bit_identical() {
    // The suspicion: "every bibite I open the panels for has an increased energy cost, so it starves quickly". Two identical worlds
    // run through the viewer's frame loop (the input, then the frame's ticks): one left alone, the other with its first bibite
    // selected (the camera follows it), each of the four inspector panels opened in turn and the pointer wandering over the world and
    // the panels. Nothing the viewer does for a selection may reach the world: the selected bibite's energy, and every other
    // number of the state fingerprint, are the same bits in both worlds at every check.
    let size = Vec2::new(1280.0, 800.0);
    let mut plain = App::new(synthetic(9_201, 24), size, None);
    let mut watched = App::new(synthetic(9_201, 24), size, None);
    plain.speed = 3.0;
    watched.speed = 3.0;
    assert!(watched.select_first());
    let target = watched.selected.expect("a selected bibite");
    let energy_of = |app: &App| {
        app.world
            .bibites
            .get(target)
            .map(|record| record.body.energy.amount.to_bits())
    };
    assert!(
        energy_of(&plain).is_some(),
        "the same bibite lives in both worlds"
    );
    for frame in 0..800_u32 {
        if frame % 100 == 0 {
            watched.open_bibite_panel(InspectorTab::ALL[(frame / 100) as usize % 4], false);
        }
        let phase = frame as f32 * 0.05;
        let cursor = Vec2::new(
            640.0 + 500.0 * phase.cos(),
            400.0 + 300.0 * (phase * 1.3).sin(),
        );
        for app in [&mut plain, &mut watched] {
            app.handle_input(&FrameInput {
                cursor,
                dt: 1.0 / 60.0,
                ..FrameInput::default()
            });
            app.advance(1.0 / 60.0);
        }
        if frame % 50 == 0 {
            assert_eq!(plain.sim_ticks, watched.sim_ticks, "frame {frame}");
            assert_eq!(
                energy_of(&plain),
                energy_of(&watched),
                "the selected bibite's energy, frame {frame}"
            );
            assert_eq!(
                state_fingerprint(&plain.world),
                state_fingerprint(&watched.world),
                "the world, frame {frame}"
            );
        }
    }
    assert!(
        plain.sim_ticks > 500,
        "the worlds ran: {} ticks",
        plain.sim_ticks
    );
    assert_eq!(
        state_fingerprint(&plain.world),
        state_fingerprint(&watched.world)
    );
}

#[test]
fn a_press_on_a_sliders_handle_keeps_the_handle_where_it_was_and_one_on_the_track_moves_it_there() {
    // The game's sliders are Unity `Slider`s: `OnPointerDown` on the handle only records the pointer's offset from it (nothing moves until the
    // pointer does, then the handle follows the pointer's travel), and anywhere else on the track the handle jumps under the pointer. A 1080p
    // window: one screen px is one reference px.
    let mut app = App::new(synthetic(9_301, 6), Vec2::new(1920.0, 1080.0), None);
    // The time-speed slider: its track is 845..1075 reference px (a log scale).
    let track = (845.0, 1075.0);
    let span = track.1 - track.0;
    app.speed = 1.0;
    let handle = track.0 + App::speed_fraction(1.0) * span;
    let press = handle + 8.0;
    app.begin_slider_hold(app.speed_slider_grab(track, press), press);
    assert!((app.slider_grab - 8.0).abs() < 1e-3, "{}", app.slider_grab);
    app.speed_slide(track, press);
    assert_eq!(app.speed, 1.0, "the press itself moves nothing");
    app.speed_slide(track, press + 23.0);
    let followed = (App::speed_fraction(app.speed) - (handle + 23.0 - track.0) / span).abs();
    assert!(
        followed < 1e-3,
        "the handle moves by the pointer's travel, whatever the offset was: {followed}"
    );
    // A press far from the handle is on the track: the handle goes under the pointer from the first call.
    let far = handle + 150.0;
    assert_eq!(app.speed_slider_grab(track, far), None);
    app.begin_slider_hold(app.speed_slider_grab(track, far), far);
    assert_eq!(app.slider_grab, 0.0);
    app.speed_slide(track, far);
    let jumped = (App::speed_fraction(app.speed) - (far - track.0) / span).abs();
    assert!(jumped < 1e-3, "{jumped}");

    // A settings row's slider the same way: the handle is where the setting's value puts it on the row's track.
    use crate::setting_ui_data::{SETTING_UI, SettingUiKind};
    let index = (0..SETTING_UI.len())
        .find(|&index| {
            SETTING_UI[index].kind != SettingUiKind::Bool
                && crate::dyn_panel::slide_value(
                    &mut app.world.settings.clone(),
                    index,
                    (0.0, 100.0),
                    50.0,
                    app.tps_defaults,
                )
        })
        .expect("a slider row");
    let track = (0.0, 100.0);
    assert!(crate::dyn_panel::slide_value(
        &mut app.world.settings,
        index,
        track,
        40.0,
        app.tps_defaults
    ));
    let original = app.world.settings.clone();
    let row = &SETTING_UI[index];
    let (mode, _) = crate::dyn_panel::slider_info_or_default(row);
    let handle = 100.0
        * crate::dyn_panel::fraction_of(
            mode,
            row,
            crate::dyn_panel::default_of(row, app.tps_defaults),
            crate::dyn_panel::read_value(&app.world.settings, row),
        );
    let press = handle + 6.0;
    app.begin_slider_hold(app.dyn_slider_grab(index, track, press), press);
    app.dyn_slide(index, track, press);
    assert_eq!(
        app.world.settings, original,
        "a press on the handle moves nothing"
    );
    app.dyn_slide(index, track, press + 20.0);
    let mut expected = original.clone();
    assert!(crate::dyn_panel::slide_value(
        &mut expected,
        index,
        track,
        handle + 20.0,
        app.tps_defaults
    ));
    let (got, want) = (
        crate::dyn_panel::read_value(&app.world.settings, row),
        crate::dyn_panel::read_value(&expected, row),
    );
    assert!(
        (got - want).abs() <= 1e-3 * want.abs().max(1.0),
        "the setting follows the handle, which followed the pointer's travel: {got} against {want}"
    );
    assert_ne!(
        got,
        crate::dyn_panel::read_value(&original, row),
        "and it did move"
    );
}

#[test]
fn a_hit_flashes_the_skin_and_the_flash_falls_two_a_second() {
    let mut app = App::new(synthetic(9_004, 6), Vec2::new(1280.0, 800.0), None);
    app.step_tails();
    let id = app
        .world
        .bibites
        .iter()
        .map(|(id, _)| id)
        .next()
        .expect("a bibite");
    assert_eq!(app.tail_states[&id].hurt, 0.0);
    // A hit that takes a quarter of the health: the flash is twice that, then it falls by dt / 0.5 a tick.
    let health = app
        .world
        .bibites
        .get(id)
        .expect("record")
        .body
        .health
        .amount;
    app.world
        .bibites
        .get_mut(id)
        .expect("record")
        .body
        .health
        .amount = health * 0.75;
    app.step_tails();
    let dt = app.world.settings.fixed_dt();
    let flash = app.tail_states[&id].hurt;
    assert!((flash - (0.5 - dt / 0.5)).abs() < 1e-4, "{flash}");
    for _ in 0..40 {
        app.step_tails();
    }
    assert_eq!(app.tail_states[&id].hurt, 0.0, "it has fallen away");
}

#[test]
fn the_ticks_per_second_can_be_edited_in_the_middle_of_a_simulation() {
    let mut app = App::new(synthetic(9_006, 12), Vec2::new(1280.0, 800.0), None);
    let index = crate::setting_ui_data::SETTING_UI
        .iter()
        .position(|row| row.field == "simTPS")
        .expect("the Ticks Per Second row");
    let field = crate::dyn_panel::FieldRef::Setting(u16::try_from(index).expect("a small index"));
    assert_eq!(app.world.clock.tps(), 30);
    // Two seconds at the world's 30 ticks a second, speed 1, 60 frames a second.
    for _ in 0..120 {
        app.advance(1.0 / 60.0);
    }
    assert!(
        (app.time_keeper.tps() - 30.0).abs() < 2.5,
        "tps {}",
        app.time_keeper.tps()
    );
    let (tick, time) = (app.world.clock.tick(), app.world.simulated_time());
    // The number typed into the row (the game's slider has a number box too): 60.
    app.apply_typed_value(field, 60.0);
    assert!(app.last_action.contains("updated"), "{}", app.last_action);
    assert_eq!(
        (app.world.clock.tps(), app.world.settings.sim_tps),
        (60, 60)
    );
    assert_eq!(
        (app.world.clock.tick(), app.world.simulated_time()),
        (tick, time),
        "the edit itself moves nothing"
    );
    // Two more seconds: twice the ticks a second and still one simulated second per real second (the time panel's `sim/real`).
    for _ in 0..120 {
        app.advance(1.0 / 60.0);
    }
    let keeper = &app.time_keeper;
    assert!((keeper.tps() - 60.0).abs() < 4.0, "tps {}", keeper.tps());
    assert!(
        (keeper.sim_seconds_per_second() - 1.0).abs() < 0.1,
        "sim/real {}",
        keeper.sim_seconds_per_second()
    );
    let made = app.world.simulated_time() - time;
    assert!(
        (made - 2.0).abs() < 0.1,
        "{made} simulated seconds in two real ones"
    );
    // Down to 15 (a slider drag or a reset lands in the same place): half the ticks a second.
    app.apply_typed_value(field, 15.0);
    for _ in 0..120 {
        app.advance(1.0 / 60.0);
    }
    assert_eq!(app.world.clock.tps(), 15);
    assert!(
        (app.time_keeper.tps() - 15.0).abs() < 2.0,
        "tps {}",
        app.time_keeper.tps()
    );
}

#[test]
fn the_time_panel_shows_the_ticks_and_frames_that_really_ran() {
    let mut app = App::new(synthetic(9_002, 24), Vec2::new(1280.0, 800.0), None);
    let sim_tps = app.world.settings.sim_tps as f32;
    // Speed 1 at 60 frames per second for three seconds: the simulation's own rate, one simulated second per real second.
    for _ in 0..180 {
        app.advance(1.0 / 60.0);
    }
    let keeper = &app.time_keeper;
    assert!((keeper.fps() - 60.0).abs() < 2.5, "fps {}", keeper.fps());
    assert!(
        (keeper.tps() - sim_tps).abs() < 2.5,
        "tps {} of {sim_tps}",
        keeper.tps()
    );
    assert!(
        (keeper.sim_seconds_per_second() - 1.0).abs() < 0.1,
        "sim/real {}",
        keeper.sim_seconds_per_second()
    );
    assert_eq!(app.fps, keeper.fps().round() as i32);
    // Speed 3: three times the ticks, three simulated seconds per real second.
    app.speed = 3.0;
    for _ in 0..180 {
        app.advance(1.0 / 60.0);
    }
    let keeper = &app.time_keeper;
    assert!(
        (keeper.tps() - 3.0 * sim_tps).abs() < 6.0,
        "tps {} of {}",
        keeper.tps(),
        3.0 * sim_tps
    );
    assert!(
        (keeper.sim_seconds_per_second() - 3.0).abs() < 0.25,
        "sim/real {}",
        keeper.sim_seconds_per_second()
    );
    // Paused: the numbers stay what they were (the game does not zero them).
    let before = (keeper.fps(), keeper.tps(), keeper.sim_seconds_per_second());
    app.paused = true;
    for _ in 0..120 {
        app.advance(1.0 / 60.0);
    }
    let keeper = &app.time_keeper;
    assert_eq!(
        before,
        (keeper.fps(), keeper.tps(), keeper.sim_seconds_per_second())
    );
    // The text of the panel carries them.
    let text = crate::time_keeper::time_panel_text(app.simulated_time(), keeper);
    assert!(text.contains(&format!("{:.0} tps", keeper.tps())), "{text}");
}

#[test]
fn the_time_panel_shows_the_rate_the_viewer_manages_not_the_speed_asked_for() {
    // Speed 100 in frames of a tenth of a second asks for 300 ticks a frame; the catch-up cap lets 32 run, 320 a second:
    // the panel says so (and not 100 x 30 = 3000, nor the setting of 30).
    let mut app = App::new(synthetic(9_003, 8), Vec2::new(800.0, 600.0), None);
    // Without a minimum FPS only the catch-up cap limits the ticks of a frame (a tick of 4 ms: the cap is the 32 of a world of bibites; ticks that
    // cost next to nothing have a higher one, see `cheap_ticks_are_not_held_to_32_a_frame_at_the_top_time_speed`).
    app.prefs.min_fps = 0;
    app.model_tick_secs = Some(0.004);
    app.speed = 100.0;
    for _ in 0..60 {
        app.advance(0.1);
    }
    let keeper = &app.time_keeper;
    assert!((keeper.tps() - 320.0).abs() < 20.0, "tps {}", keeper.tps());
    let expected = keeper.tps() * app.world.settings.fixed_dt();
    assert!((keeper.sim_seconds_per_second() - expected).abs() < 1e-3);
}

#[test]
fn a_world_too_slow_for_the_minimum_fps_is_slowed_down_and_the_frames_are_kept() {
    let mut app = App::new(synthetic(9_004, 8), Vec2::new(800.0, 600.0), None);
    app.prefs.min_fps = 15;
    // The machine of the model: a tick costs 20 ms (at most 50 a second, 1.7 simulated seconds a second at 30 ticks a
    // second) and the rest of a frame 5 ms, against the speed 10 asked for.
    app.model_tick_secs = Some(0.020);
    app.set_target_speed(10.0);
    let mut dt = 0.005_f32;
    let mut frames = Vec::new();
    for frame in 0..900 {
        let before = app.sim_ticks;
        app.advance(dt);
        let ticks = (app.sim_ticks - before) as f32;
        dt = 0.005 + 0.020 * ticks;
        if frame >= 600 {
            frames.push(dt);
        }
    }
    let fps = app.time_keeper.fps();
    assert!(
        (12.0..=19.0).contains(&fps),
        "fps {fps}: the frames should be held near the minimum of 15"
    );
    let tps = app.time_keeper.tps();
    assert!((30.0..=50.0).contains(&tps), "tps {tps}");
    assert_eq!(app.speed, 10.0, "the slider keeps what was asked for");
    // What the panel says: the simulated seconds per real second the machine really manages, nowhere near the 10 asked for.
    let measured = app.time_keeper.sim_seconds_per_second();
    assert!((0.9..=1.8).contains(&measured), "sim/real {measured}");
    // Over the last stretch no frame was much longer than the minimum frame time.
    assert!(frames.iter().all(|dt| *dt < 0.1), "frame times {frames:?}");
}

#[test]
fn a_fast_machine_runs_at_the_speed_asked_for() {
    let mut app = App::new(synthetic(9_005, 8), Vec2::new(800.0, 600.0), None);
    app.prefs.min_fps = 15;
    app.set_target_speed(3.0);
    for _ in 0..300 {
        app.advance(1.0 / 60.0);
    }
    assert_eq!(app.engine_speed(), 3.0);
    // Without a minimum nothing is ever slowed, whatever the frames.
    let mut slow = App::new(synthetic(9_006, 8), Vec2::new(800.0, 600.0), None);
    slow.prefs.min_fps = 0;
    slow.set_target_speed(5.0);
    for _ in 0..40 {
        slow.advance(0.2);
    }
    assert_eq!(slow.engine_speed(), 5.0);
}

/// An app on a model machine (a tick costs `tick_secs`) that runs its frames' ticks beside the drawing when asked to.
fn overlap_app(seed: u64, bibites: usize, overlap: bool, tick_secs: f64, min_fps: u32) -> App {
    let mut app = App::new(synthetic(seed, bibites), Vec2::new(800.0, 600.0), None);
    app.prefs.min_fps = min_fps;
    app.model_tick_secs = Some(tick_secs);
    app.overlap_ticks = overlap;
    app
}

/// SPEC-036 (model clock, no window): frames of `1/60 s` at speed 2 with one frame of `stall` seconds in the middle. Returns the time panel's
/// ticks-per-second reading after every frame, the ticks the stalled frame ran, and the steady ticks per second the speed asks for.
fn tps_readings_around_a_stall(overlap: bool, stall: f32, at: usize) -> (Vec<f32>, u64, f32) {
    let mut app = overlap_app(9_036, 8, overlap, 0.0005, 0);
    app.set_target_speed(2.0);
    let target = 2.0 / app.world.settings.fixed_dt();
    let mut readings = Vec::new();
    let mut stalled_ticks = 0;
    for frame in 0..420 {
        let dt = if frame == at { stall } else { 1.0 / 60.0 };
        let before = app.sim_ticks;
        app.advance(dt);
        app.begin_frame();
        app.dispatch_overlapped_ticks();
        app.join_overlapped_ticks();
        if frame == at || frame == at + 1 {
            stalled_ticks = stalled_ticks.max(app.sim_ticks - before);
        }
        readings.push(app.time_keeper.tps());
    }
    (readings, stalled_ticks, target)
}

/// SPEC-036 stage 1 modelled the mechanism (a frame that stalls `0.2 s` left `0.2 * engine / fixed_dt` ticks that were paid in ONE frame, and the time panel's
/// 0.5 s window that closed in between read up to 20 tps over the target); SPEC-044 stage 1 bounds it: a stalled frame owes a couple of frames' worth of ticks
/// (the time of the stall is lost, as in the game) and every tick is counted when it ran. A steady run never read over and still does not; no window reads
/// more than a tick over, on the loop and on the ticks beside the drawing.
#[test]
fn a_stalled_frame_leaves_no_burst_that_a_time_panel_window_reads_above_the_target() {
    for overlap in [false, true] {
        let (steady, _, target) = tps_readings_around_a_stall(overlap, 1.0 / 60.0, 240);
        let steady_peak = steady[60..].iter().copied().fold(0.0_f32, f32::max);
        assert!(
            steady_peak <= target + 1.0,
            "overlap {overlap}: a steady run read {steady_peak} of {target}"
        );
        let mut worst = 0.0_f32;
        let mut burst = 0;
        for at in 230..262 {
            let (readings, ticks, target) = tps_readings_around_a_stall(overlap, 0.2, at);
            worst = worst.max(readings[at..].iter().copied().fold(0.0_f32, f32::max) - target);
            burst = burst.max(ticks);
        }
        assert!(
            burst <= 6,
            "overlap {overlap}: the stalled frame ran {burst} ticks"
        );
        // One tick in a window of half a second is 2 tps.
        assert!(
            worst <= 2.0,
            "overlap {overlap}: the worst window read {worst} tps over the target"
        );
    }
}

#[test]
fn ticks_run_beside_the_drawing_are_the_ticks_the_loop_would_have_run() {
    let mut plain = overlap_app(9_010, 40, false, 0.010, 0);
    // The model frames are the ordinary ones: they owe all of their time (SPEC-044 bounds only the frames far above the usual).
    plain.frame_pace.adopt(0.05);
    let mut beside = overlap_app(9_010, 40, true, 0.010, 0);
    beside.frame_pace.adopt(0.05);
    plain.set_target_speed(3.0);
    beside.set_target_speed(3.0);
    let mut handed = 0;
    for frame in 0..60 {
        plain.advance(0.05);
        beside.advance(0.05);
        beside.begin_frame();
        beside.dispatch_overlapped_ticks();
        handed += u32::from(beside.ticks_in_flight);
        beside.join_overlapped_ticks();
        assert_eq!(beside.sim_ticks, plain.sim_ticks, "frame {frame}");
    }
    assert!(
        handed > 50,
        "only {handed} of the frames' ticks went to the helper"
    );
    assert!(beside.sim_ticks > 100, "{} ticks", beside.sim_ticks);
    // The same ticks, one after the other: the same world.
    assert_eq!(
        state_fingerprint(&beside.world),
        state_fingerprint(&plain.world)
    );
    assert_eq!(beside.world_tick(), plain.world_tick());
    assert!((beside.accumulator - plain.accumulator).abs() < 1e-9);
    // The time panel counted every tick that ran.
    assert!((beside.time_keeper.tps() - plain.time_keeper.tps()).abs() < 1e-3);
}

#[test]
fn a_world_on_the_helper_is_home_before_anything_reads_it() {
    let mut app = overlap_app(9_011, 40, true, 0.010, 0);
    app.set_target_speed(3.0);
    // The first frame has no cost to go by and runs its ticks itself.
    app.advance(0.05);
    assert!(!app.ticks_deferred);
    app.advance(0.05);
    assert!(app.ticks_deferred, "the owed ticks wait for the dispatch");
    let ticks = app.sim_ticks;
    app.dispatch_overlapped_ticks();
    assert!(app.ticks_in_flight);
    assert_eq!(
        app.world.bibites.len(),
        0,
        "a husk stands in while the ticks run"
    );
    // Whatever reads the world brings it home first: the scene build, the input, the next frame.
    app.rebuild_scene();
    assert!(!app.ticks_in_flight);
    assert!(!app.world.bibites.is_empty());
    assert!(app.sim_ticks > ticks);
    for read in 0..3 {
        app.advance(0.05);
        app.dispatch_overlapped_ticks();
        assert!(app.ticks_in_flight);
        match read {
            0 => app.handle_input(&FrameInput::default()),
            1 => app.refresh_overlay(0.0),
            _ => app.advance(0.05),
        }
        assert!(!app.ticks_in_flight, "read {read}");
        assert!(!app.world.bibites.is_empty(), "read {read}");
    }
}

#[test]
fn the_ticks_beside_the_drawing_get_the_frames_room_less_what_came_before_them() {
    use std::time::{Duration, Instant};
    // A tick costs 20 ms; the minimum of 15 frames a second gives a frame 66.7 ms.
    let mut app = overlap_app(9_012, 40, true, 0.020, 15);
    // The model frames are the ordinary ones: they owe all of their time (SPEC-044 bounds only the frames far above the usual).
    app.frame_pace.adopt(0.25);
    app.set_target_speed(100.0);
    app.advance(0.25);
    assert!(!app.ticks_deferred, "no cost to go by yet");
    // Nothing came before the ticks: 3 ticks fit (20, 40, 60 ms).
    app.advance(0.25);
    app.frame_started = Some(Instant::now());
    let before = app.sim_ticks;
    app.dispatch_overlapped_ticks();
    app.join_overlapped_ticks();
    assert_eq!(app.sim_ticks - before, 3);
    // The frame spent 40 ms before the ticks started: 26.7 ms are left, one tick (the first always runs).
    app.advance(0.25);
    app.frame_started = Instant::now().checked_sub(Duration::from_millis(40));
    let before = app.sim_ticks;
    app.dispatch_overlapped_ticks();
    app.join_overlapped_ticks();
    assert_eq!(app.sim_ticks - before, 1);
    // Only what came before the ticks is taken off the room (the drawing and the wait for the display run beside them): a frame
    // that spent 5 ms before them leaves room for three.
    app.advance(0.25);
    app.frame_started = Instant::now().checked_sub(Duration::from_millis(5));
    let before = app.sim_ticks;
    app.dispatch_overlapped_ticks();
    app.join_overlapped_ticks();
    assert_eq!(app.sim_ticks - before, 3);
}

#[test]
fn a_cheap_world_hands_its_ticks_over_as_well() {
    // Multithreading always runs: the ticks of a world of eight bibites (20 microseconds each) go to the helper too, from the
    // second frame on (the first one has no cost to go by).
    let mut app = overlap_app(9_013, 8, true, 0.000_02, 0);
    app.set_target_speed(3.0);
    app.advance(0.05);
    assert!(!app.ticks_deferred, "no cost to go by yet");
    let mut handed = 0;
    for frame in 0..20 {
        app.advance(0.05);
        assert!(app.ticks_deferred, "frame {frame}");
        app.dispatch_overlapped_ticks();
        handed += u32::from(app.ticks_in_flight);
        app.join_overlapped_ticks();
    }
    assert_eq!(handed, 20);
    assert!(app.sim_ticks > 50);
}

/// One frame of a model machine in the window: the frame's owed ticks, the hand-over, the drawing and the display taking `beside` seconds beside the ticks (a
/// big window on a modest graphics card), the join. Returns the frame's length (nothing came before the ticks in the model): the longer of the two.
fn model_window_frame(app: &mut App, frame_dt: f64, beside: f64) -> f64 {
    app.model_beside_secs = Some(beside);
    app.advance(frame_dt as f32);
    app.begin_frame();
    app.dispatch_overlapped_ticks();
    app.join_overlapped_ticks();
    beside.max(app.last_tick_secs)
}

/// Runs `frames` frames of a model machine and returns (simulated seconds per real second over the second half, the frame rate over it).
fn model_window_speed(app: &mut App, frames: usize, beside: f64) -> (f64, f64) {
    let (mut dt, mut time) = (0.01_f64, 0.0_f64);
    let (mut ticks_then, mut time_then) = (0_u64, 0.0_f64);
    for frame in 0..frames {
        if frame == frames / 2 {
            (ticks_then, time_then) = (app.sim_ticks, time);
        }
        dt = model_window_frame(app, dt, beside);
        time += dt;
    }
    let fixed = f64::from(app.world.settings.fixed_dt());
    let seconds = time - time_then;
    (
        (app.sim_ticks - ticks_then) as f64 * fixed / seconds,
        (frames - frames / 2) as f64 / seconds,
    )
}

/// The testers' "at 4K it does not let you go fast, but as soon as the window is smaller it goes super fast (4,200 bibites at 3x)": the ticks run beside the drawing
/// and the display, so a window whose drawing takes long (a 4K window on a modest graphics card: 10 frames a second and less) costs the simulation nothing as long as
/// the ticks fit in the drawing. The minimum-FPS rule used to slow the simulation to a tenth below 13 frames a second as if the ticks held the frames up (they did
/// in the game, where ticks and drawing take turns), and the ticks' room was a frame of the minimum's length whatever the frame really took.
#[test]
fn a_slow_display_does_not_slow_the_simulation_down() {
    for beside in [0.005_f64, 0.04, 0.08, 0.2] {
        // A tick takes 4 ms: 3x of 30 ticks a second is 90 ticks, 0.36 s of every second.
        let mut app = overlap_app(9_020, 40, true, 0.004, 15);
        app.set_target_speed(3.0);
        let (speed, fps) = model_window_speed(&mut app, 1_200, beside);
        assert!(
            speed > 2.85,
            "drawing and display {} ms ({fps:.1} frames a second): the simulation ran at x{speed:.2}",
            beside * 1000.0
        );
        assert_eq!(
            app.engine_speed(),
            3.0,
            "drawing and display {} ms: the time scale was lowered",
            beside * 1000.0
        );
    }
}

/// The rule still works when the ticks ARE what holds the frames up: 20 ms a tick, a quick display and 10x asked for.
#[test]
fn ticks_that_outlast_the_drawing_still_hold_the_frame_rate_near_the_minimum() {
    let mut app = overlap_app(9_021, 40, true, 0.020, 15);
    app.set_target_speed(10.0);
    let (speed, fps) = model_window_speed(&mut app, 1_200, 0.005);
    assert!(
        (12.0..=19.0).contains(&fps),
        "frames a second {fps:.1}: held near the minimum of 15"
    );
    // 20 ms a tick is at most 50 ticks a second, 1.7 simulated seconds a second at 30; the asked-for 10x is far out of reach.
    assert!(
        (0.9..=1.8).contains(&speed),
        "simulated seconds per second {speed:.2}"
    );
    assert_eq!(app.speed, 10.0, "the slider keeps what was asked for");
}

/// A time scale the rule lowered while the ticks held the frames up comes back when they no longer do (a slow display, ticks that fit in its drawing).
#[test]
fn a_time_scale_lowered_for_slow_ticks_recovers_under_a_slow_display() {
    let mut app = overlap_app(9_022, 40, true, 0.004, 15);
    app.set_target_speed(3.0);
    app.engine_fraction = 0.2;
    let (speed, _) = model_window_speed(&mut app, 1_200, 0.1);
    assert!(speed > 2.85, "x{speed:.2}");
    assert_eq!(app.engine_speed(), 3.0);
}

/// The top time speed in a world whose ticks cost almost nothing (pellets at rest: tens of microseconds): 100x of the world's ticks a second is more than 32
/// ticks in a 60 Hz frame, and the old cap (32 a frame) held it to 64x.
#[test]
fn cheap_ticks_are_not_held_to_32_a_frame_at_the_top_time_speed() {
    let mut app = overlap_app(9_023, 40, true, 0.0001, 15);
    app.set_target_speed(100.0);
    let (speed, fps) = model_window_speed(&mut app, 600, 1.0 / 60.0);
    assert!(speed > 95.0, "x{speed:.1} at {fps:.1} frames a second");
    assert!(app.catchup_cap() > MAX_CATCHUP_TICKS);
    // Ticks that cost what a world of bibites costs keep the old cap.
    let mut slow = overlap_app(9_024, 40, true, 0.004, 15);
    slow.set_target_speed(100.0);
    let _ = model_window_speed(&mut slow, 100, 1.0 / 60.0);
    assert_eq!(slow.catchup_cap(), MAX_CATCHUP_TICKS);
}

#[test]
fn pause_and_single_step_advance_exactly_one_tick() {
    let mut app = App::new(synthetic(5, 8), Vec2::new(800.0, 600.0), None);
    app.handle_input(&FrameInput {
        toggle_pause: true,
        ..FrameInput::default()
    });
    assert!(app.paused);
    let tick_before = app.world_tick();
    app.handle_input(&FrameInput {
        step: true,
        ..FrameInput::default()
    });
    assert_eq!(app.world_tick(), tick_before + 1);
    app.advance(1.0);
    assert_eq!(app.world_tick(), tick_before + 1, "paused world advanced");
}

#[test]
fn catch_up_is_capped() {
    let mut app = App::new(synthetic(6, 8), Vec2::new(800.0, 600.0), None);
    // Without a minimum FPS only the cap limits the ticks of a frame (with one, the frame's room does too).
    app.prefs.min_fps = 0;
    app.speed = 8.0;
    // A 250 ms frame at 8× speed would be 60 ticks; the cap is 32.
    app.advance(0.25);
    assert!(app.sim_ticks <= u64::from(MAX_CATCHUP_TICKS));
    assert!(app.sim_ticks > 0);
}

#[test]
fn clicking_selects_the_nearest_bibite() {
    let mut app = App::new(synthetic(7, 8), Vec2::new(800.0, 600.0), None);
    let (id, _, motion) = app
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("spawned bibites");
    let screen = app.camera.world_to_screen(motion.pos);
    app.handle_input(&FrameInput {
        cursor: screen,
        primary_pressed: true,
        primary_down: true,
        primary_released: true,
        ..FrameInput::default()
    });
    assert_eq!(app.selected, Some(id));
    let panel = app.selection.as_ref().expect("selection panel");
    assert_eq!(panel.target, SelectionTarget::Bibite(id));
    assert!(panel.brain_nodes > 0);
}

#[test]
fn scene_culls_and_lods_distant_bodies() {
    use crate::render::{GRID_AXIS, GRID_LINE, Primitive, SceneOptions};

    let mut app = App::new(synthetic(3, 120), Vec2::new(1280.0, 800.0), None);
    let anchor = app
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("spawned bibite")
        .2
        .pos;

    // Zoomed in hard on one bibite: bodies outside the view are culled.
    app.camera = Camera::new(anchor, 8.0, Vec2::new(1280.0, 800.0));
    app.rebuild_scene();
    let visible_capsules = app
        .scene
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Capsule { .. }))
        .count();
    assert!(visible_capsules >= 1, "anchor bibite must be in view");
    assert!(
        visible_capsules < app.world.bibites.len(),
        "culling did not remove off-screen bibites ({} of {})",
        visible_capsules,
        app.world.bibites.len()
    );

    // Grid on/off changes the primitive count (and grid lines are lines).
    let counts = |grid: bool| {
        let mut scene = Scene::new();
        build_scene(
            &mut scene,
            &app.world,
            &app.camera,
            None,
            &SceneOptions {
                grid,
                ..SceneOptions::default()
            },
            None,
            None,
        );
        scene.primitives
    };
    let with_grid = counts(true);
    let without_grid = counts(false);
    assert!(
        with_grid.len() > without_grid.len(),
        "grid toggle did not add primitives"
    );
    assert!(with_grid.iter().any(|primitive| matches!(
        primitive,
        Primitive::Line { color, .. } if *color == GRID_LINE || *color == GRID_AXIS
    )));

    // Zoomed all the way out: organ detail is LOD'd away, so no mouth bars
    // (grid disabled, so the scene contains no line primitives at all).
    let mut far = Scene::new();
    build_scene(
        &mut far,
        &app.world,
        &Camera::new(anchor, 0.05, Vec2::new(1280.0, 800.0)),
        None,
        &SceneOptions {
            zones: false,
            pellets: false,
            pheromones: false,
            grid: false,
            fov: false,
            targets: false,
            pheromone_strength: 0.1,
        },
        None,
        None,
    );
    assert!(
        !far.primitives
            .iter()
            .any(|primitive| matches!(primitive, Primitive::Line { .. })),
        "tiny bodies should not draw organ detail"
    );
}

#[test]
fn screenshot_renders_a_non_trivial_world() {
    // Headless proof that rendering works in CI: build a starter world, run
    // it for two simulated seconds, rasterise one frame without a display and
    // assert the image contains real content (bodies, plants, zone tints).
    let mut app = App::new(synthetic(12_345, 64), Vec2::new(960.0, 600.0), None);
    for _ in 0..120 {
        app.advance(1.0 / 60.0);
    }
    app.refresh_overlay(0.0);
    app.rebuild_scene();
    assert!(
        app.scene.len() > 8,
        "scene should contain world/zone/sprite content, got {}",
        app.scene.len()
    );

    let image = crate::render::render_scene(&app.scene, &app.camera, 960, 600, 2, &[]);
    let stats = image.stats();
    assert_eq!((stats.width, stats.height), (960, 600));
    assert!(
        stats.non_background > 150_000,
        "image looks blank: {stats:?}"
    );
    assert!(stats.distinct_colors > 20, "image is flat: {stats:?}");
    assert!(stats.green > 300, "no plant/zone greens: {stats:?}");
    assert!(stats.bright > 200, "no bright bodies/eggs: {stats:?}");
    assert!(stats.mean_luma > 4.0, "image is too dark: {stats:?}");

    let path = screenshot_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create target dir");
    }
    image.write_png(&path).expect("write screenshot PNG");
    let bytes = std::fs::metadata(&path).expect("screenshot exists").len();
    assert!(bytes > 10_000, "PNG is suspiciously small: {bytes} bytes");
    eprintln!("viewer screenshot written to {}", path.display());
}

/// `target/viewer-screenshot.png`, resolved from the crate directory (where
/// `cargo test` runs).
fn screenshot_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("viewer-screenshot.png")
}

/// SPEC-035: below 1x the window runs one tick of `1 / sim_tps` per tick unless the game's slow motion is chosen.
#[test]
fn slow_motion_below_one_x_is_constant_by_default_and_the_world_runs_at_the_engine_speed() {
    let mut app = App::new(synthetic(9_020, 24), Vec2::new(1280.0, 800.0), None);
    app.prefs.min_fps = 0;
    let sim_tps = app.world.settings.sim_tps as f32;
    app.set_target_speed(0.5);
    for _ in 0..180 {
        app.advance(1.0 / 60.0);
        assert!(app.world.steps_last_tick() <= 1);
    }
    assert_eq!(app.world.slow_motion(), SlowMotionMode::Constant);
    assert_eq!(app.world.speed(), 0.5, "the world runs at the engine speed");
    let keeper = &app.time_keeper;
    assert!(
        (keeper.tps() - 0.5 * sim_tps).abs() < 2.0,
        "tps {} of {}",
        keeper.tps(),
        0.5 * sim_tps
    );
    assert!(
        (keeper.sim_seconds_per_second() - 0.5).abs() < 0.05,
        "sim/real {}",
        keeper.sim_seconds_per_second()
    );
}

/// SPEC-035 D4: in the game's slow motion a tick of the window is the game's steps, and the time panel counts steps as `TimeKeeper.FixedUpdate`
/// counts `FixedUpdate`s: at 0.5x the game shows the ticks per second of 1x and half a simulated second per real second.
#[test]
fn vanilla_slow_motion_runs_the_games_steps_and_the_time_panel_counts_them() {
    let mut app = App::new(synthetic(9_021, 24), Vec2::new(1280.0, 800.0), None);
    app.prefs.min_fps = 0;
    app.slow_motion = SlowMotionMode::Vanilla;
    let sim_tps = app.world.settings.sim_tps as f32;
    app.set_target_speed(0.5);
    for _ in 0..180 {
        app.advance(1.0 / 60.0);
    }
    assert_eq!(app.world.slow_motion(), SlowMotionMode::Vanilla);
    assert_eq!(app.world.steps_last_tick(), 2);
    let keeper = &app.time_keeper;
    assert!(
        (keeper.tps() - sim_tps).abs() < 2.5,
        "tps {} of {sim_tps}",
        keeper.tps()
    );
    assert!(
        (keeper.sim_seconds_per_second() - 0.5).abs() < 0.05,
        "sim/real {}",
        keeper.sim_seconds_per_second()
    );
    // At 1x a tick is one step again.
    app.set_target_speed(1.0);
    for _ in 0..30 {
        app.advance(1.0 / 60.0);
    }
    assert_eq!(app.world.steps_last_tick(), 1);
}

#[test]
fn vanilla_slow_motion_ticks_beside_the_drawing_are_the_loops_ticks() {
    let mut plain = overlap_app(9_022, 40, false, 0.002, 0);
    let mut beside = overlap_app(9_022, 40, true, 0.002, 0);
    for app in [&mut plain, &mut beside] {
        app.slow_motion = SlowMotionMode::Vanilla;
        app.set_target_speed(0.3);
    }
    for frame in 0..90 {
        plain.advance(0.05);
        beside.advance(0.05);
        beside.begin_frame();
        beside.dispatch_overlapped_ticks();
        beside.join_overlapped_ticks();
        assert_eq!(beside.sim_ticks, plain.sim_ticks, "frame {frame}");
    }
    assert!(beside.sim_ticks > 20, "{} ticks", beside.sim_ticks);
    assert_eq!(beside.world.slow_motion(), SlowMotionMode::Vanilla);
    assert_eq!(
        state_fingerprint(&beside.world),
        state_fingerprint(&plain.world)
    );
    assert!((beside.time_keeper.tps() - plain.time_keeper.tps()).abs() < 1e-3);
    // At 0.3x the steps run at the rate of 1x: the panel counts them, not the ticks.
    let sim_tps = beside.world.settings.sim_tps as f32;
    assert!(
        (beside.time_keeper.tps() - sim_tps).abs() < 3.0,
        "tps {} of {sim_tps}",
        beside.time_keeper.tps()
    );
}

/// One frame of a model machine whose UI (an open panel, a selected or followed bibite, a menu over the world) costs `ui` seconds before the frame's ticks are
/// handed over, as the window does it: the UI is built from the world first, then the ticks run beside the drawing.
fn model_window_frame_with_ui(app: &mut App, frame_dt: f64, beside: f64, ui: f64) -> f64 {
    app.model_beside_secs = Some(beside);
    app.advance(frame_dt as f32);
    app.begin_frame();
    app.frame_started =
        std::time::Instant::now().checked_sub(std::time::Duration::from_secs_f64(ui));
    app.note_ui_time(ui);
    app.dispatch_overlapped_ticks();
    app.join_overlapped_ticks();
    ui + beside.max(app.last_tick_secs)
}

fn model_window_speed_with_ui(app: &mut App, frames: usize, beside: f64, ui: f64) -> f64 {
    let (mut dt, mut time) = (0.01_f64, 0.0_f64);
    let (mut ticks_then, mut time_then) = (0_u64, 0.0_f64);
    for frame in 0..frames {
        if frame == frames / 2 {
            (ticks_then, time_then) = (app.sim_ticks, time);
        }
        dt = model_window_frame_with_ui(app, dt, beside, ui);
        time += dt;
    }
    let fixed = f64::from(app.world.settings.fixed_dt());
    (app.sim_ticks - ticks_then) as f64 * fixed / (time - time_then)
}

/// SPEC-040 etapa 4, the user's report: the ticks per second fell when a panel opened (settings animator, simulation settings, the bibite's panel) or the camera
/// followed a bibite. Those cost the UI milliseconds every frame, and the minimum-FPS rule slowed the simulation for frames the ticks did not make slow (and the
/// ticks' room lost the UI's time). With the UI's time left out, a costly UI takes nothing off the time scale.
#[test]
fn an_open_panel_does_not_slow_the_simulation_down() {
    // 4 ms a tick and 3x asked for: 0.36 s of ticks in every second, well within reach.
    let mut plain = overlap_app(9_040, 40, true, 0.004, 15);
    plain.set_target_speed(3.0);
    let without = model_window_speed_with_ui(&mut plain, 1_200, 0.01, 0.0);
    for ui in [0.005_f64, 0.03, 0.06] {
        let mut app = overlap_app(9_040, 40, true, 0.004, 15);
        app.set_target_speed(3.0);
        let with = model_window_speed_with_ui(&mut app, 1_200, 0.01, ui);
        assert!(
            with > 0.9 * without,
            "UI {} ms a frame: the simulation ran at x{with:.2} against x{without:.2} with nothing open",
            ui * 1000.0
        );
        assert_eq!(
            app.engine_speed(),
            3.0,
            "UI {} ms a frame: the time scale was lowered",
            ui * 1000.0
        );
    }
}

/// SPEC-042 etapa 4, the user's report: with some 70 bibites the speed read x50 to x80, fell now and then to x10 or x20 and climbed back slowly. The ticks fill
/// their room every frame (a high time speed), so the frames wait for them; a frame held up by something else (a stall of the machine, the autosave: `stall`
/// seconds before the ticks are handed over, every `every` frames) dragged a half second's frame rate under the minimum, and the minimum-FPS rule cut the time
/// scale in proportion although the ticks of a frame fit in a frame of the minimum. Returns the lowest time scale of the second half.
fn lowest_speed_with_stalls(stall: f64, every: usize) -> f32 {
    let mut app = overlap_app(9_042, 70, true, 0.004, 15);
    app.set_target_speed(20.0);
    let (frames, beside) = (1_200, 0.01);
    let mut dt = 0.01_f64;
    let mut lowest = f32::MAX;
    for frame in 0..frames {
        let hold = if frame % every == every - 1 {
            stall
        } else {
            0.0
        };
        app.model_beside_secs = Some(beside);
        app.advance(dt as f32);
        app.begin_frame();
        app.frame_started =
            std::time::Instant::now().checked_sub(std::time::Duration::from_secs_f64(hold));
        app.dispatch_overlapped_ticks();
        app.join_overlapped_ticks();
        dt = hold + beside.max(app.last_tick_secs);
        if frame >= frames / 2 {
            lowest = lowest.min(app.engine_speed());
        }
    }
    lowest
}

#[test]
fn a_stalled_frame_does_not_cut_the_time_scale_when_the_ticks_fit() {
    for (stall, every) in [(0.25_f64, 20_usize), (0.5, 40), (0.1, 5)] {
        let lowest = lowest_speed_with_stalls(stall, every);
        assert_eq!(
            lowest,
            20.0,
            "a stall of {} ms every {every} frames cut the time scale to x{lowest:.2}",
            stall * 1000.0
        );
    }
}

/// SPEC-041 etapa 2, the user's report: corpses counted in the save panel's "Number of Bibites". `SaveGamePanel.OpenPanel` shows `BibiteTracker.bibites.Count +
/// eggs.Count`, and `BibiteBody.Die` takes the bibite out of the tracker while its corpse stays in the world.
#[test]
fn the_save_panel_does_not_count_corpses_as_bibites() {
    let mut app = App::new(synthetic(9_041, 12), Vec2::new(800.0, 600.0), None);
    let ids: Vec<_> = app.world.bibites.iter().map(|(id, _)| id).take(4).collect();
    for id in ids {
        assert!(app.world.kill_bibite(id));
    }
    app.world.step_death_resolution();
    let corpses = app
        .world
        .bibites
        .iter()
        .filter(|(_, record)| record.body.dead)
        .count();
    assert_eq!(corpses, 4, "the killed bibites stay as corpses");
    let live = app.world.bibites.len() - corpses;
    let panel = crate::save_panel::SavePanel::open(&app);
    assert_eq!(panel.bibites, live + app.world.eggs.len());
}

/// SPEC-044 etapa 1 (a): a frame whose drawing stalled (here 0.5 s beside the ticks) does not teach the pacing that the display is slow: the room of the batches
/// that follow stays what the ordinary frames made it.
#[test]
fn a_stalled_frame_does_not_widen_the_room_of_the_batches_after_it() {
    let mut app = overlap_app(9_044, 40, true, 0.004, 15);
    app.frame_pace.adopt(0.016);
    app.set_target_speed(3.0);
    let frame = |app: &mut App, beside: f64| {
        app.model_beside_secs = Some(beside);
        app.advance(0.016);
        app.begin_frame();
        app.dispatch_overlapped_ticks();
        app.join_overlapped_ticks();
    };
    for _ in 0..80 {
        frame(&mut app, 0.008);
    }
    let learned = app.overlap_hidden;
    assert!((learned - 0.008).abs() < 1e-3, "learned {learned}");
    frame(&mut app, 0.5);
    assert_eq!(app.overlap_hidden, learned, "a stall taught the display");
    // A display that really is slow is learned all the same.
    for _ in 0..8 {
        frame(&mut app, 0.2);
    }
    assert!(app.overlap_hidden > 0.1, "{}", app.overlap_hidden);
}

/// SPEC-044 etapa 1 (c): the ticks of a batch are counted over the time they ran, so a window that closes in the middle of the batch takes only
/// the ticks that ran before it.
#[test]
fn the_ticks_of_a_batch_are_counted_when_they_ran() {
    use crate::time_keeper::{TimeKeeper, UPDATE_INTERVAL};
    let mut keeper = TimeKeeper::new(0.0);
    // A window of ticks, one per 50 ms, up to the half second.
    keeper.fixed_tick(0.0, 0.02);
    for i in 1..10 {
        keeper.fixed_tick(f64::from(i) * 0.05, 0.02);
    }
    assert_eq!(keeper.tps(), 0.0, "the window is still open");
    // A batch of 10 ticks that ran during the next 0.5 s, handed in at once: the window that closes at 0.5 s reads the ticks that ran before
    // it, not the whole batch.
    keeper.fixed_ticks_spread(0.45, 0.95, 10, 0.02);
    let read = keeper.tps();
    assert!(
        read > 0.0 && read <= 12.0 / UPDATE_INTERVAL as f32,
        "{read}"
    );
    // A tick is never counted earlier than the last one was.
    let mut keeper = TimeKeeper::new(0.0);
    keeper.fixed_tick(0.0, 0.02);
    keeper.fixed_tick(1.0, 0.02);
    keeper.fixed_tick(0.5, 0.02);
    assert!(keeper.tps().is_finite());
}
