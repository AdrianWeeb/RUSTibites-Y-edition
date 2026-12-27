//! SPEC-039: the hand-drawn panels (those that are not captured nodes `ui_layout::relayout` moves) in every window of the D5 matrix.
//!
//! `UiFrame::scaler` makes the canvas `window / (min(h / 1080, w / 1920) * UIScale)`, so it measures 1920 x 1080 only in a 16:9 window at UI scale 1.
//! A panel that writes its place in reference pixels (`1080 - ...`, `960`, `width / 1920`) leaves the canvas elsewhere. The audit draws each panel in
//! each window and lists every rectangle drawn, or hit zone, that falls outside the window.

use bibites_core::math::Vec2;
use bibites_core::settings::BibiteSpawn;
use bibites_io::storage::StoragePaths;

use crate::app::{App, LoadedWorld};
use crate::ui::{UiAction, UiAssets, UiDraw, UiFrame, set_ui_scale_settings};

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

    let mut app = app_in("legend", width, height);
    app.panels.open(crate::ui::PanelKind::Graphs);
    app.graphs_legend_open = true;
    let mut frame = new_frame();
    crate::hud::draw_graphs(&mut frame, &ui, None, &app, width, height);
    panels.push(("graphs legend", frame));

    let mut app = app_in("editor", width, height);
    app.select_first();
    app.open_template_editor_for_selection();
    let mut frame = new_frame();
    crate::template_editor_ui::draw(&mut frame, &app, &ui, None, width, height);
    panels.push(("template editor", frame));

    panels
}

/// The panels stage 3 adds to the audit (not in [`panels_in`]: the capture's golden list of test 2 is of those): the Brain tab of the editor and
/// the pause menu and the pop-ups and tooltips of stage 4.
fn later_panels_in(width: f32, height: f32) -> Vec<(&'static str, UiFrame)> {
    let ui = UiAssets::empty();
    let new_frame = || UiFrame::new(UiFrame::scaler(width, height));
    let mut panels = Vec::new();

    let mut app = app_in("editor_brain", width, height);
    app.select_first();
    app.open_template_editor_for_selection();
    if let Some(session) = app.bibite_editor.as_mut() {
        session.view.tab = crate::template_editor_ui::Tab::Brain;
    }
    let mut frame = new_frame();
    crate::template_editor_ui::draw(&mut frame, &app, &ui, None, width, height);
    panels.push(("template editor brain", frame));

    let mut app = app_in("pause", width, height);
    app.panels.open(crate::ui::PanelKind::Escape);
    let mut frame = new_frame();
    crate::hud::draw_escape_menu(&mut frame, &ui, None, &app, width, height);
    panels.push(("pause menu", frame));

    // Stage 4: the pop-ups (the world's `Popuholder` scales them by 1.35) and the tooltip at the four corners and the middle of the window.
    let mut frame = new_frame();
    crate::error_popup::emit(
        &mut frame,
        &ui,
        None,
        width,
        height,
        "Corrupted Save",
        "The save could not be read.\nA second line of text that wraps because it is quite long, and a path C:/a/very/long/folder/name/that/does/not/break.bb8",
        1.35,
        UiAction::ClosePanel,
        100,
    );
    panels.push(("error popup", frame));
    let mut frame = new_frame();
    let spec = crate::warning_popup::Spec {
        title: "Delete everything?",
        text: "This cannot be undone and the text is long enough to wrap onto a few lines of the popup.",
        proceed: "Delete",
        checked: false,
        scale: 1.35,
    };
    let actions = crate::warning_popup::Actions {
        cancel: UiAction::ClosePanel,
        proceed: UiAction::ClosePanel,
        toggle: UiAction::ClosePanel,
    };
    crate::warning_popup::emit(&mut frame, &ui, None, width, height, &spec, actions, 200);
    panels.push(("warning popup", frame));
    let body = crate::tooltip::Body {
        header: "A header".to_owned(),
        lines: vec![
            "A line of the tooltip that is fairly long and wraps in its box.".to_owned(),
            "Another.".to_owned(),
        ],
        wrapped: true,
    };
    for (name, at) in [
        ("tooltip top left", (0.0, 0.0)),
        ("tooltip top right", (1.0, 0.0)),
        ("tooltip bottom left", (0.0, 1.0)),
        ("tooltip bottom right", (1.0, 1.0)),
        ("tooltip middle", (0.5, 0.5)),
    ] {
        let mut frame = new_frame();
        crate::tooltip::draw(
            &mut frame,
            &ui,
            &body,
            1.0,
            Vec2::new(width * at.0, height * at.1),
            Vec2::new(width, height),
            &crate::tooltip::measurer(None),
        );
        panels.push((name, frame));
    }

    panels
}

/// D4 (containment) over the whole D5 matrix: every drawn rectangle and hit zone of every hand-drawn panel of the inventory stays in the window.
/// Stage 1 left it red as the baseline; stage 3 turned the editor green and stage 4 adds the pop-ups and tooltips.
#[test]
fn every_hand_drawn_panel_fits_every_canvas() {
    let mut failures = Vec::new();
    for (width, height, scale) in MATRIX {
        set_ui_scale_settings(true, 1.0, scale);
        for (panel, frame) in panels_in(width, height)
            .into_iter()
            .chain(later_panels_in(width, height))
        {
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

/// FNV-1a over the debug text of everything a frame holds (draws, hit zones, actions): the geometry, to the last bit.
fn fingerprint(frame: &UiFrame) -> u64 {
    let text = format!("{:?}|{:?}|{:?}", frame.draws, frame.hits, frame.actions);
    text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// D3: what each panel draws at the capture's canvas (1920 x 1080, UI scale 1), taken before SPEC-039 touched them.
const CAPTURE_GOLDEN: [(&str, u64); 7] = [
    ("hud graphs", 12_452_133_319_220_947_761),
    ("gene analysis", 2_012_462_236_483_508_799),
    ("bibite placer", 6_274_807_198_626_412_958),
    ("pellet placer", 15_367_274_448_982_260_236),
    ("save dialog", 16_510_441_016_003_127_664),
    ("graphs legend", 4_382_509_112_096_737_886),
    ("template editor", 357_829_948_726_465_734),
];

#[test]
fn hand_drawn_panels_are_unchanged_at_the_capture_canvas() {
    set_ui_scale_settings(true, 1.0, 1.0);
    let found: Vec<(&str, u64)> = panels_in(1920.0, 1080.0)
        .iter()
        .map(|(panel, frame)| (*panel, fingerprint(frame)))
        .collect();
    assert_eq!(found.as_slice(), CAPTURE_GOLDEN.as_slice());
}

/// `[x0, y0, x1, y1]` around every drawn rectangle of `frame` that is not the window-wide veil.
fn bounds_without_veil(frame: &UiFrame, width: f32, height: f32) -> [f32; 4] {
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for r in frame.draws.iter().filter_map(covered) {
        if r[2] - r[0] >= width - 1.0 && r[3] - r[1] >= height - 1.0 {
            continue;
        }
        bounds = [
            bounds[0].min(r[0]),
            bounds[1].min(r[1]),
            bounds[2].max(r[2]),
            bounds[3].max(r[3]),
        ];
    }
    bounds
}

fn panel_in(name: &str, width: f32, height: f32, scale: f32) -> UiFrame {
    set_ui_scale_settings(true, 1.0, scale);
    let frame = panels_in(width, height)
        .into_iter()
        .find(|(panel, _)| *panel == name)
        .expect("a panel of the inventory")
        .1;
    set_ui_scale_settings(true, 1.0, 1.0);
    frame
}

#[test]
fn the_placers_hang_from_the_bottom_edge_of_every_canvas() {
    // `PlacerPanels` is anchored bottom left with a 10 offset: its lowest edge is 10 canvas units above the window's bottom.
    for name in ["bibite placer", "pellet placer"] {
        for (width, height, scale) in [
            (1920.0, 1080.0, 1.0),
            (1920.0, 1200.0, 1.0),
            (1024.0, 768.0, 1.0),
            (1920.0, 1080.0, 1.33),
        ] {
            let frame = panel_in(name, width, height, scale);
            set_ui_scale_settings(true, 1.0, scale);
            let s = UiFrame::scaler(width, height);
            set_ui_scale_settings(true, 1.0, 1.0);
            let bounds = bounds_without_veil(&frame, width, height);
            let gap = crate::placer_panel::BOTTOM_GAP * s;
            assert!(
                (bounds[3] - (height - gap)).abs() < 0.01,
                "{name} @ {width}x{height} x{scale}: bottom {} vs {}",
                bounds[3],
                height - gap
            );
            assert!(
                (bounds[0] - 10.0 * s).abs() < 0.01,
                "{name}: the left margin stays"
            );
        }
    }
}

#[test]
fn the_save_dialog_stays_in_the_middle_of_every_canvas() {
    let (cx, cy) = {
        let b = bounds_without_veil(
            &panel_in("save dialog", 1920.0, 1080.0, 1.0),
            1920.0,
            1080.0,
        );
        ((b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5)
    };
    assert!(
        (cx - 960.0).abs() < 0.01,
        "centred across at the capture's canvas"
    );
    for (width, height) in [
        (2560.0, 1080.0),
        (1920.0, 1200.0),
        (1024.0, 768.0),
        (1000.0, 1000.0),
    ] {
        let frame = panel_in("save dialog", width, height, 1.0);
        let s = UiFrame::scaler(width, height);
        let b = bounds_without_veil(&frame, width, height);
        assert!(
            ((b[0] + b[2]) * 0.5 - width * 0.5).abs() < 0.01,
            "{width}x{height}: across"
        );
        // Down it keeps its own offset from the middle (the dialog's rows are not symmetric).
        assert!(
            ((b[1] + b[3]) * 0.5 - (height * 0.5 + (cy - 540.0) * s)).abs() < 0.01,
            "{width}x{height}: down"
        );
    }
}

#[test]
fn the_graphs_page_hangs_from_the_top_middle_and_its_background_fills_the_window() {
    for (width, height) in [(2560.0, 1080.0), (1920.0, 1200.0), (1024.0, 768.0)] {
        let frame = panel_in("hud graphs", width, height, 1.0);
        let s = UiFrame::scaler(width, height);
        // The exit button (the top right of the page's 1920) keeps its 5 under the top and sits (width - 1920 s) / 2 further right.
        let exit = frame
            .hits
            .iter()
            .find(|(id, ..)| *id == 8103)
            .expect("exit button");
        assert!(
            (exit.1.y - 5.0 * s).abs() < 0.01,
            "{width}x{height}: the top bar stays on top"
        );
        assert!(
            (exit.1.x - (1865.0 * s + (width - 1920.0 * s) * 0.5)).abs() < 0.01,
            "{width}x{height}: centred"
        );
        // The dark body reaches both side edges and the bottom.
        let body = frame
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::Rect { pos, size, color } if *color == [47, 47, 47, 255] => {
                    Some([pos.x, pos.y, pos.x + size.x, pos.y + size.y])
                }
                _ => None,
            })
            .next()
            .expect("the body");
        assert_eq!(
            [body[0], body[2], body[3]],
            [0.0, width, height],
            "{width}x{height}"
        );
    }
}

#[test]
fn the_legend_button_and_the_gene_slider_follow_the_page_to_where_it_is() {
    set_ui_scale_settings(true, 1.0, 1.0);
    let (width, height) = (2560.0, 1080.0);
    let mut app = app_in("hover", width, height);
    app.panels.open(crate::ui::PanelKind::Graphs);
    // The "?" button is at (1830, 140) 40 square of the page, 320 further right in a 2560 wide window.
    let on_button = Vec2::new(1830.0 + 320.0 + 20.0, 160.0);
    assert!(crate::hud::graphs_legend_hovered(
        &app, on_button, false, width, height
    ));
    assert!(!crate::hud::graphs_legend_hovered(
        &app,
        Vec2::new(1830.0 + 20.0, 160.0),
        false,
        width,
        height
    ));
    // The slider turns a window x into the page's own unit.
    app.camera.set_screen(Vec2::new(width, height));
    assert!((app.graphs_gene_canvas_x(320.0 + 500.0) - 500.0).abs() < 1e-3);
    app.camera.set_screen(Vec2::new(1920.0, 1080.0));
    assert_eq!(app.graphs_gene_canvas_x(500.0), 500.0);
}

#[test]
fn the_template_editor_hangs_from_the_top_middle_of_every_canvas() {
    // The prefab's `BibiteEditor` is not in the capture (D2): the editor is laid out at 1920 x 1080 and moved by half of what the canvas has more.
    for tab in ["template editor", "template editor brain"] {
        set_ui_scale_settings(true, 1.0, 1.0);
        let find = |width: f32, height: f32| {
            let mut all = panels_in(width, height);
            all.extend(later_panels_in(width, height));
            let frame = all.into_iter().find(|(name, _)| *name == tab).unwrap().1;
            bounds_without_veil(&frame, width, height)
        };
        let capture = find(1920.0, 1080.0);
        // 2560 x 1080: 640 more across, so 320 to the right and the same height.
        let wide = find(2560.0, 1080.0);
        for (index, delta) in [(0, 320.0), (1, 0.0), (2, 320.0), (3, 0.0)] {
            assert!(
                (wide[index] - (capture[index] + delta)).abs() < 0.01,
                "{tab} @ 2560x1080: bound {index} {} vs {}",
                wide[index],
                capture[index] + delta
            );
        }
        // 1920 x 1200 only has more height: the editor keeps its top and its place across, and its panels reach down the 120 more (SPEC-043 D6).
        let tall = find(1920.0, 1200.0);
        assert_eq!(
            tall,
            [capture[0], capture[1], capture[2], capture[3] + 120.0],
            "{tab} @ 1920x1200"
        );
    }
}

#[test]
fn the_editor_pointer_follows_the_editor_to_where_it_is() {
    set_ui_scale_settings(true, 1.0, 1.0);
    let (width, height) = (2560.0, 1080.0);
    let mut app = app_in("pointer", width, height);
    app.select_first();
    app.open_template_editor_for_selection();
    app.camera.set_screen(Vec2::new(width, height));
    // 320 further right than at the capture's canvas.
    assert_eq!(
        app.editor_point(Vec2::new(320.0 + 500.0, 100.0)),
        [500.0, 100.0]
    );
    // A slider held on the track follows the same x (`grab` 0).
    app.begin_slider_hold(None, 0.0);
    assert_eq!(app.slider_x(820.0), Some(500.0));
    // At 1920 x 1080 nothing moves.
    app.camera.set_screen(Vec2::new(1920.0, 1080.0));
    assert_eq!(app.editor_point(Vec2::new(500.0, 100.0)), [500.0, 100.0]);
    // UI scale 1.33: the editor shrinks to the window (scale 1) and nothing moves either.
    set_ui_scale_settings(true, 1.0, 1.33);
    assert_eq!(app.editor_point(Vec2::new(500.0, 100.0)), [500.0, 100.0]);
    set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn the_pause_menu_stays_in_the_middle_of_every_canvas() {
    for (width, height, scale) in MATRIX {
        set_ui_scale_settings(true, 1.0, scale);
        let frame = later_panels_in(width, height)
            .into_iter()
            .find(|(name, _)| *name == "pause menu")
            .unwrap()
            .1;
        let bounds = bounds_without_veil(&frame, width, height);
        set_ui_scale_settings(true, 1.0, 1.0);
        assert!(
            ((bounds[0] + bounds[2]) / 2.0 - width / 2.0).abs() < 0.01
                && ((bounds[1] + bounds[3]) / 2.0 - height / 2.0).abs() < 0.01,
            "{width}x{height} x{scale}: {bounds:?}"
        );
    }
}

#[test]
fn the_inspectors_wheel_zone_follows_the_ui_scaler() {
    set_ui_scale_settings(true, 1.0, 1.0);
    // 1920 x 1080: 450 x 460 at the top right corner.
    let zone = |w: f32, h: f32, x: f32, y: f32| {
        crate::app::inspector_wheel_zone(Vec2::new(w, h), Vec2::new(x, y))
    };
    assert!(zone(1920.0, 1080.0, 1500.0, 100.0) && !zone(1920.0, 1080.0, 1400.0, 100.0));
    assert!(zone(1920.0, 1080.0, 1500.0, 459.0) && !zone(1920.0, 1080.0, 1500.0, 461.0));
    // 1024 x 768 is a 4:3 window: the width sets the scale (0.5333), not the height (`768 / 1080` = 0.711).
    let s = 1024.0 / 1920.0;
    assert!(zone(1024.0, 768.0, 1024.0 - 449.0 * s, 10.0));
    assert!(!zone(1024.0, 768.0, 1024.0 - 451.0 * s, 10.0));
    assert!(zone(1024.0, 768.0, 1000.0, 459.0 * s) && !zone(1024.0, 768.0, 1000.0, 461.0 * s));
    // The UI scale of the settings counts too.
    set_ui_scale_settings(true, 1.0, 1.33);
    assert!(zone(1920.0, 1080.0, 1920.0 - 449.0 * 1.33, 10.0));
    assert!(!zone(1920.0, 1080.0, 1920.0 - 451.0 * 1.33, 10.0));
    set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn the_popups_stay_in_the_middle_of_every_canvas_and_a_tooltip_keeps_to_its_side_of_the_pointer() {
    for (width, height, scale) in MATRIX {
        set_ui_scale_settings(true, 1.0, scale);
        let panels = later_panels_in(width, height);
        set_ui_scale_settings(true, 1.0, 1.0);
        for name in ["error popup", "warning popup"] {
            let frame = &panels.iter().find(|(panel, _)| *panel == name).unwrap().1;
            let bounds = bounds_without_veil(frame, width, height);
            assert!(
                ((bounds[0] + bounds[2]) / 2.0 - width / 2.0).abs() < 0.01
                    && ((bounds[1] + bounds[3]) / 2.0 - height / 2.0).abs() < 0.01,
                "{name} @ {width}x{height} x{scale}: {bounds:?}"
            );
        }
        // The box opens to the side with room: left of a pointer on the right half, above one on the lower half.
        for (name, right, low) in [
            ("tooltip top left", false, false),
            ("tooltip top right", true, false),
            ("tooltip bottom left", false, true),
            ("tooltip bottom right", true, true),
        ] {
            let frame = &panels.iter().find(|(panel, _)| *panel == name).unwrap().1;
            let bounds = bounds_without_veil(frame, width, height);
            let (x, y) = (
                if right { width } else { 0.0 },
                if low { height } else { 0.0 },
            );
            assert!(
                (if right {
                    bounds[2] <= x
                } else {
                    bounds[0] >= x
                }) && (if low { bounds[3] <= y } else { bounds[1] >= y }),
                "{name} @ {width}x{height} x{scale}: {bounds:?}"
            );
        }
    }
}
