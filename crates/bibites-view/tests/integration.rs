//! Black-box integration tests exercising `bibites_view`'s public library API.

use bibites_core::math::Vec2;
use bibites_view::app::{App, FrameInput, LoadedWorld};
use bibites_view::render::render_scene;

#[test]
fn starter_world_renders_deterministically_through_library_api() {
    let loaded_a = LoadedWorld::load(None, 12_345, 20, 1).expect("load starter world A");
    let loaded_b = LoadedWorld::load(None, 12_345, 20, 1).expect("load starter world B");

    let mut app_a = App::new(loaded_a, Vec2::new(320.0, 200.0), None);
    let mut app_b = App::new(loaded_b, Vec2::new(320.0, 200.0), None);
    app_a.fit_bibites();
    app_b.fit_bibites();

    let input = FrameInput {
        dt: 1.0 / 30.0,
        ..FrameInput::default()
    };
    for _ in 0..5 {
        app_a.frame_world(&input);
        app_b.frame_world(&input);
    }

    app_a.rebuild_scene();
    app_b.rebuild_scene();

    assert!(!app_a.scene.is_empty());
    assert_eq!(app_a.scene.len(), app_b.scene.len());

    let img_a = render_scene(&app_a.scene, &app_a.camera, 320, 200, 1, &[]);
    let img_b = render_scene(&app_b.scene, &app_b.camera, 320, 200, 1, &[]);
    assert_eq!(img_a.rgba, img_b.rgba);
}
