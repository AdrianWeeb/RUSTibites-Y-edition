# SPEC-061 — SimulationPagePerformanceOptions

- **Status:** cerrada (drafted 2026-12-21, approved 2026-12-26, closed 2026-12-26 by the user's decision with the measurements only: no option was programmed)
- **Branch:** `feat/spec-061-simulation-page-performance-options` (from `develop`)
- **Item:** — (user request: options on the Simulation page to get the most out of drawing and ticks per second, off by default, applied when the game restarts)

## 1. Goal and scope

The Settings > Simulation page (`crates/bibites-view/src/panels/settings_pages.rs`, SPEC-035) has one row today, "Vanilla Slow Motion". Several performance switches already exist but only as launch arguments or environment variables, which a player who starts the game from its executable never sees:

| Switch | Where today | What it does |
|---|---|---|
| `--fast-math` | `host/cli.rs` → `bibites_core::math::set_fast_math` | Pure-`f32` approximations in brains, senses and math. **Not Faithful:** the run drifts from the game. |
| `--threads N` | `host/cli.rs` → `LoadedWorld::load(.., threads)` | Size of the tick worker pool (0 = automatic). |
| `--sim-thread` / `RUSTIBITES_SIM_THREAD=1` | `host/mod.rs`, `app/sim_thread.rs` | Ticks on a thread of its own while the player only watches. Has an intermittent slow mode with no known cause (SPEC-023 stage 8; `docs/PROFILING.md`). |
| `--overlap` / `RUSTIBITES_OVERLAP` | `host/mod.rs` | Ticks overlapped with drawing. Already on by default. |

Goal: the Simulation page offers performance options, **all off by default**, saved in the user settings and **read once at start-up** (the page says that a change applies after restarting the game). With every option off the game behaves exactly as today.

Options in scope:

1. **Fast Math** (existing switch). A clear warning in its help text: the simulation stops being identical to the game.
2. **Worker Threads** (existing switch): Automatic (default) or a fixed number. On a crowded world more threads barely help and slow the physics down (crowded-worlds measurements, 2026-12-20: 415 ticks/s on 1 thread, 435 automatic), and fewer threads leave cores to the window and other programs. Faithful at any value (serial and pooled give the same `state_fingerprint`).
3. **Frame Cap While Fast-Forwarding** (new): above a speed threshold the window draws at most N frames per second, so the frame time goes to ticks. Interacts with the existing "Minimum FPS" governor (`time_keeper::min_fps_scale`): the cap must never make that governor slow the simulation down.
4. **Simplified Drawing** (new): one switch that draws bibites, corpses and pellets as plain shapes and turns off what is costly to draw (pheromones, status bars, procedural sprites), without touching the existing individual toggles' saved values.
5. **Slower HUD Refresh** (new): panels, statistics and graphs refresh every few hundred milliseconds instead of every frame, where they do not already.

Each new option (3-5) is kept only if it gives a measured gain (D4); otherwise its code is dropped and its figures stay in the log.

**Out of scope:**
- The simulation thread (`--sim-thread`): not exposed until its slow mode is understood; that needs its own spec.
- Anything that changes the ecology to gain speed (faster corpse decay, pellet caps): that changes the game, not its speed.
- Engine work on the tick itself (SPEC-053, SPEC-060).
- Applying the options live without a restart (possible for some, but not asked for).

## 2. Contracts

- **D1 (default unchanged):** with every new setting at its default, the window, the simulation and the saved settings file behave as today; `state_fingerprint` of a run is unchanged. Existing users' settings files load without change (missing keys take the default).
- **D2 (restart):** the values are read once at start-up. The page shows them as edited, and the help text of each row says it applies after restarting. A launch argument or environment variable, when given, overrides the saved value for that run (so tests and scripts keep working).
- **D3 (Faithful):** only Fast Math may change the simulation. Worker Threads, the frame cap, simplified drawing and the HUD refresh must leave `state_fingerprint` identical (they change when and how things are drawn, never what is simulated). While Fast Math is on, the window shows it (for example in the HUD's speed line), so a run is never mistaken for a Faithful one.
- **D4 (gain):** a new option (3-5) stays only if the window's ticks per second at x20 and x50 on the reference save improve by at least 10 %, measured with `RUSTIBITES_LOG_FRAMES=1`, interleaved, on a quiet machine, with the default as baseline. Fast Math and Worker Threads are existing switches: stage 1 records their figures so the help text can say what to expect, without a threshold.
- **D5 (where):** settings in `app/user_settings.rs` (`DEFS`, persisted keys), rows and help in `panels/settings_pages.rs`, start-up wiring in `host/mod.rs` / `host/cli.rs`, drawing in `render/`. No change in `bibites-core` beyond reading the existing switches.

## 3. Tests

- **T1 (defaults):** a missing or old settings file gives every new option its default; saving and loading round-trips each new key.
- **T2 (page):** the Simulation page lists the new rows with their help text, each saying it applies after a restart (the page and help tests of SPEC-035 are the model).
- **T3 (start-up):** the saved value reaches the start-up configuration (fast math flag, pool size, cap, drawing mode), and a launch argument overrides it.
- **T4 (Faithful):** a world ticked with Worker Threads 1, 4 and automatic, and with the frame cap, simplified drawing and slow HUD on, gives the same `state_fingerprint` as with every option off.
- **T5 (fast math marker):** with Fast Math on, the HUD shows the marker; with it off, it does not.
- **Measurement:** reference save (copy of the user's 406 h "Drifting Scenario" autosave) and a synthetic world, window at x1, x20 and x50, ticks/s and frames/s per second from `RUSTIBITES_LOG_FRAMES=1`, default against each option, interleaved.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Measurement of today's switches in the window (fast math, thread counts) and of drawing's share of the frame at x20/x50 (section 6) | `6312e39` |
| 2 | Fast Math and Worker Threads on the page (saved, read at start-up, help text, fast-math marker); T1-T5 for them | dropped |
| 3 | Frame cap while fast-forwarding; D4 decides | dropped |
| 4 | Simplified drawing; D4 decides | dropped |
| 5 | Slower HUD refresh; D4 decides | dropped |

## 5. Closing criteria

The user closed the spec after stage 1 (2026-12-26), so the criteria of the options no longer apply:

- [x] Stage 1 figures in section 6
- [x] `scripts\check.ps1` exit 0
- [x] `docs/CHANGELOG.md` updated
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`
- Section 3 tests, the audit of the files touched and the note in `docs/PROFILING.md`: not applicable, no option was programmed

## 6. Log

- 2026-12-21: drafted at the user's request. Files are all in `bibites-view`, so it can run at the same time as SPEC-060 (`bibites-core`) without touching the same files.
- 2026-12-26: approved by the user. **Stage 1, measurement (no code).** Alpha package `0ff4878` (same code as `develop`), i7-13620H (16 threads), RTX 4060 Laptop, window at its default size, `Minimum FPS` 15, autosave off, private data folder, runs one at a time, options interleaved and their order reversed every round; each run is the median of 6-8 s after a 4 s settling time. World: a copy of the user's "Drifting Scenario" save of 2026-12-22 (1,066 bibites, 6,110 pellets, 20 ticks/s at x1; the 406 h autosave named in section 3 was no longer in the autosave folder). It is saturated at x20 (400 owed) and at x50 (1,000 owed).

  | Run at x50 | ticks/s (range) | against its batch's default |
  |---|---|---|
  | default (batch A, 4 rounds) | 261 (252-270) | - |
  | Fast Math | 259 (251-266) | -0.8 % |
  | 1 thread | 195 (191-198) | -25.4 % |
  | 2 threads | 280 (275-284) | +7.1 % |
  | 4 threads | 272 (270-274) | +4.2 % |
  | 8 threads | 271 (264-274) | +3.7 % |
  | default (batch B, 3 rounds) | 259 (254-294) | - |
  | plain shapes (`--no-assets`), game's camera | 265 (257-270) | +2.3 % |
  | whole world in view, sprites / plain shapes | 261 / 264 | +0.7 % / +1.6 % |
  | window held at 6 fps (`Minimum FPS` 5), stand-in for option 3 | 272 (266-272) | +4.7 % |
  | a bibite selected and followed (its panel open) | 242 (242-243) | -6.6 % |

  At x20 (2 rounds): default 284, Fast Math 295 (+4.0 %), whole world in plain shapes 291 (+2.5 %). At x1 every run holds 19.9 ticks/s at 144 fps. A generated world of 600 bibites at x50 (3 rounds) ran at two machine speeds (about 1,040 and 1,485 ticks/s, all options alike), so its medians are not comparable; within each speed no option stood out.

  **Drawing's share.** At x20 and x50 a frame lasts 65 ms (15 fps): the `Minimum FPS` rule already gives the frame to the ticks. What runs before the ticks are handed over and so delays them (advance, scene, UI) is 1.5-2.5 ms of it, 2-4 %. The drawing itself runs beside the ticks and costs them nothing measurable: 17 ms per frame of drawing (whole world in plain shapes) leaves the ticks per second where they were. With a bibite followed the UI takes 3.7 ms.

  **Reading against D4 (10 %).** Options 3, 4 and 5 cannot reach it on this world: the stand-in for the cap gives under 5 %, plain shapes about 2 %, and removing the whole cost of following a bibite, more than a slower HUD could save, about 7 %. Fast Math shows no gain outside the noise in the window. Two to four threads are slightly faster than automatic here and leave cores free; one thread is clearly slower, unlike in the 2026-12-20 measurement on another world. Limits: one machine, with a fast graphics card.
- 2026-12-26: **closed by the user with the measurements only.** Stages 2-5 are dropped, Fast Math and Worker Threads included: both stay available as launch arguments (`--fast-math`, `--threads N`). The program is unchanged.
