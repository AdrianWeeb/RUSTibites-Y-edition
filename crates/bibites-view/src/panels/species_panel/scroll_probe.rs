use super::*;
use crate::app::{FrameInput, LoadedWorld};

#[test]
#[ignore]
fn lineage_scroll_probe() {
    let Ok(path) = std::env::var("RUSTIBITES_PROBE_SAVE") else {
        return;
    };
    let loaded = LoadedWorld::load(Some(std::path::Path::new(&path)), 1, 0, 1).expect("load");
    let assets = if std::env::var("PROBE_NO_ASSETS").is_ok() {
        None
    } else {
        crate::assets::GameAssets::discover().ok().flatten()
    };
    let mut app = App::new(loaded, Vec2::new(1920.0, 1080.0), assets);
    app.world
        .species
        .set_n_records(app.world.species.n_records().max(5));
    let ui = crate::ui::UiAssets::discover().ok().flatten();
    let empty = UiAssets::empty();
    for mesh in [true, false] {
        app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenLineage)]);
        app.apply_ui_actions(&[UiAction::SelectLineagePanel(!mesh)]);
        let mut times: Vec<(&str, f64)> = Vec::new();
        let at = Vec2::new(900.0, 500.0);
        let mut frame_ms = |app: &mut App, label: &'static str, input: FrameInput| {
            let start = std::time::Instant::now();
            app.handle_input(&input);
            let input_ms = start.elapsed().as_secs_f64() * 1000.0;
            let mut frame = UiFrame::new(1.0);
            emit(
                &mut frame,
                app,
                ui.as_ref().unwrap_or(&empty),
                None,
                1920.0,
                1080.0,
            );
            let total = start.elapsed().as_secs_f64() * 1000.0;
            if total > 10.0 {
                eprintln!(
                    "slow frame {label}: input {input_ms:.1} ms, emit {:.1} ms",
                    total - input_ms
                );
            }
            times.push((label, total));
        };
        frame_ms(
            &mut app,
            "first",
            FrameInput {
                cursor: at,
                ..FrameInput::default()
            },
        );
        for _ in 0..40 {
            frame_ms(
                &mut app,
                "scroll",
                FrameInput {
                    cursor: at,
                    wheel: -1.0,
                    ..FrameInput::default()
                },
            );
        }
        for _ in 0..30 {
            frame_ms(
                &mut app,
                "zoom",
                FrameInput {
                    cursor: at,
                    wheel: 1.0,
                    ctrl_down: true,
                    ..FrameInput::default()
                },
            );
        }
        for _ in 0..30 {
            frame_ms(
                &mut app,
                "zoomout",
                FrameInput {
                    cursor: at,
                    wheel: -1.0,
                    ctrl_down: true,
                    ..FrameInput::default()
                },
            );
        }
        for _ in 0..40 {
            frame_ms(
                &mut app,
                "idle",
                FrameInput {
                    cursor: at,
                    ..FrameInput::default()
                },
            );
        }
        for label in ["first", "scroll", "zoom", "zoomout", "idle"] {
            let mut v: Vec<f64> = times
                .iter()
                .filter(|(l, _)| *l == label)
                .map(|(_, t)| *t)
                .collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            eprintln!(
                "{} {label:>8}: n {:>3} median {:7.2} ms  p90 {:7.2}  max {:7.2}",
                if mesh { "mesh" } else { "tree" },
                v.len(),
                v[v.len() / 2],
                v[(v.len() * 9 / 10).min(v.len() - 1)],
                v[v.len() - 1]
            );
        }
    }
}
