//! SPEC-045: the «UI Scale» setting reaches the screen (the cached world HUD included).

use super::*;

const SCALE_ROW: &str = "UI Scale";

/// The committed native runtime UI plus the local fonts; `None` when the fonts are not extracted.
fn themed() -> Option<ThemedUi> {
    let atlas = ui::UiAssets::discover().ok().flatten()?;
    let fonts = ui::FontSet::load(&atlas).ok()?;
    let native = ui::resolve_repo_path(NATIVE_ATLAS);
    let mut runtime =
        ui_runtime::RuntimeUi::load_native(&native).expect("the committed native runtime capture");
    runtime.adopt_native_fixed_sessions();
    Some(ThemedUi {
        ui: atlas,
        fonts,
        runtime: Some(runtime),
    })
}

fn idle_app() -> App {
    App::new(
        LoadedWorld::load(None, 45, 4, 1).expect("fallback world"),
        Vec2::new(1920.0, 1080.0),
        None,
    )
}

fn rect_area(frame: &ui::UiFrame) -> f32 {
    frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            ui::UiDraw::Rect { size, .. } => Some(size.x * size.y),
            _ => None,
        })
        .sum()
}

fn reuse(cache: &mut Option<CachedUiFrame>, app: &App, themed: &ThemedUi) -> Arc<ui::UiFrame> {
    build_or_reuse_ui_frame(cache, app, themed, 1920.0, 1080.0, FrameInput::default())
}

#[test]
fn an_idle_hud_is_rebuilt_when_the_ui_scale_changes() {
    let Some(themed) = themed() else {
        return; // fonts are local-only
    };
    let app = idle_app();
    let mut cache = None;
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let normal = reuse(&mut cache, &app, &themed);
    assert!(cache.is_some(), "the idle HUD is cacheable");
    assert!(Arc::ptr_eq(&normal, &reuse(&mut cache, &app, &themed)));

    ui::set_ui_scale_settings(true, 1.0, 0.5);
    let small = reuse(&mut cache, &app, &themed);
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    assert!(!Arc::ptr_eq(&normal, &small), "the old frame was reused");
    assert!((small.scale - 0.5).abs() < 1e-6, "{}", small.scale);
    assert!(
        rect_area(&small) < rect_area(&normal),
        "{} vs {}",
        rect_area(&small),
        rect_area(&normal)
    );
}

#[test]
fn the_screen_resolution_settings_also_rebuild_the_idle_hud() {
    let Some(themed) = themed() else {
        return;
    };
    let app = idle_app();
    let mut cache = None;
    ui::set_ui_scale_settings(false, 1.0, 1.0);
    let manual = reuse(&mut cache, &app, &themed);
    ui::set_ui_scale_settings(false, 2.0, 1.0);
    let doubled = reuse(&mut cache, &app, &themed);
    assert!(!Arc::ptr_eq(&manual, &doubled));
    assert!((doubled.scale - 2.0).abs() < 1e-6);
    // «Automatically Detect» on: 1920x1080 resolves to 1.0 whatever the manual factor says.
    ui::set_ui_scale_settings(true, 2.0, 1.0);
    let automatic = reuse(&mut cache, &app, &themed);
    assert!(!Arc::ptr_eq(&doubled, &automatic));
    assert!((automatic.scale - 1.0).abs() < 1e-6);
    ui::set_ui_scale_settings(false, 2.0, 1.0);
    let manual_again = reuse(&mut cache, &app, &themed);
    assert!(!Arc::ptr_eq(&automatic, &manual_again));
    assert!((manual_again.scale - 2.0).abs() < 1e-6);
    ui::set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn picking_ui_scale_in_the_settings_list_reaches_the_world_hud() {
    use crate::ui::DropdownTarget as Target;
    let dir = std::env::temp_dir().join(format!("rustibites-uiscale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu = menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    let row = user_settings::index_of(SCALE_ROW).expect("the setting");
    let mut app = idle_app();

    ui::set_ui_scale_settings(true, 1.0, 1.0);
    menu.open_dropdown_list(Target::Setting(row as u16), [900.0, 300.0, 200.0, 40.0]);
    menu.pick_dropdown_list(0); // Smaller (0.5)
    apply_user_settings(&mut app, menu.user_settings());
    assert_eq!(ui::ui_scale_settings().2, 0.5);
    menu.open_dropdown_list(Target::Setting(row as u16), [900.0, 300.0, 200.0, 40.0]);
    menu.pick_dropdown_list(4); // Larger (1.25)
    apply_user_settings(&mut app, menu.user_settings());
    assert_eq!(ui::ui_scale_settings().2, 1.25);

    if let Some(themed) = themed() {
        let mut cache = None;
        let large = reuse(&mut cache, &app, &themed);
        assert!((large.scale - 1.25).abs() < 1e-6);
        menu.open_dropdown_list(Target::Setting(row as u16), [900.0, 300.0, 200.0, 40.0]);
        menu.pick_dropdown_list(0);
        apply_user_settings(&mut app, menu.user_settings());
        let small = reuse(&mut cache, &app, &themed);
        assert!(
            (small.scale - 0.5).abs() < 1e-6,
            "next frame after the pick"
        );
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_default_scale_keeps_the_same_idle_hud_frame() {
    let Some(themed) = themed() else {
        return;
    };
    let app = idle_app();
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let mut cache = None;
    let cached = reuse(&mut cache, &app, &themed);
    let fresh = build_ui_frame(&app, &themed, 1920.0, 1080.0);
    assert_eq!(cached.scale.to_bits(), fresh.scale.to_bits());
    assert_eq!(format!("{:?}", cached.draws), format!("{:?}", fresh.draws));
    assert!(Arc::ptr_eq(&cached, &reuse(&mut cache, &app, &themed)));
}
