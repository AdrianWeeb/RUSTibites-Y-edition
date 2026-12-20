# SPEC-053 — AnimatedSettingsWakeStorm

- **Status:** en curso (approved by the user on 2026-12-19)
- **Branch:** `fix/spec-053-animated-settings-wake`
- **Item:** — (user report: ticks per second collapse as simulated time goes by, with fewer than 20 bibites; blocks the next PR to the fork and to upstream)

## 1. Goal and scope

The cost of a tick must not depend on whether a scenario animator is moving a setting. Today it does, and that is the long-run TPS collapse.

### Root cause (reproduced headless from the user's autosave)

The resting-pellet layer (`pellet_sleep.rs`) keeps pellets at rest out of the physics step. `PelletSleep::begin_tick` forgets every sleeper when its stamp changes, and the stamp (`pellet_sleep_stamp`, `body/physics_bridge.rs`) holds the exact bits of `drag_coefficient`.

The scenario "3 micro-lands" has a `Season Cycle` animator on `dragCoefficient` (1000 h period, `EaseInOut`, power 10). When the `f32` value of the drag changes by one bit, about 6,000 resting pellets wake up, go through the whole physics step, and fall asleep again at its end. The curve is almost flat at first, so the bits rarely change. They change more and more often towards the middle of the segment (125 h), where it happens every tick or nearly so. Hence a slow decline that looks like ageing.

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

Any world with an animator on `dragCoefficient`: among the local ones, "3 micro-lands", "Drifting Scenario" and "The Blood Ocean". `simulationSize` is in the same stamp, so animating it would do the same.

**Out of scope:** the reliability of the test suite and of the benchmarks in general, the `bench` preset with animated settings and the guard over every animatable setting (`SPEC-054`, its own worktree); changing the animator curves or quantising the drag (it would change the simulation); pool tuner changes; the ~14% cost of following a bibite.

## 2. Contracts

- **D1:** Faithful stays bit-exact, serial and multithreaded. Reference: the same world with `RUSTIBITES_GATES=nosleep`. In relaxed mode the stored rotation of resting pellets may differ, as it already does today.
- **D2:** A drag change does not wake a pellet whose velocity and angular velocity are exactly zero: with no speed, drag has nothing to act on. In the slow save, 5,773 of 6,059 pellets have zero linear velocity.
- **D3:** A coaster stays a coaster. `coast_free` already reads the current drag every tick, and with a drag that is finite and not negative the displacement can only shrink, so its pose cannot start to move.
- **D4:** A plain sleeper with a non-zero residual speed does depend on the drag. On a drag change it becomes a coaster if it overlaps no other sleeper, and wakes otherwise. These pellets must be found without walking every sleeper.
- **D5:** A negative or non-finite drag, or a change of time step or collision flags, still resets the layer.
- **D6:** A change of `simulationSize` must not reset the layer while the existing grid still serves (out-of-range boxes are already clamped to the border cells).
- **D7:** Audit of every setting an animator can move: list which caches each one invalidates per tick. Known candidates: `BibiteStore::set_settings` (drag and metabolism invalidate every bibite) and the resting corpses, whose key includes the damping. They cost little with 36 bodies; with thousands they must be measured. Fix here only what the measurement shows; anything stuck goes to its own spec.

## 3. Tests

Synthetic, no `testdata/`. Work is asserted with counters, not with wall time.

- **T1 (fails today):** resting pellets and an animator that changes the drag every tick. Pellets that fall asleep or wake per tick stay bounded by the pellets that bodies touch, not by the total.
- **T2:** T1 with the drag animated, against `nosleep`: same state on 1 and several threads, with resting, coasting and piled-up pellets.
- **T3:** edge cases of D4 and D5: residual subnormal speed, overlapping sleepers, drag to zero, negative drag.
- **T4:** animated `simulationSize`: same state as `nosleep`, and no mass wake-up.
- The general guard over every animatable setting and the `seasons` bench preset moved to `SPEC-054`.

Performance criterion: `PhaseTimings` before and after on a synthetic animated world and, as a local check, on the autosave. At 115 h the save must run within 10% of the same save with the drag animator removed, and at no less than 90% of its own speed at 15 h. No regression in `default` and `rich`.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | T1 (red) | — |
| 2 | D2-D5: drag out of the stamp, sleepers with residual speed handled (T1-T3) | — |
| 3 | D6: `simulationSize` (T4) | — |
| 4 | D7: audit with figures and the fixes it justifies | — |
| 5 | "After" figures, the save in the real window, `check.ps1`, changelog, index | — |

## 5. Closing criteria

- [ ] Synthetic tests of section 3 green
- [ ] Performance criterion of section 3 met, with figures in section 6
- [ ] Long-run check in the window with the user's save
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariants of `AGENTS.md` audited
- [ ] `docs/PARITY_REMAINING.md` and `docs/CHANGELOG.md` up to date; the SPEC-052 note corrected (it was not the cause of this report)
- [ ] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

Diagnosis only so far; no engine code changed.
