# SPEC-075: ModTestingAndReference

- **Status:** borrador
- **Branch:** `feat/spec-075-mod-testing`
- **Milestone:** [M2](../modding/M2-Behaviour.md)
- **Depends on:** SPEC-074

## 1. Goal and scope
An author finds mistakes without opening the game and looks up every API function.
**Out of scope:** a graphical editor, publishing or distributing mods.

## 2. Contracts
- **D1:** a CLI command runs a mod on a small synthetic world for N ticks and reports failures, log and timing.
- **D2:** the API reference covers every function, event, field and command of the current `0.x`.
- **D3:** errors name the mod, the call and the reason.

## 3. Tests
The command passes the example mod and fails each hostile test mod with a clear message.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | Test command | - |
| 2 | Reference and example of a mod that changes the world | - |

## 5. Closing criteria
- [ ] Tests of section 3 pass
- [ ] `scripts\check.ps1` exit 0
- [ ] `docs/CHANGELOG.md` updated

## 6. Record
