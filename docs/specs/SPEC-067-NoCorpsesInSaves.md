# SPEC-067 — NoCorpsesInSaves

- **Status:** cerrada (drafted and approved by the user on 2026-12-26)
- **Branch:** `fix/spec-067-no-corpses-in-saves` (from `develop`, after SPEC-063)
- **Item:** — (user report on the alpha build `feea3ae`: "I have about 100 bibites, but saving and loading brings some 300 corpses that no longer exist")

## 1. Goal and scope

A save holds the living world. Corpses are not written, not loaded and not counted. Their meat is not lost: each one becomes the meat it was going to leave.

**What was found (2026-12-26, on copies of the user's saves):**

| Save | Living | Corpses in the file | Bibites on the Load card |
|---|---|---|---|
| Desert (2026-11-30) | 99 | 23 | **122** |
| Drifting Scenario (2026-12-23) | 361 | 1015 | 372 (living and eggs) |
| The Drifting Scenario (2026-12-22) | 735 | 1891 | 746 |
| Drifting Scenario, game folder (2026-12-22) | 1066 | 2585 | 1082 |

1. **Corpses outnumber the living almost three to one, and they all travel in the file.** They are not invented by the save: the engine holds them while the world runs (1015 at tick 0 of the Drifting save, 1010 after 1500 ticks) and the viewer draws them. The original game also writes and loads them (`SaveSystem.cs`, every child of `bibiteHolder`).
2. **They pile up because of `corpseDecayFactor` 0.1** in the Drifting worlds: a corpse lasts ten times longer. At the measured decay, half of them still had more than 24 simulated minutes left.
3. **The Load card can count them.** It shows the `nBibites` stored in the file. Builds before SPEC-030 stored corpses in it, so Desert says 122 with 99 living and no eggs. The Save panel counts right, so both screens disagree about the same world.

The user decided that corpses must not come back from a save. That leaves the original game's behaviour (section 2, D5).

**Out of scope:**
- Corpses while a world runs: they stay, decay and burst as today, with the same `corpseDecayFactor`.
- The command line (`run`, `info`, `check`, `bench`) and checkpoints: they keep the exact state, corpses included, because the fingerprints and parity tests depend on it.
- Existing files are never rewritten. An old save is cleaned when it is loaded.

## 2. Contracts

- **D1 (saving):** a save or autosave written by the viewer holds no corpse. In the file, each corpse is replaced by one meat pellet with the energy it would leave on bursting, plus one spill of its stomach, under the rules of SPEC-063 (the minimum pellet size included). The running world does not change: it keeps its corpses, and saving uses none of its random numbers. The pellet goes at the corpse's place, without jitter.
- **D2 (loading):** a save opened in the viewer goes through the same conversion, so files from older builds and from the original game also start without corpses. Links to a removed corpse (a mouth holding it, a selection) are dropped.
- **D3 (energy):** the total energy of the world is the same before and after the conversion, except for what the minimum pellet size already discards today.
- **D4 (count):** the Load card shows living bibites plus eggs, counted from the save's own entries and not from the stored `nBibites`. It is the number the Save panel shows for the same world.
- **D5 (intentional deviation):** new entry D34 in `docs/DEVIATIONS.md`, active by default. It names the cost: a world that is saved and loaded is no longer identical to one that kept running, because meat that was still inside corpses is available at once.
- **D6 (compatibility):** the original game opens the file: it only finds fewer bibites and more pellets.

## 3. Tests

All synthetic, written first:

- **A (fails today, D1):** a world with 2 living bibites, 1 egg and 3 corpses is saved: the file holds 2 bibites, 1 egg and the meat of the 3 corpses; the world in memory keeps its corpses and its fingerprint.
- **B (fails today, D2):** a save with corpses written by hand is opened: no corpse in the world, and the living are untouched.
- **C (D3):** total energy before and after, with a corpse that has plant and meat in its stomach, and one under the minimum pellet size.
- **D (fails today, D4):** a save whose `nBibites` says 122 with 99 living shows 99.
- **E:** saving, loading and saving again gives the same bibites and pellets.
- **F:** a living bibite that holds a corpse in its mouth loads without the link.
- **G (guard):** the command line path and the checkpoints keep corpses; golden fingerprints unchanged.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | The conversion, on saving and on loading (D1, D2, D3, D6; tests A, B, C, E, F, G), D34 | `a5a253e` |
| 2 | The count on the Load card (D4; test D) | `9fc1bf9` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/DEVIATIONS.md` and `docs/CHANGELOG.md` updated (`docs/PARITY_REMAINING.md` does not apply)
- [x] Copies of the four saves above load without corpses and with the right count
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

Closed on 2026-12-26. Stage 1 `a5a253e`, stage 2 `9fc1bf9`; `scripts\check.ps1` exit 0.

- Tests A, B, C and E failed before the change because the file held 5 bibites instead of 2; D because the card said 122 instead of 99. F is checked inside B: the port never writes what a mouth holds, so it already passed. G is a guard. No golden fingerprint changed.
- The conversion is `WorldContents::corpses_to_meat`. `SaveBrowser` (used only by the viewer) and the viewer's `load_save` call it; `to_contents`, `save_world_contents` and `load_world_contents` keep the corpses.
- Section 1, on copies of the four saves, loaded through `SaveBrowser` without a window:

| Save | Bibites in the file | Loaded | Eggs | Load card, before and after | File saved again |
|---|---|---|---|---|---|
| Desert | 122 | 99 | 0 | 122 -> 99 | 0.67 -> 0.54 MB |
| Drifting Scenario | 1376 | 361 | 11 | 372 -> 372 | 7.1 -> 2.3 MB |
| The Drifting Scenario | 2626 | 735 | 11 | 746 -> 746 | 11.0 -> 3.6 MB |
| Drifting Scenario, game folder | 3651 | 1066 | 16 | 1082 -> 1082 | 14.3 -> 4.7 MB |

- Cost: the conversion takes 9 ms at most. The card reads every entry of the selected save, on up to 8 threads: 10, 50, 97 and 126 ms on these saves (18 to 395 ms on one thread). It is paid once per selected save, not for the whole list.
- Left as it is: the fallback Load browser (`read_save_metadata`, "pop N" in its rows) still shows the stored `nBibites`; it reads up to 12 files at each refresh.
