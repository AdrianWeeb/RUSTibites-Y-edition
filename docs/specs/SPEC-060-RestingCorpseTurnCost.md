# SPEC-060 — RestingCorpseTurnCost

- **Status:** cerrada (gate green 2026-12-21; approved by the user on 2026-12-21; drafted the same day from the crowded-worlds measurements)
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

### Stage 1 figures

`develop` `d16ee17` (SPEC-059 included), `perf` build, one thread, `bench --ticks 4000 --warmup 500 --repeat 3`, three interleaved rounds under the shared measuring lock; median of the nine runs, ms per tick.

| | autosave as is | without corpses | synthetic (`--bibites 2000 --corpses 1500 --corpse-decay 0.01`) |
|---|---|---|---|
| ticks/s | 495.9 | 753.4 | 570.1 |
| `body` | 0.566 | 0.354 | 0.419 |
| `body/pass-a` | 0.065 | 0.017 | 0.051 |
| `body/pass-b` | 0.288 | 0.160 | 0.305 |
| `sensing` | 0.408 | 0.302 | 0.033 |
| `sensing/hash-refresh` | 0.061 | 0.018 | 0.006 |
| `rad` | 0.060 | 0.013 | 0.032 |
| `physics` | 0.825 | 0.546 | 1.236 |

All three candidates still cost. A temporary probe (not committed) located candidate 2: walking the bibites without touching the hash takes ~5 µs per tick, the pass with `update` ~57 µs. The cost is in `update`.

### Design of candidate 2 (written before its code, D2)

`SpatialHash::update` returns early when the entry already holds the given position and radius, compared bit by bit: every writer of an entry leaves it in `cell_of(pos)`, mirrored in its cell, with `max_radius` at least its radius, so the writes it would do are the values already there. No entry is moved, so the order inside every cell is untouched. The read of the entry stays; what is saved is the cell computation and the write into the cell. The gain of D4 is judged on `sensing/hash-refresh`.

### Design of candidates 1 and 3 (written before their code, D2)

Stage 1 found that the body tick has two corpse turns, not one. A world on the pool runs the turn described in section 1 (the sweep of `fused_body_tick`). A world on one thread runs `tick_brain_pre` and `tick_brain_post`, which take every corpse, every tick, through `get_mut` in both passes. `get_mut` clears the physics stamps of the record and the pose, and marks the slot's summary for a rebuild; pass B then recomputes the whole rigid-body cache and copies the pose. The figures above are at one thread, so they are mostly this serial path, and candidate 3's cost (`rad`) is its by-product: the summary of every corpse is rebuilt each tick because the serial turn marks it.

Design, in two parts that are measured apart:

- **Candidate 3 (summaries), by the serial turn.** Pass A returns at once for a dead record (it does nothing to one), and pass B takes a corpse that does not burst and does not lay eggs without `get_mut`: `corpse_tick`, `refresh_physics_cache`, `sync_pose_slot`, the same writes as today. A corpse that bursts takes `get_mut` first, as before. Nothing the summaries or the HUD read changes in a corpse's turn (dead, ready, rad, species, the brain's pheromone sensing, `is_corpse`, generation and age), and whatever changed it from outside a turn marked it already. The gain of D4 is judged on `rad`.
- **Candidate 1 (the turn itself), as drafted:** a corpse with a current cache only re-stamps, and a pose that was in step with its record only gets the new stamp, instead of `sync_pose_from_record`. It was built and checked in test builds against the full write, and measured apart (stage 2). It is judged on `body/pass-b`.

## 3. Tests

- **T1 (turn):** a synthetic world with resting corpses, serial and on 8 threads: after the change the worlds stay byte for byte the same, the resting-corpse layer still has corpses asleep (no corpse woken by its own turn), and both turns ran many times. Includes a corpse bitten, pushed, renewed by a drag change (SPEC-053 D7) and one that bursts.
- **T2 (hash):** after many ticks with resting, moving, dying and hatching corpses, the bibite hash equals a hash refreshed the old way, cell order included, on 1 and 8 threads. Done as the check inside `update` (an entry left alone must hold exactly what a write would put there, run by every test that ticks a world), a unit test of an update that moves nothing (order, checkpoint round trip, one bit of position or radius), and the serial/pool checkpoint comparisons, which carry the hash.
- **T3 (summaries):** HUD counts (population, corpses, generation, age) and `rad_live` equal the full recount every tick of a run where corpses appear, decay and burst.
- **T4 (bit-exact):** the corpse-sleep tests, SPEC-053 T4/T5 and the SPEC-054 guard stay green; `state_fingerprint` unchanged on the reference worlds.
- **Measurement:** `bench --scenario <copy of the autosave> --ticks 4000 --warmup 500 --repeat 3`, 1 thread and automatic threads, `PhaseTimings` of `body` (pass-a, pass-b), `sensing` (hash-refresh), `rad` and ticks/s, before and after, interleaved.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Measurement on the current `develop` (`d16ee17`); candidate 2's cost located in `update`; all three candidates still cost | — (figures above) |
| 2 | Candidate 1: the corpse turn keeps the pose and the cache | discarded (D4), see the log |
| 3 | Candidate 2: the hash refresh leaves an unmoved entry alone | `b5fffc1` |
| 4 | Candidate 3: the serial turn takes corpses without `get_mut` (the summaries stop being rebuilt) | `15f4361` |

## 5. Closing criteria

- [x] Section 3 tests green (T1, T2, T3 new; T4: the corpse-sleep, SPEC-053 and SPEC-054 tests stay green, `state_fingerprint` equal to `develop` on the autosave at 1 and 8 threads and on the synthetic world)
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited (no new files; `body/tick.rs` and `world/spatial.rs` stay under the size limit; Faithful bit for bit; every kept stage has measured before/after figures)
- [x] `docs/CHANGELOG.md` updated
- [x] Status `cerrada` in `docs/specs/README.md` (the focus stays on SPEC-053, still in progress)

## 6. Log

- 2026-12-21: drafted from the crowded-worlds phase 1-2 measurements (develop `4884758`, `perf` build, copy of `autosave_20261220113313.zip`). Files: `body/tick.rs`, `body/store.rs`, `world/step.rs`, possibly `world/spatial.rs`; SPEC-059 owns `physics_bridge.rs` and `corpse_sleep.rs`. If both run at once, neither touches the other's files.
- 2026-12-21: stage 1 on `develop` `d16ee17`, see the figures above. The first runs of the stage were discarded: another session's builds and tests, and later the user's open game, halved the ticks/s, and the runs spread from 170 to 460 ticks/s. The measuring script waits for a quiet machine and shares a lock with the other session.
- 2026-12-21, **stage 2 (candidate 1) discarded.** Built with its oracle (test builds compared every skipped pose write and every skipped cache recompute with the full ones, and 819 tests passed). On the user's save with the animated drag the cache is renewed every other tick, so a pose is kept half the ticks; `body/pass-b` did not move (0.286 against 0.286 ms at one thread on the first quiet run). On the synthetic world (no animator), `body/pass-b` in three rounds: base 0.757/0.753/0.715, without the pose skip and the recompute skip 0.774/0.792/0.791, with them 0.799/0.711/0.722 ms: a change of +3 % to -10 % from round to round, under the 10 % of D4. Skipping the cache recompute in the serial turn gains nothing either (0.79 against 0.75 without it). The code is gone; the serial turn keeps `refresh_physics_cache` and `sync_pose_slot`.
- 2026-12-21, **stage 3 (candidate 2) kept.** `SpatialHash::update` returns early for an entry that holds the bits it is given. `sensing/hash-refresh`, the same save at one thread, three interleaved rounds before/after: -28 %, -28 %, -30 % (0.129 to 0.092, 0.143 to 0.103, 0.128 to 0.090 ms); with automatic threads -18 %, -22 %, -29 %.
- 2026-12-21, **stage 4 (candidate 3) kept.** The serial turn takes corpses without `get_mut`. Final code against the base `d16ee17`, interleaved, median of the runs (the machine ran at about half the speed of stage 1 throughout, so the absolute ms are higher; the ratios are what the runs compare; `state_fingerprint` equal to the base in all three):

| ms per tick | save, 1 thread: base | final | change | synthetic, 1 thread: base | final | change | save, automatic threads: base | final | change |
|---|---|---|---|---|---|---|---|---|---|
| `rad` | 0.137 | 0.048 | -65 % | 0.080 | 0.028 | -65 % | 0.122 | 0.045 | -63 % |
| `body/pass-a` | 0.132 | 0.095 | -28 % | 0.122 | 0.060 | -51 % | 0.115 | 0.086 | -25 % |
| `body/pass-b` | 0.622 | 0.612 | -2 % | 0.707 | 0.695 | -2 % | 0.556 | 0.569 | +2 % |
| `sensing/hash-refresh` | 0.133 | 0.098 | -27 % | 0.017 | 0.014 | -19 % | 0.129 | 0.099 | -23 % |
| `body` | 1.237 | 1.165 | -6 % | 0.982 | 0.912 | -7 % | 1.157 | 1.122 | -3 % |
| ticks/s | 234 | 248 | +6 % | 256 | 267 | +4 % | 242 | 243 | 0 % |

  The ticks/s gain is small because the cost the corpses add outside the physics was spread over four phases, and the biggest piece (the turn in pass B, 0.12-0.13 ms) is not reachable without changing what the turn computes. The animated drag of the user's save renews every corpse's cache every second tick (SPEC-053), which is what keeps pass B flat.
- 2026-12-21, found while writing T3 and **not fixed here:** on the pool (`--threads` above 1 in the bodies sweep) the mean age of the HUD (`hud_population_stats`) does not follow the living: the sweep does not mark their summaries, and the age is summed only when a slot is refreshed. At one thread every living bibite goes through `get_mut` and the figure is right. Independent of the corpses; left as a follow-up.
