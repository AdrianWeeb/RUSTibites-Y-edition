# SPEC-072: ModEvents

- **Status:** borrador
- **Branch:** `feat/spec-072-mod-events`
- **Milestone:** [M2](../modding/M2-Behaviour.md)
- **Depends on:** SPEC-071

## 1. Goal and scope
The engine tells mods what happens: tick, birth, death.
**Out of scope:** reading details of the world (SPEC-073), changing it (SPEC-074), other events.

## 2. Contracts
- **D1:** a mod receives only the events it subscribes to. Unused events cost nothing.
- **D2:** events arrive in batches, never one call per bibite.
- **D3:** order is fixed (by entity id, then mod load order) and independent of the thread count.
- **D4:** the time each mod takes is measured and visible to the player.
- **D5:** events are delivered once per `World::tick`, at its end. In `Vanilla` slow motion a tick runs several shorter steps: their events are gathered and delivered together, with one tick event that carries the simulated time that passed.
- **D6:** an event carries its own data, because the bibite may be gone at the end of the tick (swallowed, or dead with corpses off). Birth: id, parent if any, species, position, and whether it hatched or was spawned. Death: id, species, position, age, energy and cause, all taken at the moment of death.
- **D7:** the engine has no birth event today (hatching and the spawner are separate paths) and its death event carries only id and cause; both are completed here. Loading a world is not a birth.

## 3. Tests
A counting mod matches the engine's hatched births and deaths, also across a save and load; spawned births match the spawner. A bibite swallowed whole and one that dies with corpses off arrive with their data. `Vanilla` slow motion gives one tick event per tick and loses no birth or death. Same result serial and multithreaded. No mods: results unchanged.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | Subscriptions and tick event | - |
| 2 | Birth and death batches | - |
| 3 | Per-mod timing | - |

## 5. Closing criteria
- [ ] Tests of section 3 pass
- [ ] `scripts\check.ps1` exit 0
- [ ] `PhaseTimings` with no mods, before and after
- [ ] `docs/CHANGELOG.md` updated

## 6. Record
