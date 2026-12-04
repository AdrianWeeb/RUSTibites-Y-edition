# RUSTibites — Consolidated Parity Board (`PARITY_REMAINING`)

Single prioritized tracking board for remaining simulation, format, and viewer/UI parity gaps against *The Bibites* `0.6.3.1`.

- **Historical chronological log:** [`archive/PARITY_REMAINING_LOG.md`](archive/PARITY_REMAINING_LOG.md)
- **Original source audits:** [`PARITY_AUDIT_SOURCE.md`](PARITY_AUDIT_SOURCE.md), [`PARITY_AUDIT_UI.md`](PARITY_AUDIT_UI.md)
- **Intentional divergences:** [`DEVIATIONS.md`](DEVIATIONS.md)

> [!NOTE]
> Each item below is tracked as an individual PR/issue against this board. No item may be closed without a deterministic regression test (synthetic CI test where possible, or local `-WithParity` verification when real game captures are required).

---

## 1. P0 — Core Simulation & Formats

| ID | Gap / Description | C# Reference (`Here/`) | Rust File(s) | Verification Criteria & Regression Test |
|---|---|---|---|---|
| **CORE-P0-1** | **Early contact impulse response (first 5 ticks):** Contact response in dense pellet piles is slightly weaker than Box2D in the first 5 ticks after initial contact; also residual throw/jam behavior in dense pellet jams. | `BibitePart.cs`, Box2D solver config | `crates/bibites-core/src/physics/{narrowphase,solver}.rs` | Contact pile fixture matches velocity/displacement within ±10% over ticks 1–5; no extreme throw spikes in `crates/bibites-core/tests/synthetic_determinism.rs` + `tools/parity/compare.py`. |
| **CORE-P0-2** | **Bibite-to-bibite grab joints:** Holding a pellet is at parity, but a bibite grabbing another bibite does not yet match full Box2D weld/break dynamics. | `BibiteMouth.cs`, `GrabJoint` | `crates/bibites-core/src/body/mouth.rs`, `crates/bibites-core/src/physics/solver.rs` | Unit + integration test verifying grab attach, carry velocity, `breakForce` release, and recoil without NaN velocities in `crates/bibites-core/src/body/tests.rs`. |
| **CORE-P0-3** | **Slow-motion sub-stepping (`< 1x`):** The game runs `1/speed` physics sub-steps per tick at slow motion (`0.5x`, `0.25x`); the engine only reproduces fixed step counts via `RUSTIBITES_PHYS` and does not scale dynamically with speed. | `TimeController.cs`, `FixedUpdate` | `crates/bibites-core/src/world/step.rs`, `crates/bibites-core/src/physics/mod.rs` | Deterministic test confirming sub-step count scales with slow-motion factor while preserving `1x` bit-exact golden fingerprint in `crates/bibites-core/tests/synthetic_determinism.rs`. |
| **CORE-P0-4** | **Sense input last-digit precision:** ~70% of FOV inputs match bit-for-bit against live game captures (~85% allowing save rotation rounding); ~1 in 8 ticks has an unexplained ULP/last-digit closeness difference; energy/fullness/speed/angVel inputs need live capture verification. | `FieldOfView.cs`, `NEATBrain.cs` | `crates/bibites-core/src/senses.rs`, `crates/bibites-core/src/world/fov.rs` | `crates/bibites-cli/examples/sense_vs_game.rs` achieves ≥99% exact FOV closeness agreement on live game capture (`scripts/check.ps1 -WithParity`). |
| **CORE-P0-5** | **Save/load challenge parameters & `data.bin` regeneration:** Challenge-specific parameters and full `data.bin` history regeneration on export (currently pass-through) plus `0.4.x` save floor (game updates `0.4.x`, port floor is `0.5`). | `SaveSystem.cs`, `VersionTracker.cs`, `DataLogger.cs` | `crates/bibites-io/src/{bundle,migrate,version,world}.rs` | Synthetic migration & round-trip test in `crates/bibites-io/tests/synthetic_ci.rs` + `crates/bibites-io/tests/save_coverage.rs` passing without data loss. |

---

## 2. P0 — Viewer & UI

| ID | Gap / Description | C# Reference (`Here/UIScripts*`) | Rust File(s) | Verification Criteria & Regression Test |
|---|---|---|---|---|
| **UI-P0-1** | **Non-16:9 / UI-scale layout for in-world Settings & Scenario Editor:** In-world settings panel and scenario editor keep a fixed 1920×1080 composition instead of expanding vertically/reflowing in taller/wider windows or at UI scales > Normal. | `SettingsPanel.cs`, `ScenarioEditor.cs` | `crates/bibites-view/src/ui/ui_runtime/`, `crates/bibites-view/src/editors/scenario_editor.rs` | Headless UI layout tests at `1920x1080`, `2560x1080`, and `1920x1200` in `crates/bibites-view/src/ui/ui_runtime/tests.rs` verifying bounds and hit-targets stay inside viewport. |
| **UI-P0-2** | **Show Targets (*WeightDisplay*) overlay:** The View panel's *Show Targets* switch and user setting are not yet wired to render target-weight labels in the world. | `WeightDisplay.cs`, `ViewPanel.cs` | `crates/bibites-view/src/render/`, `crates/bibites-view/src/panels/hud.rs` | Unit + headless screenshot test in `crates/bibites-view/src/render/tests.rs` verifying target-weight labels appear when toggled ON and disappear when OFF. |
| **UI-P0-3** | **Native inspector live bindings (Brain graph values, Biology flows/sliders, Egg stats):** Header values are live, but several native inspector sub-elements still reflect static capture placeholders in the native runtime UI path. | `BiologyPanel.cs`, `BrainPanel.cs`, `EggStatsPanel.cs` | `crates/bibites-view/src/ui/ui_runtime/`, `crates/bibites-view/src/panels/biology.rs` | Unit test in `crates/bibites-view/src/ui/ui_runtime/tests.rs` asserting live state changes propagate to rendered text/sliders for selected bibite and egg. |
| **UI-P0-4** | **Real mouse/keyboard verification for Brain Editor & Lineage panels:** Brain editor editing flows and Lineage mesh pan-on-shape-click have unit coverage but lack end-to-end interactive pointer/keyboard regression checks. | `BrainEditor.cs`, `LineageWindow.cs`, `LineageMesh.cs` | `crates/bibites-view/src/editors/brain_editor.rs`, `crates/bibites-view/src/lineage/` | Interactive input-sequence integration test in `crates/bibites-view/tests/integration.rs` covering node add/connect/delete and lineage pan/zoom. |

---

## 3. P1 — Secondary Parity, Visual Polish & Unreproduced Reports

| ID | Gap / Description | C# Reference (`Here/`) | Rust File(s) | Verification Criteria & Regression Test |
|---|---|---|---|---|
| **CORE-P1-1** | **Uncompared world tools & edge systems:** Towers, colour killers, and Red Death have unit tests but no side-by-side game capture comparison; `ColorKiller` / `Pherosense` collider-vs-centre checks; bite-killed victims' `CorpseUpdate` order; ripped chunks not recycled by zones; newborn `underfed birth` branch; egg-spawn `Mutate(n)`. | `ColorKiller.cs`, `RedDeath.cs`, `BibiteBody.cs`, `Zone.cs` | `crates/bibites-core/src/{tools,zone}.rs`, `crates/bibites-core/src/body/` | Targeted unit tests in `crates/bibites-core/src/body/tests.rs` and `crates/bibites-core/src/world/tests.rs`, plus local capture check via `scripts/check.ps1 -WithParity`. |
| **CORE-P1-2** | **Pellet rotation toggle & spawn-row species lookup:** `UpdatePelletRotation` setting not wired; `SpeciesRegistry::find_species_from_template` exists and is tested, but spawn rows do not yet carry a species name to call it. | `MatterPellet.cs`, `SpeciesManager.cs` | `crates/bibites-core/src/{pellet,species}.rs`, `crates/bibites-core/src/world/spawner.rs` | Unit test in `crates/bibites-core/src/world/tests.rs` verifying rotation toggle and template species resolution on spawn. |
| **UI-P1-1** | **Remaining slider handle jump & window-exit capture:** Sliders in zones, materials, default bibites, towers, pellet placer, genes, and brain editor still jump to pointer on handle press; releasing a slider outside the window leaves it held (macroquad has no mouse capture). | `Slider` / Unity `EventSystem` | `crates/bibites-view/src/ui/widgets.rs`, `crates/bibites-view/src/editors/` | Unit test in `crates/bibites-view/src/app/tests.rs` verifying handle press without drag preserves slider value. |
| **UI-P1-2** | **Settings gear popups, hover tints, tooltips & Graphs legend popup:** Gears next to *Show Grid* and *Show Experimental Background* do nothing yet; hover tints on buttons; tooltips for placer/tower/Brain panels; compared dropdown overflow; Graphs legend popup. | `SettingsPanel.cs`, `GraphsPanel.cs`, `TooltipManager.cs` | `crates/bibites-view/src/panels/`, `crates/bibites-view/src/ui/tooltips.rs` | Headless UI tests in `crates/bibites-view/src/ui/ui_runtime/tests.rs` verifying popup open/close and tooltip text resolution. |
| **UI-P1-3** | **Visual shader polish:** Experimental background parallax camera globals are estimated; synapse shader animation, animated radio-zone shader, kill laser, and Red Death red pheromone particles; Lineage tree zoomed-out fit 0.5 px offset; `SpriteGeneratorSavePath` / Output Pixel Ratio settings for sprite export. | Shaders (un-decompiled DXBC), `LineageTreePanel.cs`, `SpriteExporter.cs` | `crates/bibites-view/src/render/`, `crates/bibites-view/src/lineage/tree.rs` | Visual reference comparison against game screenshots (`tools/assets/`) and headless golden PNG checks in `crates/bibites-view/src/host/tests.rs`. |
| **UI-P1-4** | **Unreproduced tester reports (awaiting repro data):** Fullscreen 2560×1440 title button clicks (`RUSTIBITES_INPUT_LOG=1`), heavy disk reads during sim, species window missing in Print Screen, GTX 1050 Ti `0xC0000005` startup crash (`Make-Bug-Report.bat`). | N/A (host/driver/windowing) | `crates/bibites-view/src/host/window.rs`, `crates/bibites-view/src/app/` | Reproduce with diagnostic logs first, then add targeted regression test before closing. |

---

## 4. Deliberate Divergences (Not Parity Bugs)

See [`DEVIATIONS.md`](DEVIATIONS.md) for full rationale:
- **Custom 2D physics solver vs Box2D:** Exact contact-level trajectories are intentionally not a bit-for-bit parity target; statistical/behavioral invariants are.
- **Starvation death timing (1-tick deferral):** Starvation deaths resolve at the start of the next tick rather than mid-organ update (~20–33 ms difference); kept to preserve bit-exact capture baselines unless an ecology test shows impact.
- **Collision contacts inside rigid grab groups:** Kept excluded from the solver to prevent velocity wind-up explosions seen in dense piles.

---

## 5. Automated CI & Local Parity Coverage

- **CI (no `testdata/` required — runs on `windows-latest` and `ubuntu-latest`):**
  - [`crates/bibites-io/tests/synthetic_ci.rs`](../crates/bibites-io/tests/synthetic_ci.rs) — `.bb8`/`.bb8template`/`.bb8settings`/`.zip` migrations, negative health, eggs, animated zones, and 3×20 disk `.zip` + `.bb8state` v2 multi-chunk checkpoint/resume.
  - [`crates/bibites-io/tests/checkpoint_state.rs`](../crates/bibites-io/tests/checkpoint_state.rs) — `.bb8state` v1/v2 sidecar round-trip, corruption, and seed/base/settings rejection using `save_min.zip` fallback.
  - [`crates/bibites-io/tests/nan_positions.rs`](../crates/bibites-io/tests/nan_positions.rs) — `NaN`/`null` position and `d2Size` filtering.
  - [`crates/bibites-core/tests/synthetic_determinism.rs`](../crates/bibites-core/tests/synthetic_determinism.rs) — locked golden `u64` fingerprint (`16669489463609345664`), 1-thread vs 4-thread bit-exactness, and 3×40 `SimSnapshot` checkpoint/resume.
- **Local parity gate (requires `testdata/`):**
  - Run `powershell -ExecutionPolicy Bypass -File scripts\check.ps1 -WithParity`.
