# SPEC-077: SingleOwnerRegionalPhysics

- **Status:** en curso (drafted and approved by the user 2026-12-27)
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
- **D5 (single owner):** position, velocity, rotation, angular velocity, pending force and torque, mass, inertia and damping live only in the per-slot column. `BibiteRecord` loses those fields, and `sync_pose_from_record` / `sync_pose_slot` disappear. Code that needs a record and its motion receives both.
- **D6 (one working copy):** free bodies are integrated from the column without a `PhysicsBody` or a stored `SolverBody`. Only bodies in an island are copied, once, into that island's contiguous scratch. Colliders and centre of mass sit in a separate column, written only when the bibite's size changes.
- **D7 (pellets and eggs):** the bodies of awake pellets persist between ticks as the bibites' do; eggs follow only if stage 1 shows a cost.
- **D8 (kept neighbours):** each awake body keeps the list of what overlaps its box enlarged by a margin, sleeping pellets and corpses included. The list is remade when the box leaves the enlarged one, or when something enters, leaves, wakes, sleeps or changes size nearby. The exact box test still runs every tick, so the candidate pairs are the same set as today.

Part B:
- **D9 (independence):** the result does not depend on the number, size or position of the regions, nor on the number of threads. Regions are chosen for speed only.
- **D10 (borders):** a body belongs to the region of its position. One whose box reaches another region is a *crosser*: its island always goes to the join pass, and the body is listed in every region it reaches as a visitor. In each region, an island with a crosser, a visitor, a resting body that is not wholly inside the region, or a weld or grab naming a body of another region goes to the join pass; the region solves the others. The join pass runs the same function on what was set aside, as one region without borders. (Two crossers can meet inside a third region, where neither of their own regions sees the pair: that is why every crosser is set aside.)
- **D11 (order of effects):** contacts, triggers, broken welds and new welds are published in today's order (contacts by the pair's tags). Whatever touches several bodies or draws random numbers (collision damage, deaths, pellet merges, grabs) stays serial, in that order.
- **D12 (dense and slow worlds):** the pair caps of the dense broadphase depend on the whole world's candidate order. A tick that would reach them (`SWEEP_ABORT_PAIRS` or the coverage rule in `build_broadphase`, both evaluated for the whole world) takes today's path. So does slow motion (`fine_steps` above 1). Today's path stays in the code for these cases and as the tests' oracle.
- **D13 (small worlds):** a world too small for regions to pay runs as one region on the calling thread. The existing pool tuner decides, from measured tick times.

Code:
- **D14:** new files `body/motion.rs` (the column) and `physics/regions.rs`. `body/store.rs` has 3,423 lines and must end smaller. No new `unsafe`.

## 3. Tests

All synthetic, without `testdata/`.

- **T1 (fingerprints):** before any engine change, pin the fingerprint of worlds with resting and moving pellets, eggs, corpses, grabs across bibites and pellets, giant pellets, births and deaths, pellet merges and world wrapping, at 1 and 4 threads. The existing golden fingerprints stay unchanged.
- **T2 (saves):** the same worlds, saved after N ticks, give the same contents as before the spec. A world written, read and written again is unchanged. The existing save tests stay green.
- **T3 (kept neighbours):** test builds compare the kept lists' candidate pairs with a full search every tick, including bodies that spawn, die, grow, teleport, wake and sleep beside a resting one.
- **T4 (regions):** the same world with 1, 2, 3, 7 and 64 regions, at 1, 4 and 8 threads, gives equal checkpoints byte for byte. Cases: a visitor touching a body that does not reach the border, an island across two borders, a corner of four regions, a giant pellet over many regions, a weld across a border, a body crossing a border in the tick, everything in one region, positions outside the world.
- **T5 (order of effects):** contact, trigger and weld lists equal those of today's path, item by item, and so does the random generator's state after a tick with collision deaths.
- **T6 (fallback):** a pile above the caps and a slow-motion world take today's path and give its result. The ticks just below and just above the limit are both covered.
- **T7 (work, not time):** counters with upper bounds (`docs/TESTING_POLICY.md`, rule 7): bodies copied per tick, neighbour lists remade in a resting world, pool hand-offs per physics step, bodies sent to the join pass.

**Measurement.** Protocol of `docs/PROFILING.md`: quiet machine, before and after interleaved, 5 runs each, median and range, at 1, 6 and automatic threads. `NOISY` runs are repeated. Worlds:
1. A copy of the user's "Drifting Scenario" save (the reported case, local only).
2. `--preset rich --bibites 2000 --pellets 10000`
3. `--bibites 20000 --pellets 20000`
4. `--preset seasons`
5. The cluster world of `tools/bench/run_cluster.ps1` (must not get slower)

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | **Prototype, measured, then a decision.** Quiet-machine baseline. On the spike branch, the engine gets switchable paths for part A and for parts A + B, the world really evolves with each, and `state_fingerprint` is compared with today's path. No engine file on the working branch changes. Figures go to section 6 | - |
| 2 | Safety net: T1 and T2 pinned on the current engine, counters of T7 | - |
| 3 | A: the column is the only owner of the bibites' motion (D5) | - |
| 4 | A: the step works on the column, one copy per island body (D6), awake pellets persist (D7) | - |
| 5 | A: kept neighbours (D8, T3) | - |
| 6 | B: regions on one thread, with the join pass and the fallback (D9-D12, T4-T6) | - |
| 7 | B: regions on the pool, chosen by the tuner (D13) | - |
| 8 | Close: final figures, `docs/ARCHITECTURE.md`, `docs/PROFILING.md`, changelog, index | - |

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

- [ ] Stage 1 figures and the decision in section 6
- [ ] Tests of section 3 pass; no pinned value or threshold changed
- [ ] `state_fingerprint` equal before and after on the five worlds, at 1, 6 and automatic threads
- [ ] Before/after figures of the reported save in section 6, `steady`
- [ ] A save written by the final build opens in the original game (local check by the user, optional)
- [ ] `scripts\check.ps1` exit 0
- [ ] `AGENTS.md` invariants audited
- [ ] `docs/ARCHITECTURE.md`, `docs/PROFILING.md` and `docs/CHANGELOG.md` updated
- [ ] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

- 2026-12-27: drafted. The user chose A and then B over A alone and over A + B + a new solver (which would change how an existing world evolves), with a measured prototype before the engine is touched.
- 2026-12-27: approved. Stage 1 changes method: the paths run inside the engine of the spike branch, not on recorded inputs, because a replay would find every body in the cache and flatter the figures. D10 corrected: the draft missed two bodies of different regions that meet inside a third.
