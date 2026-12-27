# SPEC-071: FirstModApiAndKit

- **Status:** borrador
- **Branch:** `feat/spec-071-first-mod-api`
- **Milestone:** [M1](../modding/M1-FirstMod.md)
- **Depends on:** SPEC-070

## 1. Goal and scope
An outside author writes a Rust mod that loads and writes to the log.
**Out of scope:** events, reading the world, commands, other languages.

## 2. Contracts
- **D1:** API `0.1` has one hook, `on_load`, and one function, writing a message to the log.
- **D2:** Rust first, through an SDK crate that hides the raw WebAssembly boundary.
- **D3:** the kit is the SDK, a template, one example mod and a guide from install to a loaded mod.
- **D4:** `0.x` versions may break; the guide says so.
- **D5:** log messages have a length and rate limit.

## 3. Tests
The example mod compiles and its message appears in the log. An oversized or invalid message is handled without crashing.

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
