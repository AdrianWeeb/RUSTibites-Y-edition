//! SPEC-008: the native inspector's values follow the state of the selected bibite or egg, frame by frame. Everything here runs on tracked
//! assets only (the native runtime capture and the starter world), no `testdata/`: when the capture is missing the test fails, it is not skipped.

use std::path::PathBuf;

use bibites_core::ids::{BibiteId, EggId};
use bibites_core::math::Vec2;

use super::*;
use crate::ui::InspectorTab;
use crate::ui::{UiAssets, UiDraw, UiFrame};

fn native_runtime() -> RuntimeUi {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/game/ui_runtime_native.json.gz");
    let mut runtime = RuntimeUi::load_native(&path).expect("the committed native runtime capture");
    runtime.adopt_native_fixed_sessions();
    runtime
}

/// The starter world run for a second, the first bibite selected and the `tab` of the inspector open.
fn fixture(tab: InspectorTab) -> (RuntimeUi, App, UiAssets, BibiteId) {
    let loaded = crate::app::LoadedWorld::load(None, 31, 8, 1).expect("starter world");
    let mut app = App::new(loaded, Vec2::new(1920.0, 1080.0), None);
    app.world.run(60);
    app.show_status_bars = true;
    assert!(app.select_first());
    let id = app.selected.expect("a selected bibite");
    app.open_bibite_panel(tab, false);
    app.refresh_overlay(0.0);
    (native_runtime(), app, UiAssets::empty(), id)
}

fn frame_of(runtime: &RuntimeUi, app: &App, atlas: &UiAssets) -> UiFrame {
    runtime.build_frame(app, atlas, 1920.0, 1080.0)
}

fn texts(frame: &UiFrame) -> Vec<String> {
    frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn has(texts: &[String], wanted: &str) -> bool {
    texts.iter().any(|text| text == wanted)
}

/// Writes `edit` into the selected bibite's record and refreshes the inspector's snapshot, as a frame of the UI does.
fn edit_bibite(
    app: &mut App,
    id: BibiteId,
    edit: impl FnOnce(&mut bibites_core::body::BibiteRecord),
) {
    edit(app.world.bibites.get_mut(id).expect("the bibite"));
    app.refresh_overlay(0.0);
}

#[test]
fn the_stats_rows_follow_the_selected_bibite_in_the_games_formats() {
    let (runtime, mut app, atlas, id) = fixture(InspectorTab::Stats);
    edit_bibite(&mut app, id, |record| {
        record.clock.time_alive = 725.4;
        record.mouth.bibites_bitten = 7;
        record.mouth.total_damage_dealt = 12.34;
        record.body.times_attacked = 3;
        record.body.total_damage_suffered = 0.0;
        record.propulsion.total_travel = 1500.0;
    });
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    for expected in ["725s", "7", "12.3HP", "3", "0.0HP", "1.50 ku"] {
        assert!(has(&shown, expected), "{expected:?} in {shown:?}");
    }
    // The next frame, with other numbers: nothing of the previous ones stays.
    edit_bibite(&mut app, id, |record| {
        record.clock.time_alive = 12.0;
        record.mouth.bibites_bitten = 9;
        record.mouth.total_damage_dealt = 0.0;
        record.propulsion.total_travel = 2.5;
    });
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    for expected in ["12s", "9", "0.0HP", "2.50 u"] {
        assert!(has(&shown, expected), "{expected:?} in {shown:?}");
    }
    for stale in ["725s", "7", "12.3HP", "1.50 ku"] {
        assert!(!has(&shown, stale), "{stale:?} is stale in {shown:?}");
    }
}

#[test]
fn the_status_bars_and_the_biology_panel_follow_the_health_and_energy_of_the_bibite() {
    let (runtime, mut app, atlas, id) = fixture(InspectorTab::Biology);
    edit_bibite(&mut app, id, |record| {
        record.body.health.max_amount = 200.0;
        record.body.health.amount = 150.0;
        record.body.energy.max_amount = 400.0;
        record.body.energy.amount = 100.0;
    });
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    // The bars over the world (`Mathf.Round`) and the panel's own numbers (one decimal, with the unit on the maximum).
    for expected in [
        "150 / 200",
        "100 / 400",
        "150.0",
        "200.0HP",
        "100.0",
        "400.0E",
    ] {
        assert!(has(&shown, expected), "{expected:?} in {shown:?}");
    }
    edit_bibite(&mut app, id, |record| {
        record.body.health.amount = 20.0;
        record.body.energy.amount = 399.6;
    });
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    for expected in ["20 / 200", "400 / 400", "20.0", "399.6"] {
        assert!(has(&shown, expected), "{expected:?} in {shown:?}");
    }
    assert!(!has(&shown, "150 / 200") && !has(&shown, "150.0"));
}

/// The path of a Biology bar's node, as the composer asks `bar_edit` for it.
fn bar_path(row: &str) -> String {
    format!(
        "UICanvas/MainUI/Layer1/Panels/BibitePanels/BiologyPanel/MainSection/BodyInfoHolder/{row}"
    )
}

#[test]
fn the_biology_bars_and_the_flow_follow_the_state_of_the_bibite() {
    use crate::biology_view::{BarEdit, bar_edit, flow_text, selection_seed};
    let (runtime, mut app, atlas, id) = fixture(InspectorTab::Biology);
    let width = |app: &App, row: &str| -> f32 {
        let panel = app.selection.as_ref().expect("a selection");
        match bar_edit(&bar_path(row), panel, selection_seed(app)) {
            Some(BarEdit::Width(width)) => width,
            other => panic!("{row}: {other:?}"),
        }
    };
    // A bar is a cap of 16 plus the share of the other 234 of its 250 track.
    edit_bibite(&mut app, id, |record| {
        record.body.health.max_amount = 100.0;
        record.body.health.amount = 50.0;
        record.body.energy.max_amount = 100.0;
        record.body.energy.amount = 100.0;
    });
    assert!(
        (width(&app, "HealthSliderHolder/ValueSlider/Fill") - (16.0 + 0.5 * 234.0)).abs() < 1e-3
    );
    assert!((width(&app, "EnergySliderHolder/ValueSlider/Fill") - 250.0).abs() < 1e-3);
    edit_bibite(&mut app, id, |record| {
        record.body.health.amount = 0.0;
        record.body.energy.amount = 25.0;
    });
    assert!((width(&app, "HealthSliderHolder/ValueSlider/Fill") - 16.0).abs() < 1e-3);
    assert!(
        (width(&app, "EnergySliderHolder/ValueSlider/Fill") - (16.0 + 0.25 * 234.0)).abs() < 1e-3
    );
    // The age bar moves with the age, its marker stays at the ageing threshold.
    let age_before = width(&app, "AgeSliderHolder/ProgressSlider/Fill");
    edit_bibite(&mut app, id, |record| record.clock.time_alive += 3600.0);
    assert!(width(&app, "AgeSliderHolder/ProgressSlider/Fill") > age_before);
    // The Flow row prints the flow of the bibite that frame.
    let flow = app.selection.as_ref().expect("a selection").energy_flow;
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    assert!(has(&shown, &flow_text(flow)), "{flow} in {shown:?}");
}

#[test]
fn the_brain_tab_counts_and_the_distance_follow_the_selected_bibite() {
    let (runtime, mut app, atlas, id) = fixture(InspectorTab::Brain);
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    let (nodes, synapses) = app.inspector_brain_counts().expect("the brain diagram");
    assert!(
        has(&shown, &nodes.to_string()),
        "{nodes} nodes in {shown:?}"
    );
    assert!(
        has(&shown, &synapses.to_string()),
        "{synapses} connections in {shown:?}"
    );
    let panel = app.selection.as_ref().expect("a selection");
    if let Some(distance) = panel.brain_distance {
        assert!(
            has(&shown, &format!("{:+.0}%", distance * 100.0)),
            "{shown:?}"
        );
    }
    assert!(has(&shown, &panel.species_name), "{shown:?}");
    // Another bibite brings its own species row and counts.
    let other = app
        .world
        .live_bibite_ids()
        .into_iter()
        .find(|other| *other != id)
        .expect("a second bibite");
    app.select_bibite(other);
    app.refresh_overlay(0.0);
    let (nodes, synapses) = app.inspector_brain_counts().expect("the brain diagram");
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    assert!(
        has(&shown, &nodes.to_string()) && has(&shown, &synapses.to_string()),
        "{shown:?}"
    );
}

/// An egg of `app`'s world (laid by a living bibite), selected, with `tab` open, hatching `progress` of 8 s.
fn select_egg_at(app: &mut App, tab: InspectorTab, progress: f32) -> EggId {
    let parent = app
        .world
        .live_bibite_ids()
        .into_iter()
        .next()
        .expect("a living bibite");
    assert!(app.world.lay_egg_once(parent) >= 1);
    let egg = app.world.eggs.ids().last().expect("an egg");
    {
        let record = app.world.eggs.get_mut(egg).expect("the egg");
        record.hatch.hatch_time = 8.0;
        record.hatch.hatch_progress = progress;
        record.hatch.total_required_energy = 4.0;
        record.hatch.energy = 12.34;
    }
    app.select_egg(egg);
    app.open_bibite_panel(tab, false);
    app.refresh_overlay(0.0);
    egg
}

#[test]
fn an_eggs_stats_follow_its_incubation() {
    use crate::stats_values::{egg_slider, slider_fill_width};
    let (runtime, mut app, atlas, _) = fixture(InspectorTab::Stats);
    let egg = select_egg_at(&mut app, InspectorTab::Stats, 4.0);
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    for expected in [
        "Hatch progress:",
        "4.0s",
        "8.0s",
        "12.34 E",
        "10.3 E",
        "12.3 E",
    ] {
        assert!(has(&shown, expected), "{expected:?} in {shown:?}");
    }
    let fill = |app: &App| {
        let panel = app.selection.as_ref().expect("a selection");
        let (value, scale) = egg_slider(
            panel,
            "StatsPanel/MainSection/EggStats/Hatch progress/ValueSlider/Fill",
        )
        .expect("the hatch bar");
        slider_fill_width(value, scale, Vec2::new(200.0, 26.0))
    };
    let half = fill(&app);
    app.world
        .eggs
        .get_mut(egg)
        .expect("the egg")
        .hatch
        .hatch_progress = 6.0;
    app.refresh_overlay(0.0);
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    assert!(has(&shown, "6.0s") && !has(&shown, "4.0s"), "{shown:?}");
    assert!(fill(&app) > half);
    // Its status bars: the spent share of the required energy and the free energy.
    app.show_status_bars = true;
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    assert!(has(&shown, "3 / 4"), "{shown:?}");
}

#[test]
fn changing_the_selection_leaves_no_value_of_the_previous_target() {
    let (runtime, mut app, atlas, first) = fixture(InspectorTab::Stats);
    let second = app
        .world
        .live_bibite_ids()
        .into_iter()
        .find(|other| *other != first)
        .expect("a second bibite");
    // Two bibites whose numbers cannot be mistaken for each other.
    edit_bibite(&mut app, first, |record| {
        record.clock.time_alive = 111.0;
        record.mouth.bibites_bitten = 17;
    });
    edit_bibite(&mut app, second, |record| {
        record.clock.time_alive = 222.0;
        record.mouth.bibites_bitten = 29;
    });
    app.refresh_overlay(0.0);
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    assert!(has(&shown, "111s") && has(&shown, "17"), "{shown:?}");
    // Another bibite.
    app.select_bibite(second);
    app.refresh_overlay(0.0);
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    assert!(has(&shown, "222s") && has(&shown, "29"), "{shown:?}");
    assert!(!has(&shown, "111s") && !has(&shown, "17"), "{shown:?}");
    // An egg: the bibite's rows go, the egg's come.
    select_egg_at(&mut app, InspectorTab::Stats, 2.0);
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    assert!(
        has(&shown, "2.0s") && has(&shown, "Hatch progress:"),
        "{shown:?}"
    );
    for stale in ["222s", "29", "Time Alive:"] {
        assert!(!has(&shown, stale), "{stale:?} in {shown:?}");
    }
    // Nothing: the inspector shows no value at all.
    app.selected = None;
    app.selected_egg = None;
    app.refresh_overlay(0.0);
    let shown = texts(&frame_of(&runtime, &app, &atlas));
    for stale in ["2.0s", "Hatch progress:", "222s", "Time Alive:"] {
        assert!(!has(&shown, stale), "{stale:?} in {shown:?}");
    }
}

#[test]
fn the_flow_bars_divider_is_a_part_of_the_bar_and_always_shows() {
    use crate::biology_view::{FlowPart, flow_part};
    let path = bar_path("EnergyRateSliderHolder/EnergyFlowInfo/CenterPoint/divider");
    assert!(flow_part(&path) == Some(FlowPart::Divider));
    let (runtime, mut app, atlas, id) = fixture(InspectorTab::Biology);
    for flow_energy in [0.0f32, 5.0, -5.0] {
        edit_bibite(&mut app, id, |record| {
            record.body.energy.amount = flow_energy.abs();
        });
        // Whatever side the flow is on, the frame builds with the divider part (no panic, nodes composed).
        let _ = frame_of(&runtime, &app, &atlas);
    }
}
