# SPEC-071: FirstModApiAndKit

- **Status:** borrador
- **Branch:** `feat/spec-071-first-mod-api`
- **Milestone:** [M1](../modding/M1-FirstMod.md)
- **Depends on:** SPEC-070

## 1. Goal and scope
An outside author writes a Rust mod that loads, writes to the log and keeps its own state between sessions.
**Out of scope:** events, reading the world, commands, other languages.

## 2. Contracts
- **D1:** API `0.1` has two hooks, `on_load` and `on_save` (D6), and two functions: writing a message to the log and drawing a random number (D7).
- **D2:** Rust first, through an SDK crate that hides the raw WebAssembly boundary.
- **D3:** the kit is the SDK, a template, one example mod and a guide from install to a loaded mod.
- **D4:** `0.x` versions may break; the guide says so.
- **D5:** log messages have a length and rate limit.
- **D6:** `on_save` returns the mod's state and `on_load` receives it, or nothing in a world that is new to the mod (SPEC-070 D10). The guide says plainly that anything left out of the state is lost on loading and makes the reloaded run differ.
- **D7:** randomness comes only from the engine. Each mod has its own stream, derived from the world's seed and the mod's `id`; it never draws from the world's stream, so adding a mod does not move the engine's draws or another mod's. The position of the stream is saved with the state.

## 3. Tests
The example mod compiles and its message appears in the log. An oversized or invalid message is handled without crashing. A state survives save and load. Random numbers repeat with the same seed, continue after a load as if there had been none, and do not change when another mod is added; a mod that only draws leaves the world's results unchanged.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | API and SDK | - |
| 2 | Template, example and guide | - |

## 5. Closing criteria
- [ ] Tests of section 3 pass
- [ ] Someone outside creates a mod following only the guide
- [ ] `scripts\check.ps1` exit 0
- [ ] `docs/CHANGELOG.md` updated

## 6. Record
