//! SPEC-012: a press on a slider's handle keeps the handle where it was (`Slider.OnPointerDown` records the pointer's offset), one on the
//! track moves it there. One case per in-game panel; a 1080p window makes one screen px one reference px.

use super::*;

fn synthetic(seed: u64, count: usize) -> LoadedWorld {
    LoadedWorld::load(None, seed, count, 1).expect("starter world")
}

pub(crate) const TRACK: (f32, f32) = (100.0, 500.0);

/// Drives one slider: `press` is the panel's press at an x (and its first held-slider call, as the window makes it), `fraction` is where the
/// panel says its handle is and `slide` is the panel's held-slider call.
pub(crate) fn check_slider<C>(
    app: &mut C,
    press: impl Fn(&mut C, f32),
    fraction: impl Fn(&C) -> Option<f32>,
    slide: impl Fn(&mut C, f32),
) {
    let span = TRACK.1 - TRACK.0;
    // Put the handle in the middle of the track (a press on the track moves it under the pointer).
    let middle = TRACK.0 + 0.5 * span;
    press(app, middle);
    slide(app, middle);
    let start = fraction(app).expect("the slider");
    assert!(
        (start - 0.5).abs() < 0.02,
        "the track press jumps to the pointer: {start}"
    );

    // A press on the handle (6 px off its middle) changes nothing, not even when the slider is asked again at the same place...
    let press_at = &press;
    let press = TRACK.0 + start * span + 6.0;
    press_at(app, press);
    slide(app, press);
    slide(app, press);
    assert_eq!(
        fraction(app),
        Some(start),
        "the press on the handle moves nothing"
    );
    // ...and the pointer's travel, not its place, moves it.
    slide(app, press + 40.0);
    let moved = fraction(app).expect("the slider");
    assert!(
        (moved - (start + 40.0 / span)).abs() < 2e-3,
        "{moved} against {}",
        start + 40.0 / span
    );

    // A press on the track (far from the handle) jumps to the pointer.
    let far = TRACK.0 + 0.9 * span;
    press_at(app, far);
    slide(app, far);
    let jumped = fraction(app).expect("the slider");
    assert!((jumped - 0.9).abs() < 2e-3, "{jumped}");
}

fn app() -> App {
    App::new(synthetic(9_412, 2), Vec2::new(1920.0, 1080.0), None)
}

#[test]
fn a_tower_slider_keeps_the_offset_of_a_press_on_its_handle() {
    let mut app = app();
    let id = app.world.place_rad_tower_at(Vec2::new(400.0, 400.0), None);
    app.select_placed_tool(id);
    let field = crate::tower_panel::TAPER;
    check_slider(
        &mut app,
        |app, x| app.press_slider(app.tool_slider_fraction(field), TRACK, x),
        |app| app.tool_slider_fraction(field),
        |app, x| app.tool_slide(field, TRACK, x),
    );
}

#[test]
fn a_pellet_placer_slider_keeps_the_offset_of_a_press_on_its_handle() {
    let mut app = app();
    let field = crate::placer_panel::PELLET_SIZE;
    check_slider(
        &mut app,
        |app, x| app.press_slider(app.pellet_slider_fraction(field), TRACK, x),
        |app| app.pellet_slider_fraction(field),
        |app, x| app.pellet_slide(field, TRACK, x),
    );
}

#[test]
fn a_zone_slider_keeps_the_offset_of_a_press_on_its_handle() {
    let mut app = app();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    let index = app.world.zones.zones.len() - 1;
    let field = crate::zone_editor::POS_X;
    check_slider(
        &mut app,
        |app, x| app.press_slider(app.zone_slider_fraction(index as u16, field), TRACK, x),
        |app| app.zone_slider_fraction(index as u16, field),
        |app, x| app.zone_slide(index, field, TRACK, x),
    );
}

#[test]
fn a_material_slider_keeps_the_offset_of_a_press_on_its_handle() {
    let mut app = app();
    let field = crate::zone_editor::MAT_ENERGY;
    check_slider(
        &mut app,
        |app, x| app.press_slider(app.material_slider_fraction(0, field), TRACK, x),
        |app| app.material_slider_fraction(0, field),
        |app, x| app.material_slide(0, field, TRACK, x),
    );
}

#[test]
fn a_default_bibite_slider_keeps_the_offset_of_a_press_on_its_handle() {
    let mut app = app();
    app.world
        .set_bibite_spawns(vec![bibites_core::settings::BibiteSpawn::game_defaults()])
        .expect("one default bibite");
    let field = crate::bibite_editor::PRIORITY;
    check_slider(
        &mut app,
        |app, x| app.press_slider(app.bibite_slider_fraction(0, field), TRACK, x),
        |app| app.bibite_slider_fraction(0, field),
        |app, x| app.bibite_slide(0, field, TRACK, x),
    );
}

#[test]
fn an_animator_creator_slider_keeps_the_offset_of_a_press_on_its_handle() {
    let mut app = app();
    let reference = crate::zone_editor::CREATOR_REF;
    let field = crate::animators::START;
    check_slider(
        &mut app,
        |app, x| {
            app.press_slider(app.zone_slider_fraction(reference, field), TRACK, x);
        },
        |app| app.zone_slider_fraction(reference, field),
        |app, x| app.zone_slide(usize::from(reference), field, TRACK, x),
    );
}
