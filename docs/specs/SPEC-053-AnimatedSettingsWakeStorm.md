# SPEC-053 — AnimatedSettingsWakeStorm

- **Status:** cerrada (approved by the user on 2026-12-19; closed on 2026-12-21 with the user's acceptance of the unmet part of the performance criterion)
- **Branch:** `fix/spec-053-animated-settings-wake`
- **Item:** — (user report: ticks per second collapse as simulated time goes by, with fewer than 20 bibites; blocks the next PR to the fork and to upstream)

## 1. Goal and scope

The cost of a tick must not depend on whether a scenario animator is moving a setting. Today it does, and that is the long-run TPS collapse.

### Root cause (reproduced headless from the user's autosave)

The resting-pellet layer (`pellet_sleep.rs`) keeps pellets at rest out of the physics step. `PelletSleep::begin_tick` forgets every sleeper when its stamp changes, and the stamp (`pellet_sleep_stamp`, `body/physics_bridge.rs`) holds the exact bits of `drag_coefficient`.

The scenario "3 micro-lands" has a `Season Cycle` animator on `dragCoefficient` (1000 h period, `EaseInOut`, power 10). When the `f32` value of the drag changes by one bit, about 6,000 resting pellets wake up, go through the whole physics step, and fall asleep again at its end. The curve is almost flat at first, so the bits rarely change. They change more and more often towards the middle of the segment (125 h), where it happens at every evaluation of the animators (every 0.1 s of simulated time, so every second tick at 20 TPS). Hence a slow decline that looks like ageing.

The stamp entered with `fee2d0c` (SPEC-041 stage 4, coasting pellets). SPEC-052 fixed a different cost (extinct species) and was closed without measuring a real long run, so this one stayed.

### Evidence

Binary 0.3.0, `bench`, the last autosave (115.5 h, 15 living bibites, 21 corpses, 6,059 pellets), 1 thread, 500 ticks. Only the clock of a copy of the save was changed between rows:

| Simulated time | Ticks/s | Pellets that fell asleep per tick |
|---|---|---|
| 15 h | 4,982 | 22.6 |
| 60 h | 4,010 | 43.5 |
| 80 h | 1,385 | 283 |
| 115 h | 236 | 2,986 |
| 125 h | 202 | 3,105 |
| 180 h | 4,596 | 37.6 |
| 115 h, drag removed from the animator | 5,528 | 12.2 |

- `run` on the untouched save, 4,000 ticks: 268 ticks/s on 1 thread and 193 on 16 (9.6x realtime). An earlier autosave of the same world (15 h, 63 living bibites) gave 2,356 and 3,372.
- Physics is 97.6% of the tick in the slow save.
- Absolute figures of the slow save varied between runs (about 200 to 600 ticks/s); the shape of the curve and the wake counts did not depend on that.
- Not measured: the same save inside the window.

### Why the tests and benchmarks missed it

- Every synthetic `bench` world has constant settings; no world with an animator is ever timed.
- The tests of the resting layer compare results (bit-exact), and the result is correct here. None of them animates the drag or limits how many pellets may wake.
- The SPEC-052 tests count visits to species records only.

### Affected scenarios

Any world with an animator on `dragCoefficient`: among the local ones, "3 micro-lands", "Drifting Scenario" and "The Blood Ocean". (`simulationSize` is in the same stamp, but the game does not let an animator move it.)

### The same storm in the resting corpses (extension approved by the user on 2026-12-20)

The resting-corpse layer (`body/corpse_sleep.rs`) keeps a corpse out of the step while a key holds, and the key has the bits of its damping, which is `drag_coefficient * d1_size / mass`. Every change of the drag therefore wakes nearly every resting corpse: each is put in the step, sorted and swept, and falls asleep again at the end of the same tick. Stage 3 listed this as a candidate and dismissed it wrongly: it timed the `animators` phase, not the physics phase where the cost falls.

Measured on a copy of the user's autosave of 2026-12-20 ("Drifting Scenario", 406 h, 464 living, 1,401 corpses, 1 thread, 900 ticks, the game running beside it):

| Tick | Share | Mean cost | Corpses woken by the change |
|---|---|---|---|
| The drag did not change | 77% | 2.19 ms | 0 |
| The drag changed | 23% | 4.34 ms | 1,082 |

**Out of scope:** the reliability of the test suite and of the benchmarks in general, the `bench` preset with animated settings and the guard over every animatable setting (`SPEC-054`, its own worktree); changing the animator curves or quantising the drag (it would change the simulation); pool tuner changes; the ~14% cost of following a bibite.

## 2. Contracts

- **D1:** Faithful stays bit-exact, serial and multithreaded. Reference: the same world with `RUSTIBITES_GATES=nosleep`. In relaxed mode the stored rotation of resting pellets may differ, as it already does today.
- **D2:** A drag change does not wake a pellet whose velocity and angular velocity are exactly zero: with no speed, drag has nothing to act on. In the slow save, 5,773 of 6,059 pellets have zero linear velocity.
- **D3:** A coaster stays a coaster. `coast_free` already reads the current drag every tick, and with a drag that is finite and not negative the displacement can only shrink, so its pose cannot start to move.
- **D4:** A plain sleeper with a non-zero residual speed does depend on the drag. On a drag change it becomes a coaster if it overlaps no other sleeper, and wakes otherwise. These pellets must be found without walking every sleeper.
- **D5:** A negative or non-finite drag, or a change of time step or collision flags, still resets the layer.
- **D6:** Audit of every setting an animator can move: list which caches each one invalidates per tick. Known candidates: `BibiteStore::set_settings` (drag and metabolism invalidate every bibite) and the resting corpses, whose key includes the damping. They cost little with 36 bodies; with thousands they must be measured. Fix here only what the measurement shows; anything stuck goes to its own spec.

- **D7:** A resting corpse of which only the damping changed is asked again whether it is a fixed point of the step (`physics::free_motion` with the new damping, the same test that put it to sleep). If its pose comes back bit for bit it stays asleep and its key takes the new damping; otherwise it wakes as before. Nothing is approximated, so D1 holds for any drag, negative and non-finite included. Any other change of the key still wakes it.

## 3. Tests

Synthetic, no `testdata/`. Work is asserted with counters, not with wall time.

- **T1 (fails today):** resting pellets and an animator that changes the drag every tick. Pellets that fall asleep or wake per tick stay bounded by the pellets that bodies touch, not by the total.
- **T2:** T1 with the drag animated, against `nosleep`: same state on 1 and several threads, with resting, coasting and piled-up pellets.
- **T3:** edge cases of D4 and D5: residual subnormal speed, overlapping sleepers, drag to zero, negative drag.
- **T4 (fails before stage 5):** resting corpses and an animator that changes the drag every tick: hardly any corpse is woken by a change of its own.
- **T5:** the same world, with corpses pushed and moved and some left with a residual speed, against the layer off: byte for byte the same on 1 and 8 threads.
- The general guard over every animatable setting and the `seasons` bench preset moved to `SPEC-054`.

Performance criterion: `PhaseTimings` before and after on a synthetic animated world and, as a local check, on the autosave. At 115 h the save must run within 10% of the same save with the drag animator removed, and at no less than 90% of its own speed at 15 h. No regression in `default` and `rich`.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | T1 (red) | `45d77ba` |
| 2 | D2-D5: drag out of the stamp, sleepers with residual speed handled (T1-T3) | `45d77ba` |
| 3 | D6: audit with figures and the fixes it justifies | no code change |
| 4 | "After" figures, the save in the real window, `check.ps1`, changelog, index | `8b2a5ee` |
| 5 | D7: resting corpses under an animated drag (T4, T5), figures on the user's autosave | `2f7b92a` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] Performance criterion of section 3: the collapse is fixed; the 90 % targets are not met as written, accepted by the user on 2026-12-21 (figures in section 6)
- [x] Long-run check in the window with the user's save
- [x] `scripts\check.ps1` exit 0
- [x] Invariants of `AGENTS.md` audited
- [x] `docs/PARITY_REMAINING.md` and `docs/CHANGELOG.md` up to date; the SPEC-052 note corrected (it was not the cause of this report)
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

**Stages 1-2 (`45d77ba`).** `PelletSleep` no longer resets on a drag change. Sleepers with no speed and coasters are left alone; sleepers with a residual speed are listed, and on a change they coast or, if they overlap others, wake. While the drag is moving (32 ticks since the last change), a pellet of a pile with a residual speed is kept in the step.

The last rule was not in the draft. The relaxed layer of 0.3.0 already differed from `nosleep` under an animated drag: two touching pellets, about 1e-18 in velocity, probably because their contacts lose the impulses they carry when the pellets leave the step. The new test fails on that in the old code and passes now.

The `debug_assert` that a coaster never moves is gone: its pose may move by a rounding when the drag changes, and the code already handled that case (it wakes with the step's result).

**Before and after** (release build, 1 thread unless noted, 500 ticks, 2 repetitions, machine quiet, ticks/s):

| Save | Before | After | Same `state_fingerprint` |
|---|---|---|---|
| 15 h clock | 7,986 / 8,381 | 8,532 / 8,540 | yes |
| 80 h clock | 2,995 / 2,977 | 5,724 / 5,708 | yes |
| 115 h (the report) | 439 / 437 | 5,160 / 4,975 | yes |
| 115 h, 16 threads | 413 / 405 | 4,797 / 4,776 | yes |
| 125 h clock | 404 / 395 | 4,998 / 4,979 | yes |
| 115 h, drag not animated | 10,917 / 10,750 | 11,313 / 11,237 | yes |

(The machine was faster here than for the table of section 1; compare within a table only.)

**Criterion not met as written:** 115 h runs about 12 times faster, but at 45% of the still-drag figure (90% was asked) and 60% of the 15 h one (90% was asked). The remaining 0.1 ms per tick is about 36 pellets in touching piles whose residual speed does depend on the drag; leaving them out would break D1. It does not grow with the world: in denser local saves the animated drag adds 2 to 33 promoted pellets per tick and at most 30 awake ones.

**Stage 3, audit of animated settings** (1,723 bibites, 5,840 pellets, 1 thread, 250 ticks, 2 repetitions, one setting animated at a time):

| Animated setting | `animators` phase, ms/tick | Share of a 4.1 ms tick |
|---|---|---|
| `pelletGrowth`, zone radius | 0.001 | none |
| `dragCoefficient` (every bibite's physics cache) | 0.073-0.085 | ~2% |
| `energyUsageEfficiency` | 0.085-0.090 | ~2% |
| `baseMetabolismCost` | 0.106-0.155 | 3-4% |

Proportional to the bibites alive, not to simulated time. No fix is justified. (Wrong for `dragCoefficient`: this table times the `animators` phase only, and the resting corpses pay in `physics`. See stage 5.) `simulationSize`, in the same stamp, cannot be animated.

**Stage 4, the save in the real window** (`scripts/tick_cost_runs.ps1 -Runs 1 -Seconds 20 -Speed 100`, default tick mode, one run each):

| Viewer | Ticks/s at x100 | Real speed | Frames/s | Cost of a tick |
|---|---|---|---|---|
| 0.3.0 | 363-379 | x18-19 | 32 | 2.57 ms |
| This branch | ~2,000 (the x100 target) | x100 | 123-143 | 0.32 ms |

`scripts\check.ps1` exit 0 on the engine code of `45d77ba`. The user's save folder was not written to (listing compared before and after).

**Stage 5, resting corpses (2026-12-20).** T4 failed before the fix (2,624 wake-ups by a change in 100 ticks with 79 corpses asleep) and passes now; T5 is byte for byte equal on 1 and 8 threads. Per tick, on a copy of the user's autosave ("Drifting Scenario", 406 h, 464 living, 1,401 corpses), 1 thread, 1,200 ticks after 300 of warm-up, two interleaved runs each:

| | Mean | p50 | p95 | Coefficient of variation | Tick with a drag change | Other ticks | Corpses woken by a change |
|---|---|---|---|---|---|---|---|
| Before | 2.34 / 2.32 ms | 1.96 / 1.94 | 3.89 / 3.81 | 0.32 | 3.67 / 3.66 ms | 1.93 / 1.92 ms | 1,083 |
| After | 2.12 / 2.12 ms | 1.94 / 1.93 | 2.91 / 2.93 | 0.18-0.19 | 2.79 / 2.82 ms | 1.92 / 1.91 ms | 0 |

`bench`, interleaved, three runs each, ticks/s, same `state_fingerprint` in every row:

| World | Before | After |
|---|---|---|
| The autosave, 1 thread, 1,500 ticks | 429, 427, 402 | 465, 457, 473 |
| The autosave, automatic threads (the machine was noisy) | 410, 215, 202 | 441, 312, 256 |
| "3 micro-lands" at 272 h, 220 living, 338 corpses, 1 thread | 378, 369, 361 | 368, 367, 341 |
| `default`, 500 bibites, 1 thread | 1190, 1217, 1222 | 1248, 1246, 1286 |
| `rich`, 500 bibites, 1 thread | 878, 908, 865 | 822, 955, 846 |

A tick with a drag change still costs about 0.9 ms more than the others: about 0.2 ms in `animators` (the physics cache of every body is made again, since the damping is made of the drag), 0.4 ms in `physics` (the question of D7 for each corpse and the pellets of section 6 that depend on the drag) and the rest in `sensing` and `body`.

**Long runs without a window (2026-12-20, stages 1-2 code, 1-2 threads).** The Default scenario ran from 0 to 554 h with no decay (15,554 ticks/s in the first 10 h, 13,817 in the last band). "3 micro-lands", with its clock set to 330 h, ran on to 510 h with no stall. At 371 h, with 9 living bibites and 10,000 pellets, 0.3.0 gives 367-373 ticks/s and this branch 7,045-7,243. A clock that stops altogether was not reproduced.

**Closed on 2026-12-21.** The user accepted closing with the performance criterion not met as written: the collapse is gone (the reported 115 h save runs about 12 times faster, resting pellets and corpses no longer wake on a drag change), while an animated drag still costs more than a still one (45 % of the still-drag figure at 115 h; about 0.9 ms more on a tick with a drag change, part of it required for bit-exactness). Left for future work: the physics cache rebuilt for every body on each drag change (`animators`, ~0.2 ms) and the drag-dependent piles of section 6.
