# SPEC-077: SingleOwnerRegionalPhysics

- **Status:** cerrada (drafted and approved by the user 2026-12-27, closed 2026-12-28)
- **Branch:** `perf/spec-077-single-owner-regional-physics` (from `develop`); prototype on `spike/spec-077-physics-prototype`, never merged
- **Item:** none (user request 2026-12-27: change how data is handled to get maximum speed, physics first)

## 1. Goal and scope

Make the physics phase cheaper by changing where its data lives (part A) and how its work is split among threads (part B), without changing a bit of the result. The user's two invariants: saves load both ways between RUSTibites and the original game, and the simulation is deterministic.

**Where the time goes.** `bench --scenario <copy of the user's "Drifting Scenario"> --warmup 150 --ticks 600 --repeat 3`, `perf` build of `5f5c9b1`, i7-13620H, 1,056 living bibites, 2,596 corpses and about 3,250 pellets. The machine had other load. These figures locate the cost; stage 1 takes the real baseline.

| | 1 thread (`steady`) | automatic, 16 threads (`NOISY`) |
|---|---|---|
| ticks/s, median | 155 | 182 |
| tick (repetition 3) | 6.71 ms | 5.48 ms |
| `physics` | 2.61 ms | 2.97 ms |

- Threads do not help the physics of this world. It has about 1,400 awake bibite bodies; most physics stages use the pool only from about 3,000 bodies, because each of some twenty stages would pay its own hand-off.
- At 1 thread, 52 % of `physics` prepares bodies and hands results back (`build-*`, `held/promote`, `mirror`, `write-back`, `bridge-after`), 23 % finds contacts and 24 % solves them.
- Islands are small: 176 per pass, 4 bodies at most. Almost all the work is independent.
- Ceiling: with physics at zero cost, the automatic run would take about 2.5 ms per tick (about 400 ticks/s).

**What exists today.** The motion of an awake bibite is held in up to four places: `BibiteRecord`, `BibitePose` (`body/store.rs`, a 64-byte column kept equal to the record by `sync_pose_from_record`), `PhysicsBody` (`physics/mod.rs`) and `SolverBody`. A bibite in an island is copied once more (`fine_steps`). SPEC-037 to SPEC-060 already made each copy cheap; this spec removes copies.

**Part A, one owner.** The column is the only home of a body's motion and rigid-body values, and the physics works on it.

**Part B, regions.** The world is cut into regions; one worker does all the physics of a region in one hand-off.

**Out of scope:**
- A new solver (graph colouring, wide SIMD): it changes trajectories. The GPU. Any approximation or `--fast-math` change.
- Turning the organs, genome or brain into columns: `docs/archive/BENCHMARKS.md` ("second round") estimated 0.5-0.9 ms of 29.5 for about a thousand use sites.
- `sensing` and `body`, except reading the new column where they read the old fields.
- The save format and the checkpoint format.

## 2. Contracts

Common:
- **D1 (bit-exact):** `state_fingerprint` is the same as before this spec for every reference world, at 1, 4 and automatic threads. A change that moves it is discarded, never re-pinned.
- **D2 (saves):** files are converted at the same boundary as today (`bibites-io`, `world/io_surface.rs`). A world saved after N ticks has the same contents before and after this spec, field order and entity order included.
- **D3 (gain):** the rule of SPEC-023. Each kept stage gains at least 10 % in the phase stages it touches and loses no more than 3 % of the whole tick in any reference world. A stage that only prepares the next one says so and is judged together with it.
- **D4 (order):** slot numbers and the dense order stay as they are, because the serial turns and the saves depend on them. Regions keep lists of slots; they never reorder the store.

Part A:
- **D5 (single owner):** position, velocity, rotation, angular velocity, pending force and torque, mass, inertia and damping live only in the per-slot column. `BibiteRecord` loses those fields, and `sync_pose_from_record` / `sync_pose_slot` disappear. Code that needs a record and its motion receives both. Clarified with the user before stage 3 (2026-12-27):
  - The sense-throttle counters, which had the same mirror, also get one owner outside the record.
  - The body's size (`d1_size`), the generation of its colliders and three facts (is a corpse, wants to grab, how many things it holds) belong to the record. The column keeps a small *summary* of them, always derived from the record and never read back into it, so that the scans do not open the record.
- **D6 (one working copy):** free bodies are integrated from the column without a `PhysicsBody` or a stored `SolverBody`. Only bodies in an island are copied, once, into that island's contiguous scratch. Colliders and centre of mass sit in a separate column, written only when the bibite's size changes. Clarified while doing stage 4 (2026-12-27):
  - A body is made when a candidate pair or a weld names it, not only when it ends in an island, because the exact contact test needs its colliders. A bibite nothing names has a box and no body.
  - The copy of an island's bodies from the solver's array into the island's own scratch and back stays until stage 6, which redoes that share-out. It costs about 0.03 ms of 6.3 ms of physics in `rich` (measured by doing it 20 times more), under what D3 asks of a change.
- **D7 (pellets and eggs):** the bodies of awake pellets persist between ticks as the bibites' do; eggs follow only if stage 1 shows a cost. Clarified while doing stage 4 (2026-12-27): what persists of a pellet is what is costly to work out (radius, mass, drag, material: one small row per slot), not its 256-byte body, which would have to be moved every time a pellet wakes or sleeps. The body is made from the row when something names the pellet.
- **D8 (kept neighbours):** each awake body keeps the list of what overlaps its box enlarged by a margin, sleeping pellets and corpses included. The list is remade when the box leaves the enlarged one, or when something enters, leaves, wakes, sleeps or changes size nearby. The exact box test still runs every tick, so the candidate pairs are the same set as today. Clarified while doing stage 5 (2026-12-27):
  - The kept thing is one list of pairs for the step, not a list per body, and only a body that is new or left its enlarged box is searched for again. What enters, wakes or changes size nearby is such a body itself.
  - Of what sleeps, a body keeps whether anything is near, not what: with nothing near it is not asked for, and with something near the sleepers' grid is asked every tick as before. Something that falls asleep tells the enlarged boxes it touches.
  - Above 16,000 bodies on 4 threads or more the pooled grid of today finds the pairs, because one thread going through the kept ones is no faster there. Slow motion, dense worlds and boxes that are not finite take today's path (D12).

Part B:
- **D9 (independence):** the result does not depend on the number, size or position of the regions, nor on the number of threads. Regions are chosen for speed only.
- **D10 (borders):** a body belongs to the region of its position. One whose box reaches another region is a *crosser*: its island always goes to the join pass, and the body is listed in every region it reaches as a visitor. In each region, an island with a crosser, a visitor, a resting body that is not wholly inside the region, or a weld or grab naming a body of another region goes to the join pass; the region solves the others. The join pass runs the same function on what was set aside, as one region without borders. (Two crossers can meet inside a third region, where neither of their own regions sees the pair: that is why every crosser is set aside.)
- **D10b (groups instead of borders; approved by the user 2026-12-28, after a measured trial):** replaces D10 and the map regions of D9. The candidate pairs of the whole step are known before any contact is worked out (D8). Bodies joined by a candidate pair, a weld or a grab form a *group*. Nothing in the exact contact tests or the solver of one group reads or writes another, so a region is a set of whole groups, with no crossers, visitors or join pass. One hand-off does the poses, contacts and solving of a region's groups; the walks along the columns before and after are handed off apart. A group too big for one region runs alone. D9, D11, D12 and D13 stand; the cases of T4 about borders become groups of every size and one group that holds everybody.
- **D11 (order of effects):** contacts, triggers, broken welds and new welds are published in today's order (contacts by the pair's tags). Whatever touches several bodies or draws random numbers (collision damage, deaths, pellet merges, grabs) stays serial, in that order.
- **D12 (dense and slow worlds):** the pair caps of the dense broadphase depend on the whole world's candidate order. A tick that would reach them (`SWEEP_ABORT_PAIRS` or the coverage rule in `build_broadphase`, both evaluated for the whole world) takes today's path. So does slow motion (`fine_steps` above 1). Today's path stays in the code for these cases and as the tests' oracle.
- **D13 (small worlds; clarified while doing stage 6, 2026-12-28: the sizes of `ParallelGates`, which the tuner's levels scale, decide; besides, a step where one group has more than an eighth of the pairs is solved as a whole):** a world too small for regions to pay runs as one region on the calling thread. The existing pool tuner decides, from measured tick times.

Code:
- **D14:** new files `body/motion.rs` (the column) and `physics/regions.rs`. `body/store.rs` has 3,423 lines and must end smaller. No new `unsafe`.

## 3. Tests

All synthetic, without `testdata/`.

- **T1 (fingerprints):** before any engine change, pin the fingerprint of worlds with resting and moving pellets, eggs, corpses, grabs across bibites and pellets, giant pellets, births and deaths, pellet merges and world wrapping, at 1 and 4 threads. The existing golden fingerprints stay unchanged.
- **T2 (saves):** the same worlds, saved after N ticks, give the same contents as before the spec. A world written, read and written again is unchanged. The existing save tests stay green.
- **T3 (kept neighbours):** test builds compare the kept lists' candidate pairs with a full search every tick, including bodies that spawn, die, grow, teleport, wake and sleep beside a resting one.
- **T4 (regions; with D10b the cases about borders are groups of every size, up to one that holds everybody):** the same world with 1, 2, 3, 7 and 64 regions, at 1, 4 and 8 threads, gives equal checkpoints byte for byte. Cases: a visitor touching a body that does not reach the border, an island across two borders, a corner of four regions, a giant pellet over many regions, a weld across a border, a body crossing a border in the tick, everything in one region, positions outside the world.
- **T5 (order of effects):** contact, trigger and weld lists equal those of today's path, item by item, and so does the random generator's state after a tick with collision deaths.
- **T6 (fallback):** a pile above the caps and a slow-motion world take today's path and give its result. The ticks just below and just above the limit are both covered.
- **T7 (work, not time):** counters with upper bounds (`docs/TESTING_POLICY.md`, rule 7): bodies copied per tick, neighbour lists remade in a resting world, pool hand-offs per physics step, bodies sent to the join pass (with D10b, bodies handed to a region).

**Measurement.** Protocol of `docs/PROFILING.md`: quiet machine, before and after interleaved, 5 runs each, median and range, at 1, 6 and automatic threads. `NOISY` runs are repeated. Worlds:
1. A copy of the user's "Drifting Scenario" save (the reported case, local only).
2. `--preset rich --bibites 2000 --pellets 10000`
3. `--bibites 20000 --pellets 20000`
4. `--preset seasons`
5. The cluster world of `tools/bench/run_cluster.ps1` (must not get slower)

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | **Prototype, measured, then a decision.** Quiet-machine baseline. On the spike branch, the engine gets switchable paths for part A and for parts A + B, the world really evolves with each, and `state_fingerprint` is compared with today's path. No engine file on the working branch changes. Figures go to section 6 | `3acd019` (spike branch) |
| 2 | Safety net: T1 and T2 pinned on the current engine, counters of T7 | `9b6e9f1` |
| 3 | A: the column is the only owner of the bibites' motion (D5) | `fc7c184` |
| 4 | A: the step works on the column, one copy per island body (D6), awake pellets persist (D7) | `2455c63` |
| 5 | A: kept neighbours (D8, T3) | `3ca9ee5` |
| 6 | B: regions of groups, on one thread and on the pool, and the fallback (D9, D10b, D11-D13, T4-T7) | `bf30af5` |
| 7 | Done with stage 6: on one thread regions gain nothing, so only the pool shows whether they pay | `bf30af5` |
| 8 | Close: final figures, `docs/ARCHITECTURE.md`, `docs/PROFILING.md`, changelog, index | the one that closes this spec |

**Decision after stage 1**, on world 1 at automatic threads, taken with the user:
- `physics` of A + B at least 25 % below the baseline, with equal bits: go on to stage 2.
- Less than 25 %, or bits that cannot be made equal: stop. The spec closes with the measurements and the engine stays as it is.
- A alone under 10 % while A + B passes: stages 3-5 keep only what B needs.
- A alone reaches 25 % and B adds under 10 %: stages 6 and 7 are dropped.

If part B gets stuck later, it moves to its own spec and this one closes with part A.

**Expected gain (estimates, to be replaced by stage 1):** A, 15-20 % more ticks/s on world 1; A + B, 50-70 %. The estimate for A is the less certain one, because the current copies are already cheap.

**Risks:** the join pass is serial, so many islands on borders would eat the gain; D8 may cost more than it saves where most bodies move; stage 3 touches about 150 places in `bibites-core` and about 90 in the other crates (text search, approximate).

**Order with other work:** `SPEC-073` (mods read the world) should wait for stage 4 or for the decision to stop. `SPEC-069` to `SPEC-072` and `SPEC-076` do not depend on this spec.

## 5. Closing criteria

- [x] Stage 1 figures and the decision in section 6
- [x] Tests of section 3 pass; no pinned value or threshold changed
- [x] `state_fingerprint` equal before and after on the five worlds, at 1, 6 and automatic threads
- [ ] Before/after figures of the reported save in section 6, `steady`: the figures are there, but not from `steady` runs (see the log, stage 8); closed without it by the user (2026-12-28)
- [ ] A save written by the final build opens in the original game (local check by the user, optional): not done
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/ARCHITECTURE.md`, `docs/PROFILING.md` and `docs/CHANGELOG.md` updated
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

- 2026-12-27: drafted. The user chose A and then B over A alone and over A + B + a new solver (which would change how an existing world evolves), with a measured prototype before the engine is touched.
- 2026-12-27: approved. Stage 1 changes method: the paths run inside the engine of the spike branch, not on recorded inputs, because a replay would find every body in the cache and flatter the figures. D10 corrected: the draft missed two bodies of different regions that meet inside a third.
- 2026-12-27, stage 1 measured (prototype: `55afef2` on `spike/spec-077-physics-prototype`). Median `physics` in ms per tick (whole tick in brackets), today's path and prototype interleaved:

| World | Threads | Runs | Today | A | A + B | A + B, `physics` |
|---|---|---|---|---|---|---|
| 1, user's save | automatic | 4 | 2.64 (4.78) | 2.17 (4.37) | 1.47 (3.46) | -44 % |
| 1, user's save | automatic | 4 | 2.51 (4.40) | 2.06 (4.01) | 1.38 (3.33) | -45 % |
| 1, user's save | automatic | 5 | 2.66 (4.76) | - | 1.56 (3.68) | -42 % |
| 1, user's save | 6 | 5 | 2.69 (4.89) | 2.36 (4.57) | 1.61 (3.70) | -40 % |
| 1, user's save | 1 | 4 | 2.15 (5.59) | 1.78 (4.74) | - | - |
| 1, user's save | 1 | 4 | 2.04 (5.34) | 1.92 (5.09) | - | - |
| `rich`, 2,000 | automatic | 3 | 3.72 (5.37) | 4.45 (6.01) | 3.00 (4.37) | -19 % |
| `rich`, 2,000 | automatic | 5 | 3.64 (5.37) | - | 3.17 (4.65) | -13 % |
| `rich`, 2,000 | 6 | 5 | 3.47 (4.93) | 4.29 (5.89) | 2.57 (3.97) | -26 % |
| 20,000 bibites | automatic | 3 | 6.15 (11.03) | 17.28 (22.06) | 7.05 (11.47) | +15 % |
| 20,000 bibites | automatic | 5 | 5.03 (9.01) | - | 6.87 (10.95) | +37 % |
| 20,000 bibites | 6 | 5 | 5.15 (9.38) | 14.07 (18.21) | 7.07 (10.97) | +37 % |

- Bits: `state_fingerprint` equal to today's path on world 1 (up to 1,500 ticks), `rich`, `seasons`, 3,000 bibites with 40 % corpses, 8,000 and 20,000 bibites, not every pairing of world and setting: A at 1 thread, A + B at 1, 4 and automatic threads, 7 and 23 forced regions. No tick was handed back to today's path. Of the core's tests with A + B on, 816 pass and 6 fail; the six assert counters, stage times or solver scratch the prototype does not fill.
- `physics` includes the prototype's copy of the motion to the records, timed as `write-back`: 0.02 ms on world 1, 0.4 ms with 20,000. D5 removes it.
- Where A + B loses: with 20,000 bibites the serial parts weigh, by stage about 0.8 ms sharing the bodies out, 0.6 the join pass and up to 1.3 publishing. In `rich` the join pass is the largest known cost: 800 of 3,300 bodies per tick end there, about 1.4 ms. A alone has no pool, so it loses in both worlds. As it stands A + B breaks D3 with 20,000 bibites.
- Limits: the computer was not fully idle (other programs open, and another project compiling around some runs), the runs are fewer than the protocol's 5 where the table says so, and A + B was not timed at 1 thread. Slow outliers in the first series are runs where the thread tuner stayed inline.
- By the rule above, world 1 passes with equal bits, and A alone falls between 10 % and 25 %: stages 2-7 stand. The decision is the user's.
- 2026-12-27, stage 1, second prototype (`00b1014`, same spike branch), asked by the user to fix the loss with 20,000 bibites before deciding. A + B only; 5 interleaved runs each, medians in ms per tick, whole tick in brackets:

| World | Threads | Today | A + B | `physics` | Tick |
|---|---|---|---|---|---|
| 1, user's save | automatic | 2.65 (4.79) | 1.68 (3.93) | -37 % | -18 % |
| 1, user's save | 6 | 2.49 (4.35) | 1.57 (3.49) | -37 % | -20 % |
| 1, user's save | 1 | 1.83 (4.74) | 1.73 (4.64) | -6 % | -2 % |
| `rich`, 2,000 | automatic | 3.43 (4.97) | 2.13 (3.37) | -38 % | -32 % |
| `rich`, 2,000 | 6 | 3.32 (4.71) | 2.14 (3.35) | -36 % | -29 % |
| `rich`, 2,000 | 1 | 3.59 (5.55) | 4.15 (6.04) | +16 % | **+9 %** |
| 20,000 bibites | automatic | 4.90 (9.09) | 4.65 (8.78) | -5 % | -3 % |
| 20,000 bibites | 6 | 4.99 (9.11) | 5.07 (8.98) | +2 % | -1 % |
| 20,000 bibites | 1 | 11.12 (25.09) | 11.66 (24.41) | +5 % | -3 % |

- A series of 4 runs just before gave, at automatic threads, 1.39 against 2.51 on world 1 (-45 %) and 1.90 against 3.03 in `rich` (-37 %). In both series another project was compiling during part of the time.
- What fixed it, in order of what it showed: (1) sharing the bodies out and publishing run on the pool; (2) the cuts that no group of bodies joins are independent borders, each solved apart, so D10's join pass is one per border; (3) boxes are computed in the first pass along the columns, and bodies nothing touches never enter a region's results: a second pass along the columns moves them. A region that visits the columns body by body waits for memory; (4) minimum sizes before handing work to the pool, without which world 1 went from about 1.4 to 1.8 ms.
- Bits: equal to today's path on the same six worlds with 7 and 23 forced regions, and on world 1, `rich`, 8,000 and 20,000 bibites at 6 and automatic threads. The one-thread region rule came after that; with it, world 1, `rich` and 20,000 were compared again at 1 thread, equal. The core's tests gave the same 816 passes and the same six failures (before that last rule).
- Open: `rich` at 1 thread breaks D3 (+9 %). Both paths give the same bits, so the engine may keep today's path for one thread, at the price of keeping both; that is a decision for stage 6. With 20,000 bibites the gain is small: today's step already uses the pool well there.
- 2026-12-27, stage 1, third prototype (`3acd019`, same spike branch), asked by the user to remove the loss of `rich` at 1 thread (+9 % above). Medians in ms per tick, whole tick in brackets:

| World | Threads | Runs | Today | A + B | `physics` | Tick |
|---|---|---|---|---|---|---|
| `rich`, 2,000 | 1 | 8 | 3.12 (4.76) | 3.23 (4.82) | +3 % | +1 % |
| `rich`, 2,000 | automatic | 5 | 3.19 (4.62) | 2.06 (3.30) | -35 % | -29 % |
| `rich`, 2,000 | 6 | 5 | 3.20 (4.55) | 2.08 (3.29) | -35 % | -28 % |
| 1, user's save | automatic | 5 | 2.73 (4.84) | 1.47 (3.62) | -46 % | -25 % |
| 1, user's save | 6 | 5 | 2.70 (5.43) | 1.64 (3.84) | -39 % | -29 % |
| 1, user's save | 1 | 5 | 2.25 (5.86) | 2.21 (5.73) | -2 % | -2 % |
| 20,000 bibites | automatic | 5 | 5.05 (9.18) | 4.59 (8.58) | -9 % | -7 % |
| 20,000 bibites | 6 | 5 | 5.01 (8.87) | 4.92 (8.80) | -2 % | -1 % |
| 20,000 bibites | 1 | 5 | 10.16 (22.48) | 10.87 (21.89) | +7 % | -3 % |

- Only the first row is the final code. The others were taken just before its last change (two copies skipped when there is one region), when `rich` at 1 thread gave +3 % in 5 runs. Another project was compiling at the start of that series, and the runs of world 1 spread widely.
- What removed it: no cuts at 1 thread below 8,000 bodies; the sweep compares eight boxes at a time over columns; the grouped bodies are listed in the step's order, so there is little to sort; with one region nothing is shared out and no reach of the pellets is worked out.
- Tried and discarded: leaving pellet-pellet pairs out. Pellets are layer 9 and the pair (9, 9) collides; the tick looked 11 % faster than today's and every fingerprint was different. A figure counts only after its bits are compared.
- Bits of the final code: equal on the six worlds with 7 and 23 forced regions; on world 1, `rich` and 20,000 bibites at 1 thread; on world 1 and `rich` at 6 and automatic threads. The core's tests, with 1 and with 5 forced regions: 816 pass, and the same six fail.
- By D3 no measured world loses more than 3 % of the tick any more, at 1, 6 or automatic threads. At 1 thread A + B gains almost nothing: its gain is the pool's.
- 2026-12-27, stage 2, approved by the user after the third prototype. Nothing the engine computes changes; it only counts.
  - **T1:** nine synthetic worlds in `bibites-core/tests/physics_worlds/mod.rs` (resting and moving pellets, eggs, corpses, grabs of pellets and of bibites, giant pellets, births and deaths, pellet merges, wrapping, and one with all of it). Each fails if what it is for did not happen. `physics_safety_net.rs` pins their `state_fingerprint` and compares the whole checkpoint, byte for byte, between 1 and 4 threads. The numbers were taken before the counters below were added.
  - **T2:** `bibites-io/tests/physics_saves.rs` pins the unpacked files of the same worlds' saves, names and order included. A save read and written again is identical. Through a world, the motion of every body is what the file says; the rest is not compared there, because loading works out the brains' outputs again and these worlds set them by hand.
  - **T7:** `World::physics_work` counts steps, bodies, copies of a body's motion and hand-offs to the pool. Bounds, as the engine is today: 4 copies per body and step plus 3 per body in an island (reached exactly in `grabs`), and 18 hand-offs per step with every stage on the pool. Stages 3-7 lower them. The other two counters of T7 (neighbour lists remade, bodies sent to the join pass) have nothing to count yet; they come with stages 5 and 6.
  - Three planted errors were caught and removed: an egg turned by 1e-6, a speed changed on wrapping, one copy more per body.
  - Found, out of scope: the game writes the rigid body of an egg (`SaveSystem.SerializeEgg` calls `SerializePosition`, `rb2d` included) and reads it back; `bibites-io` neither writes nor reads it, so a moving egg stops when a world is saved and loaded. A spec that mends it changes the digests of T2 on purpose, and only the eggs' files.
  - Cost of the counters, 300 ticks, 2,000 bibites, 10 interleaved pairs of whole runs against the engine before this stage: median +0.6 % both plain and `rich`; the fastest runs differ by -1.5 % and +1.1 %. That is within the noise of the measurement. `scripts\check.ps1`: exit 0.
- 2026-12-27, stage 3. The motion of a bibite lives only in `BodyMotion` (`body/motion.rs`, 64 bytes per slot) and the sense-throttle counters only in their own column; `BibiteRecord` lost those fields, and `sync_pose_from_record` and `sync_pose_slot` are gone. This is a preparatory stage (D3): it is judged with stage 4.
  - A record goes from 2.3 KB to 1,792 bytes, `body/store.rs` from 3,423 to 3,199 lines. No new `unsafe`. Saves and checkpoints keep their contents and order.
  - T1 and T2 pass with their pinned numbers unedited. T7: a bibite's motion is written once on the way out instead of twice, so the bound falls by one copy per bibite and step (`PhysicsWork::bibites` counts them).
  - Bits: `state_fingerprint` equal to the engine before the stage on the five worlds of section 3, at 1, 6 and automatic threads.
  - Time against the engine before the stage, interleaved pairs, change of the whole tick (median of the pairs' ratios; in brackets, change of the fastest run):

| World | Pairs | Automatic | 6 threads | 1 thread |
|---|---|---|---|---|
| 1, user's save | 16 | -4.6 % (+3.0 %) | -2.6 % (-2.5 %) | -11.6 % (-1.9 %) |
| `rich`, 2,000 | 12, 12 (6 threads: 16) | +1.4 % (-1.4 %), +4.7 % (+0.6 %) | -0.5 % (+2.5 %) | +0.7 % (+0.2 %), +0.2 % (-1.2 %) |
| 20,000 bibites | 5 | -9.0 % (-3.3 %) | 0.0 % (-1.5 %) | -3.1 % (-3.1 %) |
| `seasons` | 5 | +0.3 % (-1.9 %) | -4.5 % (outlier) | 0.0 % (0.0 %) |
| cluster, 2,000 in 100 x 100 | 5 | -0.7 % (-1.1 %) | -1.4 % (-0.6 %) | +1.4 % (-1.8 %) |

  - Limits: the machine was not quiet. Other programs were open and the processor's speed fell at times to about half, so ticks of the same world vary up to twofold between runs, and an earlier series was thrown away for that. Read as "no loss found", not as a gain. `rich` at automatic threads is the one cell left open: the four series kept gave +0.9 %, +4.4 %, +1.4 % and +4.7 %, with fastest runs at -0.9 %, -2.7 %, -1.4 % and +0.6 %. Stage 4 measures it again on a quiet machine, against the engine before stage 3.
  - `scripts\check.ps1`: exit 0.
- 2026-12-27, stage 4. A bibite or a pellet that no candidate pair and no weld names gets no `PhysicsBody` and no solver's copy: it moves where its motion lives (D6). Of a pellet, its radius, mass, drag and material persist by slot (D7, `body/pellet_rows.rs`). The two contracts were clarified in section 2 with what the work showed.
  - T1 and T2 pass with their pinned numbers unedited. T7: `PhysicsWork::free` counts the bodies never made; the bound of copies falls by three for each of them, the hand-offs from 18 to 16 per step, and a new bound per world limits the bodies made.
  - New tests: the box and the solver's copy of a body that is not made, against the body's, bit for bit; a pellet's row after every change its body depends on; and a whole world, serial and on the pool, against the same world with every body made.
  - No new `unsafe`. `body/store.rs` stays at 3,199 lines.
  - Bits: `state_fingerprint` equal to the engine before stage 3 on the five worlds of section 3, at 1, 6 and automatic threads.
  - Time against the engine before stage 3 (so stages 3 and 4 together, D3), interleaved runs: change of the whole tick (median of the pairs' ratios; in brackets, change of the fastest run):

| World | Runs | Automatic | 6 threads | 1 thread |
|---|---|---|---|---|
| 1, user's save | 3 | -1.2 % (-1.2 %) | -1.5 % (-1.2 %) | -6.2 % (-6.5 %) |
| `rich`, 2,000 | 4 | -7.2 % (-5.2 %) | -7.2 % (-8.8 %) | -4.1 % (-4.0 %) |
| 20,000 bibites | 3 | -5.9 % (-4.1 %) | -4.2 % (-3.6 %) | -6.4 % (-6.4 %) |
| `seasons` | 7 | -4.9 % (-2.4 %) | -4.2 % (-3.8 %) | -5.1 % (-5.3 %) |
| cluster, 2,000 in 100 x 100 | 2 | -0.1 % (+0.2 %) | -0.5 % (-0.6 %) | -0.3 % (+0.2 %) |

  - The stages it touches, added up (builds, promotion, mirror, boxes, poses, write-back and the sweep after the step), 5 pairs, median of the ratios:

| World | Automatic | 6 threads | 1 thread |
|---|---|---|---|
| 1, user's save | -5.7 % | not measured | -7.5 % |
| `rich`, 2,000 | -16.9 % | -14.5 % | -9.2 % |
| 20,000 bibites | -10.0 % | not measured | -10.9 % |

  - Against D3: the limit on losses holds everywhere. The 10 % is reached in `rich` with several threads and with 20,000 bibites, and **not on world 1**, where few pellets take part in the step and many bibites touch something. Stages 5 and 6 are built on it, and it loses nowhere: the user accepted it as it is (2026-12-27).
  - The cell stage 3 left open: `rich` at automatic threads took 7.8 % (5 runs, before the fix below), 7.2 % (4) and 5.8 % (3) less than the engine before stage 3. No loss is left there, though the last two series did not have the machine to themselves (see the limits).
  - Found while measuring: an animated drag (`seasons`) remade the whole table of pellet rows every time it changed and cost 3 % of the tick at 1 thread. The rows carry a version now and stop holding without being written.
  - Limits: the machine was not quiet. A simulation of another project held about 11 cores during one series, which was thrown away (it had `rich` at automatic threads at +4.3 %), and another held about 2 of the 16 threads during both tables above. The engines were interleaved, so both had the same load, and the times were close to those of the series before it (`rich` automatic, before stage 3: 6.17 ms against 5.82). The runs are few and short; differences under about 2 % are noise.
  - `scripts\check.ps1`: exit 0.
- 2026-12-27, stage 5. The candidate pairs of a step come from those of the last one (D8, `physics/neighbours.rs`), and a body with nothing asleep near its enlarged box does not ask for the sleepers. The contract was clarified in section 2.
  - Measured before writing it: with a margin of 4 units, 4 % (`rich`) to 15 % (world 1) of the bodies leave their enlarged box in a tick, and few enter the step. With a margin of each body's own that reaches ahead the way it moves, about 4 % leave on world 1 and with 20,000 bibites, 3 % in `rich`.
  - T3: every step of every test of the core compares the kept pairs with a full search, and every body said to have nothing asleep near is asked about all the same. A synthetic world with bodies that jump, grow, turn up, leave, sit out and turn into giants is compared over 900 steps. T1 passes with its pinned numbers unedited.
  - Found by the new tests and mended before any use: two new bodies of one tag in the same step crashed the search. It leaves such a step to the sweep now.
  - T7: `PhysicsWork::neighbour_lists` counts the searches; each world of the safety net has its bound, and a world where nothing moves makes none after its first step. The hand-offs fall from 16 to 13 per step.
  - Bits: `state_fingerprint` equal to stage 4 on the five worlds of section 3, at 1, 6 and automatic threads.
  - Time against stage 4, interleaved pairs (5; cluster 3), median of the pairs' ratios (in brackets, change of the fastest run). *Touched* adds up x order, broadphase, pair sort and promotion:

| World | Threads | Tick | `physics` | Touched |
|---|---|---|---|---|
| 1, user's save | automatic | -4.2 % (-4.8 %) | -8.3 % | -31.3 % |
| 1, user's save | 6 | -1.3 % (-1.8 %) | -4.3 % | -27.0 % |
| 1, user's save | 1 | -3.4 % (-3.5 %) | -8.4 % | -32.6 % |
| `rich`, 2,000 | automatic | -3.6 % (-3.6 %) | -5.6 % | -21.4 % |
| `rich`, 2,000 | 6 | -7.2 % (-3.7 %) | -5.3 % | -17.6 % |
| `rich`, 2,000 | 1 | -5.9 % (+4.8 %) | -10.3 % | -32.9 % |
| 20,000 bibites | automatic | +1.2 % (+0.9 %) | +1.4 % | +6.8 % |
| 20,000 bibites | 6 | -0.8 % (+0.8 %) | +0.1 % | -0.7 % |
| 20,000 bibites | 1 | -8.6 % (-9.8 %) | -22.2 % | -57.0 % |
| `seasons` | automatic, 6, 1 | -1.2 %, +0.5 %, -0.2 % | 0.0 %, +1.5 %, +0.3 % | -0.3 %, +4.0 %, +2.6 % |
| cluster, 2,000 in 100 x 100 | automatic, 6, 1 | -2.5 %, -1.2 %, -1.5 % | -2.6 %, -1.2 %, -1.6 % | -3.4 %, -2.2 %, -1.9 % |

  - Against D3: the 10 % is reached on world 1 and in `rich` with any number of threads, and with 20,000 bibites on one. With 20,000 on several threads today's path answers and nothing is gained; no tick loses more than 3 %.
  - Tried and discarded: smaller cells in the sleepers' grid (16 and 32 units instead of 64), no difference. The promotion stage hardly falls on world 1 and in `rich`, where many bodies do have a sleeper near.
  - Limits: a simulation of another project held about 2 threads during all of it, and `rich` at automatic and at 1 thread ran while the machine was slowed (about 1.7 times its usual ticks). The pairs are interleaved, so the comparison holds; read differences under about 2 % as noise.
  - `scripts\check.ps1`: exit 0.
- 2026-12-28, stage 6, studied before any code. Medians of `physics` in ms per tick, three engines interleaved: before stage 3, after stage 5, and the third prototype (A + B); fingerprints equal in every row:

| World | Threads | Runs | Before stage 3 | Stage 5 | Prototype | Prototype against stage 5 |
|---|---|---|---|---|---|---|
| 1, user's save | automatic | 4 | 5.93 | 4.50 | 3.34 | -26 % |
| 1, user's save | 6 | 4 | 4.41 | 4.05 | 3.32 | -18 % |
| 1, user's save | 1 | 4 | 5.08 | 4.71 | 4.85 | +3 % |
| `rich`, 2,000 | automatic | 4 | 6.78 | 5.48 | 4.98 | -9 % |
| `rich`, 2,000 | 6 | 4 | 5.84 | 4.82 | 4.25 | -12 % |
| `rich`, 2,000 | 1 | 4 | 7.11 | 5.83 | 7.35 | +26 % |
| 20,000 bibites | 1 | 3 | 24.50 | 16.53 | 23.83 | +44 % |

  - The machine ran at about half its usual speed, so only the comparison counts. With 20,000 bibites on several threads the runs spread up to threefold and say nothing.
  - What is left for part B is the pool's gain. On one thread the prototype's regions lose to stage 5, so one thread must keep today's path.
  - Groups of bodies joined by candidate pairs (welds not counted), sampled in three worlds: world 1 has about 300, the biggest of 3 to 6 pairs out of 320; `rich` about 920, the biggest 7 % of 2,900 pairs; 20,000 bibites about 2,400, the biggest of 6. That is small enough to share out, and is what D10b proposes. Its gain has not been measured.
- 2026-12-28, stage 6. Regions of groups (D10b, `physics/regions.rs`), on the pool from the start, so stage 7 is included: on one thread regions gain nothing and the step keeps today's path.
  - What decides: about one region a thread, with at least `region_pairs` (64) candidate pairs each. A step where one group has more than an eighth of the pairs is solved as a whole, and the groups are not looked at again for 64 steps. The trial had no such rule, and the cluster (one giant group) lost about 40 % of its tick.
  - Tests: T4 with 1, 2, 3, 7 and 64 regions at 1, 4 and 8 threads, whole checkpoints; T5 is every step of every in-crate test, solved both ways and compared item by item; T6 `a_dense_pile_and_slow_motion_are_not_cut_into_regions`; T7 has the bodies handed to a region, and its bound of hand-offs a step went from 13 to 12.
  - Time against stage 5, whole tick and, in brackets, the stages it touches (poses, narrowphase, solver, write-back); median of the ratios of interleaved runs. *Control* is a copy of the stage 5 program measured in the same rounds, so it shows the noise:

| World | Threads | Rounds | Stage 6 | Control |
|---|---|---|---|---|
| 1, user's save | automatic | 9 | -7.4 % (-37.1 %) | -0.9 % (+0.2 %) |
| 1, user's save | 6 | 9 | -7.0 % (-35.3 %) | -0.6 % (+0.4 %) |
| `rich`, 2,000 | automatic | 10 | -6.6 % (-25.9 %) | +1.6 % (+1.9 %) |
| `rich`, 2,000 | 6 | 9 | -6.3 % (-20.5 %) | -0.6 % (-0.3 %) |
| 20,000 bibites | automatic | 4 | +0.3 % (-12.2 %) | -1.7 % (-1.1 %) |
| 20,000 bibites | 6 | 4 | -1.3 % (-8.7 %) | -1.6 % (-0.8 %) |
| `seasons` | automatic | 10 | +0.9 % (+2.3 %) | -0.9 % (-0.1 %) |
| `seasons` | 6 | 10 | +0.0 % (+2.4 %) | -1.2 % (-1.8 %) |
| cluster, 2,000 in 100 x 100 | 1 | 12 | -0.5 % (not kept) | -0.5 % (not kept) |

  - Against D3: the 10 % is reached on world 1 and in `rich`, and with 20,000 bibites at automatic threads; at 6 threads those stop at 8.7 %, and their whole tick does not change beyond the noise. No tick loses more than 3 %. The user accepted the stage as it is, with that cell below the 10 % (2026-12-28).
  - Bits: `state_fingerprint` equal to stage 5 in every run of the five worlds.
  - Series before this table, on a slowed machine and without a control, said other things: cluster at 1 thread +3.4 % and +3.8 %, at 6 threads +8.9 % and then -0.1 %; `seasons` up to +3.2 %; `rich` -9 % and, in another series, -0.4 %. The 12 rounds of the cluster were decided beforehand, with 3 % as the limit, to settle it.
  - Limits: the table's programs were built with the `perf` profile and one codegen unit, closer to the release than its usual sixteen. The cluster at 6 threads, and the other worlds at 1 thread, have only the series of 2 to 4 rounds on the slowed machine; no loss over 3 % stood in them. In a step by regions the poses, contacts and solver are all timed as `physics/solve`.
  - `scripts\check.ps1`: exit 0 (2,266 passed, 0 failed, 41 ignored).
- 2026-12-28, stage 8, close. No engine file changes. Final figures of the whole spec, the engine of `develop` (`5f5c9b1`) against `bf30af5`: 5 interleaved rounds, both built with the `perf` profile and one codegen unit, i7-13620H. Medians in ms per tick (seasons: microseconds); the changes are the median of the pairs' ratios (in brackets, change of the fastest run):

| World | Threads | Tick | Change | `physics` | Change |
|---|---|---|---|---|---|
| 1, user's save | automatic | 4.30 -> 3.65 | -14.8 % (-13.4 %) | 2.45 -> 1.88 | -23.0 % |
| 1, user's save | 6 | 4.13 -> 3.57 | -14.2 % (-14.2 %) | 2.38 -> 1.88 | -23.1 % |
| 1, user's save | 1 | 4.76 -> 4.19 | -11.3 % (-11.5 %) | 1.86 -> 1.62 | -13.1 % |
| `rich`, 2,000 | automatic | 5.81 -> 4.82 | -16.6 % (-15.7 %) | 4.25 -> 3.21 | -23.7 % |
| `rich`, 2,000 | 6 | 5.75 -> 4.82 | -16.1 % (-15.7 %) | 4.18 -> 3.31 | -20.8 % |
| `rich`, 2,000 | 1 | 6.87 -> 5.97 | -13.0 % (-13.3 %) | 4.40 -> 3.60 | -17.7 % |
| 20,000 bibites | automatic | 10.73 -> 10.20 | -5.2 % (-5.6 %) | 5.98 -> 5.58 | -6.7 % |
| 20,000 bibites | 6 | 10.64 -> 10.28 | -3.2 % (-4.6 %) | 5.98 -> 5.73 | -4.0 % |
| 20,000 bibites | 1 | 28.66 -> 23.69 | -17.3 % (-16.9 %) | 12.92 -> 9.45 | -26.8 % |
| `seasons` | automatic | 47.0 -> 45.2 us | -5.2 % (-4.9 %) | 25.3 -> 24.1 us | -5.0 % |
| `seasons` | 6 | 45.5 -> 43.9 us | -5.5 % (-3.0 %) | 24.2 -> 23.2 us | -7.3 % |
| `seasons` | 1 | 33.4 -> 31.9 us | -5.3 % (-3.8 %) | 19.1 -> 17.8 us | -7.6 % |
| cluster, 2,000 in 100 x 100 | automatic | 155.5 -> 156.9 | -0.4 % (-0.2 %) | 153.9 -> 155.2 | -0.4 % |
| cluster, 2,000 in 100 x 100 | 6 | 163.4 -> 158.7 | -2.1 % (-0.2 %) | 161.6 -> 157.1 | -2.1 % |
| cluster, 2,000 in 100 x 100 | 1 | 207.3 -> 207.5 | 0.0 % (0.0 %) | 205.4 -> 205.6 | 0.0 % |

  - Bits: `state_fingerprint` equal in every run of the 15 cells.
  - Not met: before/after figures of world 1 from runs that `bench` calls `steady` (`--repeat 3`). Another project kept compiling and testing on the machine, and in six tries at automatic threads the two engines were never both steady (1 thread was not reached). The user chose to close without them (2026-12-28). The table above stands in: single-repetition runs, interleaved, to which `bench` gives no such verdict. The fingerprints of those six tries are equal too.
  - Against section 1 and the estimates of section 4: the reported world gains about 17 % more ticks/s at automatic threads, not the 50-70 % estimated, and less than the 42-46 % of `physics` the prototype measured. No world is slower. The decision rule of stage 1 (25 %) was applied to the prototype; the finished engine stops at 23 %.
  - Limits: another project's tests used all the processor at times. The script waited for a quiet machine before each pair, and a few runs were still caught (the wide ranges are in the cluster); medians of ratios and fastest runs agree. A save of the final build was not opened in the original game.
  - Audit: no new `unsafe`; new files only in `body/` and `physics/`; `body/store.rs` 3,199 lines (3,423 before); no pinned value of an existing test changed (the bounds of T7, new in this spec, only went down).
  - `docs/ARCHITECTURE.md` was brought up to date with stages 3 to 6 and needed nothing more.
  - `scripts\check.ps1`: exit 0 (2,266 passed, 0 failed, 41 ignored).
