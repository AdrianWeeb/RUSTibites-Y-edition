# SPEC-073: ModWorldReading

- **Status:** borrador
- **Branch:** `feat/spec-073-mod-world-reading`
- **Milestone:** [M2](../modding/M2-Behaviour.md)
- **Depends on:** SPEC-072

## 1. Goal and scope
A mod reads a first, small set of bibite data.
**Out of scope:** writing; pellets, zones and brains unless added before approval.

## 2. Contracts
- **D1:** the mod receives copies; nothing it writes into them reaches the game.
- **D2:** first fields: id, position, energy, age.
- **D3:** only the fields a mod asks for are copied.
- **D4:** every field added here is part of the public API.

## 3. Tests
A test mod reads known values. Modifying its copy changes nothing. A dead or unknown id is handled.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | Batched read of the first fields | - |

## 5. Closing criteria
- [ ] Tests of section 3 pass
- [ ] `scripts\check.ps1` exit 0
- [ ] `docs/CHANGELOG.md` updated

## 6. Record
