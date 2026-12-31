# SPEC-074: ModCommands

- **Status:** borrador
- **Branch:** `feat/spec-074-mod-commands`
- **Milestone:** [M2](../modding/M2-Behaviour.md)
- **Depends on:** SPEC-073

## 1. Goal and scope
A mod requests changes and the engine applies them.
**Out of scope:** new content; reordering mods by the player (M4).

## 2. Contracts
- **D1:** mods never write state; they emit commands applied at a fixed point: the end of the tick, once every mod has received its events.
- **D2:** first commands: change a bibite's energy (add, multiply, set) and spawn a pellet.
- **D3:** the commands on one value combine in this order: `set`, then adds, then multiplies. With several `set`, the last mod in load order wins. Within each kind they apply in mod load order and then in the order each mod sent them, so rounding is always the same.
- **D4:** the engine enforces limits (energy never below zero) once, on the combined result.
- **D5:** an invalid command counts as a mod failure (SPEC-070 D6).

## 3. Tests
Two mods changing the same energy give the same, documented result on every run and thread count, with `set`, add and multiply mixed: energy 50 with `set 10`, `add 5` and `multiply 2` ends at 30 whichever mod sends each one. Invalid commands pause the world. A command for a dead bibite is defined and tested.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | Command queue and energy | - |
| 2 | Combination rules | - |
| 3 | Pellet spawning | - |

## 5. Closing criteria
- [ ] Tests of section 3 pass
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariants of `AGENTS.md` audited
- [ ] `docs/CHANGELOG.md` updated

## 6. Record
