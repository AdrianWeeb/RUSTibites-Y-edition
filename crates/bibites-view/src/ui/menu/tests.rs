use super::*;
use crate::ui::MenuCommand;

fn menu() -> MenuState {
    MenuState::new(None, Path::new(r"Z:\RUSTibites\testdata\does-not-exist"))
}

#[test]
fn a_held_slider_of_the_settings_pages_or_the_tps_panel_follows_the_pointer_until_the_button_is_let_go()
 {
    // A press on a slider sets it where it lands and holds it (`click_native` does both); from there the pointer moves it, wherever it
    // goes (the Settings pages used to ignore a drag: the value stayed where the button went down).
    let dir = std::env::temp_dir().join(format!("rustibites-menuslider-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu = MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    let index = crate::user_settings::DEFS
        .iter()
        .position(|def| def.key == "PheromonesStrength")
        .expect("a percent slider");
    assert!(
        !menu.slider_dragging() && !menu.slider_drag_move(Vec2::new(900.0, 0.0)),
        "nothing is held"
    );
    menu.slider_drag = Some(HeldSlider::Setting(index as u16, 800, 1100, 0.0));
    assert!(menu.slider_dragging());
    assert!(menu.slider_drag_move(Vec2::new(875.0, 300.0)));
    assert!((menu.user_settings().fraction(index) - 0.25).abs() < 1e-4);
    // The pointer leaves the row (any height) and the track's ends hold.
    assert!(menu.slider_drag_move(Vec2::new(1010.0, 900.0)));
    assert!((menu.user_settings().fraction(index) - 0.7).abs() < 1e-4);
    assert!(menu.slider_drag_move(Vec2::new(5000.0, 0.0)));
    assert_eq!(menu.user_settings().fraction(index), 1.0);
    assert!(
        !menu.slider_drag_move(Vec2::new(6000.0, 0.0)),
        "the value did not change: nothing to draw again"
    );
    assert!(menu.slider_drag_move(Vec2::new(-5000.0, 0.0)));
    assert_eq!(menu.user_settings().fraction(index), 0.0);
    // Let go: the pointer moves nothing any more.
    menu.slider_release();
    assert!(!menu.slider_dragging() && !menu.slider_drag_move(Vec2::new(950.0, 0.0)));
    assert_eq!(menu.user_settings().fraction(index), 0.0);
    // A TPS slider (a log scale from 5 to 100) follows the same way.
    menu.slider_drag = Some(HeldSlider::Tps(0, 100, 500, 0.0));
    assert!(menu.slider_drag_move(Vec2::new(500.0, 0.0)));
    assert_eq!(menu.tps_values()[0], 100);
    assert!(menu.slider_drag_move(Vec2::new(100.0, 0.0)));
    assert_eq!(menu.tps_values()[0], 5);
    // A press on the handle keeps the offset it found (`slider_grab`), one on the track (past the handle's 15 px) does not.
    assert_eq!(slider_grab(900.0, 910.0, 1.0), 10.0);
    assert_eq!(slider_grab(900.0, 890.0, 1.0), -10.0);
    assert_eq!(slider_grab(900.0, 930.0, 1.0), 0.0);
    assert_eq!(
        slider_grab(900.0, 930.0, 2.0),
        30.0,
        "the handle is 30 px half-wide on a 2x menu"
    );
    // A slider grabbed by its handle 10 px off its middle keeps that offset: the value is where the HANDLE is, not the pointer.
    menu.slider_drag = Some(HeldSlider::Setting(index as u16, 800, 1100, 10.0));
    assert!(menu.slider_drag_move(Vec2::new(960.0, 0.0)));
    assert!(
        (menu.user_settings().fraction(index) - 150.0 / 300.0).abs() < 1e-4,
        "{}",
        menu.user_settings().fraction(index)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dragging_a_scrolling_screen_moves_the_list_and_a_still_press_is_a_click() {
    let dir = std::env::temp_dir().join(format!("rustibites-menudrag-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    for index in 0..30 {
        std::fs::write(dir.join(format!("save{index:02}.zip")), b"x").expect("save");
    }
    let mut menu = MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(2);
    let _ = menu.activate();
    menu.reload_saves();
    assert!(menu.list_bar().is_some());
    let (w, h) = (1920.0, 1080.0);
    // A press that does not move is given back as the click on release.
    assert!(menu.press_hold(Vec2::new(300.0, 300.0), w, h));
    assert!(!menu.content_drag_move(Vec2::new(300.0, 303.0), w, h, 0.016));
    assert_eq!(menu.content_release(w, h), Some(Vec2::new(300.0, 300.0)));
    // A press that moves drags the content (up: further down the list), is no click, and the list keeps moving after the release.
    assert!(menu.press_hold(Vec2::new(300.0, 600.0), w, h));
    for step in 1..=10 {
        menu.content_drag_move(Vec2::new(300.0, 600.0 - 30.0 * step as f32), w, h, 0.016);
    }
    assert!(
        (menu.list_scroll() - 300.0).abs() < 1e-3,
        "{}",
        menu.list_scroll()
    );
    assert_eq!(menu.content_release(w, h), None);
    for _ in 0..10 {
        menu.spring(0.016);
    }
    assert!(menu.list_scroll() > 300.0, "it keeps moving");
    // A press on the scrollbar is left to the bar.
    let track = menu.list_bar().expect("bar").track;
    assert!(!menu.press_hold(Vec2::new(track[0] + 5.0, track[1] + 5.0), w, h));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_load_lists_scrollbar_is_there_only_when_the_rows_do_not_fit_and_pages_and_drags() {
    let dir = std::env::temp_dir().join(format!("rustibites-loadbar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    // Fifteen rows fit (110 + 55 * 15 = 935 does not fit in 930, so use fourteen to be sure), thirty do not.
    for index in 0..14 {
        std::fs::write(dir.join(format!("save{index:02}.zip")), b"x").expect("save");
    }
    let mut menu = MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    menu.move_selection(2);
    let _ = menu.activate();
    assert_eq!(menu.view(), MenuView::LoadGame);
    assert!(menu.list_bar().is_none(), "fourteen rows fit");
    for index in 14..30 {
        std::fs::write(dir.join(format!("save{index:02}.zip")), b"x").expect("save");
    }
    menu.reload_saves();
    let bar = menu.list_bar().expect("thirty rows do not");
    // 110 + 55 * 30 = 1760 in a view 930 high.
    assert_eq!(bar.max_scroll(), 830.0);
    // A press on the track moves a page, as far as the end.
    menu.menu_command(MenuCommand::ListBarPage(1));
    assert_eq!(menu.list_scroll(), 830.0);
    menu.menu_command(MenuCommand::ListBarPage(-1));
    assert_eq!(menu.list_scroll(), 0.0);
    // A held handle follows the pointer (the window is 1920 x 1080: reference px).
    let handle = bar.handle();
    menu.bar_grab = Some(25.0);
    assert!(menu.bar_dragging());
    assert!(menu.bar_drag_move(Vec2::new(900.0, handle[1] + 25.0 + 200.0), 1920.0, 1080.0));
    assert_eq!(
        menu.list_scroll(),
        bar.scroll_for_handle_top(handle[1] + 200.0)
    );
    assert!(menu.list_scroll() > 0.0);
    menu.bar_release();
    assert!(!menu.bar_dragging());
    // Let go, the pointer moves nothing.
    assert!(!menu.bar_drag_move(Vec2::new(900.0, 900.0), 1920.0, 1080.0));
    // Only the Load Game screen has this bar.
    menu.menu_command(MenuCommand::Back);
    assert!(menu.list_bar().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_scenario_and_library_lists_have_scrollbars_of_their_own() {
    use bibites_io::storage::{LibraryEntry, TemplateKind};
    let mut menu = menu();
    // The scenario list: 30 rows 70 apart in a view 946 high; 13 fit.
    menu.view = MenuView::NewGame;
    menu.scenario_entries = (0..30)
        .map(|index| ScenarioEntry {
            path: PathBuf::from(format!("{index}.zip")),
            name: index.to_string(),
            description: String::new(),
            version: String::new(),
            is_official: false,
            is_challenge: false,
            rank: 0,
            stars: Default::default(),
            preview_png: None,
        })
        .collect();
    let bar = menu.list_bar().expect("thirty scenarios do not fit");
    assert_eq!(bar.track, [733.2, 108.0, 16.0, 946.0]);
    assert_eq!(bar.max_scroll(), 30.0 * 70.0 - 946.0);
    // The wheel stops where the bar's end is (and not at the number of saves, which the old formula also counted).
    for _ in 0..40 {
        menu.scroll_list(100.0);
    }
    menu.settle_scroll();
    assert_eq!(menu.list_scroll(), 30.0 * 70.0 - 946.0);
    menu.scenario_entries.truncate(13);
    assert!(menu.list_bar().is_none(), "thirteen fit");
    // The Library's open tab: 40 templates 56 apart from 82 under the view's top.
    menu.view = MenuView::Library;
    menu.templates = (0..40)
        .map(|index| LibraryEntry {
            name: index.to_string(),
            description: String::new(),
            version: String::new(),
            is_official: false,
            n_hidden_nodes: 0,
            n_synapses: 0,
            path: PathBuf::from(format!("{index}.bb8template")),
            kind: TemplateKind::Template,
        })
        .collect();
    menu.library_tab = 0;
    let bar = menu.list_bar().expect("forty templates do not fit");
    assert_eq!(bar.track, [1114.8, 91.0, 12.0, 963.0]);
    assert_eq!(bar.max_scroll(), 40.0 * 56.0 - 880.0);
    // The Saved tab holds none of them: no bar. The other screens have none.
    menu.library_tab = 1;
    assert!(menu.list_bar().is_none());
    // The Settings pages: the contents the captures measured in a view 920 high (115, 495 and 464.8 to scroll), not one number for all.
    menu.view = MenuView::Settings;
    for (tab, scrollable) in [(0, 115.0), (1, 495.0), (2, 464.8)] {
        menu.settings_tab = tab;
        let bar = menu
            .list_bar()
            .expect("every settings page is taller than its view");
        assert_eq!(bar.track, [1254.3, 80.0, 20.0, 903.0]);
        assert!(
            (bar.max_scroll() - scrollable).abs() < 0.01,
            "{tab}: {}",
            bar.max_scroll()
        );
        *menu.scroll_slot() = 0.0;
        for _ in 0..20 {
            menu.scroll_list(100.0);
        }
        menu.settle_scroll();
        assert!(
            (menu.list_scroll() - scrollable).abs() < 0.01,
            "{tab}: the wheel stops at the end"
        );
    }
    // Achievements has none of these (its list is not this one).
    menu.view = MenuView::Achievements;
    assert!(menu.list_bar().is_none());
}

#[test]
fn the_credits_and_tools_tabs_and_every_list_keep_their_own_place() {
    let mut menu = menu();
    // The Credits tab opens where its prefab left it: 622.96 down, with the handle near the end of the track (the capture's 467.1 / 582.8).
    menu.open_view_for_capture(MenuView::Credits);
    assert_eq!(menu.list_scroll(), CREDITS_START_SCROLL);
    let bar = menu.list_bar().expect("the credits do not fit their view");
    assert_eq!(bar.track, [1875.0, 100.0, 20.0, 955.0]);
    assert!((bar.max_scroll() - 631.57).abs() < 0.001);
    assert!((bar.handle()[1] - 467.1).abs() < 0.1, "{:?}", bar.handle());
    assert!((bar.handle()[3] - 582.8).abs() < 0.1, "{:?}", bar.handle());
    // A wheel notch is the ScrollRect's 35, and the end is where the content ends.
    assert_eq!(menu.wheel_step(), 35.0);
    menu.scroll_list(-menu.wheel_step());
    assert!((menu.list_scroll() - (CREDITS_START_SCROLL - 35.0)).abs() < 0.001);
    for _ in 0..40 {
        menu.scroll_list(menu.wheel_step());
    }
    menu.settle_scroll();
    assert!((menu.list_scroll() - 631.57).abs() < 0.001);
    // The Additional Tools tab opens at its top, and has 73.32 to scroll (its Steam Workshop section is not there).
    menu.menu_command(MenuCommand::Back);
    menu.open_view_for_capture(MenuView::Tools);
    assert_eq!(menu.list_scroll(), 0.0);
    let bar = menu.list_bar().expect("the tools do not fit their view");
    assert!(
        (bar.max_scroll() - 73.32).abs() < 0.001,
        "{}",
        bar.max_scroll()
    );
    // The handle (888.3 long in the capture) sits at the top of the track.
    assert!((bar.handle()[3] - 888.3).abs() < 0.1, "{:?}", bar.handle());
    menu.menu_command(MenuCommand::ListBarPage(1));
    assert!((menu.list_scroll() - 73.32).abs() < 0.001);
    // Closed and opened again, each tab is where it was left (a `ScrollRect` is only deactivated); one tab's place is not the other's.
    menu.menu_command(MenuCommand::Back);
    menu.open_view_for_capture(MenuView::Credits);
    assert!((menu.list_scroll() - 631.57).abs() < 0.001);
    menu.menu_command(MenuCommand::Back);
    menu.open_view_for_capture(MenuView::Tools);
    assert!((menu.list_scroll() - 73.32).abs() < 0.001);
    // The lists are not the tabs: a list opens at its top and the scenario list keeps its place under the Library.
    menu.menu_command(MenuCommand::Back);
    menu.view = MenuView::NewGame;
    menu.scenario_entries = (0..30)
        .map(|index| ScenarioEntry {
            path: PathBuf::from(format!("{index}.zip")),
            name: index.to_string(),
            description: String::new(),
            version: String::new(),
            is_official: false,
            is_challenge: false,
            rank: 0,
            stars: Default::default(),
            preview_png: None,
        })
        .collect();
    menu.scroll_list(300.0);
    assert_eq!(menu.list_scroll(), 300.0);
    // The list is elastic: pushed past its start it goes below 0, and the spring brings it back.
    menu.scroll_list(-400.0);
    assert!(menu.list_scroll() < 0.0, "{}", menu.list_scroll());
    for _ in 0..120 {
        menu.spring(1.0 / 60.0);
    }
    assert_eq!(menu.list_scroll(), 0.0);
    menu.scroll_list(300.0);
    menu.open_view_for_capture(MenuView::Library);
    assert_eq!(menu.list_scroll(), 0.0, "the Library opens at its top");
    menu.view = MenuView::NewGame;
    assert_eq!(menu.list_scroll(), 300.0, "the scenario list was not moved");
}

#[test]
fn the_links_are_urlmanagers() {
    // `URLManager`'s `OpenWiki`, `OpenResearchDiscord`, `OpenPatreon`, `OpenReddit`, `OpenTwitter`, `OpenBlueSky`, `OpenYoutube`.
    assert_eq!(URLS[0], "https://the-bibites.fandom.com/wiki/");
    assert_eq!(URLS[1], "https://discord.gg/zTpMQrVER6");
    assert_eq!(URLS[2], "https://www.patreon.com/leocaussan");
    assert_eq!(URLS[3], "https://www.reddit.com/r/TheBibites/");
    assert_eq!(URLS[4], "https://twitter.com/TBibites");
    assert_eq!(URLS[5], "https://bsky.app/profile/leocaussan.bsky.social");
    assert_eq!(
        URLS[6],
        "https://www.youtube.com/channel/UCjJEUMnBFHOP2zpBc7vCnsA"
    );
    // Opening one asks the browser (the tests open nothing); a number past the table does nothing.
    let mut menu = menu();
    for which in 0..=URLS.len() as u8 {
        assert_eq!(
            menu.menu_command(MenuCommand::OpenUrl(which)),
            MenuAction::None
        );
    }
    // The Patreon simulation is another scene of the game, which the port does not have.
    menu.menu_command(MenuCommand::Unavailable(7));
    assert_eq!(menu.status(), "The Patreon simulation is not available");
}

#[test]
fn menu_starts_on_new_game_and_wraps_navigation() {
    let mut menu = menu();
    assert_eq!(menu.view(), MenuView::Main);
    assert_eq!(menu.selected(), 0);
    menu.move_selection(-1);
    assert_eq!(menu.selected(), 8);
    menu.move_selection(1);
    assert_eq!(menu.selected(), 0);
    assert_eq!(
        menu.rows(),
        [
            "Continue",
            "New",
            "Load",
            "Bibite Library",
            "Settings",
            "Achievements",
            "Additional Tools",
            "Credits",
            "Quit"
        ]
    );
    assert_eq!(menu.rows().len(), 9);
}

#[test]
fn missing_default_scenario_keeps_menu_open() {
    let mut menu = menu();
    assert!(matches!(menu.activate(), MenuAction::None));
    assert_eq!(menu.view(), MenuView::Main);
    assert!(!menu.status().is_empty());
}

#[test]
fn load_view_back_returns_to_main() {
    let mut menu = menu();
    menu.move_selection(2);
    assert!(matches!(menu.activate(), MenuAction::None));
    assert_eq!(menu.view(), MenuView::LoadGame);
    menu.back();
    assert_eq!(menu.view(), MenuView::Main);
}

#[test]
fn scan_saves_only_zips_newest_first() {
    let dir = std::env::temp_dir().join(format!("rustibites-menu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(dir.join("a.zip"), b"a").expect("a");
    std::fs::write(dir.join("b.txt"), b"b").expect("b");
    std::fs::write(dir.join("c.zip"), b"c").expect("c");
    let saves = scan_saves(&dir);
    assert_eq!(saves.len(), 2);
    assert!(
        saves
            .iter()
            .all(|path| path.extension().is_some_and(|e| e == "zip"))
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn empty_saves_continue_and_load_are_graceful() {
    let mut menu = menu();
    assert!(matches!(menu.activate(), MenuAction::None)); // Continue
    assert_eq!(menu.view(), MenuView::Main);
    assert_eq!(menu.status(), "No saves found");
    menu.move_selection(2); // Load Game
    assert!(matches!(menu.activate(), MenuAction::None));
    assert_eq!(menu.view(), MenuView::LoadGame);
    assert!(menu.rows()[0].contains("no saves"));
    assert_eq!(menu.rows().last().map(String::as_str), Some("Back"));
    assert!(matches!(menu.activate(), MenuAction::None));
    assert_eq!(menu.view(), MenuView::Main);
}

#[test]
fn default_scenario_activation_starts_loading() {
    let dir = std::env::temp_dir().join(format!("rustibites-menu-start-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("testdata")
        .join("real")
        .join("Default.zip");
    if !source.is_file() {
        eprintln!("skipping: testdata/real/Default.zip absent");
        return;
    }
    let scenario = dir.join("Default.zip");
    std::fs::copy(&source, &scenario).expect("scenario copy");
    let mut menu = MenuState::new(Some(scenario.clone()), &dir);
    menu.move_selection(1); // New
    assert!(matches!(menu.activate(), MenuAction::None));
    assert_eq!(menu.view(), MenuView::NewGame);
    assert!(menu.scenarios().iter().any(|path| path == &scenario));
    // New Game now selects a scenario first, then starts from the generated row.
    assert!(matches!(menu.activate(), MenuAction::None));
    let start_row = menu.scenarios().len().min(8) + 5;
    menu.move_selection(start_row as isize);
    assert!(matches!(menu.activate(), MenuAction::Start(_)));
    assert_eq!(menu.view(), MenuView::Loading);
    assert!(menu.pending().is_some());
    let _ = std::fs::remove_dir_all(dir);
}

/// A menu on the Load Game screen over three throwaway saves, with a settings file of its own
/// (the test never writes the player's).
fn load_menu(name: &str) -> (MenuState, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rustibites-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    for file in ["a.zip", "b.zip", "c.zip"] {
        std::fs::write(dir.join(file), b"x").expect("save");
    }
    let mut menu = MenuState::new(None, &dir);
    menu.user_settings = crate::user_settings::UserSettings::load(Some(dir.join("settings.json")));
    // Shown, whatever the installed game remembers.
    menu.user_settings.reset_warnings();
    menu.view = MenuView::LoadGame;
    menu.reload_saves();
    assert_eq!(menu.saves.len(), 3);
    (menu, dir)
}

#[test]
fn opening_the_load_list_raises_a_corrupted_save_popup_for_each_unreadable_save_and_ok_dismisses_them()
 {
    use crate::ui::MenuCommand;
    let (mut menu, dir) = load_menu("corrupt");
    assert!(menu.error_popup().is_none());
    menu.report_corrupted_saves();
    // The saves are read beside the window: what they hold comes up as the frames take it in.
    menu.finish_save_check();
    let (source, text) = menu.error_popup().expect("a popup");
    assert_eq!(source, "Corrupted Save");
    assert!(
        text.starts_with(
            "A corrupted save was found and couldn't ne displayed:
"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            ".zip
Delete the file to stop this problem"
        ),
        "{text}"
    );
    assert_eq!(menu.errors.len(), 3);
    menu.menu_command(MenuCommand::DismissError);
    menu.menu_command(MenuCommand::DismissError);
    assert!(menu.error_popup().is_some());
    menu.menu_command(MenuCommand::DismissError);
    assert!(menu.error_popup().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_saves_are_checked_beside_the_window_so_the_click_on_load_returns_at_once() {
    let (mut menu, dir) = load_menu("beside");
    // The call only starts the check: whatever it finds is taken in by the window loop's `poll_background`, never by the call itself.
    menu.report_corrupted_saves();
    assert!(
        menu.error_popup().is_none(),
        "the call itself waited for the saves"
    );
    // Opening the list again while the first check runs replaces it: the popups are not raised twice.
    menu.report_corrupted_saves();
    menu.finish_save_check();
    assert!(!menu.save_check_running());
    assert_eq!(
        menu.errors.len(),
        3,
        "one popup for each unreadable save, once"
    );
    assert!(!menu.poll_background(), "nothing is left to take in");
    // A list with nothing in it starts no check.
    menu.saves.clear();
    menu.errors.clear();
    menu.report_corrupted_saves();
    assert!(!menu.save_check_running());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_check_of_the_saves_stops_when_a_world_starts_loading_and_when_the_menu_goes_away() {
    use std::sync::atomic::Ordering;
    let (mut menu, dir) = load_menu("stops");
    // The player picked a save: the Loading screen starts, and the rest of the check would only slow the world's own read down.
    menu.report_corrupted_saves();
    let cancel = std::sync::Arc::clone(
        &menu
            .save_check
            .0
            .as_ref()
            .expect("a check is running")
            .cancel,
    );
    assert!(!cancel.load(Ordering::Relaxed));
    menu.view = MenuView::Loading;
    assert!(
        !menu.poll_background(),
        "no popups come up over the Loading screen"
    );
    assert!(
        !menu.save_check_running(),
        "the check goes on while a world is read"
    );
    assert!(
        cancel.load(Ordering::Relaxed),
        "its thread was not told to stop"
    );
    // The menu goes away (the world is open): its check is told to stop too.
    menu.view = MenuView::LoadGame;
    menu.report_corrupted_saves();
    let cancel = std::sync::Arc::clone(
        &menu
            .save_check
            .0
            .as_ref()
            .expect("a check is running")
            .cancel,
    );
    drop(menu);
    assert!(
        cancel.load(Ordering::Relaxed),
        "a menu that is gone left its check running"
    );
    // A copy of a menu has no check of its own (and so cannot stop the original's).
    let (mut menu, other) = load_menu("stops-copy");
    menu.report_corrupted_saves();
    let copy = menu.clone();
    assert!(!copy.save_check_running());
    drop(copy);
    assert!(menu.save_check_running());
    menu.finish_save_check();
    assert_eq!(
        menu.errors.len(),
        3,
        "the copy's end did not stop the original's check"
    );
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(other);
}

#[test]
fn the_challenge_list_picks_a_champion_in_the_library_and_starts_the_challenge() {
    use crate::challenge_run::{ChallengeStart, Champion};
    use crate::ui::MenuCommand;
    let (mut menu, scenario, champion) = MenuState::for_challenge_tests("pick");
    // The scenario list has no champion panel and no way to pick one.
    assert!(!menu.showing_challenges());
    assert_eq!(
        menu.menu_command(MenuCommand::SelectChampion),
        MenuAction::None
    );
    assert!(menu.pick().is_none());
    // The challenge list (`SwitchList(false)`): nothing picked, "Start Challenge" is not interactable, the modifiers' start is gone.
    menu.menu_command(MenuCommand::ToggleChallenges);
    assert!(menu.showing_challenges() && menu.champion().is_none());
    assert_eq!(
        menu.selected_scenario().map(|entry| entry.name.as_str()),
        Some("Little Rabbits")
    );
    assert_eq!(
        menu.menu_command(MenuCommand::StartChallenge(true)),
        MenuAction::None
    );
    assert_eq!(
        menu.menu_command(MenuCommand::StartSimulation),
        MenuAction::None
    );
    assert!(menu.pending_challenge().is_none() && menu.view() == MenuView::NewGame);
    // "Select Champion" opens the Library to pick (`OpenWithCallBacks`); the submit button brings the New Game screen back.
    menu.menu_command(MenuCommand::SelectChampion);
    assert_eq!(menu.view(), MenuView::Library);
    assert_eq!(menu.pick(), Some(TemplatePick::Champion));
    menu.menu_command(MenuCommand::SelectTemplate(0));
    assert_eq!(
        menu.menu_command(MenuCommand::StartTemplate),
        MenuAction::None
    );
    assert_eq!(menu.view(), MenuView::NewGame);
    assert_eq!(
        menu.champion(),
        Some(&Champion {
            path: champion.clone(),
            name: "Basic bibite".to_owned()
        })
    );
    // Leaving the Library without a pick keeps the champion (`Select Other` then Escape).
    menu.menu_command(MenuCommand::SelectChampion);
    menu.menu_command(MenuCommand::Back);
    assert_eq!(menu.view(), MenuView::NewGame);
    assert!(menu.champion().is_some());
    // "Start Challenge": the scenario with the champion, as a challenge.
    assert_eq!(
        menu.menu_command(MenuCommand::StartChallenge(true)),
        MenuAction::Start(scenario.clone())
    );
    assert_eq!(menu.view(), MenuView::Loading);
    assert_eq!(
        menu.pending_challenge(),
        Some(&ChallengeStart {
            scenario: scenario.clone(),
            champion: Some(Champion {
                path: champion.clone(),
                name: "Basic bibite".to_owned()
            }),
            as_challenge: true,
        })
    );
    assert!(!menu.pending_is_save());
    // The small button launches the challenge as a scenario (`StartChallenge(false)`), with or without a champion.
    menu.fail("again");
    menu.view = MenuView::NewGame;
    assert_eq!(
        menu.menu_command(MenuCommand::StartChallenge(false)),
        MenuAction::Start(scenario.clone())
    );
    assert!(
        menu.pending_challenge()
            .is_some_and(|start| !start.as_challenge)
    );
    // A scenario that is not started from the challenge list is not a challenge start.
    menu.fail("again");
    menu.view = MenuView::NewGame;
    menu.menu_command(MenuCommand::ToggleChallenges);
    assert!(!menu.showing_challenges());
    assert!(menu.pending_challenge().is_none());
    // Going back to the challenge list forgets the champion (`SwitchList(false)`).
    menu.menu_command(MenuCommand::ToggleChallenges);
    assert!(menu.champion().is_none());
    let _ = std::fs::remove_dir_all(scenario.parent().expect("dir"));
}

#[test]
fn only_a_save_is_a_loaded_game_for_pause_after_load() {
    let (mut menu, dir) = load_menu("menu-loaded-game");
    assert!(!menu.pending_is_save());
    // Load Game > a save row: `GameManager.saveToLoad`, so `SimulationManager.loadedGame`.
    menu.select(0);
    assert!(matches!(menu.activate(), MenuAction::Start(_)));
    assert_eq!(menu.view(), MenuView::Loading);
    assert!(menu.pending_is_save());
    // A load that failed goes back to the main menu with nothing pending.
    menu.fail("broken");
    assert!(!menu.pending_is_save() && menu.pending().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deleting_a_save_asks_first_and_cancel_remembers_nothing() {
    use crate::warnings::ActionWarning;
    let (mut menu, dir) = load_menu("menu-delete-cancel");
    menu.menu_command(MenuCommand::DeleteSave);
    assert!(menu.confirm_delete());
    assert!(!menu.confirm_checked(), "every popup starts unticked");
    menu.menu_command(MenuCommand::ToggleDoNotShowAgain);
    assert!(menu.confirm_checked());
    menu.menu_command(MenuCommand::ConfirmDelete(false));
    assert!(!menu.confirm_delete() && !menu.confirm_checked());
    assert_eq!(menu.saves.len(), 3, "cancel deleted a save");
    assert!(!menu.warning_off(ActionWarning::DeleteSaveFile));
    // The next popup is unticked again.
    menu.menu_command(MenuCommand::DeleteSave);
    assert!(menu.confirm_delete() && !menu.confirm_checked());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_ticked_confirm_switches_the_delete_warning_off_until_reset_warnings() {
    use crate::warnings::ActionWarning;
    let (mut menu, dir) = load_menu("menu-delete-ticked");
    menu.menu_command(MenuCommand::DeleteSave);
    menu.menu_command(MenuCommand::ToggleDoNotShowAgain);
    menu.menu_command(MenuCommand::ConfirmDelete(true));
    assert_eq!(menu.saves.len(), 2, "the save went");
    assert!(menu.warning_off(ActionWarning::DeleteSaveFile));
    assert!(
        crate::user_settings::UserSettings::load(Some(dir.join("settings.json")))
            .warning_off(ActionWarning::DeleteSaveFile),
        "kept in the settings file"
    );

    // The next delete goes at once, with no popup.
    menu.menu_command(MenuCommand::DeleteSave);
    assert!(!menu.confirm_delete());
    assert_eq!(menu.saves.len(), 1);

    // "Reset Warnings" shows it again.
    menu.menu_command(MenuCommand::ResetWarnings);
    assert!(!menu.warning_off(ActionWarning::DeleteSaveFile));
    menu.menu_command(MenuCommand::DeleteSave);
    assert!(menu.confirm_delete());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_checkbox_does_nothing_without_a_warning_popup() {
    let (mut menu, dir) = load_menu("menu-delete-idle");
    menu.menu_command(MenuCommand::ToggleDoNotShowAgain);
    assert!(!menu.confirm_checked());
    let _ = std::fs::remove_dir_all(dir);
}

/// A menu over a throwaway game folder: two templates (`mine` and the official one) and one
/// saved bibite, with a settings file of its own.
fn library_menu(name: &str) -> (MenuState, PathBuf) {
    let root = throwaway_library(name);
    let menu = MenuState::new(None, &root)
        .with_private_settings(&root.join("s.json"))
        .with_library_root(&root);
    assert_eq!(menu.templates.len(), 3, "{:?}", menu.templates);
    (menu, root)
}

#[test]
fn the_library_tabs_list_their_own_files_and_keep_the_selection() {
    use bibites_io::storage::TemplateKind;
    let (mut menu, root) = library_menu("library-tabs");
    // Templates first (by file name), then the saved bibites; the first one is selected.
    let kinds: Vec<_> = menu.templates.iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        [
            TemplateKind::Template,
            TemplateKind::Template,
            TemplateKind::Genome
        ]
    );
    assert_eq!(menu.library_selected(), Some(0));
    assert_eq!(menu.library_tab(), 0);
    assert_eq!(menu.library_rows(), vec![0, 1]);
    menu.menu_command(MenuCommand::LibraryTab(1));
    assert_eq!(menu.library_rows(), vec![2]);
    // Switching tabs only changes the list: the selected bibite stays (`OpenTab`).
    assert_eq!(menu.library_selected(), Some(0));
    menu.menu_command(MenuCommand::SelectTemplate(2));
    assert_eq!(menu.library_selected(), Some(2));
    menu.menu_command(MenuCommand::LibraryTab(0));
    assert_eq!(menu.library_rows(), vec![0, 1]);
    assert_eq!(menu.library_selected(), Some(2));
    // Up / Down walk the open tab.
    menu.view = MenuView::Library;
    menu.menu_command(MenuCommand::SelectTemplate(0));
    menu.native_move(1);
    assert_eq!(menu.library_selected(), Some(1));
    menu.native_move(1);
    assert_eq!(
        menu.library_selected(),
        Some(1),
        "the saved bibite is not on this tab"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_librarys_folders_are_the_one_the_port_saves_to_and_the_games_when_it_is_another() {
    let (game, mine) = (PathBuf::from("game"), PathBuf::from("mine"));
    // The owner's setup: the port saves to the game's own folder.
    assert_eq!(
        library_roots_of(game.clone(), Some(game.clone())),
        std::slice::from_ref(&game)
    );
    // The alpha's `Play.bat`: a folder of its own, then the player's game.
    assert_eq!(
        library_roots_of(mine.clone(), Some(game.clone())),
        [mine.clone(), game]
    );
    // No game installed.
    assert_eq!(library_roots_of(mine.clone(), None), [mine]);
}

#[test]
fn the_library_lists_what_the_port_saved_in_its_own_folder_before_the_games_bibites() {
    use bibites_io::storage::TemplateKind;
    let (mine, game) = (
        throwaway_library("library-mine"),
        throwaway_library("library-game"),
    );
    let template = |name: &str| {
        format!(
            r#"{{"name":"{name}","description":"","version":"0.6.3.1","nodes":[],"synapses":[]}}"#
        )
    };
    std::fs::write(
        mine.join("Bibites")
            .join("Templates")
            .join("Saved here.bb8template"),
        template("Saved here"),
    )
    .expect("the port's template");
    std::fs::write(
        game.join("Bibites")
            .join("Templates")
            .join("Players own.bb8template"),
        template("Players own"),
    )
    .expect("the game's template");
    let mut menu = MenuState::new(None, &mine)
        .with_private_settings(&mine.join("s.json"))
        .with_library_roots(&mine, std::slice::from_ref(&game));
    // Each folder lists its templates, then its saved bibites (3 of the helper's and the one added here); the port's folder is first.
    let place = |index: usize| usize::from(menu.templates[index].path.starts_with(&game));
    assert_eq!(menu.templates.len(), 8, "{:?}", menu.templates);
    assert_eq!(
        (0..8).map(place).collect::<Vec<_>>(),
        [0, 0, 0, 0, 1, 1, 1, 1]
    );
    let named = |name: &str| {
        menu.templates
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| (entry.kind, entry.path.clone()))
    };
    assert_eq!(
        named("Saved here").map(|found| found.0),
        Some(TemplateKind::Template)
    );
    assert!(
        named("Saved here").is_some_and(|found| found.1.starts_with(&mine)),
        "listed from the port's folder"
    );
    assert!(
        named("Players own").is_some_and(|found| found.1.starts_with(&game)),
        "and the player's own from the game's"
    );
    assert_eq!(menu.library_selected(), Some(0));
    // "Reload" reads both folders again.
    std::fs::write(
        mine.join("Bibites")
            .join("Templates")
            .join("Later.bb8template"),
        template("Later"),
    )
    .expect("a later template");
    menu.menu_command(MenuCommand::LibraryReload);
    assert_eq!(menu.templates.len(), 9);
    assert!(menu.templates.iter().any(|entry| entry.name == "Later"));
    let _ = std::fs::remove_dir_all(mine);
    let _ = std::fs::remove_dir_all(game);
}

#[test]
fn the_library_delete_button_asks_first_and_spares_the_official_bibites() {
    use crate::warnings::ActionWarning;
    let (mut menu, root) = library_menu("library-delete");
    let templates = root.join("Bibites").join("Templates");
    // Index 0 is `mine`, index 1 the official one.
    assert!(menu.library_can_delete());
    menu.menu_command(MenuCommand::SelectTemplate(1));
    assert!(
        !menu.library_can_delete(),
        "the official bibites cannot be deleted"
    );
    menu.menu_command(MenuCommand::LibraryDelete);
    assert!(!menu.confirm_library_delete());
    assert!(templates.join("official.bb8template").is_file());

    // Delete asks; cancelling with the box ticked remembers nothing.
    menu.menu_command(MenuCommand::SelectTemplate(0));
    menu.menu_command(MenuCommand::LibraryDelete);
    assert!(menu.confirm_library_delete() && !menu.confirm_checked());
    menu.menu_command(MenuCommand::ToggleDoNotShowAgain);
    assert!(menu.confirm_checked());
    menu.menu_command(MenuCommand::ConfirmLibraryDelete(false));
    assert!(!menu.confirm_library_delete() && !menu.confirm_checked());
    assert!(templates.join("mine.bb8template").is_file());
    assert!(!menu.warning_off(ActionWarning::DeleteBibiteFile));

    // Confirming with the box ticked deletes the file, selects the first bibite of the same
    // list and switches the warning off.
    menu.menu_command(MenuCommand::LibraryDelete);
    menu.menu_command(MenuCommand::ToggleDoNotShowAgain);
    menu.menu_command(MenuCommand::ConfirmLibraryDelete(true));
    assert!(!templates.join("mine.bb8template").exists());
    assert_eq!(menu.templates.len(), 2);
    assert_eq!(menu.library_selected(), Some(0));
    assert!(menu.templates[0].is_official);
    assert!(menu.warning_off(ActionWarning::DeleteBibiteFile));

    // The saved bibite now goes at once; no other bibite of its list is left to select.
    menu.menu_command(MenuCommand::SelectTemplate(1));
    assert!(menu.library_can_delete());
    menu.menu_command(MenuCommand::LibraryDelete);
    assert!(!menu.confirm_library_delete());
    assert!(!root.join("Bibites").join("saved.bb8").exists());
    assert_eq!(menu.library_selected(), None);
    assert!(!menu.library_can_delete());

    // "Reset Warnings" does not bring this one back (it is not in `allInfoShown`).
    menu.menu_command(MenuCommand::ResetWarnings);
    assert!(menu.warning_off(ActionWarning::DeleteBibiteFile));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_librarys_edit_buttons_open_the_bibite_editor_unless_it_picks_a_template() {
    let (mut menu, root) = library_menu("library-edit");
    menu.view = MenuView::Library;
    menu.menu_command(MenuCommand::SelectTemplate(1));
    let selected = menu.templates[1].path.clone();
    // A Library opened without a goal (`OpenWithoutGoals`) says "Edit Bibite" on its submit button: `EditSelectedBibite`, the
    // editor on the selected bibite with "Save and submit" (`AfterEditorSubmit`). The Edit button beside it is the same.
    let edit = MenuAction::EditTemplate {
        path: Some(selected),
        submit: true,
    };
    assert_eq!(menu.menu_command(MenuCommand::StartTemplate), edit);
    assert_eq!(menu.menu_command(MenuCommand::EditTemplate), edit);
    // Create New (`OpenEditorForNewBibite`) opens a new template with no submit action.
    assert_eq!(
        menu.menu_command(MenuCommand::NewTemplate),
        MenuAction::EditTemplate {
            path: None,
            submit: false
        }
    );
    // The same over a running world.
    menu.set_overlay(true);
    assert_eq!(menu.menu_command(MenuCommand::StartTemplate), edit);
    // Nothing selected: `EditSelectedBibite` still opens the editor, on an empty template.
    menu.library_selected = None;
    assert_eq!(
        menu.menu_command(MenuCommand::StartTemplate),
        MenuAction::EditTemplate {
            path: None,
            submit: true
        }
    );
    // A Library that picks a template hands it back instead (the Edit and Create New buttons still open the editor).
    menu.begin_pick(TemplatePick::PlaceBibite);
    menu.menu_command(MenuCommand::SelectTemplate(0));
    assert!(matches!(
        menu.menu_command(MenuCommand::StartTemplate),
        MenuAction::PickedTemplate(_)
    ));
    menu.begin_pick(TemplatePick::PlaceBibite);
    menu.menu_command(MenuCommand::SelectTemplate(0));
    assert!(matches!(
        menu.menu_command(MenuCommand::EditTemplate),
        MenuAction::EditTemplate { .. }
    ));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_library_fills_its_lists_again_after_the_editor_closes() {
    let (mut menu, root) = library_menu("library-refill");
    menu.view = MenuView::Library;
    menu.menu_command(MenuCommand::SelectTemplate(1));
    let templates = root.join("Bibites").join("Templates");
    std::fs::write(
        templates.join("fresh.bb8template"),
        r#"{"name":"fresh","version":"0.6.3.1","nodes":[],"synapses":[]}"#,
    )
    .expect("a template saved in the editor");
    // `AfterEditorClose`: the lists are read again and the bibite that was selected is still the one (it moved down the list).
    menu.refill_library(None);
    assert_eq!(menu.templates.len(), 4);
    let selected = menu.library_selected().expect("selected");
    assert_eq!(
        menu.templates[selected].path,
        templates.join("official.bb8template")
    );
    // `AfterEditorSubmit`: the template that was saved is selected.
    menu.refill_library(Some("fresh"));
    let selected = menu.library_selected().expect("selected");
    assert_eq!(menu.templates[selected].name, "fresh");
    // A name that the Templates list does not have selects nothing (`FirstOrDefault` is null).
    menu.refill_library(Some("nobody"));
    assert_eq!(menu.library_selected(), None);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_template_saved_again_gets_a_new_picture_in_the_library() {
    // The picture is made from the genes of the selected file, read once per file: after the editor saved the template under the same name, and when the lists are
    // filled again, they are read again (a file that did not read was remembered as none for good, too).
    let (mut menu, root) = library_menu("library-picture-cache");
    menu.view = MenuView::Library;
    menu.menu_command(MenuCommand::SelectTemplate(1));
    let previews = crate::preview::PreviewCache::default();
    menu.refresh_library_picture(None, &previews, 1.0);
    assert_eq!(
        menu.library_genomes.len(),
        1,
        "the selected file's genes are kept"
    );
    menu.refill_library(None);
    assert!(
        menu.library_genomes.is_empty(),
        "the editor may have saved it again"
    );
    menu.refresh_library_picture(None, &previews, 1.0);
    assert_eq!(menu.library_genomes.len(), 1);
    menu.menu_command(MenuCommand::LibraryReload);
    assert!(
        menu.library_genomes.is_empty(),
        "the Reload button fills the lists again"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn escape_closes_a_warning_popup_without_deleting_or_remembering() {
    use crate::warnings::ActionWarning;
    let (mut menu, root) = library_menu("library-escape");
    menu.view = MenuView::Library;
    menu.menu_command(MenuCommand::LibraryDelete);
    assert!(menu.confirm_library_delete());
    menu.menu_command(MenuCommand::ToggleDoNotShowAgain);
    menu.back();
    // The popup went (Cancel), the Library is still open and nothing was deleted or kept.
    assert!(!menu.confirm_library_delete() && !menu.confirm_checked());
    assert_eq!(menu.view(), MenuView::Library);
    assert!(
        root.join("Bibites")
            .join("Templates")
            .join("mine.bb8template")
            .is_file()
    );
    assert!(!menu.warning_off(ActionWarning::DeleteBibiteFile));
    // The next Esc leaves the Library.
    menu.back();
    assert_eq!(menu.view(), MenuView::Main);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_file_that_cannot_be_deleted_stays_in_the_list_with_a_message() {
    let (mut menu, root) = library_menu("library-delete-fails");
    menu.user_settings
        .set_warning_off(crate::warnings::ActionWarning::DeleteBibiteFile, true);
    // The file vanished behind the Library's back: the delete fails.
    std::fs::remove_file(
        root.join("Bibites")
            .join("Templates")
            .join("mine.bb8template"),
    )
    .expect("remove");
    menu.menu_command(MenuCommand::LibraryDelete);
    assert!(
        menu.status().starts_with("Couldn't delete template"),
        "{}",
        menu.status()
    );
    assert_eq!(menu.templates.len(), 3);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn reload_reads_the_folders_again_and_selects_the_first_bibite() {
    let (mut menu, root) = library_menu("library-reload");
    menu.menu_command(MenuCommand::SelectTemplate(2));
    std::fs::write(
        root.join("Bibites")
            .join("Templates")
            .join("aaa.bb8template"),
        r#"{"name":"a","version":"0.6.3.1","nodes":[],"synapses":[]}"#,
    )
    .expect("new template");
    menu.menu_command(MenuCommand::LibraryReload);
    assert_eq!(menu.templates.len(), 4);
    assert_eq!(menu.library_selected(), Some(0));
    assert_eq!(menu.templates[0].name, "a");
    let _ = std::fs::remove_dir_all(root);
}

/// A menu with settings of its own, over an empty folder.
fn plain_menu(name: &str) -> (MenuState, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rustibites-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let menu = MenuState::new(None, &dir).with_private_settings(&dir.join("s.json"));
    (menu, dir)
}

#[test]
fn a_new_game_modifier_opens_a_list_and_a_pick_sets_the_option() {
    use crate::ui::DropdownTarget as Target;
    let (mut menu, dir) = plain_menu("dropdown-modifier");
    menu.view = MenuView::NewGame;
    let anchor = [1118.0, 795.0, 200.0, 40.0];
    menu.open_dropdown_list(Target::Modifier(1), anchor);
    let list = menu.dropdown_list().expect("the list opens");
    // The biomass dropdown's options, the current one checked, hung under the control.
    assert_eq!(list.choices.len(), NEWGAME_BIOMASS_OPTIONS.len());
    assert_eq!(list.selected, menu.newgame_options[1]);
    assert_eq!(list.anchor, anchor);
    menu.pick_dropdown_list(2);
    assert!(menu.dropdown_list().is_none(), "a pick closes the list");
    assert_eq!(menu.newgame_options[1], 2);
    assert!(menu.newgame_dirty[1]);
    // A second click on the same dropdown closes its list.
    menu.open_dropdown_list(Target::Modifier(1), anchor);
    menu.open_dropdown_list(Target::Modifier(1), anchor);
    assert!(menu.dropdown_list().is_none());
    // Esc closes an open list and nothing else: the screen stays.
    menu.open_dropdown_list(Target::Modifier(3), anchor);
    menu.back();
    assert!(menu.dropdown_list().is_none());
    assert_eq!(menu.view(), MenuView::NewGame);
    menu.back();
    assert_eq!(menu.view(), MenuView::Main);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_new_game_modifier_item_shows_the_setting_name_and_the_landmark_value() {
    use bibites_core::format::{ScientificOptions, scientific_format};
    let item = |index: usize, at: usize| MenuState::modifier_choices(index).swap_remove(at);
    // `NumericSettingDropdown.OnItemHovered`: `setting.Name + ": " + label` over the value
    // `landmark.value.ScientificFormat(precision, units)`.
    let smallest = item(0, 0);
    assert_eq!(smallest.title, "Size of the Simulation Area: Smallest");
    assert_eq!(smallest.tip, "1.00 ku");
    assert_eq!(item(0, 7).tip, "15.0 ku");
    let normal = item(1, 4);
    assert_eq!(normal.title, "Global Biomass Density: Normal");
    assert_eq!(
        normal.tip,
        scientific_format(
            0.0075,
            1,
            ScientificOptions {
                units: " E/u²",
                ..ScientificOptions::default()
            }
        )
    );
    assert_eq!(normal.tip, "7.5 mE/u²");
    // "Sterile" has a text of its own.
    let sterile = item(2, 0);
    assert_eq!(sterile.title, "Global Fertility: Sterile");
    assert_eq!(sterile.tip, "No Growth at all (or very close to none)");
    assert_eq!(item(2, 3).title, "Global Fertility: Normal");
    assert!(item(2, 3).tip.ends_with("E/u²s"), "{}", item(2, 3).tip);
    // Every option of the three has a tooltip; radioactivity and the limit have none.
    for index in 0..3 {
        let choices = MenuState::modifier_choices(index);
        assert_eq!(choices.len(), MenuState::modifier_options(index).len());
        assert!(
            choices
                .iter()
                .all(|c| !c.title.is_empty() && !c.tip.is_empty())
        );
    }
    for index in 3..5 {
        let choices = MenuState::modifier_choices(index);
        assert_eq!(choices.len(), MenuState::modifier_options(index).len());
        assert!(
            choices
                .iter()
                .all(|c| c.title.is_empty() && c.tip.is_empty())
        );
    }
}

#[test]
fn the_settings_dropdowns_show_item_tooltips_only_for_the_float_ones() {
    use crate::ui::DropdownTarget as Target;
    let (mut menu, dir) = plain_menu("dropdown-setting-tips");
    menu.view = MenuView::Settings;
    let anchor = [900.0, 300.0, 200.0, 40.0];
    // Screen Resolution and UI Scale are `FloatSettingDropdown`s: the value under the name.
    let index = crate::user_settings::index_of("Screen Resolution").expect("a dropdown row");
    menu.open_dropdown_list(Target::Setting(index as u16), anchor);
    let list = menu.dropdown_list().expect("the list opens");
    assert_eq!(list.choices[3].title, "Screen Resolution: 1080p");
    assert_eq!(list.choices[3].tip, "1.00 X");
    assert_eq!(list.choices[0].title, "Screen Resolution: 720p");
    assert_eq!(list.choices[0].tip, "667 mX");
    let index = crate::user_settings::index_of("UI Scale").expect("a dropdown row");
    menu.open_dropdown_list(Target::Setting(index as u16), anchor);
    let list = menu.dropdown_list().expect("the list opens");
    assert_eq!(list.choices[2].title, "UI Scale: Normal (1.0)");
    assert!(!list.choices[2].tip.is_empty());
    // Procedural Size and Autosave Period are `ChoiceSettingDropdown`s without `SettingChoices`.
    for name in ["Procedural Size", "Autosave Period"] {
        let index = crate::user_settings::index_of(name).expect("a dropdown row");
        menu.open_dropdown_list(Target::Setting(index as u16), anchor);
        let list = menu.dropdown_list().expect("the list opens");
        assert!(
            list.choices
                .iter()
                .all(|c| c.title.is_empty() && c.tip.is_empty()),
            "{name}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_settings_dropdown_opens_its_options_and_the_wheel_scrolls_the_list() {
    use crate::ui::DropdownTarget as Target;
    let (mut menu, dir) = plain_menu("dropdown-setting");
    menu.view = MenuView::Settings;
    let index = crate::user_settings::index_of("Autosave Period").expect("a dropdown row");
    menu.open_dropdown_list(Target::Setting(index as u16), [900.0, 300.0, 200.0, 40.0]);
    let labels = crate::user_settings::UserSettings::choice_labels(index).expect("options");
    let list = menu.dropdown_list().expect("the list opens");
    assert_eq!(list.choices.len(), labels.len());
    assert_eq!(
        list.choices
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        labels
    );
    assert!(list.max_scroll() > 0.0, "seven options do not fit in 150");
    // The wheel scrolls the list, not the page behind it.
    menu.scroll_list(70.0);
    assert_eq!(menu.dropdown_list().map(|list| list.scroll), Some(30.0));
    assert_eq!(menu.list_scroll(), 0.0);
    // A pick changes the setting and closes the list.
    menu.pick_dropdown_list(4);
    assert!(menu.dropdown_list().is_none());
    assert_eq!(menu.user_settings().current_choice(index), Some(4));
    let _ = std::fs::remove_dir_all(dir);
}

/// Probe: every title-menu screen at several UI scales and window shapes (`RUSTIBITES_PROBE_OUT` = a folder for the PNGs).
#[test]
fn every_menu_screen_at_other_ui_scales() {
    let Ok(out) = std::env::var("RUSTIBITES_PROBE_OUT") else {
        return;
    };
    let Ok(Some(ui)) = UiAssets::discover() else {
        return;
    };
    let Ok(mut fonts) = FontSet::load(&ui) else {
        return;
    };
    let runtime = RuntimeUi::discover().ok().flatten();
    for (scale, w, h) in [
        (1.0_f32, 1920_u32, 1080_u32),
        (0.75, 1920, 1080),
        (1.25, 1920, 1080),
        (1.0, 2560, 1080),
        (1.0, 1280, 800),
    ] {
        for (name, view) in [
            ("new", MenuView::NewGame),
            ("load", MenuView::LoadGame),
            ("settings", MenuView::Settings),
            ("library", MenuView::Library),
            ("achievements", MenuView::Achievements),
            ("tools", MenuView::Tools),
            ("credits", MenuView::Credits),
        ] {
            crate::ui::set_ui_scale_settings(true, 1.0, scale);
            let mut menu = menu();
            menu.open_view_for_capture(view);
            let frame = menu.build_frame(&ui, &mut fonts, w as f32, h as f32, runtime.as_ref());
            let overlay = menu_overlay(&ui, &frame, &mut fonts);
            let image = crate::render::render_ui_only(w, h, 1, Some(overlay));
            let _ = image.write_png(format!("{out}/{name}_{scale}_{w}x{h}.png"));
        }
    }
    crate::ui::set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn a_click_on_a_title_button_hits_it_whatever_the_ui_scale_and_the_window() {
    let Ok(Some(runtime)) = RuntimeUi::discover() else {
        return; // extracted game assets are local-only
    };
    let menu = menu();
    // (UI automatic, resolution factor, UI scale), the picture's pixels, the window's logical pixels (a display scaled to 150 %, a window
    // of another shape, a fixed resolution factor that does not follow the size).
    for (automatic, resolution, scale) in [
        (true, 1.0, 1.0),
        (true, 1.0, 1.25),
        (true, 1.0, 0.5),
        (false, 1.0, 1.0),
        (false, 2.0, 1.15),
    ] {
        for ((picture_w, picture_h), (screen_w, screen_h)) in [
            ((1920.0, 1080.0), (1920.0, 1080.0)),
            ((2560.0, 1440.0), (1706.7, 960.0)),
            ((2560.0, 1440.0), (2560.0, 1440.0)),
            ((1280.0, 720.0), (1280.0, 720.0)),
            ((2560.0, 1080.0), (2560.0, 1080.0)),
        ] {
            crate::ui::set_ui_scale_settings(automatic, resolution, scale);
            let rects = runtime.menu_button_rects(picture_w, picture_h);
            assert_eq!(rects.len(), 9);
            for (row, (pos, size)) in rects.iter().enumerate() {
                // The button's centre as it is drawn in the picture, as the pointer finds it on the window.
                let on_window = Vec2::new(
                    (pos.x + size.x / 2.0) * screen_w / picture_w,
                    (pos.y + size.y / 2.0) * screen_h / picture_h,
                );
                let point = picture_point(
                    on_window,
                    Vec2::new(screen_w, screen_h),
                    Vec2::new(picture_w, picture_h),
                );
                let old =
                    menu.hit_row(on_window.x, on_window.y, screen_w, screen_h, Some(&runtime));
                if old != Some(row) {
                    eprintln!(
                        "(the old test in window pixels missed button {row}: scale {scale}, automatic {automatic}, picture {picture_w}x{picture_h}, window {screen_w}x{screen_h})"
                    );
                }
                assert_eq!(
                    menu.hit_row(point.x, point.y, picture_w, picture_h, Some(&runtime)),
                    Some(row),
                    "button {row} at scale {scale} (automatic {automatic}, factor {resolution}), picture {picture_w}x{picture_h}, window {screen_w}x{screen_h}"
                );
            }
        }
    }
    crate::ui::set_ui_scale_settings(true, 1.0, 1.0);
}

#[test]
fn menu_screenshot_frames_are_deterministic() {
    let Ok(Some(ui)) = UiAssets::discover() else {
        return; // extracted game assets are local-only
    };
    let Ok(mut fonts) = FontSet::load(&ui) else {
        return;
    };
    let menu = menu();
    let runtime = RuntimeUi::discover().ok().flatten();
    if let Some(runtime) = runtime.as_ref() {
        assert_eq!(runtime.menu_button_rects(1920.0, 1080.0).len(), 9);
    }
    let render = |ui: &UiAssets, fonts: &mut FontSet| {
        let frame = menu.build_frame(ui, fonts, 640.0, 400.0, runtime.as_ref());
        let overlay = menu_overlay(ui, &frame, fonts);
        crate::render::render_ui_only(640, 400, 1, Some(overlay)).rgba
    };
    let first = render(&ui, &mut fonts);
    let second = render(&ui, &mut fonts);
    assert_eq!(first, second);
}

#[test]
fn menu_views_navigate_and_back() {
    let mut menu = menu();
    // Bibite Library / Achievements / Additional Tools / Credits.
    for (index, view) in [
        (3, MenuView::Library),
        (5, MenuView::Achievements),
        (6, MenuView::Tools),
        (7, MenuView::Credits),
    ] {
        menu.select(index);
        assert!(matches!(menu.activate(), MenuAction::None));
        assert_eq!(menu.view(), view);
        assert!(!menu.rows().is_empty());
        menu.back();
        assert_eq!(menu.view(), MenuView::Main);
    }
    // Settings view exposes scene toggles + TPS + apply/reset.
    menu.select(4);
    assert!(matches!(menu.activate(), MenuAction::None));
    assert_eq!(menu.view(), MenuView::Settings);
    let rows = menu.rows();
    assert!(rows[0].starts_with("Grid:"));
    assert!(rows[5].starts_with("Simulation TPS:"));
    let before = menu.settings();
    menu.select(0);
    let _ = menu.activate();
    assert_ne!(menu.settings().grid, before.grid);
    menu.select(7);
    let _ = menu.activate();
    assert_eq!(menu.settings(), MenuSettings::default());
}

#[test]
fn settings_persist_and_reload() {
    let dir = std::env::temp_dir().join(format!("rustibites-menu-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("menu-settings.txt");
    let mut menu = MenuState::new_with_settings(None, &dir, &path);
    menu.select(4);
    let _ = menu.activate(); // Settings view
    menu.select(0);
    let _ = menu.activate(); // Grid -> Off
    menu.select(5);
    let _ = menu.activate(); // TPS 30 -> 60
    menu.select(6);
    let _ = menu.activate(); // Apply & Back
    assert_eq!(menu.view(), MenuView::Main);
    let loaded = MenuState::new_with_settings(None, &dir, &path);
    assert!(!loaded.settings().grid);
    assert_eq!(loaded.settings().sim_tps, 60);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn new_view_lists_scenarios() {
    let dir =
        std::env::temp_dir().join(format!("rustibites-menu-scenarios-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let default = dir.join("Default.zip");
    std::fs::write(&default, b"zip").expect("scenario");
    std::fs::write(dir.join("Ring.zip"), b"zip").expect("ring");
    let mut menu = MenuState::new(Some(default), &dir);
    assert_eq!(menu.scenarios().len(), 2);
    menu.select(1);
    let _ = menu.activate();
    assert_eq!(menu.view(), MenuView::NewGame);
    assert!(menu.rows().iter().any(|row| row == "Default.zip"));
    assert!(menu.rows().iter().any(|row| row == "Ring.zip"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn panel_state_stack_modal_and_escape() {
    use crate::ui::PanelKind;
    let mut panels = PanelState::default();
    assert!(panels.top().is_none());
    panels.open(PanelKind::Settings);
    panels.open(PanelKind::Library);
    assert!(panels.is_open(PanelKind::Settings));
    assert_eq!(panels.top(), Some(PanelKind::Library));
    assert!(panels.escape());
    assert_eq!(panels.top(), Some(PanelKind::Settings));
    panels.set_modal(Some(PanelKind::Escape));
    assert_eq!(panels.top(), Some(PanelKind::Escape));
    assert!(panels.escape());
    assert!(panels.modal().is_none());
    assert_eq!(panels.top(), Some(PanelKind::Settings));
    panels.toggle(PanelKind::Settings);
    assert!(!panels.is_open(PanelKind::Settings));
    assert!(!panels.escape());
}

#[test]
fn a_panels_close_button_closes_the_panel_and_not_the_placer_or_tower_entry_above_it() {
    use crate::ui::PanelKind;
    // `sync_escape_stack` keeps an entry for the pellet placer, a bibite placer and a tower's panel on the stack, above whatever was opened before them.
    let mut panels = PanelState::default();
    panels.open(PanelKind::WorldDynamics);
    panels.open_once(PanelKind::PelletPlacer);
    panels.open_once(PanelKind::ToolPanel);
    panels.open_once(PanelKind::BibitePlacer);
    assert!(panels.close_top());
    assert!(
        !panels.is_open(PanelKind::WorldDynamics),
        "the panel whose X it was is closed"
    );
    for entry in [
        PanelKind::PelletPlacer,
        PanelKind::ToolPanel,
        PanelKind::BibitePlacer,
    ] {
        assert!(panels.is_open(entry), "{entry:?} stays");
    }
    assert!(
        !panels.close_top(),
        "only the entries of the Escape stack are left: no panel to close"
    );
    // Escape pops them, newest first.
    assert_eq!(panels.pop_escape(), Some(PanelKind::BibitePlacer));
    assert_eq!(panels.pop_escape(), Some(PanelKind::ToolPanel));
}

#[test]
fn library_selector_rows_and_actions() {
    let dir = std::env::temp_dir().join(format!("rustibites-library-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("testdata")
        .join("real")
        .join("Default.zip");
    if !source.is_file() {
        eprintln!("skipping: testdata/real/Default.zip absent");
        return;
    }
    let scenario = dir.join("Default.zip");
    std::fs::copy(&source, &scenario).expect("scenario copy");
    let mut menu = MenuState::new(Some(scenario.clone()), &dir);
    // The library of this test is empty (`MenuState::new` reads the player's own Templates folder: with 221 of them the Create New row is not row 8).
    menu.templates.clear();
    menu.library_selected = None;
    menu.select(3); // Bibite Library row
    assert!(matches!(menu.activate(), MenuAction::None));
    assert_eq!(menu.view(), MenuView::Library);
    let rows = menu.rows();
    assert!(rows.iter().any(|row| row.contains("Create New")));
    assert!(rows.iter().any(|row| row == "Accept"));
    assert!(rows.iter().any(|row| row == "Edit"));
    let template_count = menu.templates().len().min(8);
    // Create New starts the default scenario.
    menu.select(template_count);
    assert_eq!(menu.activate(), MenuAction::Start(scenario.clone()));
    assert_eq!(menu.view(), MenuView::Loading);
    assert!(menu.pending_template().is_none());
    // Back to main and Accept uses the same scenario without a template.
    menu.back_to_main();
    menu.select(3);
    let _ = menu.activate();
    menu.select(template_count + 1);
    assert_eq!(menu.activate(), MenuAction::Start(scenario));
    assert!(menu.pending_template().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn newgame_options_cycle_and_generate_a_world() {
    let default = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("testdata/real/Default.zip");
    if !default.is_file() {
        return; // canonical scenario is local-only
    }
    let dir = std::env::temp_dir().join(format!("rustibites-newgame-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut menu = MenuState::new(Some(default), &dir);
    menu.select(1); // New
    let _ = menu.activate();
    assert_eq!(menu.view(), MenuView::NewGame);
    let rows = menu.rows();
    assert!(rows.iter().any(|row| row.starts_with("Size:")));
    assert!(rows.iter().any(|row| row.contains("Biomass Density:")));
    assert!(rows.iter().any(|row| row == "Create Scenario & Start"));
    let scenario_count = menu.scenarios.len().min(8);
    let before = menu.rows()[scenario_count].clone();
    menu.select(scenario_count);
    let _ = menu.activate();
    assert_ne!(
        menu.rows()[scenario_count],
        before,
        "size option did not cycle"
    );
    menu.select(scenario_count + 5); // Create Scenario & Start
    let action = menu.activate();
    assert!(matches!(action, MenuAction::Start(_)));
    assert_eq!(menu.view(), MenuView::Loading);
    assert!(
        !menu.pending_is_save(),
        "a new scenario is not a loaded game"
    );
    let path = menu.pending().expect("generated path").to_path_buf();
    assert!(
        path.is_file(),
        "generated world missing: {}",
        path.display()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn color_picker_modal_edits_submits_cancels_and_respects_allow_alpha() {
    let dir = std::env::temp_dir().join(format!(
        "rustibites-color-picker-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let settings_file = dir.join("settings.json");

    let mut menu = MenuState::new_with_settings(None, &dir, &settings_file);
    menu.open_view_for_capture(MenuView::Settings);

    let fertility_idx = crate::user_settings::index_of("Fertility Color").expect("Fertility Color");
    let bg_idx = crate::user_settings::index_of("Background Color").expect("Background Color");

    // Reset to deterministic defaults so host PlayerPrefs cannot interfere.
    menu.menu_command(crate::ui::MenuCommand::SettingReset(fertility_idx as u16));
    menu.menu_command(crate::ui::MenuCommand::SettingReset(bg_idx as u16));

    // 1. Open on Fertility Color (allow_alpha = true), edit SV/Hue/Alpha, then Cancel/Escape -> original preserved.
    let orig_fertility = menu.user_settings().color("Fertility Color");
    menu.menu_command(crate::ui::MenuCommand::SettingColorOpen(
        fertility_idx as u16,
    ));
    assert!(menu.color_picker_open());
    assert!(menu.color_picker().expect("picker").allow_alpha);
    menu.color_picker_cancel();
    assert!(!menu.color_picker_open());
    assert_eq!(
        menu.user_settings().color("Fertility Color"),
        orig_fertility
    );

    // Reopen, drag via HeldSlider (SV, Hue, Alpha), then Escape via `back()` -> cancels without leaving Settings.
    menu.menu_command(crate::ui::MenuCommand::SettingColorOpen(
        fertility_idx as u16,
    ));
    assert!(menu.color_picker_open());
    menu.slider_drag = Some(HeldSlider::ColorHue(100, 300));
    assert!(menu.slider_drag_move(Vec2::new(0.0, 100.0))); // Hue 0 deg (red)
    menu.slider_drag = Some(HeldSlider::ColorSv(100, 100, 300, 300));
    assert!(menu.slider_drag_move(Vec2::new(300.0, 100.0))); // S=1, V=1
    menu.slider_drag = Some(HeldSlider::ColorAlpha(100, 300));
    assert!(menu.slider_drag_move(Vec2::new(200.0, 0.0))); // alpha ~128
    assert_eq!(menu.color_picker().expect("picker").current_rgba()[0], 255);
    assert!((i32::from(menu.color_picker().expect("picker").current_rgba()[3]) - 128).abs() <= 1);
    menu.back();
    assert!(!menu.color_picker_open());
    assert_eq!(menu.view(), MenuView::Settings);
    assert_eq!(
        menu.user_settings().color("Fertility Color"),
        orig_fertility
    );

    // 2. Reopen on Fertility Color, type hex `#11223380`, and Submit via `native_enter()` -> persists.
    menu.menu_command(crate::ui::MenuCommand::SettingColorOpen(
        fertility_idx as u16,
    ));
    menu.menu_command(crate::ui::MenuCommand::ColorPickerHexFocus);
    for _ in 0..10 {
        menu.color_picker_backspace();
    }
    for ch in "#11223380".chars() {
        assert!(menu.color_picker_type(ch));
    }
    assert_eq!(
        menu.color_picker().expect("picker").current_rgba(),
        [0x11, 0x22, 0x33, 0x80]
    );
    let _ = menu.native_enter();
    assert!(!menu.color_picker_open());
    assert_eq!(
        menu.user_settings().color("Fertility Color"),
        [0x11, 0x22, 0x33, 0x80]
    );

    // 3. Open on Background Color (`allow_alpha = false`): alpha bar is disabled and alpha stays 255.
    menu.menu_command(crate::ui::MenuCommand::SettingColorOpen(bg_idx as u16));
    assert!(!menu.color_picker().expect("picker").allow_alpha);
    menu.slider_drag = Some(HeldSlider::ColorAlpha(100, 300));
    assert!(!menu.slider_drag_move(Vec2::new(150.0, 0.0)));
    assert_eq!(menu.color_picker().expect("picker").current_rgba()[3], 255);
    menu.menu_command(crate::ui::MenuCommand::ColorPickerSubmit);
    assert!(!menu.color_picker_open());
    assert_eq!(menu.user_settings().color("Background Color")[3], 255);

    let _ = std::fs::remove_dir_all(dir);
}

/// SPEC-043 T1, T2, T5, as changed by SPEC-066 D2: "Open Saves Folder" of the Load list opens the folder of the selected save, else the `Savefiles` of
/// the folder in use (the first data folder), and says so; with no data folder at all it says that there is none. The scenarios' button opens the
/// folder in use.
#[test]
fn the_open_folder_buttons_open_the_folders_their_lists_read() {
    let root = std::env::temp_dir().join(format!("rustibites-spec043-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let empty = root.join("empty");
    let game = root.join("game");
    std::fs::create_dir_all(&empty).expect("empty root");
    std::fs::create_dir_all(game.join("Savefiles")).expect("saves");
    std::fs::create_dir_all(game.join("Scenarios")).expect("scenarios");
    let mut menu = MenuState::new(None, &root.join("no-saves-here"));
    menu.set_data_roots(Vec::new());
    assert_eq!(menu.saves_folder(), None);
    menu.menu_command(MenuCommand::OpenSavesFolder);
    assert_eq!(menu.status(), "Saves folder not found");
    menu.menu_command(MenuCommand::OpenFolder);
    assert_eq!(menu.status(), "Scenarios folder not found");
    menu.set_data_roots(vec![game.clone(), empty]);
    assert_eq!(menu.saves_folder(), Some(game.join("Savefiles")));
    menu.menu_command(MenuCommand::OpenSavesFolder);
    assert!(
        menu.status().starts_with("Opened ") && menu.status().ends_with("Savefiles"),
        "{}",
        menu.status()
    );
    menu.menu_command(MenuCommand::OpenFolder);
    assert!(menu.status().ends_with("Scenarios"), "{}", menu.status());
    let _ = std::fs::remove_dir_all(&root);
}

/// SPEC-043 T6: the title editor's save form has the refresh of its picture (`ResetToPreview`, `ScenarioSaver.RefreshToScreenshot`): it takes the
/// picture again, and the form stays open.
#[test]
fn the_save_form_of_the_scenario_editor_takes_its_picture_again() {
    let mut menu = MenuState::blank_save_form_for_test(std::path::Path::new("no-saves-here"));
    let editor = menu.editor().expect("the editor is open");
    assert!(matches!(
        editor.popup,
        Some(crate::scenario_editor::EditorPopup::Save { .. })
    ));
    let first = editor.save_preview.clone().expect("the form has a picture");
    menu.menu_command(MenuCommand::EditorRefreshPreview);
    let editor = menu.editor().expect("the editor is open");
    let again = editor.save_preview.clone().expect("the form has a picture");
    assert!(
        !std::sync::Arc::ptr_eq(&first, &again),
        "the picture was not taken again"
    );
    assert_eq!(
        first.rgba, again.rgba,
        "the same scenario makes the same picture"
    );
    assert!(matches!(
        editor.popup,
        Some(crate::scenario_editor::EditorPopup::Save { .. })
    ));
}
