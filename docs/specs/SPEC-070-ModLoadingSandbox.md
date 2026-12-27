# SPEC-070: ModLoadingSandbox

- **Status:** borrador
- **Branch:** `feat/spec-070-mod-loading`
- **Milestone:** [M1](../modding/M1-FirstMod.md)
- **Depends on:** SPEC-069

## 1. Goal and scope
The game loads mods from `mods/`, runs them isolated and survives their failures.
**Out of scope:** what a mod can ask for (SPEC-071 onwards), dependencies, mod data.

## 2. Contracts
- **D1:** `mods/` sits in the game's root folder, one subfolder per mod.
- **D2:** each mod has `mod.toml` (`id`, `name`, `version`, `api`) and `logic.wasm`. An unsupported `api` or a broken manifest is logged and the mod is not loaded.
- **D3:** mods load in `id` order.
- **D4:** a mod reaches only the functions the game hands it: no disk, network or clock. It has its own memory, never the game's.
- **D5:** every call has instruction and memory limits. Instructions are counted, not timed.
- **D6:** on failure the call's effects are dropped, the world pauses and the mod is named.
- **D7:** a saved world records the `id` and `version` of its mods. Opening it without one of them warns and continues.
- **D8:** the runtime lives in its own crate; `bibites-core` stays `forbid(unsafe_code)`. `docs/ARCHITECTURE.md` is updated in this spec.
- **D9:** the viewer and the headless CLI load mods the same way. Without mods, results are bit for bit unchanged.

Open before approval:
- Where the log file goes.
- Whether "root folder" means next to the executable or next to the saves (SPEC-066).
- Limit values (from SPEC-069).
- That the recorded mod list does not stop the original game from loading the save.

## 3. Tests
Synthetic, with test mods: a valid one; broken manifest; unsupported `api`; endless loop; too much memory; a trap. Saved world round trip with a mod present and missing. Faithful results unchanged with no mods.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | Discover and read manifests, log | - |
| 2 | Sandbox, limits and failures | - |
| 3 | Record mods in the saved world | - |

## 5. Closing criteria
- [ ] Tests of section 3 pass
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariants of `AGENTS.md` audited
- [ ] `docs/CHANGELOG.md` updated

## 6. Record
