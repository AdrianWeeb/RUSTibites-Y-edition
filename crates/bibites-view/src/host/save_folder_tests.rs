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
