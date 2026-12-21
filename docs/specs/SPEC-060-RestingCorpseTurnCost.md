# SPEC-060 — RestingCorpseTurnCost

- **Status:** aprobada (approved by the user on 2026-12-21; drafted the same day from the crowded-worlds measurements)
- **Branch:** `perf/spec-060-resting-corpse-turn-cost` (from `develop`)
- **Item:** — (user report: TPS are low and uneven in crowded worlds; after SPEC-053)

## 1. Goal and scope

On the user's autosave ("Drifting Scenario", 406 h, 466 living, 1,396 corpses, ~5,500 pellets, one thread, 2.41 ms per tick) the corpses cost ~1.0 ms per tick. SPEC-059 takes the 0.46 ms in `physics`; this spec takes what a corpse at rest still pays outside it:

| Phase | ms added by the corpses | Where |
|---|---|---|
| `body` | 0.31 (pass-b 0.18, pass-a 0.05) | the corpse turn |
| `sensing` | 0.14 (hash-refresh 0.05) | the bibite hash refresh |
| `rad` | 0.05 at 1 thread, nearly 0 with automatic threads | the summary refresh |
| `events-stats`, `animators` | 0.02 each | not looked at |

Three candidates, each kept or discarded on its own measured gain:

1. **The corpse turn re-syncs the whole pose.** In pass B (`body/tick.rs`, around lines 893-925 on `develop` `06c24fe`) a corpse that does not burst re-stamps `phys_stamp` and calls `sync_pose_from_record` (`body/store.rs`), which rewrites the 64-byte `BibitePose`, the flags and the sense throttle, although `corpse_tick` (`body/params.rs`) only changes health, energy and decay. Risk medium: `phys_stamp` and the pose feed the resting-corpse key (`body/corpse_sleep.rs`) and the 64-byte path of `build-bibites`.
2. **The hash refresh re-places every corpse.** `World::refresh_bibite_hash` (`world/step.rs`) calls `SpatialHash::update` for every bibite, resting corpses included. `update` (`world/spatial.rs`) already has a fast path for an entry that stays in its cell, so the cost may be the walk itself rather than the update; stage 1 checks this before anything is designed. Risk medium: the order inside a cell decides what fills the 128-slot vision buffer (SPEC-058), so an entry must never move inside its cell because of this change.
3. **The summaries are rebuilt for corpses.** `BibiteStore::refresh_summaries` (`body/store.rs`) recomputes a summary and HUD stats per slot. Risk low.

**Measurements date from `develop` `4884758`.** SPEC-058 changed the spatial hash afterwards (ghost entries are gone, which shrinks the cells sensing walks), so stage 1 measures again on the current `develop`; a candidate whose cost is gone is dropped.

**Out of scope:** the physics bridge walk (SPEC-059); the animated drag (SPEC-053); corpse decay and what the living sense of corpses (required work); pool sizes per stage (measured, no gain).

## 2. Contracts

- **D1 (measure first):** stage 1 gives, on the current `develop`, the per-phase cost the corpses add (the autosave copy as is against the same copy without corpses, and a synthetic `bench --corpses` world), and for candidate 2 whether the cost is in the walk or in `update`. No engine change in stage 1.
- **D2:** each candidate is its own stage with its own before/after figures. The design of each is written into this spec before its code.
- **D3 (Faithful):** `state_fingerprint` identical before and after, serial and multithreaded (1 and 8 threads). The spatial hash after the change is identical to the one before, down to the order inside every cell (the existing test that compares `sync_bibite_hash` with the full pass is the model). The pose a corpse hands the physics is the same bits as today.
- **D4 (gain):** a candidate is kept only if the phase it touches drops by at least 10 % of that phase (the SPEC-048/049 rule), measured interleaved, median `steady`, on a quiet machine. Otherwise its code is discarded and the figures stay in the log.

## 3. Tests

- **T1 (turn):** a synthetic world with resting corpses: after the change, a corpse turn that does not burst leaves its `BibitePose` bit-identical to what `sync_pose_from_record` would write, and the resting-corpse key holds (no corpse woken by its own turn). Includes a corpse bitten, renewed by a drag change (SPEC-053 D7) and one that bursts.
- **T2 (hash):** after many ticks with resting, moving, dying and hatching corpses, the bibite hash equals a hash refreshed the old way, cell order included, on 1 and 8 threads.
- **T3 (summaries):** HUD counts (population, corpses, generation, age) and `rad_live` equal the full recount every tick of a run where corpses appear, decay and burst.
- **T4 (bit-exact):** the corpse-sleep tests, SPEC-053 T4/T5 and the SPEC-054 guard stay green; `state_fingerprint` unchanged on the reference worlds.
- **Measurement:** `bench --scenario <copy of the autosave> --ticks 4000 --warmup 500 --repeat 3`, 1 thread and automatic threads, `PhaseTimings` of `body` (pass-a, pass-b), `sensing` (hash-refresh), `rad` and ticks/s, before and after, interleaved.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Measurement on the current `develop`; candidate 2's cost located; candidates that no longer cost dropped | — |
| 2 | Candidate 1: the corpse turn | — |
| 3 | Candidate 2: the hash refresh (only if stage 1 keeps it) | — |
| 4 | Candidate 3: the summaries | — |

## 5. Closing criteria

- [ ] Section 3 tests green
- [ ] `scripts\check.ps1` exit 0
- [ ] `AGENTS.md` invariants audited
- [ ] `docs/CHANGELOG.md` updated
- [ ] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

- 2026-12-21: drafted from the crowded-worlds phase 1-2 measurements (develop `4884758`, `perf` build, copy of `autosave_20261220113313.zip`). Files: `body/tick.rs`, `body/store.rs`, `world/step.rs`, possibly `world/spatial.rs`; SPEC-059 owns `physics_bridge.rs` and `corpse_sleep.rs`. If both run at once, neither touches the other's files.
