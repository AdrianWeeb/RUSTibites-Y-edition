//! SPEC-006: the in-world settings panel and the scenario editor in a canvas that is not the capture's. Everything here runs on tracked assets only (the
//! native runtime capture and the original game's own rectangles in `assets/game/reference/layout_gt`), no `testdata/`.

use std::path::PathBuf;

use bibites_core::math::Vec2;

use super::*;
use crate::scenario_editor::{EditorInput, EditorReflow, EditorState};
use crate::ui::{MenuCommand, UiAction};

fn asset(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/game")
        .join(relative)
}

fn runtime() -> Option<RuntimeUi> {
    RuntimeUi::load_native(&asset("ui_runtime_native.json.gz")).ok()
}

/// The game's own rectangles at a window of `size` (`2560x1080`, `1920x1200`): `(path, captured, game)`, both `[x0, y0, x1, y1]` y up in canvas units.
type Truth = Vec<(String, [f32; 4], [f32; 4])>;

fn truth(size: &str, session: &str) -> Option<(Vec2, Truth)> {
    let file = std::fs::File::open(asset(&format!("reference/layout_gt/{size}.json.gz"))).ok()?;
    let value: serde_json::Value =
        serde_json::from_reader(flate2::read::GzDecoder::new(file)).ok()?;
    let canvas = Vec2::new(
        value["size"][0].as_f64()? as f32,
        value["size"][1].as_f64()? as f32,
    );
    let rect = |entry: &serde_json::Value, from: usize| -> [f32; 4] {
        std::array::from_fn(|i| entry[from + i].as_f64().unwrap_or(0.0) as f32)
    };
    let rows = value["sessions"][session].as_array()?;
    Some((
        canvas,
        rows.iter()
            .map(|entry| {
                (
                    entry[0].as_str().unwrap_or_default().to_owned(),
                    rect(entry, 6),
                    rect(entry, 2),
                )
            })
            .collect(),
    ))
}

/// `[dx, dy, dw, dh]` (top edge y down) the game made of the node whose path ends with `suffix`.
fn game_delta(rows: &Truth, canvas: Vec2, suffix: &str) -> [f32; 4] {
    let (_, old, new) = rows
        .iter()
        .filter(|(path, ..)| path.ends_with(suffix))
        .min_by_key(|(path, ..)| path.len())
        .unwrap_or_else(|| panic!("{suffix} is not in the game's rectangles"));
    [
        new[0] - old[0],
        (canvas.y - new[3]) - (1080.0 - old[3]),
        (new[2] - new[0]) - (old[2] - old[0]),
        (new[3] - new[1]) - (old[3] - old[1]),
    ]
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.5)
}

const SIZES: [&str; 2] = ["2560x1080", "1920x1200"];

#[test]
fn the_generated_screens_chrome_has_the_rectangles_the_game_gives_it() {
    let Some(runtime) = runtime() else {
        eprintln!("skipping: the native runtime capture is absent");
        return;
    };
    let mut compared = 0;
    for size in SIZES {
        for (session, source) in [
            (
                "main_world_dynamic_parameters",
                "main_world_dynamic_parameters",
            ),
            ("main_menu_scenario_editor", "main_menu_scenario_editor"),
        ] {
            let Some((canvas, rows)) = truth(size, session) else {
                continue;
            };
            let paths = runtime.reflow_paths(source, canvas);
            let mut worst = (0.0_f32, String::new());
            let (mut total, mut within) = (0, 0);
            for (path, old, game) in &rows {
                // What the viewer places itself (rows, handles, estimation texts) or the game fills at run time.
                if path.contains("/Content/")
                    || path.ends_with("/Content")
                    || path.ends_with("/Handle")
                    || path.contains("/Estimation/")
                {
                    continue;
                }
                let Some(solved) = paths.solved(path) else {
                    continue;
                };
                let Some(node_old) = paths_native(&runtime, source, path) else {
                    continue;
                };
                // The same node in the capture the viewer holds and in the run of the ground truth.
                if (0..4).any(|i| (node_old[i] - old[i]).abs() > 0.5) {
                    continue;
                }
                let error = (0..4)
                    .map(|i| (solved[i] - game[i]).abs())
                    .fold(0.0, f32::max);
                total += 1;
                within += usize::from(error < 1.5);
                if error > worst.0 {
                    worst = (error, path.clone());
                }
            }
            compared += total;
            assert!(total > 30, "{size} {session}: only {total} nodes compared");
            assert!(
                within as f32 / total as f32 > 0.9,
                "{size} {session}: {within} of {total} nodes within 1.5 px, worst {:.1} at {}",
                worst.0,
                worst.1
            );
        }
    }
    assert!(compared > 0, "no ground truth was found");
}

fn paths_native(runtime: &RuntimeUi, session: &str, path: &str) -> Option<[f32; 4]> {
    fn find(node: &Node, path: &str) -> Option<[f32; 4]> {
        if node.path == path {
            return node.native_rect;
        }
        node.children.iter().find_map(|child| find(child, path))
    }
    runtime
        .session_by_name(session)?
        .canvases
        .iter()
        .find_map(|canvas| find(canvas, path))
}

#[test]
fn the_in_world_panel_grows_taller_with_the_canvas_as_the_game_does() {
    let Some(runtime) = runtime() else {
        eprintln!("skipping: the native runtime capture is absent");
        return;
    };
    let session = "main_world_dynamic_parameters";
    let mut checked = 0;
    for size in SIZES {
        let Some((canvas, rows)) = truth(size, session) else {
            continue;
        };
        checked += 1;
        let game = game_delta(&rows, canvas, "/DynamicSettingsPanel/background");
        let solved = runtime
            .reflow_paths(session, canvas)
            .delta("/DynamicSettingsPanel/background")
            .expect("the panel's background is solved");
        assert!(
            near(solved, game),
            "{size}: the panel's background changes by {solved:?}, the game's by {game:?}"
        );
        let dh = solved[3];
        // The list's geometry follows: its view and its scroll bar end `dh` lower, the hits that the build gives stay inside the panel.
        let grown = crate::dyn_panel::DYN_GEOMETRY.grown(0.0, dh);
        let base = crate::dyn_panel::DYN_GEOMETRY;
        assert_eq!(
            grown.viewport[3],
            base.viewport[3]
                + dh.max(crate::dyn_panel::MIN_VIEW_HEIGHT - (base.viewport[3] - base.viewport[1]))
        );
        let scrollbar_game = game_delta(&rows, canvas, "/SimulationSettings/Scrollbar Vertical");
        assert!(
            (scrollbar_game[3] - dh).abs() < 1.5,
            "{size}: the game's scroll bar grows by {} and the panel by {dh}",
            scrollbar_game[3]
        );
        let panel = crate::dyn_panel::PANEL;
        let dx = canvas.x - 1920.0;
        let bottom = panel[3] + dh;
        let template = runtime
            .session_by_name(session)
            .and_then(|s| {
                fn find(node: &Node) -> Option<&Node> {
                    if node.path.ends_with("/Right Panels/DynamicSettingsPanel") {
                        return Some(node);
                    }
                    node.children.iter().find_map(find)
                }
                s.canvases.iter().find_map(find)
            })
            .expect("the panel");
        let settings = bibites_core::settings::SimSettings::default();
        for tab in 0..4u8 {
            let state = crate::dyn_panel::DynState {
                tab,
                ..Default::default()
            };
            let input = crate::dyn_panel::DynInput {
                reflow: crate::dyn_panel::ListReflow { dw: 0.0, dh },
                settings: &settings,
                state: &state,
                tps_defaults: [30, 30, 30, 30, 30],
                edit: None,
                lists: None,
            };
            let build = crate::dyn_panel::build_with_extras(template, None, &input)
                .expect("the panel builds");
            assert!(!build.hits.is_empty());
            for hit in &build.hits {
                let [x, y, w, h] = hit.rect;
                assert!(
                    x >= panel[0] - 1.0
                        && x + w <= panel[2] + 1.0
                        && y >= panel[1] - 1.0
                        && y + h <= bottom + 1.0,
                    "{size} tab {tab}: {:?} at {:?} is outside the panel {panel:?} (+{dh} tall, {dx} right)",
                    hit.action,
                    hit.rect
                );
            }
        }
    }
    assert!(checked > 0, "no ground truth was found");
}

fn captured_editor(runtime: &RuntimeUi) -> Option<&Node> {
    fn find(node: &Node) -> Option<&Node> {
        if node.path == "UI/ScenarioEditor" {
            return Some(node);
        }
        node.children.iter().find_map(find)
    }
    runtime
        .session_by_name("main_menu_scenario_editor")?
        .canvases
        .iter()
        .find_map(find)
}

#[test]
fn the_scenario_editor_follows_the_canvas_as_the_game_does() {
    let Some(runtime) = runtime() else {
        eprintln!("skipping: the native runtime capture is absent");
        return;
    };
    let session = "main_menu_scenario_editor";
    let mut checked = 0;
    for size in SIZES {
        let Some((canvas, rows)) = truth(size, session) else {
            continue;
        };
        checked += 1;
        let reflow = runtime.editor_reflow(canvas);
        let game = |suffix: &str| game_delta(&rows, canvas, suffix);
        assert!(
            near(reflow.list, game("/Holder/Panels/SimTab/Scroll View")),
            "{size}: list {:?}",
            reflow.list
        );
        assert!(
            (reflow.right_dx - game("/Right Side Buttons/StartButton")[0]).abs() < 1.5,
            "{size}: right buttons {}",
            reflow.right_dx
        );
        assert!(
            (reflow.challenge_dx - game("/LeftSide Buttons/ChallengeOptions")[0]).abs() < 1.5,
            "{size}: challenge button {}",
            reflow.challenge_dx
        );
        assert!(
            near(reflow.preview, game("/Preview Holder/ZonePreview")),
            "{size}: preview {:?}",
            reflow.preview
        );
        // The editor, tab by tab: every click area is inside the canvas, the list's on the left, the buttons where the game has them.
        let captured = captured_editor(&runtime).expect("the captured editor");
        for tab in 0..crate::scenario_editor::TAB_COUNT as u8 {
            let mut state = EditorState::new(
                PathBuf::new(),
                bibites_core::settings::SimSettings::default(),
                bibites_core::world::ScenarioData::default(),
                None,
                String::new(),
                String::new(),
            );
            state.select_tab(tab);
            let measure = |text: &str, px: f32| text.chars().count() as f32 * px * 0.5;
            let input = EditorInput {
                state: &state,
                tps_defaults: [30; 5],
                measure: &measure,
                library: &[],
                reflow,
            };
            let build = crate::scenario_editor::build(captured, &input).expect("the editor builds");
            let list_right = 1129.0 + reflow.list[2] + 1.0;
            for hit in &build.hits {
                let [x, y, w, h] = hit.rect;
                assert!(
                    x >= -0.5 && y >= -0.5 && x + w <= canvas.x + 0.5 && y + h <= canvas.y + 0.5,
                    "{size} tab {tab}: {:?} at {:?} is outside the {canvas:?} canvas",
                    hit.action,
                    hit.rect
                );
                // Rows are in the list (left of the preview), under the header buttons.
                if y > 90.0 && !matches!(hit.action, UiAction::DynTab(_)) && x < 1130.0 {
                    assert!(
                        x + w <= list_right && y + h <= canvas.y - 26.0 + 1.0,
                        "{size} tab {tab}: {:?} at {:?} is outside the list",
                        hit.action,
                        hit.rect
                    );
                }
            }
            let start = build
                .hits
                .iter()
                .find(|hit| matches!(hit.action, UiAction::Menu(MenuCommand::EditorStart)))
                .expect("Start");
            let game_start = rows
                .iter()
                .find(|(path, ..)| path.ends_with("/Right Side Buttons/StartButton"))
                .expect("the game's Start");
            assert!(
                (start.rect[0] - game_start.2[0]).abs() < 1.5
                    && (start.rect[0] + start.rect[2] - game_start.2[2]).abs() < 1.5,
                "{size}: Start answers at {:?}, the game draws it at {:?}",
                start.rect,
                game_start.2
            );
        }
    }
    assert!(checked > 0, "no ground truth was found");
}

#[test]
fn nothing_moves_at_the_captures_own_canvas() {
    let Some(runtime) = runtime() else {
        eprintln!("skipping: the native runtime capture is absent");
        return;
    };
    let capture = Vec2::new(1920.0, 1080.0);
    assert_eq!(runtime.editor_reflow(capture), EditorReflow::default());
    assert!(
        runtime
            .reflow_paths("main_world_dynamic_parameters", capture)
            .is_empty()
    );
    let base = crate::dyn_panel::DYN_GEOMETRY;
    let same = base.grown(0.0, 0.0);
    assert_eq!(
        (same.viewport, same.scrollbar, same.content_x),
        (base.viewport, base.scrollbar, base.content_x)
    );
    assert_eq!(
        EditorReflow::default().preview_square(),
        crate::scenario_editor::PREVIEW_SQUARE
    );
}

/// SPEC-043 T7: the estimation lines hang under the preview in every canvas the game has truth for (they move down as the game moves them).
#[test]
fn the_estimation_lines_follow_the_preview_down() {
    let Some(runtime) = runtime() else {
        eprintln!("skipping: the native runtime capture is absent");
        return;
    };
    let mut checked = 0;
    for size in SIZES {
        let Some((canvas, rows)) = truth(size, "main_menu_scenario_editor") else {
            continue;
        };
        checked += 1;
        let reflow = runtime.editor_reflow(canvas);
        let game = game_delta(&rows, canvas, "/ZonePreview/Estimation/Line");
        assert!(
            (reflow.estimation_dy - game[1]).abs() < 1.5,
            "{size}: the lines move {} down, the game's {}",
            reflow.estimation_dy,
            game[1]
        );
    }
    assert!(checked > 0, "no ground truth was found");
}
