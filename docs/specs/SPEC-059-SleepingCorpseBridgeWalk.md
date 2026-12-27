# SPEC-059 — SleepingCorpseBridgeWalk

- **Status:** cerrada (approved by the user on 2026-12-21; drafted the same day from the crowded-worlds measurements)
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

### D2 design (stage 2)

What a sleeper is after the build does not change from one tick to the next: its kept body, its invalid box and its static solver copy are by dense position and survive the step (`integrate_free` and the write-back leave a static body alone). So the build **parks** it: a per-position tag in `CorpseSleep` says the position already holds that sleeper's three entries. A tick then costs a parked sleeper only the check D3 requires:

- **Parked and its rest holds** (same slot, pose stamped this tick, same colliders generation, same key and flags): nothing else is written. The pose itself must still be compared: the writers of poses (`body/tick.rs`, `body/store.rs`) give no change notice, and waking rules may not change.
- **Only its damping changed** (animated drag, SPEC-053 D7): the same `is_fixed_point` question as before, after putting the new damping into the parked body and solver copy. It stays parked.
- **Anything else** (other key, other position, other body, touched by a box or a joint): the position is unparked and takes the full build, as today.
- A parked body stays `active = false` between steps; the full build and the waking set it back to `true`. The two per-tick loops that switched sleepers off and on again, and rebuilt their solver copy, run for newly parked ones only.
- The write-back after the step looks at the dense rank before it touches the record (pooled path) and at the sleep state before it looks the slot up (serial path).

**Not changed: `x-order`.** Its passes over the invalid boxes are in `physics/broadphase.rs` and cost a few nanoseconds per sleeper; most of what the corpses add there is the awake ones.

**Visit counters:** a position counts as a build visit when the build writes its body, box or solver copy (a parked sleeper does not, renewed or not).

## 3. Tests

- **T1 (counter):** a synthetic world with N resting corpses reports N asleep in the new `bench` counters after warm-up, and 0 when corpses are disabled.
- **T2 (work):** a synthetic world with many resting corpses and a few living bibites: the number of dense positions the build and the write-back visit per tick (a counter added in stage 1) does not grow with the sleeping corpses after the change. Fails today.
- **T3 (bit-exact):** the existing corpse-sleep tests, T4/T5 of SPEC-053 and the SPEC-054 guard stay green; a world with corpses that fall asleep, are touched, bitten, renewed and burst gives the same `state_fingerprint` with the layer as without it, on 1 and 8 threads.
- **Measurement:** `bench --scenario <copy of the autosave> --ticks 4000 --warmup 500 --repeat 3`, 1 thread and automatic threads, `PhaseTimings` of `build-bibites`, `x-order`, `solve`, `after` and ticks/s, before and after, interleaved, on a quiet machine. Plus a synthetic crowded world (`bench --corpses`) so the figure does not depend on a user save.

### "Before" figures (stage 1, `develop` `d530610`, `perf` build, 1 thread unless noted, 2026-12-21)

`bench --ticks 4000 --repeat 3`; all runs `steady`. Synthetic world: `--bibites 1860 --corpses 1400 --corpse-decay 0.01 --warmup 1500`.

| | autosave (`--warmup 500`) | autosave, auto threads | synthetic |
|---|---|---|---|
| ticks/s (median) | 462 | 458 | 627 |
| `physics` ms/tick | 0.885 | 0.945 | 1.080 |
| `build-bibites` | 0.150 | 0.162 | 0.137 |
| `x-order` | 0.055 | 0.058 | 0.029 |
| `solve` | 0.194 | 0.208 | 0.309 |
| `after/bibites` | 0.063 | 0.070 | 0.102 |
| dense positions / asleep | 1,891 / 1,336 of 1,396 corpses | same | 1,855 / 872 of 1,400 |
| per tick: skipped, slept, woken by change, by touch | 1,308 / 3.14 / 0.01 / 3.10 | same | 762 / 16.3 / 0.06 / 16.2 |
| per tick: build visits, write-back visits | 1,891 / 583 | same | 1,855 / 1,093 |

### "After" figures and D5 (stage 3, 2026-12-21)

Stage 1 and stage 3 binaries interleaved, 6 rounds, one `--ticks 4000 --repeat 1` run each, medians; one-thread runs pinned to a performance core (on this hybrid CPU an unpinned run that lands on an efficiency core takes twice as long). The "before" figures differ a little from the stage 1 table: these are the interleaved ones D5 asks for.

| | autosave, 1 thread | autosave, auto threads | synthetic, 1 thread |
|---|---|---|---|
| ticks/s | 483.5 -> 499.5 | 465 -> 483 | 619 -> 615 |
| `physics` ms/tick | 0.886 -> 0.841 | 0.931 -> 0.883 | 1.115 -> 1.115 |
| `build-bibites` | 0.148 -> 0.141 | 0.159 -> 0.150 | 0.142 -> 0.146 |
| `x-order` | 0.056 -> 0.056 | 0.058 -> 0.058 | 0.030 -> 0.030 |
| `solve` | 0.196 -> 0.191 | 0.204 -> 0.202 | 0.317 -> 0.321 |
| `after/bibites` | 0.063 -> 0.057 | 0.068 -> 0.063 | 0.105 -> 0.108 |

- Build visits on the autosave: 1,891 -> 583 per tick. Write-back visits were already 583.
- `state_fingerprint` identical before and after on 1 and 8 threads: autosave `15962296459757457028`, synthetic `13978433152087435699` (1,500 ticks).
- **D5: kept** (the user's decision, with these figures). `physics` drops 0.045 ms on the reference world. That is above 10 % of the three stages D2 changes (0.267 ms) and about at 10 % if `solve` is counted too (0.463 ms).
- The goal was only met in part. Of the 0.46 ms the corpses add to `physics`, this recovers about 0.045: the write-back already skipped sleepers and the build cost little per sleeper. The synthetic world gains nothing.
- Seen, not investigated: a sleeper is woken by a touch 3.1 times per tick on the autosave and 16 on the synthetic world, probably overlapping piles waking each other.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Corpse-sleep and bridge-walk counters in `bench`; "before" table on the autosave copy and a synthetic world | `ef046a7` |
| 2 | Design (D2) written into the spec after reading the invariants; T2 failing | `adeb97f` |
| 3 | Engine change; T1-T3 green; "after" table; D5 decides | `d2d4dca` |

## 5. Closing criteria

- [x] Section 3 tests green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/CHANGELOG.md` updated (and `docs/PROFILING.md` if `bench` prints new counters)
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

- 2026-12-21: drafted from the crowded-worlds phase 1-2 measurements (develop `4884758`, `perf` build, copy of `autosave_20261220113313.zip`). Risk: medium-high, the bridge arrays are by dense position and several passes rely on it. Can run in parallel with SPEC-060 only if their files do not overlap (`physics_bridge.rs` and `corpse_sleep.rs` here; `body/tick.rs`, `body/store.rs`, `world/step.rs` there).
- 2026-12-21: stages 1-3 done and closed. T1 and T2 are CLI tests (`resting_corpses_show_in_the_bench_counters`, `sleeping_corpses_are_not_walked_by_the_bridge`); T3 adds `parked_corpses_leave_the_world_as_it_would_be_without_the_layer`. Besides its own files the spec touched `body/mod.rs` (export of the counters), `world/spawner.rs` (`corpse_bridge_stats`) and `world/tests.rs`.
