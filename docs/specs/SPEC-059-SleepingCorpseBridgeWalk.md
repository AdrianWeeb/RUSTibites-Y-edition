# SPEC-059 — SleepingCorpseBridgeWalk

- **Status:** aprobada (approved by the user on 2026-12-21; drafted the same day from the crowded-worlds measurements)
- **Branch:** `perf/spec-059-sleeping-corpse-bridge-walk` (from `develop`)
- **Item:** — (user report: TPS are low and uneven in crowded worlds; after SPEC-053)

## 1. Goal and scope

On the user's autosave ("Drifting Scenario", 406 h, 466 living, 1,396 corpses, ~5,500 pellets) a tick costs 2.41 ms on one thread (415 ticks/s). Removing the corpses from a copy of the save brings it to 1.42 ms: the corpses cost ~1.0 ms per tick, 0.72 µs each, the largest single cost of the tick. Of that, 0.46 ms is in `physics`:

| Physics stage | ms added by the corpses |
|---|---|
| `build-bibites` | 0.11 |
| `x-order` | 0.05 |
| `solve` | 0.09 |
| `after` | 0.08 |

SPEC-041 stage 5 already keeps corpses at rest out of the step (`body/corpse_sleep.rs`), but in place: the bibite arrays of the bridge are by dense position, so every sleeping corpse still walks the build and the write-back each tick (`body/physics_bridge.rs`, around lines 975-1245 on `develop` `06c24fe`): its pose is copied, its rest key is checked (`rest_state`, `is_fixed_point`), it gets an invalid box and a default solver body, and `after_step` skips it one by one. Part of the 0.46 ms is awake corpses, which is required work.

Goal: a sleeping corpse costs (close to) nothing in `physics` while it sleeps, with the world unchanged bit for bit.

**Not measured yet:** how many of the 1,396 corpses sleep in a normal tick. About 1,080 is an inference from SPEC-053 stage 5 (corpses woken per drag change), not a count. `CorpseSleepStats` (`body/corpse_sleep.rs`) has it but is not printed by `bench`.

**Measurements date from `develop` `4884758`.** SPEC-058 (ghost spatial-hash entries) landed afterwards; it does not touch the physics bridge, but stage 1 measures again on the current `develop`.

**Out of scope:**
- The per-corpse turn in `body`, the hash refresh and the summaries: SPEC-060.
- The animated drag (~0.55 ms per tick on this save): SPEC-053's open remainder.
- Pool sizes per stage: measured again for this save on a quiet machine (`RUSTIBITES_GATES=fixed,<stage>=max`), no gain, as SPEC-050 found.
- Corpse decay and what the living sense of corpses: required work.

## 2. Contracts

- **D1 (measure first):** stage 1 prints the corpse-sleep counters in `bench` (asleep now, skipped, slept, woken by a change, woken by a touch, per tick on average) and the "before" table on a synthetic crowded world. No engine change in stage 1; `state_fingerprint` unchanged.
- **D2 (what changes):** sleeping corpses stop costing per tick in `build-bibites`, `x-order` and `after`, for example by keeping their dense positions out of the walks (a compact list of awake positions, or a skip mask the loops jump over in blocks) instead of re-checking every one. The exact design is chosen in stage 2 after reading the invariants written in `body/corpse_sleep.rs` and `physics_bridge.rs`; it is written into this spec before stage 3 code.
- **D3 (what must not change):** the waking rules of SPEC-041 stage 5 and SPEC-053 D7 (a change of pose or record wakes the corpse, a box or a joint touching it wakes it, a renewed damping key does not). A corpse that would be woken today is woken on the same tick.
- **D4 (Faithful):** `state_fingerprint` identical before and after, serial and multithreaded (1 and 8 threads), on every world of section 3. No `--fast-math`.
- **D5 (gain):** the change is kept only if `physics` on the reference world drops by at least 10 % of the stages it touches (the SPEC-048/049 rule), measured interleaved, median `steady`. Otherwise the code is discarded and the spec closes with the figures.

## 3. Tests

- **T1 (counter):** a synthetic world with N resting corpses reports N asleep in the new `bench` counters after warm-up, and 0 when corpses are disabled.
- **T2 (work):** a synthetic world with many resting corpses and a few living bibites: the number of dense positions the build and the write-back visit per tick (a counter added in stage 1) does not grow with the sleeping corpses after the change. Fails today.
- **T3 (bit-exact):** the existing corpse-sleep tests, T4/T5 of SPEC-053 and the SPEC-054 guard stay green; a world with corpses that fall asleep, are touched, bitten, renewed and burst gives the same `state_fingerprint` with the layer as without it, on 1 and 8 threads.
- **Measurement:** `bench --scenario <copy of the autosave> --ticks 4000 --warmup 500 --repeat 3`, 1 thread and automatic threads, `PhaseTimings` of `build-bibites`, `x-order`, `solve`, `after` and ticks/s, before and after, interleaved, on a quiet machine. Plus a synthetic crowded world (`bench --corpses`) so the figure does not depend on a user save.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Corpse-sleep and bridge-walk counters in `bench`; "before" table on the autosave copy and a synthetic world | — |
| 2 | Design (D2) written into the spec after reading the invariants; T2 failing | — |
| 3 | Engine change; T1-T3 green; "after" table; D5 decides | — |

## 5. Closing criteria

- [ ] Section 3 tests green
- [ ] `scripts\check.ps1` exit 0
- [ ] `AGENTS.md` invariants audited
- [ ] `docs/CHANGELOG.md` updated (and `docs/PROFILING.md` if `bench` prints new counters)
- [ ] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

- 2026-12-21: drafted from the crowded-worlds phase 1-2 measurements (develop `4884758`, `perf` build, copy of `autosave_20261220113313.zip`). Risk: medium-high, the bridge arrays are by dense position and several passes rely on it. Can run in parallel with SPEC-060 only if their files do not overlap (`physics_bridge.rs` and `corpse_sleep.rs` here; `body/tick.rs`, `body/store.rs`, `world/step.rs` there).
