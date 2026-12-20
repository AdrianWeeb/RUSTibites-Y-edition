# SPEC-054 — ReliableTestsAndBenchmarks

- **Status:** cerrada (2026-12-20; the user asked for it to be written and developed in one go, 2026-12-19)
- **Branch:** `claude/spec-054-reliable-tests-benchmarks-bbaad3` (cut from `fix/spec-053-animated-settings-wake` at `37ecf42`, not from `develop`)
- **Item:** — (user report: SPEC-052 was closed as the fix for a TPS collapse without timing a real long game; the collapse was still there. [SPEC-053](SPEC-053-AnimatedSettingsWakeStorm.md) found the cause; this spec makes the tests and benchmarks able to see that kind of defect)

## 1. Goal and scope

The tests and benchmarks of RUSTibites must catch the performance regressions users see in long games, and every figure they print must be accurate and say what it was measured on.

Why: a save at 115 h with 15 living bibites and 6,059 pellets ran at about 200-600 ticks/s; with the drag constant it ran at about 5,500 on one thread. The resting-pellet layer resets all its sleepers when the bits of `dragCoefficient` change, and a scenario animator changes them every 0.1 s. Nothing caught it: every synthetic `bench` world has constant settings, the layer's tests compare results (which are correct) and not work done, and the SPEC-052 test counts species visits only.

**In scope**
1. An audit of `bench`/`run`, their report and the tests that claim to guard performance (section 2), with the defects found.
2. A `bench --preset seasons` world (few living bibites, some corpses, thousands of resting pellets, a settings animator that changes `dragCoefficient` at every evaluation) and `--start-time` to begin it at a given simulated time.
3. A guard test over every animatable setting (and the zone fields) that bounds the work of a resting world with an animator, with counters and never with wall time.
4. Fixes of the reporting defects, each calculation with a test; `--json` consumers keep working (fields are only added, with the two exceptions in D2).
5. `docs/PROFILING.md` and `docs/TESTING_POLICY.md`: how to reproduce a user's TPS report from a copy of their autosave, and the rule that a performance spec closes only with before/after figures on the reported case.

**Out of scope:** the engine fix (SPEC-053, other branch: `pellet_sleep.rs`, `body/`, `physics/`, `world/step.rs`, `world/tests.rs` are not touched here); any change of simulation results (`state_fingerprint` of the reference worlds must not change).

## 2. Audit (checked in the code, 2026-12-19)

Each entry: what it claims, what it really measures, what it would miss. File and line are those at the start of this spec.

| # | Where | Claim | What it really does | Would miss |
|---|---|---|---|---|
| A1 | `engine.rs:277-283` | `best:` line ends `bench` | Picks the repetition with the least wall time and prints it as the result | Any noisy run looks fast; with 3 repetitions at 5,500 / 3,000 / 2,800 ticks/s the headline is 5,500 |
| A2 | `engine.rs:112,244` + `report.rs:229-232` | `bibite-updates/s` | `ticks/s × prepared.spawned`: the bodies at the start, **corpses included** (synthetic: `count`, killed ones too; save: `contents.bibites.len()`), not the living, not the population over the run | A world of 15 living bibites and 500 corpses reports 515 bibites; a `run` of the Default scenario (1 → 10 living) reports the 1 |
| A3 | `engine.rs:113,247` | `bibites_end` | Living only (`stats.counts.bibites`) | Start counts bodies, end counts living: the two figures cannot be compared |
| A4 | `engine.rs:213-231` | mean/tps of the run | No warm-up: the first ticks (cold caches, the pool tuner probing inline against pool, resting pellets settling) are in the mean and in the tps | A world that is slow only while it settles, or fast only after |
| A5 | `engine.rs:220-231` | `wall_secs` = time of the ticks | The clock spans the whole loop, which with `--window` includes `TickSampler::after_tick` (`windows.rs:75-110`, four counter snapshots per tick) | tps with `--window` is lower than without it |
| A6 | `engine.rs:179` | repetitions repeat a measurement | Each repetition has its **own seed** (`0x5255_5354_0000_0000 ^ rep`): different worlds | The spread between repetitions mixes timing noise with world differences; the state fingerprints differ and cannot be compared |
| A7 | `report.rs:115-175` | spread of the repetitions | Mean and deviation of tps only | No min/max/median, no verdict: nothing says "this result is too noisy to compare" |
| A8 | `report.rs:50-98`, `engine.rs:257` | tick spread | Mean, p50, p95, p99, max | A distribution with two modes (mean 4.97 ms, p50 7.5 ms was a real case: a minority of fast ticks pulls the mean under the median) prints as five numbers that look like one skewed mode |
| A9 | `engine.rs:249`, `peak_bytes` | peak memory per repetition | Process peak, which keeps the largest of all earlier repetitions and of the world building | Repetition 2 reports repetition 1's peak |
| A10 | `engine.rs:103-105` | `run` tps | `wall_secs` includes the capture when `--capture` is given | tps of a capture run |
| A11 | `world/tests.rs:5862-5873,5922-5926,6026-6030,6073,6171,6231-6234` | resting-pellet layer tests | Assert `slept`, `promoted`, `woken` are **above** a floor ("the layer did something") and that results equal the world without the layer | A layer that does too much work with correct results: `woken` has no upper bound, no test has an animator |
| A12 | `world/tests.rs:2745-2756` (SPEC-052) | long-run decay is fixed | Counts species visits of one recount | The cost of everything else that grows or resets with simulated time (it did not see the wake storm) |
| A13 | `world/tests.rs:1553-1640` | animators | Tests of what an animator writes, with a handful of bodies | No test runs an animator over a world with resting pellets and looks at work done |
| A14 | `examples/pellet_awake_probe.rs:60-100` | probe of a save | Prints counters after N ticks | Not a test and not a gate; the only tool that reads a save's sleep counters |
| A15 | `scripts/tick_cost_analysis.ps1` | flags a "high level" start | Flags a run only when it is 1.4 × the median of the **other** runs; with one run nothing is flagged; seconds with no ticks are dropped silently | A collapse present in every run (it was) is the median |
| A16 | `bench` presets (`args.rs:236-242`) | the reference worlds | Settings are constant in every preset | Any cost that depends on settings changing, on corpses at rest, or on the simulated time |
| A17 | `scripts/check.ps1` | the gate | fmt, clippy, tests: none of them measures work or time | A regression in work done passes the gate unless a test counts it |

Verified as correct (no change): nearest-rank percentiles (`TickTimes::from_nanos`, tested), sample deviation, `ticks_per_second` / `realtime_factor` arithmetic.

## 3. Contracts and decisions

- **D1 — one clock.** `wall_secs` of `bench` is the sum of the tick durations (A5). Reading counters between ticks costs nothing in the figure.
- **D2 — figures say what they count.** `RunReport` keeps `bibites_start`/`bibites_end` but both are **living** bibites now (A2, A3), and `corpses_start`/`corpses_end` are added. `bibite_updates_per_second` = ticks/s × mean of living at start and end, and the summary says `(mean of living at start and end)`. These two fields change meaning; they are the only JSON fields that do. Everything else is appended after the old fields (JSON) or after the last column (CSV).
- **D3 — warm-up.** `bench --warmup <ticks>` (default 0, so the fingerprint of every existing command is unchanged) ticks the world before the clock and the phase timings start; the report prints and records `warmup_ticks`, and says when it is 0 that the first ticks are in the figures.
- **D4 — same seed.** Repetitions use the same seed by default (identical work, so the spread is timing noise and the fingerprints must be equal; a difference is printed as a determinism failure). `--vary-seed` restores the old behaviour.
- **D5 — no `best:`.** The headline of a `--repeat` run is the **median** repetition, next to min, max and the deviation; a run is marked `NOISY` when the coefficient of variation exceeds 5 % or max/min exceeds 1.15, and the line says not to compare it. The fastest repetition is never a headline.
- **D6 — modes.** `TickModes::detect` splits the tick durations at the threshold that maximises the between-class variance (Otsu) and reports two modes when both hold at least 10 % of the ticks, their means differ by at least 1.5× and the split explains at least 80 % of the variance. Printed (`two modes: ...`) and in JSON (`tick_modes`). A tail of a few slow ticks is not two modes.
- **D7 — `seasons` preset.** 15 living bibites, 5 corpses with slow decay, 6,000 resting plant pellets, no zones that grow pellets, and one animator on `dragCoefficient` whose curve is a ramp of 1 % over 1,000 s, so the `f32` value changes at every 0.1 s evaluation. `--start-time <hours>` sets the simulated time (the animator and the clock continue from there). It is an extension of the `rich`-style synthetic builder; the existing presets do not change.
- **D8 — guard over the tables.** For each `SETTINGS` entry with `animatable` of `ScenarioSettings` and `IndependentSettings` (82 today), and for each field `apply_zone_setting` accepts (13; they have no table, so `ZONE_FIELDS` lists them and a test checks the list against the function), a resting world (15 living bibites, 5 corpses, 2,000 pellets, one thread, fixed gates, the layer on; 60 warm-up ticks and 60 measured) with an animator on that setting is compared with the same world without it. The animator multiplies a **base** by a ramp of 1 → 1.01 over 1,000 s (an integer: 1 → 2 over 6 s, since it is truncated), so the world stays equivalent and only the bits move. The base is the default value, or, when that is 0 (`redDeathFill`, `fatSustain`, zone fields that are 0), a non-zero value inside the table range (its minimum if above 0, else half its maximum; zone fields: 0.1, or 100 for `*Absolute`), and the plain world it is compared with holds the same base as a constant. The guard also asserts that the stored value of every float, integer and zone field changed during the measured window: a setting the animator does not move **fails** ("the guard did not test it") instead of passing. Booleans cannot be moved (the animator writes a float and `set_raw` refuses a float for a boolean): they are run (the world still marks settings dirty and propagates them at every evaluation) and listed in the test output as "only propagated", never counted as moved. Bounds, from counters only, over the measured window: pellets that fell asleep and sleepers that woke ≤ the plain world's + 10 % of the pellets, and bodies put into the step (`promoted`) ≤ 2 × plain + 10 %. All three are bounded because the layer's reset of its sleepers shows as `slept`, not as `woken` (see the log). Every failing setting is listed, not only the first. A setting added to the tables is covered with no edit.
- **D9 — rule for performance specs.** A spec that claims a performance fix closes with before/after figures taken on the reported case (a copy of the user's save or a synthetic world that reproduces it, named), with the repetitions and the verdict of D5 pasted in. Written in `docs/TESTING_POLICY.md`.

- **D10 — corpses (scope extension, 2026-12-20, user: "Continúa con la 054"; found by SPEC-053 stage 5).** An animated drag also woke the resting corpses: about 1,080 of 1,401 per change on a 406 h save, because the key of the resting-corpse layer (`body/corpse_sleep.rs`) holds the bits of the damping. The guard of D8 had 5 corpses and counted pellets only, so it could not see it. The resting world now holds **200 corpses** (bodies that are dead and at rest) and the work counted adds the corpse layer's counters over the window: corpses that fell asleep (`slept`), woken by a change of their pose or record (`changed`) and woken by a body or joint (`touched`), each bounded by the plain world's + 10 % of the corpses; the plain world must have at least 90 % of the corpses asleep. A setting that wakes every corpse at every evaluation is flagged whether or not it touches a pellet.

## 4. Tests

- `report.rs`: median, min/max, CV and the noise verdict; living-based updates/s; modes detector (a bimodal sample, a heavy-tail sample, a unimodal sample, too few ticks); JSON and CSV keep the old fields in order and add the new.
- `engine.rs`: warm-up leaves the fingerprint of `warmup + ticks` ticks equal to `World::run`; `--window` does not change `wall_secs` accounting; same seed gives equal fingerprints across repetitions; `seasons` is deterministic and its drag changes at every evaluation; `--start-time` sets the simulated time.
- `args.rs`: parsing of `--warmup`, `--vary-seed`, `--preset seasons`, `--start-time`.
- `crates/bibites-core/src/world/animated_settings_guard.rs` (new): the guard of D8 plus a test that the settings tables are enumerated (not a hard-coded list) and a control test: the guard would catch a setting that wakes everything (checked by asserting the `dragCoefficient` figures below).

**Expected state until SPEC-053 is in:** the guard is red for `dragCoefficient` (it is the bug), and only for it. The output of that failure is recorded in the log below. The threshold is not weakened and the engine is not touched here.

## 5. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Spec with the audit; index row | `89e9182` |
| 2 | Reporting fixes (D1-D6) with tests | `c94df9b` |
| 3 | `seasons` preset and `--start-time` (D7) | `d53c3b1` |
| 4 | Guard over animatable settings (D8), red for drag until SPEC-053 | `a8ef8d3` (also carries the `PROFILING.md` and `TESTING_POLICY.md` edits of stage 5) |
| 5 | `PROFILING.md`, `TESTING_POLICY.md` (D9), changelog | `a8ef8d3` + this commit (changelog) |
| 6 | Gate run and report; before/after on `seasons` | `b32d828`, `22f855e`, `63197ca` (guard corrected after review) |
| 7 | SPEC-053 merged (`8b1efee`); guard counts resting corpses (D10); gate; close | scope `10bd954`, guard `d08c5eb`, close: the commit that sets this status |

## 6. Closing criteria

- [x] Tests of section 4 green (guard red on `8b2a5ee` for the corpses and on the engine before SPEC-053 for the pellets, green on the merged tip)
- [x] `scripts\check.ps1` exit 0 on the merged tip (the 4 `bibites-view` tests that read `assets/game/` PNGs and fonts needed those local, git-ignored files copied from the main checkout into this worktree; nothing from `assets/game` is committed)
- [x] `state_fingerprint` of the reference worlds unchanged (10830611088511835643)
- [x] Before/after of `bench --preset seasons` recorded: 951 → 31,194 ticks/s (below)
- [x] `docs/CHANGELOG.md` and `docs/specs/README.md` updated; status `cerrada` there

## 7. Log

### Stage 4 — the guard, red for `dragCoefficient` (2026-12-19, code of SPEC-053 not in this branch)

`cargo test --locked -p bibites-core --lib animated_settings_guard` → 5 passed, 1 failed (`the_plain_resting_world_rests`, `the_bound_...`, the table and zone-field checks and `animating_any_zone_field_leaves_a_resting_world_resting` are green: none of the 13 zone fields wakes anything):

```
animating these settings made the resting world do work (1 of 82):
  dragCoefficient: put 39972 pellets to sleep (plain 0) (bound: plain + 200; 1998 of 2000 pellets asleep at the end, plain 1998)
```

The first version of the guard said "the other 81 pass", which claimed more than it tested: it multiplied the current value, so settings whose default is 0 never moved, integers truncated back and booleans do not toggle (found in review by the SPEC-053 session). Corrected below: of the 82 animatable settings, 65 (floats and the integer `bibiteLimit`) are moved and bounded and 1 (`dragCoefficient`) fails the bound; 17 booleans are only propagated (not exercised as a value change); the 13 zone fields are all moved and bounded. 39,972 ≈ 20 evaluations × 1,998 sleepers: every evaluation of the animator sends every sleeper back to the step and the layer puts them to sleep again. Note that `woken` stays at 0 in that failure (the layer's reset on a changed stamp is not counted as a wake), which is why the guard bounds `slept` and `promoted` as well: a guard on `woken` alone would have passed. **The failing case is the bug SPEC-053 fixes; the threshold is not weakened and the engine is not touched here. This commit does not claim the gate is green: `scripts\check.ps1` is red on this one test until SPEC-053 is merged into this branch.**

### The `seasons` world reproduces it (perf profile, one thread, nothing else timing; 2026-12-19, before SPEC-053)

`target\perf\rustibites.exe bench --preset seasons --ticks 300 --repeat 3 --threads 1 --window 100`: 15 living bibites, 5 corpses, 6,000 pellets, start 115 h, 150 warm-up ticks.

- median 951.4 ticks/s (min 951.4, max 954.2, deviation 0.17 %): `steady`; the three repetitions have the same fingerprint.
- `two modes in the tick times: 67% of the ticks near 0.100 ms and 33% near 2.953 ms`: a slow tick every third tick, the 0.1 s evaluation of the animator at 30 ticks/s. Mean 1.05 ms, p50 0.15 ms: the mean describes neither mode.
- Windows: about 1,976 pellets put to sleep per tick (`slept` column), `woken` 0.1 per tick.

The old output would have read `best: ... 954 ticks/s` and a mean of 1.05 ms, with no hint of the two modes.

### Gate run (2026-12-19, commit `f26fce9`, SPEC-053 not merged)

`scripts\check.ps1`: fmt ok, clippy `-D warnings` ok, **tests exit 101**: `bibites-core` has 802 passed, 1 failed (`animating_any_setting_leaves_a_resting_world_resting`, `dragCoefficient` only: the case SPEC-053 fixes). `cargo test --locked --workspace --no-fail-fast` shows everything else: `bibites-cli` 72 + 4, `bibites-io` all green, and 4 failures in `bibites-view` (`saver_form_*` x3, `host::ui_only_session_render_...`) that need `assets/game/` (extracted game files, gitignored and absent from this fresh worktree: `could not read font .../assets/game/fonts/Roboto-Regular.ttf`); they are not touched by this branch (no diff under `crates/bibites-view`). Reference world fingerprint unchanged (10830611088511835643).

### Guard and `seasons` against the SPEC-053 fix (2026-12-19; throwaway detached worktree at `45d77ba`, this branch's guard and CLI copied over it; no branches merged)

- `cargo test --locked -p bibites-core --lib animated_settings_guard`: **6 passed, 0 failed** (82 settings and 13 zone fields; `dragCoefficient` no longer fails). On this branch's own engine (no fix) the same test fails with 39,972 pellets put to sleep, recorded above.
- `bench --preset seasons --ticks 300 --repeat 3 --threads 1 --window 100` (perf profile, same command as before): **median 30,268 ticks/s** (min 29,597, max 30,924, 2.19 %, `steady`) against **951 ticks/s** before: about 32×. No two modes any more (tick mean 0.033 ms, p50 0.028 ms); awake pellets per window 9-16 against about 1,986; fingerprints equal across repetitions.
- SPEC-053 note: touching piles with a residual speed stay awake for 32 ticks after the last drag change, so the guard's bound (plain + 10 % of the pellets) allows work bounded by such piles; the seasons world has none to speak of.

### Guard corrected after review (2026-12-19)

Counts of `cargo test --locked -p bibites-core --lib animated_settings_guard -- --nocapture` on this branch (engine without the fix): settings **65 moved a stored value and were bounded** (every animatable float, plus the integer `bibiteLimit`; `redDeathFill` and `fatSustain` from a base of 0.5 and 0.025), **17 only propagated** (the booleans `pelletCollision`, `pelletMerge`, `pelletRotation`, `eggCollision`, `disableHerding`, `corpsesEnabled`, `preventMutations`, `voidAvoidance`, `prevent{Red,Green,Blue}PheroProduction`, `enableRedDeath`, `shadeOutsideOfBounds`, `shadeAvoidance`, `worldWrapping`, `disableDragOnHeldPellet`, `limitBibiteBirth`: the animator cannot write them, so what they do under an animator is only the dirty-flag propagation); zone fields **13 of 13 moved and bounded**. One failure, unchanged: `dragCoefficient` (39,972 pellets put to sleep, bound 200). No new failure from the settings that now really move.
The corrected guard against `45d77ba` (throwaway detached worktree, nothing merged): **6 passed, 0 failed**: the 65 settings that move and the 13 zone fields stay within the bound, `dragCoefficient` included; the 17 booleans are still only propagated. The earlier "82 settings pass" of the section above referred to the first version of the guard and is superseded by this count.

### Stage 7 — SPEC-053 merged, the guard counts resting corpses (2026-12-20)

`fix/spec-053-animated-settings-wake` (tip `0943aa7`) merged into this branch (`8b1efee`; the only conflict was `docs/CHANGELOG.md`, both entries kept). The resting world has 200 corpses; the work counted adds the corpse layer's `slept`, `changed` and `touched` over the window, each bounded by plain + 20 (10 % of the corpses), and the plain world must keep 90 % of them asleep (D10).

- On `8b2a5ee` (SPEC-053 with the pellet fix and not the corpse fix; guard copied into a throwaway detached worktree): `animating_any_setting_leaves_a_resting_world_resting` **fails**, `dragCoefficient` only: `3720 resting corpses put to sleep again (plain 0, bound plain + 20), 3720 resting corpses woken by a change (plain 0, bound plain + 20)`, with the pellets within their bound (1,997 of 2,000 asleep, as plain). 3,720 = 20 evaluations × 186 of the 200 corpses. The pellet-only guard of stage 4 could not have seen it.
- On the merged tip: 6 passed, 0 failed (65 settings moved and bounded, 17 booleans only propagated, 13 of 13 zone fields moved and bounded; corpses included).

### Close (2026-12-20, merged tip with SPEC-053 `0943aa7`)

- `scripts\check.ps1`: **exit 0** (fmt, clippy `-D warnings`, `cargo test --locked --workspace`; `bibites-core` 809 passed).
- `bench --preset seasons --ticks 300 --repeat 3 --threads 1 --window 100` (perf profile, 15 living, 5 corpses, 6,000 pellets, 115 h, 150 warm-up ticks, nothing else timing): **before 951.4 ticks/s** (min 951.4, max 954.2, `steady`, two modes 67 % at 0.10 ms / 33 % at 2.95 ms) → **after 31,194.1 ticks/s** (min 31,146.2, max 31,474.9, 0.57 %, `steady`, no two modes): about 33×.
- Reference world fingerprint `bench --bibites 2000 --pellets 10000 --preset rich --ticks 300`: 10830611088511835643, unchanged.
- Open, not blocking: the 17 boolean settings are only propagated (the animator cannot write them); zone fields have no table (`ZONE_FIELDS` is kept by hand and checked against `apply_zone_setting`); SPEC-053 stays open on its own branch (the focus of the index stays there).
