# Audit of Changes vs. Upstream (`stormehardy/RUSTibites`)

This document summarizes all work done since the public snapshot on `stormehardy/RUSTibites` (`main` @ `fa07097`) so you can review the fork / Pull Request without having to wade through every single commit.

- **Upstream baseline (`stormehardy/RUSTibites` `main`):** `fa07097` (*RUSTibites Faithful: public snapshot of 2026-11-26, the stomach picture by the world's time and the threads of a big world*)
- **Audited branch (`develop`):** `bb74c7c` (*Merge fix/spec-033-docs-simplification*, plus this audit refresh)
- **Total git delta:** `177` commits (`146` non-merge commits), `667` files touched, `+136.5k` insertions / `−109.6k` deletions.

> [!NOTE]
> **Why the line diff looks huge:** Most of the `+134k / −100k` churn comes from **splitting oversized monolithic files into smaller domain modules** (`body.rs`, `world.rs`, `physics.rs`, and the flat `bibites-view/src/*.rs` files) so every production file stays under ~3,500 LOC. The core Faithful architecture and bit-exact determinism guarantees remain intact.

---

## 1. Crate-by-Crate Summary

| Area | Files Changed | Insertions | Deletions | Main Highlights |
|---|---:|---:|---:|---|
| `crates/bibites-core` | 48 | +47,585 | −38,508 | Modular split of `body/`, `world/`, `physics/`; P0/P1 simulation & physics parity (Box2D restitution, slow-motion, FOV/senses, grab joints, dense broadphase, world tools, pellet rotation, vanilla bugfixes incl. D30 & D31); opt-in `--fast-math`. |
| `crates/bibites-io` | 17 | +1,142 | −144 | `0.4.0.0` save load floor + legacy migrations, `challenge` preservation, full 4-block `data.bin` export, excluding corpses from `scene.nBibites`, pellet velocity preservation on load, synthetic CI test suites. |
| `crates/bibites-view` | 153 | +81,995 | −59,622 | Reorganized into `app/ data/ editors/ host/ lineage/ panels/ render/ ui/`; UI reflow, slider handle capture, sub-settings popups, interactive `SettingsColorPicker` modal + fertility/background/grid parity, Scenario Saver form polish, tooltip coverage, scenario preview rendering, GPU draw-batch clamp, Red Death bloom shader fix, CWD-independent `assets/game/` resolution, drag-and-drop importer. |
| `crates/bibites-cli` | 17 | +1,163 | −268 | Opt-in `--fast-math` flag, portability fixes, benchmark harness updates. |
| `crates/bibites-brainsort` | 0 | 0 | 0 | Unchanged from upstream. |
| `crates/bibites-prefetch` | 0 | 0 | 0 | Unchanged from upstream. |
| `docs/` | 84 | +4,265 | −10,699 | Spec-driven workflow (`docs/specs/SPEC-001`–`SPEC-033`), removed legacy `docs/spec/` (−8.5k lines), archived superseded reports, simplified `README.md`/`docs/README.md`, consolidated `PARITY_REMAINING.md`, `CHANGELOG.md`, updated 6-crate `ARCHITECTURE.md`, and `DEVIATIONS.md` (through D31). |
| `tools/` | 338 | +216 | −76 | `pyproject.toml`, removed hardcoded local user paths in favor of env vars, archived closed experiments. |
| `scripts/` | 1 | +39 | −5 | Unified quality gate `scripts/check.ps1` (`fmt`, `clippy -D warnings`, `cargo test --locked`, optional `-WithParity`). |

---

## 2. Phase 1 — Repo Hygiene, Portability, CI & Structural Refactors

Completed directly on top of `fa07097` before starting the numbered parity specs:

1. **Hygiene & portability (`b819156`, `ec6b469`, `9ec2a3e`, `a01f543`, `9eef785`, `0befa9b`):**
   - Added `.gitattributes` and normalized line endings.
   - Cleaned `.gitignore` and workspace `Cargo.toml`; stripped extracted game PNGs from git tracking.
   - Replaced hardcoded local machine paths with environment variables across crates and Python tools.
   - Fixed all `rustfmt` and `clippy -D warnings` issues workspace-wide.
2. **Modular code layout (`0e539e4`, `1fb47b7`, `283e6aa`, `1c90cea`, `7d5541f`, `4b88955`, `1952604`):**
   - `bibites-view`: introduced `lib.rs`, split `main.rs` into `host/`, grouped flat modules into cohesive domain directories (`app/`, `data/`, `editors/`, `host/`, `lineage/`, `panels/`, `render/`, `ui/`), extracted test suites, and kept production files under ~3,500 LOC.
   - `bibites-core`: partitioned `physics.rs` (`broadphase`, `narrowphase`, `islands`, `solver`), `body.rs` (`params`, `store`, `tick`, `mouth`, `stomach`, `physics_bridge`, `checkpoint`), and `world.rs` into focused submodules.
3. **Synthetic CI & opt-in performance (`11b4d5e`, `3416574`, `487cc09`, `7c16552`, `ee6b214`, `dc10cd5`, `24ab7dd`):**
   - Added synthetic `bibites-io` and `bibites-core` regression suites that run in CI with **zero external `testdata/` required**.
   - Added `--fast-math` opt-in mode (default Faithful mode stays bit-exact).
   - Added drag-and-drop file importing in `bibites-view` and fixed pellet velocity preservation on world load.
   - Added the `docs/PARITY_REMAINING.md` tracking board and `docs/specs/` workflow.

---

## 3. Phase 2 — Parity, Bugfixes & Audits (`SPEC-001` through `SPEC-033`)

Every closed spec was cross-checked against *The Bibites* `0.6.3.1` decompiled C# reference, backed by deterministic synthetic regression tests, and verified with `scripts/check.ps1`.

### 3.1 Core Simulation, Physics & File Formats (`bibites-core`, `bibites-io`)

| Spec | Board Item | Merge / Commit | Summary of Changes vs. Upstream |
|---|---|---|---|
| **SPEC-001** | CORE-P0-3 | `c528820` | Slow-motion (`speed < 1x`) matches Unity (`fixedDeltaTime = base * speed`), step accumulator (`3, 3, 4` at 0.3x, D25), per-step `dt` in bodies/physics, and checkpoint version `0x010E`. Since SPEC-035 this is the opt-in `Vanilla` mode; the default `Constant` runs one full step per tick at any speed (D32). |
| **SPEC-002** | CORE-P0-5 | `80bfdd4` | Preserves `challenge` parameters when saving worlds/scenarios; always exports all 4 `data.bin` blocks from live state; lowers save load floor to `0.4.0.0` with `< 0.5a4` and `< 0.5.0.6` migrations. |
| **SPEC-003** | CORE-P0-1 | `0ffd2d0` | Added `f64` Box2D 2.4 circle contact oracle (`physics/contact_oracle.rs`); implemented restitution as a pre-iteration `velocityBias` (D26), closing the 29–89% early-contact impulse gap. |
| **SPEC-004** | CORE-P0-2 | `55b5f37` | Audited bibite-to-bibite grab joints (`FixedJoint2D` / `breakForce` / `OnLinkBroke`); confirmed already ported and added synthetic drag, breakage, and 1/3/8-thread determinism tests. |
| **SPEC-005** | CORE-P0-4 | `679e83f` | Bit-exact audit of `FieldOfView` (60,000 test cases) and `NEATBrain.UpdateSenses`; matched raw energy/health division and `NaN` preservation on damage taken. |
| **SPEC-010** | CORE-P1-1 | `b77a524` | Immediate bite-kill resolution, egg spawner easter-egg order & `NormalMutations`, bitten chunk recycling (`chunk_pellets`), collider-based `ColorKiller`, `RadTower` & `Red Death` corpse handling. |
| **SPEC-011** | CORE-P1-2 | `b8e315d` | Per-pellet `freezeRotation` flag (matching `UpdatePelletRotation`, newly spawned/loaded pellets, and checkpoints) plus template-based species assignment tests. |
| **SPEC-020** | Tester report | `437f6b5` | Investigated loaded-save physics cost (`6n1pnb.zip`, 10,358 pellets): measured 45.7 ticks/s headless (1.52x realtime); closed with no code changes needed. |
| **SPEC-022** | CORE-P1-3 | `e0206d3` | `ColorKiller` and `RadTower` corpse targeting when `corpsesEnabled`, completed egg laying during instant death (`die_now`), and exact synapse shader color parity (D28). |
| **SPEC-025** | User report | `b244a8c` | Computed 3×3 grab-weld mass matrix & inverse in `f64` (eliminating 400 u/s launch spikes on tiny pellets at long lever arms), skipped bite knockback on held or `<= 0` HP prey, and added editor zone preview PNG export. |
| **SPEC-026** | User report | `dedfb88` | Split dense `grid_broadphase` into two deterministic passes prioritizing `LAYER_BIBITE` pairs (cap 256 vs. 32 pellet-pellet) and verified D2 (`constraint.welded` exclusion stability). |
| **SPEC-027** | Vanilla bugs | `5c7de9b` | Safe vanilla bugfixes (no ecology impact): `allow_easter_eggs` gate on Reaper unlock, `PheromoneOrgan.cost` reset to `0.0` when emission stops, mouth target age refresh at 10/10 full mouth, and cross-platform `open_folder`. |
| **SPEC-028** | Vanilla bugs | `0cef678` | Simulation vanilla bugfixes (D30): `Phero3Heading` now evolvable in `Brain::add_synapse` (fixed off-by-one) and `FovSensor` now returns the *closest* bibite's color instead of the last seen. |
| **SPEC-029** | Perf audit | `e0b3c60` | Measured `Pherosense` cadence (`PhaseTimings` D1): confirmed already skipped on unused/non-pre-brain ticks (`world/fov.rs`); closed with no code changes to avoid introducing drift for negligible gain. |
| **SPEC-030** | User report | `91137c0` | `scene_to_json` excludes corpses from `scene.nBibites` (alive bibites + eggs only, matching `SaveSystem.cs:253`) and resolves `assets/game/` paths independently of CWD so launching `target/release/rustibites-view.exe` directly works properly. |
| **D31** | Vanilla bug | `df95c32` | Fixed vanilla `NEATBrain.MutateNeurons` (`NEATBrain.cs:664`) subtraction bug (`u -= s.neuron_add_chance()` instead of subtracting `neuron_remove_chance` twice) with synthetic rate test `mutate_neurons_subtracts_add_chance_before_removal_check`. |
| **SPEC-033** | Docs cleanup | `bb74c7c` | Removed legacy `docs/spec/` (5 files), archived 6 superseded reports in `docs/archive/`, modernized `README.md` and `docs/README.md`, updated all living doc links, and cleaned stale `docs/spec/` comments in `crates/` and `tools/`. |

### 3.2 Viewer, Rendering & UI (`bibites-view`)

| Spec | Board Item | Merge / Commit | Summary of Changes vs. Upstream |
|---|---|---|---|
| **SPEC-006** | UI-P0-1 | `629b8d1` | Native layout reflow for World Settings and Scenario Editor (`ui_layout::PathRects`), verified against real game rects at 2560×1080 and 1920×1200. |
| **SPEC-007** | UI-P0-2 | `ad24bfd` | Persisted *Show Targets*, *Show Selected Bibite Field Of View*, and *Show Status Bars* toggles in `VisibilityPanel` + visibility regression tests. |
| **SPEC-008** | UI-P0-3 | `73ca0cb` | Audited live inspector bindings (Stats, Biology, Brain, Egg) and added 6 synthetic live-binding tests with clean selection switching. |
| **SPEC-009** | UI-P0-4 | `338e82d` | Black-box input regression tests for the Brain Editor and Lineage Tree/Grid (`route_ui_frame` + `handle_input`). |
| **SPEC-012** | UI-P1-1 | `174d386` | Proper slider handle capture (`slider_grab_at` / `slider_follow`): clicking the handle no longer jumps, dragging tracks Δx across all panels. |
| **SPEC-013** | UI-P1-2 | `f45925b` | Implemented *Grid Options* (6 settings) and *Texture Options* (1 setting) sub-panels with Reset/Close, button hover tint (`245/255`), and tower/Color Selector tooltips. |
| **SPEC-014** | UI-P1-3 | `d794757` | Sprite generator save path & `ImageRatio`, zero-tolerance golden test for experimental background parallax (`bg_pixel`, D27), and DXBC-ported `synapse_pixel` (D28). |
| **SPEC-015** | New bug | `52ddc72` | Full tooltip coverage in Scenario Editor and fixed `UICanvas/MainUI/...` paths for *Retry Challenge* and *Continue as a Simulation*. |
| **SPEC-016** | New bug | `97ad463` | Fixed blank scenario preview when saving from a running world (fetches world from simulation thread before capturing) and wired `ResetToPreview`. |
| **SPEC-017** | UI-P1-3 | `81e67d4` | Audited lineage tree zoomed-out grid alignment: no 0.5 px offset confirmed; added synthetic formula test. |
| **SPEC-018** | Tester report | `c906b3d` | Restored the always-visible center divider mark (`FlowPart::Divider`) on the Biology panel's *Flow* bar. |
| **SPEC-019** | Tester report | `780501f` | Verified disabled synapse rendering in the brain diagram matches `UISynaps.GetColorGradiant` (closed with no code changes). |
| **SPEC-021** | New bug | `1f4d3e8` | Fixed Red Death halo GLSL shader compilation error (`pub(super)` accidentally inside GLSL `const vec4 sN` declarations). |
| **SPEC-024** | New bug | `2904fe1` | Clamped GPU draw batches in `render/gpu.rs` to `832` quads (`3,328` vertices / `4,992` indices), strictly below `macroquad::Conf::default()` limits. |
| **SPEC-031** | User report | `c35c0a6` | Polished *Save Scenario* dialog: enabled word-wrap on description field, hid `ResetToPreview` when refresh is unavailable (with fixed rect bounds when active), and aligned preview pixel rect to the frame at any `UIScale`. |
| **SPEC-032** | UI parity | `01c3be7` | Full *UI Preferences* & *Background* parity: interactive `SettingsColorPicker` modal (2D SV square, Hue bar, conditional Alpha bar, editable Hex, `Submit`/`Enter`, `Cancel`/`Escape`, removing `MenuCommand::Unavailable(4)`), fixed `ColorDisplay` swatch tint & `HSV.V > 0.5` hex contrast, `#RRGGBBAA` vs `#RRGGBB` by `allow_alpha`, full RGBA `Fertility Color` alpha propagation to zone rendering, base-10 log sliders for `GridStep1`/`GridStep2`, and live `VisibilityPanel` ↔ `UserSettings` sync. |

---

## 4. Determinism & Verification Status

- **Bit-exact Faithful determinism:** Locked golden `u64` state fingerprint (`13596153303087941477` in `crates/bibites-core/tests/synthetic_determinism.rs`), 1-thread vs. 4-thread bit-exactness, and 3×40-tick checkpoint/resume bit-exactness.
- **Automated quality gate:** `powershell -ExecutionPolicy Bypass -File scripts\check.ps1` runs `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test --locked` without requiring private `testdata/`.
- **Performance check (`SPEC-029` D1):** Verified that `Pherosense` is already skipped when unused or on non-pre-brain ticks (`world/fov.rs`, `phero_query_due` from `11b4d5e`), with all of `sensing` taking only `5.3%` (`0.282 ms/tick`) on a 2,000-bibite benchmark (`188 ticks/s`, `6.3x` realtime on 16 threads).

---

## 5. Remaining Documented Residuals

All numbered specs (`SPEC-001`–`SPEC-022` and `SPEC-024`–`SPEC-033`) are **closed** and merged into `develop`. Only low-priority P1 residuals remain tracked in [`docs/PARITY_REMAINING.md`](PARITY_REMAINING.md):

- **`CORE-P1-3`:** Minor Unity execution-order nuances not verifiable without additional prefab/capture data (D29).
- **`UI-P1-3`:** Estimated experimental background camera globals (D27).
- **`UI-P1-4`:** Unreproduced tester reports awaiting diagnostic logs (`RUSTIBITES_INPUT_LOG=1` / `Make-Bug-Report.bat`).
- **`UI-P1-5`:** Steam Workshop screens (out of scope).
