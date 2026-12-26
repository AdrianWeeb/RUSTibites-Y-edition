# SPEC-066 — OneSaveFolder

- **Status:** cerrada (drafted and approved by the user on 2026-12-26)
- **Branch:** `fix/spec-066-one-save-folder` (from `develop`)
- **Item:** — (user report on the alpha build `feea3ae`: the saves folder and the list of saves change from one time to the next)

## 1. Goal and scope

The player always knows which folder the game saves to, and the lists and the *open folder* buttons agree with it, however the build was started.

There are two data folders: the build's own `userdata` and the original game's (`AppData/LocalLow/The Bibites/The Bibites`). The launcher decides which one receives the saves:

| Started with | Saves, autosaves, bibites and scenarios go to |
|---|---|
| `Play.bat` | `userdata` of the build |
| `Play-with-my-game-saves.bat` | the original game's folder |
| `RUSTibites.exe` directly | the original game's folder when it exists, else `userdata` |

**Cause, read in the code.** The screens do not follow that choice in the same way:

- Load Game lists both folders together without saying which save is where (`reload_saves`).
- The Save Game panel lists only the folder in use (`save_panel::read_rows`), so the same save is in one list and not in the other.
- *Open folder* of Load Game and of Scenarios opens the first folder that exists in `menu_data_roots`, and the original game's always comes first. After `Play.bat` it shows a folder where the new saves are not.
- The Library already does it right: it uses the folder in use.
- `userdata` is relative to the working directory (`StoragePaths::default_local`), so starting the executable from another place looks for another `userdata`.

**Out of scope:** moving, copying, renaming or deleting any save of the player; changing the destination of each launcher.

## 2. Contracts

- **D1 (the folder in use comes first):** `menu_data_roots` starts with the folder that receives the saves; the other one follows when it exists.
- **D2 (open folder):** Load Game opens the folder of the selected save, or the one in use with nothing selected. Scenarios opens the one in use. A folder in use that does not exist yet is created before it is opened.
- **D3 (one list):** the lists of Load Game and Save Game show the saves of both folders. Each save of the folder that is not in use carries a short label saying where it is.
- **D4 (saving never writes to the other folder):** the Save Game panel always writes to the folder in use. Picking a save of the other folder only takes its name, and the "already exists" mark looks at the folder in use alone.
- **D5 (visible destination):** the Save Game panel says where it saves.
- **D6 (fixed place):** without `RUSTIBITES_DATA_DIR`, a packaged build finds `userdata` beside its executable. Runs from the repository keep using the working directory.

D3 and D5 add text the original game does not have, because it has a single folder.

## 3. Tests

Synthetic, in temporary folders, with the file manager replaced by a recorder:

- **A (fails today, D1, D2):** two folders with saves: with each one in use, *open folder* opens it, and with a save selected opens that save's folder.
- **B (D2):** the folder in use does not exist: it is created and opened, with no error message.
- **C (fails today, D3):** both lists hold the same saves, with the label on those of the other folder only.
- **D (D4):** saving under the name of a save of the other folder writes to the one in use and leaves the other file's bytes as they were.
- **E (D6):** the location for a packaged build and for a repository run.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Folder in use first, *open folder*, fixed place (D1, D2, D6; tests A, B, E) | `66d8d3b` |
| 2 | Lists with labels and visible destination (D3, D4, D5; tests C, D) | `0ff4878` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/DEVIATIONS.md`, `docs/CHANGELOG.md` and the README of the package updated (`docs/PARITY_REMAINING.md` does not apply)
- [x] Checked in the exported build with each of the three ways to start it
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

Stage hashes and audit notes.

**Stage 1 (`66d8d3b`).** A, B and E failed first for the stated cause (the game's folder was opened with `userdata` in use; a packaged executable resolved the relative `userdata`). A packaged build is recognised by the package's `VERSION.txt` beside the executable. The SPEC-043 test of the *open folder* buttons was changed to D2: a missing folder is now created instead of reported.

**Stage 2 (`0ff4878`, deviation D36).** C and D failed first (the Save Game panel listed only the folder in use). The label is the name of the data folder ("in userdata", "in The Bibites"). Two choices beyond the text of D4: the panel's Delete does nothing on a save of the other folder (its button shows disabled), so the panel cannot remove a file it could not write; Load Game still deletes from either folder, as before. Opening the panel checks only the saves of the folder in use for corruption, so that a large game folder does not hold the click.

**Audit and close (2026-12-26).** `scripts\check.ps1` exit 0 (SPEC-065's click audit and SPEC-064's layout tests included). No simulation code changed; no new file in the root of `src/`. Package `RUSTibites-alpha-2026-12-26-0ff4878`, run from a copy with a temporary user profile: `Play.bat` saves to `userdata`, `Play-with-my-game-saves.bat` to the game's folder, and `RUSTibites.exe` started from another folder to the game's folder with the game present and to the `userdata` beside itself without it. The lists, labels and buttons were checked by the synthetic tests and a headless picture of the Save Game panel, not by clicking in the exported window.
