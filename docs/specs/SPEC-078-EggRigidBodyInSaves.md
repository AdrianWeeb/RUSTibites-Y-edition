# SPEC-078 — EggRigidBodyInSaves

- **Status:** cerrada (drafted, approved by the user and closed on 2026-12-27)
- **Branch:** `fix/spec-078-egg-rigid-body` (from `develop`; D8 says what it needs before stage 1)
- **Item:** — (found while building the safety net of `SPEC-077`, stage 2)

## 1. Goal and scope

An egg that is moving when the world is saved keeps moving when it is loaded, as in the original game. Today it stops.

**What the original does** (`Here/BibitesAssembly`, read 2026-12-27):

1. `SaveSystem.SerializeEgg` calls `SerializationHelper.SerializePosition`, which writes `transform` and, when the object has a `Rigidbody2D`, `rb2d` (`SerializeRigidBody2D`). An egg has one: `EggHatching.InitEgg` takes it with `GetComponent<Rigidbody2D>()` and sets its mass and damping.
2. `SaveSystem.LoadEgg` calls `DeserializePosition`: `transform` first and then, if the file has it, `rb2d` (`DeserializeRigidBody2D`: position, velocity, rotation). Mass and damping are not in the file; `ResumeHatch` works them out again from the genes, after the velocity is set.
3. World saves and the single-egg export (`SaveSystem.SaveEgg`) share `SerializeEgg`.

**What we do** (`crates/bibites-io/src/bundle.rs`): `egg_to_json` writes no `rb2d`. `parse_egg` reads it into the typed `Bb8File::rb2d`, ignores it and sets the velocity to zero; being a typed field, it is not kept among the unknown ones either, so loading and saving an original file drops it. Bibites already do both. The core needs nothing: `EggSave` has `vel`, and `to_save` and `spawn_loaded` carry it.

**Evidence and its limit:** the above comes from the C# and from our code. No save made by the original game was checked (`testdata/` is absent). The egg of the synthetic fixture `save_min.zip` has an `rb2d`, with zero velocity.

**Out of scope:**
- `bibites-core`, and with it everything `SPEC-077` changes.
- The turning speed: the original does not save it for any body, so a spinning egg stops spinning in both games.
- `.bb8state` checkpoints: they already keep the whole motion of an egg.
- Three other differences found nearby, listed in section 6.

## 2. Contracts

- **D1 (fields):** `rb2d` holds exactly these five numbers:

| Field | Original source | Unit | Ours |
|---|---|---|---|
| `px`, `py` | `rb.position` | world units | `EggSave::pos` |
| `vx`, `vy` | `rb.linearVelocity` | world units per simulated second | `EggSave::vel` |
| `r` | `rb.rotation` | degrees, counterclockwise | `EggSave::rot` (already degrees) |

- **D2 (writing):** `egg_to_json` always writes `rb2d`, with all five fields, zeros included, right after `transform`: the original's order and the shape `bibite_to_json` already uses. All five are needed: the original casts each one without a check, so a missing field makes its load fail. World saves, autosaves and both single-egg exports change together, because they share this function.
- **D3 (reading):** the velocity comes from `vx` and `vy`. Position and rotation keep coming from `transform`, and from `rb2d` only when `transform` lacks them: the rule bibites already follow. The original applies `rb2d` last, so where the two disagree it would keep `rb2d`; both describe the same body, and changing the rule for bibites too would change how existing saves load.
- **D4 (saves without it):** a file with no `rb2d`, like every save made by our builds so far, loads as today, with the egg at rest. The original does the same: it skips the step and the new body keeps zero velocity. The lost speed cannot be recovered. A partial `rb2d` also loads, with zero for each missing speed, as with bibites; the original would fail on it.
- **D5 (other direction):** older RUSTibites builds open the new files and ignore the velocity, as they do with files from the original.
- **D6 (no other change):** a world that is not saved and loaded evolves bit for bit as before. A loaded world changes only if its file has an egg with non-zero velocity. No option and no entry in `docs/DEVIATIONS.md`: this removes a difference.
- **D7 (pinned digests):** `crates/bibites-io/tests/physics_saves.rs` pins one number per world over all the files of its save. The numbers of the worlds whose save holds an egg change on purpose; the others must not. To prove that nothing else moved, the present numbers stay, as the digest of the save **with `rb2d` taken out of the `eggs/` files**, and a second number per world pins the whole save. With no egg in the save both numbers are equal, and the test checks it. The comments of that file that say the numbers never change and that an egg has no speed are corrected.
- **D8 (order with `SPEC-077`):** `physics_saves.rs` exists only from commit `9b6e9f1` (stage 2 of `SPEC-077`), not yet in `develop`. Before stage 1 this branch takes that commit, which adds tests and counters and changes no result. The `SPEC-077` branch then takes this spec's commits before its next stage, so that both work against the same numbers.

## 3. Tests

All synthetic, in `crates/bibites-io/tests/`. T1 to T3 are written first and must fail on today's code.

- **T1 (writing, D1, D2):** a world with an egg of known position, rotation and velocity (three different values, none zero) is saved. Its `eggs/egg_0.bb8` has `rb2d` with exactly the five fields and those values, after `transform`. The two single-egg exports give the same section.
- **T2 (reading, D3):** `save_min.zip`, rewritten in memory with the egg's `rb2d` at a non-zero velocity as the original writes it: the loaded egg has that velocity, bit for bit, and after one tick it has moved in that direction. Its position and rotation are those of `transform`.
- **T3 (round trip, D2, D3):** save, load, save again: same egg velocity in bits and identical `eggs/` files.
- **T4 (old saves, D4; its first half passes before and after):** the same file without `rb2d`, and with an `rb2d` that lacks `vy`: both load; the egg is at rest in the first, and has `vx` and zero in the second.
- **T5 (safety net, D7):** `physics_saves.rs` with both numbers per world. The present nine numbers are not edited. Its comparison of the motion of every body, file against loaded world, now covers eggs that move.
- **T6 (guard, D6):** the existing suites pass with no other expected value changed, `physics_safety_net.rs` and the golden fingerprints included.

No performance criterion: it adds one short section per egg to the file and does not run in a tick.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Test only: `physics_saves.rs` takes `rb2d` out of the `eggs/` files before the digest. With today's code there is nothing to take out, so the nine numbers pass unedited; that proves the method | `fa2fca1` |
| 2 | T1 to T4, `egg_to_json` and `parse_egg`, and the second number per world of T5 | `b5dee04` |

## 5. Closing criteria

- [x] Tests of section 3 pass; T1 to T3 were seen failing before the change
- [x] The nine present digests are unedited, and section 6 lists the worlds whose whole digest changed
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/CHANGELOG.md` updated, and a note in `docs/PARITY_REMAINING.md`
- [ ] A save with a moving egg opens in the original game (optional local check by the user)
- [x] Status `cerrada` in `docs/specs/README.md`; the focus stays on `SPEC-077`, in progress

## 6. Log

- 2026-12-27: drafted. Found nearby by reading the same functions, not measured and not part of this spec:
  - **An egg saved with `hatchProgress` 0 never hatches after loading.** `parse_egg` marks an egg as incubating only when its progress is above zero, and `EggStore::tick` skips the others. The original's `ResumeHatch` always resumes.
  - **Birth direction.** The original does not save `birthOrientation`, so a loaded egg hatches facing a random direction (`EggHatching.Hatch`). `parse_egg` always gives it (0, -1).
  - **Pellets.** The original writes a pellet's `rb2d` but `LoadPellet` reads only its position, so its pellets stop on loading. Ours keep their velocity and rotation.
- 2026-12-27: approved by the user as drafted. Commit `9b6e9f1` taken by a merge (D8).
- 2026-12-27, stage 1 (`fa2fca1`): the nine numbers pass unedited with the eggs' files parsed, stripped of `rb2d` and written again.
- 2026-12-27, stage 2 (`b5dee04`): T1 to T3 failed before the change, and so did the second half of T4 (an `rb2d` without `vy`), which the draft wrongly said passed; all pass after it. Of the nine worlds only `eggs` holds eggs at its end: its whole digest went from `14719596369308933228` to `13305263841571191031`. `births_and_deaths` and `everything` have eggs on the way but none in the save.
- Audit: only `crates/bibites-io` changed (`bundle.rs` and its tests); no flat file in `src/`; nothing runs in a tick. `scripts\check.ps1`: exit 0. Not done: opening a save in the original game.
