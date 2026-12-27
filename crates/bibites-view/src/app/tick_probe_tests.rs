//! SPEC-046: the frame log's tick fields (`tick_probe`) in the three routes, and what they must not change.
use super::*;
use bibites_core::pool_tuner::Arm;
use bibites_core::sim::{Phase, state_fingerprint};
use std::sync::Mutex;

/// The probe is process-wide: the tests that turn it on or off, or read what it collected, run one at a time.
static GUARD: Mutex<()> = Mutex::new(());

fn locked() -> std::sync::MutexGuard<'static, ()> {
    GUARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

const FRAME: f32 = 1.0 / 60.0;

fn synthetic(seed: u64, count: usize) -> LoadedWorld {
    LoadedWorld::load(None, seed, count, 1).expect("starter world")
}

fn app_for(route: &str, seed: u64) -> App {
    let mut app = App::new(synthetic(seed, 24), Vec2::new(800.0, 600.0), None);
    app.prefs.min_fps = 0;
    match route {
        "loop" => {}
        "overlap" => app.overlap_ticks = true,
        "sim-thread" => {
            app.enable_sim_thread();
            let started = std::time::Instant::now();
            while !app.sim.as_mut().is_some_and(|sim| sim.is_ready()) {
                assert!(
                    started.elapsed().as_secs() < 20,
                    "the simulation thread did not start"
                );
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            app.set_target_speed(10.0);
        }
        other => panic!("unknown route {other}"),
    }
    app
}

/// Frames of the window loop (without the UI) until the route has ticked, or twenty seconds have passed.
fn run_frames(app: &mut App, frames: usize, until_ticked: bool) {
    let input = FrameInput::default();
    let started = std::time::Instant::now();
    for _ in 0..frames {
        app.frame_world(&input);
        app.handle_input(&input);
        app.settle_world();
        app.advance(FRAME);
        app.dispatch_overlapped_ticks();
        app.join_overlapped_ticks();
        if until_ticked && app.sim.is_some() {
            if tick_probe::drain_peek() {
                break;
            }
            assert!(started.elapsed().as_secs() < 20, "the worker did not tick");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

#[test]
fn every_route_reports_its_ticks_with_the_log_on() {
    let _guard = locked();
    for route in ["loop", "overlap", "sim-thread"] {
        tick_probe::set_enabled(true);
        let _ = tick_probe::drain();
        let mut app = app_for(route, 9_461);
        run_frames(&mut app, 600, route == "sim-thread");
        let sample =
            tick_probe::drain().unwrap_or_else(|| panic!("route {route}: no ticks were noted"));
        assert!(sample.ticks > 0, "route {route}");
        assert!(sample.nanos > 0, "route {route}: the batches took no time");
        let line = tick_probe::fields(Some(&sample), bibites_sysprobe::current_place());
        for needle in [
            "ticker: ",
            " ticks, ",
            " ms/tick, ",
            "window: cpu ",
            "tuner: now ",
            "ms/tick by way [inline ",
            "probes ",
            "switches ",
            "phases ms/tick: clock ",
        ] {
            assert!(
                line.contains(needle),
                "route {route}: {needle:?} missing from {line}"
            );
        }
        for phase in Phase::ALL {
            assert!(
                line.contains(&format!("{} ", phase.name())),
                "route {route}: phase {}",
                phase.name()
            );
        }
        drop(app);
    }
    tick_probe::set_enabled(false);
}

#[test]
fn the_fields_are_n_a_where_nothing_is_known() {
    let line = tick_probe::fields(None, None);
    assert!(
        line.contains("ticker: 0 ticks, n/a ms/tick, cpu n/a, n/a MHz"),
        "{line}"
    );
    assert!(line.contains("window: cpu n/a, n/a MHz"), "{line}");
    assert!(
        line.contains("tuner: n/a") && line.contains("phases ms/tick: n/a"),
        "{line}"
    );
}

#[test]
fn nothing_is_collected_with_the_log_off() {
    let _guard = locked();
    tick_probe::set_enabled(false);
    let _ = tick_probe::drain();
    for route in ["loop", "overlap", "sim-thread"] {
        let mut app = app_for(route, 9_462);
        run_frames(&mut app, 120, false);
        if route == "sim-thread" {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(
            tick_probe::drain().is_none(),
            "route {route} noted ticks with the log off"
        );
    }
}

#[test]
fn the_probe_changes_neither_the_fingerprint_nor_the_ticks() {
    let _guard = locked();
    let run = |on: bool, route: &str| {
        tick_probe::set_enabled(on);
        let mut app = app_for(route, 9_463);
        app.model_tick_secs = Some(0.0005);
        run_frames(&mut app, 90, false);
        app.join_overlapped_ticks();
        let out = (app.sim_ticks, state_fingerprint(&app.world));
        tick_probe::set_enabled(false);
        out
    };
    for route in ["loop", "overlap"] {
        let off = run(false, route);
        let on = run(true, route);
        assert!(off.0 > 0, "route {route} ticked nothing");
        assert_eq!(off, on, "route {route}: the probe changed the run");
    }
    // The world alone: noting after every tick is a read.
    tick_probe::set_enabled(true);
    let mut noted = synthetic(9_464, 24).world;
    let mut plain = synthetic(9_464, 24).world;
    for _ in 0..60 {
        noted.tick();
        tick_probe::note(&noted, 1, 1);
        plain.tick();
    }
    tick_probe::set_enabled(false);
    let _ = tick_probe::drain();
    assert_eq!(state_fingerprint(&noted), state_fingerprint(&plain));
}

#[test]
fn the_tuner_state_exposed_is_the_one_of_the_world_after_a_forced_change() {
    let _guard = locked();
    tick_probe::set_enabled(true);
    for level in 0..bibites_core::pool_tuner::POOLED_LEVELS as u8 {
        let mut world = synthetic(9_465, 120).world;
        world.set_threads(4);
        let mut gates = world.parallel_gates();
        gates.adaptive = true;
        gates.start_level = level;
        // A change of the gates restarts the tuner from the level asked for (a forced change of way).
        world.set_parallel_gates(gates);
        let _ = tick_probe::drain();
        for _ in 0..40 {
            world.tick();
        }
        tick_probe::note(&world, 40, 1);
        let sample = tick_probe::drain().expect("a sample");
        assert_eq!(sample.arm, world.pool_arm(), "level {level}");
        assert_eq!(sample.stats, world.pool_tuner_stats(), "level {level}");
        assert_eq!(sample.phase_now, *world.phase_timings(), "level {level}");
        let line = tick_probe::fields(Some(&sample), None);
        assert!(
            line.contains(&format!("tuner: now {}", sample.arm.label())),
            "{line}"
        );
        let _ = Arm::Inline;
    }
    tick_probe::set_enabled(false);
}
