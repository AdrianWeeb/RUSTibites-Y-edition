# SPEC-070: ModLoadingSandbox

- **Status:** borrador
- **Branch:** `feat/spec-070-mod-loading`
- **Milestone:** [M1](../modding/M1-FirstMod.md)
- **Depends on:** SPEC-069

## 1. Goal and scope
The game loads mods from `mods/`, runs them isolated and survives their failures.
**Out of scope:** what a mod can ask for (SPEC-071 onwards), dependencies, content declared by mods and its dormant data (M3).

## 2. Contracts
- **D1:** `mods/` sits in the game's root folder, one subfolder per mod.
- **D2:** each mod has `mod.toml` (`id`, `name`, `version`, `api`) and `logic.wasm`. An unsupported `api` or a broken manifest is logged and the mod is not loaded.
- **D3:** mods load in `id` order.
- **D4:** a mod reaches only the functions the game hands it: no disk, network or clock. It has its own memory, never the game's.
- **D5:** every call has instruction and memory limits. Instructions are counted, not timed.
- **D6:** on failure the call's effects are dropped, the world pauses and the mod is named. The headless CLI has nothing to pause: it stops at that tick, prints the mod, the call and the reason, writes the `--save` file (if asked for) with the world as it stood, and exits with a non-zero code.
- **D7:** a saved world records the `id` and `version` of its mods. Opening it without one of them warns and continues; the missing mod's record and state are kept as they are and written again by the next save.
- **D8:** the runtime lives in its own crate; `bibites-core` stays `forbid(unsafe_code)`. `docs/ARCHITECTURE.md` is updated in this spec.
- **D9:** the viewer and the headless CLI load mods the same way. Without mods, results are bit for bit unchanged.
- **D10:** a mod's memory is lost when the game closes, so each mod has a state of its own: one block of bytes, with a size limit, that the mod hands over when the world is saved and gets back when it is loaded (the raw exports are fixed here and tested with hand-written test mods; SPEC-071 D6 gives authors their Rust form). It is stored next to the mod's record. The engine does not read it.
- **D11:** the `.bb8state` checkpoint carries the mod list, each mod's state and, once SPEC-071 D7 adds it, its random stream. A checkpoint promises an identical resume, so restoring it with a mod missing or in another version is an error, not a warning. A build that does not know mods must refuse the file, not ignore them.
- **D12:** the mod list and states are a field of `WorldContents`. Entries a save does not know cannot carry them: `save_world_contents` writes without the original bundle and drops them. Without mods, the files are written as today.

Open before approval:
- Where the log file goes.
- Whether "root folder" means next to the executable or next to the saves (SPEC-066).
- Limit values, the state's size included (from SPEC-069).
- That the recorded mod list and states do not stop the original game from loading the save. `Here/` or the game itself has to confirm it.

## 3. Tests
Synthetic, with test mods: a valid one; broken manifest; unsupported `api`; endless loop; too much memory; a trap. The CLI exits with an error that names the mod. Saved world round trip with a mod present and missing: the state survives both. A run of N ticks and the same run split by a checkpoint end alike, mod states included; a checkpoint is refused when a mod is missing or has another version. Faithful results unchanged with no mods.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | Discover and read manifests, log | - |
| 2 | Sandbox, limits and failures | - |
| 3 | Record mods and their state in the saved world and the checkpoint | - |

## 5. Closing criteria
- [ ] Tests of section 3 pass
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariants of `AGENTS.md` audited
- [ ] `docs/CHANGELOG.md` updated

## 6. Record
