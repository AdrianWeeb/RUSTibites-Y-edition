//! SPEC-039: the hand-drawn panels (those that are not captured nodes `ui_layout::relayout` moves) in every window of the D5 matrix.
//!
//! `UiFrame::scaler` makes the canvas `window / (min(h / 1080, w / 1920) * UIScale)`, so it measures 1920 x 1080 only in a 16:9 window at UI scale 1.
//! A panel that writes its place in reference pixels (`1080 - ...`, `960`, `width / 1920`) leaves the canvas elsewhere. The audit draws each panel in
//! each window and lists every rectangle drawn, or hit zone, that falls outside the window.

use bibites_core::math::Vec2;
use bibites_core::settings::BibiteSpawn;
use bibites_io::storage::StoragePaths;

use crate::app::{App, LoadedWorld};
use crate::ui::{UiAssets, UiDraw, UiFrame, set_ui_scale_settings};

/// D5: `(window width, window height, UI scale)`.
const MATRIX: [(f32, f32, f32); 9] = [
    (1920.0, 1080.0, 1.0),
    (2560.0, 1080.0, 1.0),
    (1920.0, 1200.0, 1.0),
    (1024.0, 768.0, 1.0),
    (1600.0, 900.0, 1.0),
    (1280.0, 720.0, 1.0),
    (1000.0, 1000.0, 1.0),
    (1920.0, 1080.0, 0.75),
    (1920.0, 1080.0, 1.33),
];

/// Pixels of slack for the rounding of the layout arithmetic.
const EPS: f32 = 0.75;

/// `[x0, y0, x1, y1]` of what a draw covers; `None` for text and clips (a text has no size here).
fn covered(draw: &UiDraw) -> Option<[f32; 4]> {
    let (pos, size) = match draw {
        UiDraw::Rect { pos, size, .. }
        | UiDraw::Pixels { pos, size, .. }
        | UiDraw::PixelsRegion { pos, size, .. }
        | UiDraw::ImageRegion { pos, size, .. }
        | UiDraw::NineSlice { pos, size, .. }
        | UiDraw::Image { pos, size, .. }
        | UiDraw::ImageTurned { pos, size, .. } => (pos, size),
        _ => return None,
    };
    Some([pos.x, pos.y, pos.x + size.x, pos.y + size.y])
}

/// What of `frame` (drawn rectangles and hit zones) leaves the `width` x `height` window.
fn outside(frame: &UiFrame, width: f32, height: f32) -> Vec<String> {
    let out = |r: [f32; 4]| r[0] < -EPS || r[1] < -EPS || r[2] > width + EPS || r[3] > height + EPS;
    let mut found = Vec::new();
    for (index, draw) in frame.draws.iter().enumerate() {
        if let Some(r) = covered(draw).filter(|r| out(*r)) {
            found.push(format!("draw #{index} {r:?}"));
        }
    }
    for (id, pos, size) in &frame.hits {
        let r = [pos.x, pos.y, pos.x + size.x, pos.y + size.y];
        if out(r) {
            found.push(format!("hit {id} {r:?}"));
        }
    }
    found
}

fn app_in(tag: &str, width: f32, height: f32) -> App {
    let loaded = LoadedWorld::load(None, 31, 8, 1).expect("starter world");
    let mut app = App::new(loaded, Vec2::new(width, height), None);
    let dir = std::env::temp_dir().join(format!(
        "rustibites_canvas_audit_{tag}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    app.storage = StoragePaths::new(dir);
    app
}

/// Every panel of the inventory, drawn in a `width` x `height` window: `(panel, frame)`.
fn panels_in(width: f32, height: f32) -> Vec<(&'static str, UiFrame)> {
    let ui = UiAssets::empty();
    let new_frame = || UiFrame::new(UiFrame::scaler(width, height));
    let mut panels = Vec::new();

    let mut app = app_in("graphs", width, height);
    app.panels.open(crate::ui::PanelKind::Graphs);
    let mut frame = new_frame();
    crate::hud::draw_graphs(&mut frame, &ui, None, &app, width, height);
    panels.push(("hud graphs", frame));
    app.graphs_genes = true;
    let mut frame = new_frame();
    crate::hud::draw_graphs(&mut frame, &ui, None, &app, width, height);
    panels.push(("gene analysis", frame));

    let mut frame = new_frame();
    crate::placer_panel::draw_options(
        &mut frame,
        &BibiteSpawn::game_defaults(),
        None,
        &ui,
        width,
        height,
    );
    panels.push(("bibite placer", frame));
    let mut frame = new_frame();
    crate::placer_panel::draw_pellets(
        &mut frame,
        &crate::app::ToolSettings::default(),
        &ui,
        width,
        height,
    );
    panels.push(("pellet placer", frame));

    let dialog = crate::save_dialog::SaveDialog {
        target: crate::save_dialog::Target::Bibite(bibites_core::ids::BibiteId::from_handle(
            bibites_core::arena::Handle::new(1, 0),
        )),
        name: "Wolf".to_owned(),
        description: "a hunter".to_owned(),
        as_template: false,
        allow_saved: true,
        format_json: false,
        focus: crate::save_dialog::Field::Name,
        previous_pause: false,
        caret: crate::text_field::Caret {
            pos: usize::MAX,
            anchor: None,
        },
    };
    let mut frame = new_frame();
    crate::save_dialog::draw_dialog(&mut frame, &dialog, false, &ui, width, height);
    panels.push(("save dialog", frame));

    let mut app = app_in("editor", width, height);
    app.select_first();
    app.open_template_editor_for_selection();
    let mut frame = new_frame();
    crate::template_editor_ui::draw(&mut frame, &app, &ui, None, width, height);
    panels.push(("template editor", frame));

    panels
}

/// Baseline of SPEC-039 stage 1: red until the panels are anchored (stages 2-4), so the gate skips it; each stage lists what it turned green and the
/// last one drops the `ignore`. Run it with `cargo test -p bibites-view every_hand_drawn -- --ignored`.
#[test]
#[ignore = "SPEC-039 baseline: red until stages 2-4 anchor the panels"]
fn every_hand_drawn_panel_fits_every_canvas() {
    let mut failures = Vec::new();
    for (width, height, scale) in MATRIX {
        set_ui_scale_settings(true, 1.0, scale);
        for (panel, frame) in panels_in(width, height) {
            let found = outside(&frame, width, height);
            if !found.is_empty() {
                failures.push(format!(
                    "{panel} @ {width}x{height} x{scale}: {} outside, first {}",
                    found.len(),
                    found[0]
                ));
            }
        }
    }
    set_ui_scale_settings(true, 1.0, 1.0);
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
