//! SPEC-047 etapa 2: what the serial part of a frame (the scene and the UI, both built before the ticks are handed to the helper) costs with
//! nothing selected and with a bibite selected and followed. Run on demand (the numbers go to the spec's register):
//! `cargo test --release -p bibites-view follow_cost_probe -- --ignored --nocapture --test-threads=1`.

use std::time::{Duration, Instant};

use bibites_core::math::Vec2;

use super::*;
use crate::ui::{InspectorTab, UiAssets};

const FRAMES: usize = 300;

fn median(mut samples: Vec<Duration>) -> f64 {
    samples.sort();
    samples[samples.len() / 2].as_secs_f64() * 1e6
}

/// Median microseconds of the scene and of the UI frame over `FRAMES` frames; `follow` puts the camera on the selected bibite every frame.
fn probe(app: &mut App, runtime: &RuntimeUi, atlas: &UiAssets, follow: bool) -> (f64, f64) {
    let mut scene = Vec::new();
    let mut ui = Vec::new();
    for _ in 0..FRAMES {
        // A tick between frames, so what the inspector shows changes as it does in the game.
        app.world.run(1);
        if follow
            && let Some(pos) = app
                .selected
                .and_then(|id| app.world.bibites.motion(id).map(|motion| motion.pos))
        {
            app.camera.center = pos;
        }
        let started = Instant::now();
        app.rebuild_scene();
        scene.push(started.elapsed());
        let started = Instant::now();
        let frame = runtime.build_frame(app, atlas, 1920.0, 1080.0);
        ui.push(started.elapsed());
        std::hint::black_box(frame);
    }
    (median(scene), median(ui))
}

#[test]
#[ignore = "a measurement, not a check"]
fn follow_cost_probe() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/game/ui_runtime_native.json.gz");
    let mut runtime = RuntimeUi::load_native(&path).expect("the native runtime capture");
    runtime.adopt_native_fixed_sessions();
    let atlas = UiAssets::empty();
    let loaded = crate::app::LoadedWorld::load(None, 31, 800, 1).expect("a world");
    let mut app = App::new(loaded, Vec2::new(1920.0, 1080.0), None);
    app.world.run(120);
    app.show_status_bars = true;
    app.panels.open(crate::ui::PanelKind::Information);
    app.refresh_overlay(0.0);
    println!("bibites: {}", app.world.bibites.iter().count());
    for round in 0..2 {
        let (scene, ui) = probe(&mut app, &runtime, &atlas, false);
        println!(
            "[{round}] nothing selected, Information panel : scene {scene:8.0} us  ui {ui:8.0} us"
        );
    }
    assert!(app.select_first());
    for tab in [
        InspectorTab::Stats,
        InspectorTab::Genes,
        InspectorTab::Brain,
    ] {
        app.open_bibite_panel(tab, false);
        app.refresh_overlay(0.0);
        for round in 0..2 {
            let (scene, ui) = probe(&mut app, &runtime, &atlas, true);
            println!(
                "[{round}] selected + followed, inspector {tab:?}: scene {scene:8.0} us  ui {ui:8.0} us"
            );
        }
    }
}
