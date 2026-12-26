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

/// The committed interface capture, as the window uses it (no extracted art needed).
fn native_runtime() -> ui_runtime::RuntimeUi {
    let mut runtime = ui_runtime::RuntimeUi::load_native(&ui::resolve_repo_path(NATIVE_ATLAS))
        .expect("the committed native runtime capture");
    runtime.adopt_native_fixed_sessions();
    runtime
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

/// SPEC-064 A (D1): no world is open; the pick is the scale of the next frame of the title menu, and the buttons answer where that frame has them.
#[test]
fn a_scale_picked_in_the_title_menu_applies_without_opening_a_world() {
    use crate::ui::DropdownTarget as Target;
    let dir = std::env::temp_dir().join(format!("rustibites-titlescale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu = menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    let index = |label: &str| user_settings::index_of(label).expect("the setting");
    let runtime = native_runtime();
    let anchor = [900.0, 300.0, 200.0, 40.0];
    // The player's own preferences may hold any scale: start from the game's defaults.
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    for label in [
        "Automatically Detect Screen Resolution",
        "Screen Resolution",
        SCALE_ROW,
    ] {
        menu.menu_command(ui::MenuCommand::SettingReset(index(label) as u16));
    }
    title_settings_frame(&menu);
    assert!(!title_settings_frame(&menu), "nothing changed: no repaint");
    let (width, height) = (1920.0, 1057.0);
    let own = height / 1080.0;

    for (pick, scale) in [0.5, 0.75, 1.0, 1.15, 1.25].into_iter().enumerate().rev() {
        menu.open_dropdown_list(Target::Setting(index(SCALE_ROW) as u16), anchor);
        menu.pick_dropdown_list(pick);
        assert!(title_settings_frame(&menu), "UI Scale {scale}: no repaint");
        assert!(!title_settings_frame(&menu), "one repaint per change");
        let got = ui::UiFrame::scaler(width, height);
        assert!((got - own * scale).abs() < 1e-5, "{scale}: {got}");
        let buttons = runtime.menu_button_rects(width, height);
        assert_eq!(buttons.len(), 9);
        for (row, (pos, size)) in buttons.into_iter().enumerate() {
            let centre = pos + size * 0.5;
            assert_eq!(
                menu.hit_row(centre.x, centre.y, width, height, Some(&runtime)),
                Some(row),
                "UI Scale {scale}"
            );
        }
    }

    // Screen Resolution, then the check box back on.
    menu.open_dropdown_list(Target::Setting(index(SCALE_ROW) as u16), anchor);
    menu.pick_dropdown_list(2);
    title_settings_frame(&menu);
    menu.open_dropdown_list(Target::Setting(index("Screen Resolution") as u16), anchor);
    menu.pick_dropdown_list(4);
    assert!(title_settings_frame(&menu), "Screen Resolution: no repaint");
    assert!((ui::UiFrame::scaler(width, height) - 1.333).abs() < 1e-5);
    let automatic = index("Automatically Detect Screen Resolution") as u16;
    menu.menu_command(ui::MenuCommand::SettingToggle(automatic));
    assert!(title_settings_frame(&menu), "the check box: no repaint");
    assert!((ui::UiFrame::scaler(width, height) - own).abs() < 1e-5);
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let _ = std::fs::remove_dir_all(dir);
}

/// SPEC-064 B (D2): a picked Screen Resolution applies at once and stays; the check box gives the window's own factor back.
#[test]
fn a_picked_screen_resolution_wins_over_the_automatic_detection() {
    let mut settings = user_settings::UserSettings::load(None);
    let automatic = user_settings::index_of("Automatically Detect Screen Resolution").expect("it");
    let resolution = user_settings::index_of("Screen Resolution").expect("it");
    settings.reset(user_settings::index_of(SCALE_ROW).expect("it"));
    let sizes = [
        (1920.0_f32, 1057.0_f32),
        (2560.0, 1080.0),
        (1280.0, 720.0),
        (1920.0, 1080.0),
    ];
    for (pick, factor) in [0.667_f32, 0.711, 0.833, 1.0, 1.333, 2.0]
        .into_iter()
        .enumerate()
    {
        settings.set(automatic, user_settings::Value::Bool(true));
        settings.pick_choice(resolution, pick);
        apply_ui_scale(&settings);
        assert!(!settings.flag("Automatically Detect Screen Resolution"));
        for (width, height) in sizes {
            // The pick does not follow the window: a resize keeps it.
            assert_eq!(ui::UiFrame::scaler(width, height), factor);
        }
        settings.toggle(automatic);
        apply_ui_scale(&settings);
        for (width, height) in sizes {
            let own = (height / 1080.0).min(width / 1920.0);
            assert_eq!(ui::UiFrame::scaler(width, height), own);
        }
        assert_eq!(settings.current_choice(resolution), Some(pick));
    }
    // A choice that is not in the list, and the pick of another list, leave the check box alone.
    settings.pick_choice(resolution, 99);
    settings.pick_choice(user_settings::index_of(SCALE_ROW).expect("it"), 1);
    assert!(settings.flag("Automatically Detect Screen Resolution"));
    ui::set_ui_scale_settings(true, 1.0, 1.0);
}

/// SPEC-064 D2: a picked resolution lasts, so the largest one in a small window must leave the way back within reach: the Settings button of the title and
/// of the pause menu, and, scrolling the page, the check box and the list.
#[test]
fn the_largest_resolution_leaves_the_way_back_on_the_screen() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    let dir = std::env::temp_dir().join(format!("rustibites-wayback-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let row = |label: &str| user_settings::index_of(label).expect("the setting") as u16;
    let wanted = [
        ui::UiAction::Menu(ui::MenuCommand::SettingToggle(row(
            "Automatically Detect Screen Resolution",
        ))),
        ui::UiAction::DropdownOpen(ui::DropdownTarget::Setting(row("Screen Resolution"))),
        ui::UiAction::Menu(ui::MenuCommand::Back),
    ];
    for (width, height) in [(1920.0_f32, 1057.0_f32), (1366.0, 768.0), (1280.0, 720.0)] {
        ui::set_ui_scale_settings(false, 2.0, 1.25);
        let on_screen = |frame: &ui::UiFrame| -> Vec<ui::UiAction> {
            frame
                .hits
                .iter()
                .map(|(_, pos, size)| *pos + *size * 0.5)
                .filter(|at| at.x > 0.0 && at.y > 0.0 && at.x < width && at.y < height)
                .filter_map(|at| frame.action_at(at))
                .collect()
        };
        let (pos, size) = runtime.menu_button_rects(width, height)[4];
        let settings = pos + size * 0.5;
        assert!(
            settings.y > 0.0 && settings.y < height && settings.x < width,
            "the title's Settings button at {settings:?} of {width} x {height}"
        );

        let mut menu = menu::MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
        menu.open_view_for_capture(menu::MenuView::Settings);
        let mut seen = Vec::new();
        for _ in 0..60 {
            let frame = runtime
                .build_menu_view_frame(&menu, &assets, width, height, None)
                .expect("the settings page");
            seen.extend(on_screen(&frame));
            menu.scroll_list(40.0);
        }
        for action in wanted {
            assert!(seen.contains(&action), "{action:?} at {width} x {height}");
        }

        let mut app = App::new(
            LoadedWorld::load(None, 45, 4, 1).expect("fallback world"),
            Vec2::new(width, height),
            None,
        );
        app.refresh_overlay(0.0);
        app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::OpenEscapeMenu)]);
        let frame = window::build_ui_frame_from(&app, Some(&runtime), &assets, None, width, height);
        let actions = on_screen(&frame);
        assert!(
            actions
                .iter()
                .any(|action| format!("{action:?}").contains("Settings")),
            "the pause menu at {width} x {height}: {actions:?}"
        );
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    let _ = std::fs::remove_dir_all(dir);
}
