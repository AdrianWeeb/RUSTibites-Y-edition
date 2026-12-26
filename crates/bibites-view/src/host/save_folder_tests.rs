//! SPEC-066: one save folder. The screens start with the folder that receives the saves, and agree with it.

use super::*;
use crate::app::OPENED_FOLDERS;

/// A temporary `game` and `userdata` pair, removed when dropped.
struct Folders {
    dir: PathBuf,
    game: PathBuf,
    local: PathBuf,
}

impl Folders {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("rustibites-spec066-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self {
            game: dir.join("game"),
            local: dir.join("userdata"),
            dir,
        }
    }

    /// A save and a `Scenarios` folder under `root`.
    fn fill(root: &Path, save: &str) {
        std::fs::create_dir_all(root.join("Savefiles")).expect("saves");
        std::fs::create_dir_all(root.join("Scenarios")).expect("scenarios");
        std::fs::write(root.join("Savefiles").join(save), save).expect("save");
    }

    /// The Load Game menu as the window builds it with `in_use` receiving the saves.
    fn menu(&self, in_use: &Path) -> menu::MenuState {
        let mut menu = menu::MenuState::new(None, &self.dir.join("no-saves"))
            .with_private_settings(&self.dir.join("settings.json"));
        menu.set_data_roots(data_roots_of(
            in_use.to_path_buf(),
            Some(self.game.clone()).filter(|game| game.is_dir()),
            self.local.clone(),
        ));
        menu
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The folder the file manager was asked for by `command`.
fn opened(menu: &mut menu::MenuState, command: ui::MenuCommand) -> Option<PathBuf> {
    OPENED_FOLDERS.with(|opened| opened.borrow_mut().clear());
    menu.menu_command(command);
    OPENED_FOLDERS.with(|opened| opened.borrow().last().cloned())
}

/// A (D1, D2): with either folder in use, *open folder* opens it; with a save selected it opens that save's folder.
#[test]
fn open_folder_follows_the_folder_in_use_and_the_selected_save() {
    let folders = Folders::new("a");
    Folders::fill(&folders.game, "of-the-game.zip");
    Folders::fill(&folders.local, "of-the-build.zip");
    for (in_use, other) in [
        (&folders.local, &folders.game),
        (&folders.game, &folders.local),
    ] {
        let mut menu = folders.menu(in_use);
        menu.select_save(None);
        assert_eq!(
            opened(&mut menu, ui::MenuCommand::OpenSavesFolder),
            Some(in_use.join("Savefiles"))
        );
        assert_eq!(
            opened(&mut menu, ui::MenuCommand::OpenFolder),
            Some(in_use.join("Scenarios"))
        );
        for row in 0..menu.save_count() {
            let folder = menu
                .save_path(row)
                .and_then(|path| Some(path.parent()?.to_path_buf()));
            menu.select_save(Some(row));
            assert_eq!(opened(&mut menu, ui::MenuCommand::OpenSavesFolder), folder);
        }
        assert_eq!(menu.save_count(), 2, "{}", other.display());
    }
}

/// B (D2): a folder in use that does not exist yet is created and opened, with no error message.
#[test]
fn a_missing_folder_in_use_is_created_and_opened() {
    let folders = Folders::new("b");
    Folders::fill(&folders.game, "of-the-game.zip");
    let mut menu = folders.menu(&folders.local);
    menu.select_save(None);
    for (command, folder) in [
        (ui::MenuCommand::OpenSavesFolder, "Savefiles"),
        (ui::MenuCommand::OpenFolder, "Scenarios"),
    ] {
        let wanted = folders.local.join(folder);
        assert_eq!(opened(&mut menu, command), Some(wanted.clone()));
        assert!(wanted.is_dir());
        assert!(menu.status().starts_with("Opened "), "{}", menu.status());
    }
}

/// An app that saves to `in_use`, with the other folders the window would give it.
fn app_saving_to(folders: &Folders, in_use: &Path) -> App {
    let mut app = App::new(
        LoadedWorld::load(None, 45, 4, 1).expect("fallback world"),
        Vec2::new(1920.0, 1080.0),
        None,
    );
    app.storage = bibites_io::storage::StoragePaths::new(in_use.to_path_buf());
    app.user_settings_path = Some(folders.dir.join("settings.json"));
    app.other_data_roots = data_roots_of(
        in_use.to_path_buf(),
        Some(folders.game.clone()).filter(|game| game.is_dir()),
        folders.local.clone(),
    )
    .split_off(1);
    app
}

/// The texts the Save Game panel draws at 1920 x 1080.
fn save_panel_texts(app: &App) -> Vec<String> {
    let mut frame = ui::UiFrame::new(ui::UiFrame::scaler(1920.0, 1080.0));
    save_panel::draw(
        &mut frame,
        app,
        &ui::UiAssets::empty(),
        None,
        1920.0,
        1080.0,
    );
    frame
        .draws
        .into_iter()
        .filter_map(|draw| match draw {
            ui::UiDraw::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

/// C (D3, D5): Load Game and Save Game hold the same saves, the ones of the other folder say where they are, and the panel says where it saves.
#[test]
fn both_lists_hold_the_same_saves_and_say_where_the_others_are() {
    let folders = Folders::new("c");
    Folders::fill(&folders.game, "of-the-game.zip");
    Folders::fill(&folders.local, "of-the-build.zip");
    for (in_use, own, other, place) in [
        (&folders.local, "of-the-build", "of-the-game", "in game"),
        (&folders.game, "of-the-game", "of-the-build", "in userdata"),
    ] {
        let mut wanted = vec![
            (own.to_owned(), None),
            (other.to_owned(), Some(place.to_owned())),
        ];
        wanted.sort();
        let menu = folders.menu(in_use);
        let mut load: Vec<_> = (0..menu.save_count())
            .filter_map(|row| Some((menu.save_row(row)?.0, menu.save_place(row))))
            .collect();
        load.sort();
        assert_eq!(load, wanted);
        let mut app = app_saving_to(&folders, in_use);
        app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::OpenSavePanel)]);
        let mut save: Vec<_> = app
            .save_panel
            .as_ref()
            .expect("the panel")
            .rows
            .iter()
            .map(|row| (row.name.clone(), row.place.clone()))
            .collect();
        save.sort();
        assert_eq!(save, wanted);
        let texts = save_panel_texts(&app);
        assert!(texts.iter().any(|text| text == place), "{texts:?}");
        assert!(
            texts.iter().any(|text| text.starts_with("Saves to: ")
                && Path::new(text).ends_with(Path::new("Savefiles"))),
            "{texts:?}"
        );
    }
}

/// D (D4): saving under the name of a save of the other folder writes to the one in use and leaves the other file's bytes as they were; the delete
/// button does not reach into the other folder either.
#[test]
fn saving_never_writes_to_the_other_folder() {
    let folders = Folders::new("d");
    Folders::fill(&folders.game, "same.zip");
    let other = folders.game.join("Savefiles").join("same.zip");
    let before = std::fs::read(&other).expect("the other save");
    let mut app = app_saving_to(&folders, &folders.local);
    app.apply_ui_actions(&[ui::UiAction::Invoke(ui::ControlCommand::OpenSavePanel)]);
    app.apply_ui_actions(&[ui::UiAction::SavePanel(save_panel::SaveAction::Row(0))]);
    let panel = app.save_panel.as_ref().expect("the panel");
    assert_eq!(panel.name, "same");
    assert!(
        !panel.replaces_a_save(),
        "the folder in use has no such save"
    );
    app.apply_ui_actions(&[ui::UiAction::SavePanel(save_panel::SaveAction::Delete)]);
    assert!(app.confirm_dialog.is_none());
    assert_eq!(std::fs::read(&other).expect("kept"), before);
    app.save_named("same");
    assert!(folders.local.join("Savefiles").join("same.zip").is_file());
    assert_eq!(std::fs::read(&other).expect("kept"), before);
}
