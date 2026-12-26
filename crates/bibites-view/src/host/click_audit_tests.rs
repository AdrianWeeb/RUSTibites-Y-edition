//! SPEC-065: what a screen covers does not answer clicks.
//!
//! The interface capture is in the repository, so these tests need neither extracted art nor `testdata/`: without the art the sprites fall back to flat
//! rectangles at the same places.

use super::*;
use crate::menu::{MenuState, MenuView};
use crate::ui::{MenuCommand, UiAction};

const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);

fn native_runtime() -> ui_runtime::RuntimeUi {
    let mut runtime = ui_runtime::RuntimeUi::load_native(&ui::resolve_repo_path(NATIVE_ATLAS))
        .expect("the committed native runtime capture");
    runtime.adopt_native_fixed_sessions();
    runtime
}

fn menu_at(view: MenuView, name: &str) -> MenuState {
    let dir = std::env::temp_dir().join(format!("rustibites-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu = MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.open_view_for_capture(view);
    menu
}

/// The screens that hide the title's buttons while the capture still holds them.
const COVERING: [MenuView; 5] = [
    MenuView::Settings,
    MenuView::Library,
    MenuView::Achievements,
    MenuView::Tools,
    MenuView::Credits,
];

#[test]
fn the_screens_that_cover_the_title_take_no_click_for_its_buttons() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    for view in COVERING {
        let mut menu = menu_at(view, "covered-title");
        let tabs = if view == MenuView::Settings { 5 } else { 1 };
        for tab in 0..tabs {
            if view == MenuView::Settings {
                menu.menu_command(MenuCommand::SettingsTab(tab));
            }
            for scale in [0.5, 0.75, 1.0, 1.25] {
                ui::set_ui_scale_settings(true, 1.0, scale);
                let frame = runtime
                    .build_menu_view_frame(&menu, &assets, SCREEN.x, SCREEN.y, None)
                    .expect("the screen");
                let title: Vec<_> = frame
                    .actions
                    .iter()
                    .filter(|(_, action)| format!("{action:?}").contains("MainButton"))
                    .collect();
                assert!(
                    title.is_empty(),
                    "{view:?} tab {tab} scale {scale}: {title:?}"
                );
            }
        }
    }
    ui::set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn the_screens_that_cover_the_title_keep_their_own_controls() {
    let runtime = native_runtime();
    let assets = ui::UiAssets::empty();
    ui::set_ui_scale_settings(true, 1.0, 1.0);
    for view in COVERING {
        let menu = menu_at(view, "own-controls");
        let frame = runtime
            .build_menu_view_frame(&menu, &assets, SCREEN.x, SCREEN.y, None)
            .expect("the screen");
        let mut wanted = vec![MenuCommand::Back];
        match view {
            MenuView::Settings => wanted.extend((0..5).map(MenuCommand::SettingsTab)),
            MenuView::Library => wanted.extend([
                MenuCommand::LibraryTab(0),
                MenuCommand::LibraryTab(1),
                MenuCommand::LibraryReload,
                MenuCommand::NewTemplate,
            ]),
            MenuView::Tools => {
                wanted.extend([MenuCommand::OpenUrl(0), MenuCommand::OpenUrl(1)]);
            }
            _ => {}
        }
        for command in wanted {
            let action = UiAction::Menu(command);
            let answers = frame
                .hits
                .iter()
                .any(|(_, pos, size)| frame.action_at(*pos + *size * 0.5) == Some(action));
            assert!(answers, "{view:?}: {command:?} is lost");
        }
    }
}
