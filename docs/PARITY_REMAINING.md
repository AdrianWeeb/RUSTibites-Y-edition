# RUSTibites — Consolidated Parity Board (`PARITY_REMAINING`)

Single prioritized tracking board for remaining simulation, format, and viewer/UI parity gaps against *The Bibites* `0.6.3.1`.

- **Historical chronological log:** [`archive/PARITY_REMAINING_LOG.md`](archive/PARITY_REMAINING_LOG.md)
- **Original source audits:** [`archive/PARITY_AUDIT_SOURCE.md`](archive/PARITY_AUDIT_SOURCE.md), [`archive/PARITY_AUDIT_UI.md`](archive/PARITY_AUDIT_UI.md)
- **Intentional divergences:** [`DEVIATIONS.md`](DEVIATIONS.md)

> [!NOTE]
> Closed since the last revision (2026-12-17): corpses no longer keep a mouth sensor, as in the game (`SPEC-041` etapa 6, `79989ac`: the death paths turn the mouth off; this changed the state fingerprint). The rest of `SPEC-041` and all of `SPEC-043` change no simulation result.

> [!NOTE]
> `SPEC-078` (closed 2026-12-27) closes a gap that was not on this board: the rigid body of an egg (`rb2d`) is written to the saves and read back, as in `SaveSystem.SerializeEgg` and `LoadEgg`. Three differences found nearby are listed in section 6 of the spec, without a fix yet.

> [!NOTE]
> `SPEC-077` (closed 2026-12-28) changes no parity item and no `state_fingerprint`.

> [!NOTE]
> `SPEC-053` (closed 2026-12-21) changes no parity item and no `state_fingerprint`.

> Version `0.3.0` (2026-12-19): `SPEC-044` to `SPEC-052` change no parity item and no `state_fingerprint` (`10830611088511835643` in `bench` `rich` 2000 bibites + 10000 pellets, 300 ticks). The board below is unchanged.

> [!NOTE]
> Specs closed 2026-12-17 without parity impact: `SPEC-040` (UI editor audit; stage 5 not run, no confirmed findings), `SPEC-042` (tps consistency; stage 4b: island scheduling and `pool tuner`, bit-identical, `5a644a0`) and `SPEC-043` (folder menus, scale 0.5). None changes `state_fingerprint`. Only `SPEC-041` stage 6 (`79989ac`) did. Open items stay as listed below (UI-P1-4 awaits repro data; the Brain tab of the Bibite Editor does not grow with a taller canvas, see `SPEC-043`).

> [!NOTE]
> Each item below is tracked as an individual PR/issue against this board. No item may be closed without a deterministic regression test (synthetic CI test where possible, or local `-WithParity` verification when real game captures are required).

---

## 1. P0 — Core Simulation & Formats

| ID | Gap / Description | C# Reference (`Here/`) | Rust File(s) | Verification Criteria & Regression Test |
|---|---|---|---|---|

---

## 2. P0 — Viewer & UI

| ID | Gap / Description | C# Reference (`Here/UIScripts*`) | Rust File(s) | Verification Criteria & Regression Test |
|---|---|---|---|---|

---

## 3. P1 — Secondary Parity, Visual Polish & Unreproduced Reports

| ID | Gap / Description | C# Reference (`Here/`) | Rust File(s) | Verification Criteria & Regression Test |
|---|---|---|---|---|
| **CORE-P1-3** (SPEC-022) | **Residual of SPEC-010, after SPEC-022:** fixed there from `Here/`: `ColorKiller` and `RadTower` now treat corpses like the game (candidates and doses while corpses are on) and a body that bursts at once (corpses off, or swallowed) lays its completed eggs inside `die_now`. Accepted, not checkable from `Here/`: the exact Unity `FixedUpdate` order between a biter and its victim (Rust resolves bites after every turn, death at once); death eggs of a body that stays a corpse are laid on its first turn, the same tick (only the RNG order differs); `ColorKiller` counts one candidate per bibite, the game one per collider (D29: the colliders are in the prefab); the newborn *underfed* branch is unreachable in both (formula identical, tested). | `BibiteBody.cs`, `ColorKiller.cs`, `RadioArea.cs`, `BibiteEggLayingOrgan.cs` | `crates/bibites-core/src/{body/physics_bridge.rs,body/tick.rs,world/step.rs}` | A spec of its own only if a capture shows a gap. |
| **UI-P1-3** (SPEC-014, SPEC-017 y SPEC-022 cerradas) | **Visual shader polish:** the lineage tree zoomed-out fit 0.5 px offset is not confirmed (SPEC-017: the formula has no offset; a game capture with the zoom noted would reopen it). The experimental background and the Red Death bloom run the game's programs with the values in the shaders' own order, in the window too (SPEC-068); only the clock of the drift differs (D27). The synapse shader (D28) is closed: the strips' CPU raster is checked against the decoded program at every texel. | Shaders (DXBC desensamblado con `tools/unity/shader_asm.py`), `LineageTreePanel.cs`, `UISynaps.cs` | `crates/bibites-view/src/render/`, `crates/bibites-view/src/lineage/tree.rs`, `crates/bibites-view/src/panels/species_panel/brain.rs` | Visual reference comparison against game screenshots (`tools/assets/`) and headless golden PNG checks in `crates/bibites-view/src/host/tests.rs`. |
| **UI-P1-4** | **Unreproduced tester reports (awaiting repro data):** Fullscreen 2560×1440 title button clicks (`RUSTIBITES_INPUT_LOG=1`), heavy disk reads during sim, species window missing in Print Screen, GTX 1050 Ti `0xC0000005` startup crash (`Make-Bug-Report.bat`). | N/A (host/driver/windowing) | `crates/bibites-view/src/host/window.rs`, `crates/bibites-view/src/app/` | Reproduce with diagnostic logs first, then add targeted regression test before closing. Tooling exists (`RUSTIBITES_INPUT_LOG=1`, `tools/release/alpha/Make-Bug-Report.bat`); SPEC-022 found no logs to work from. |
| **UI-P1-5** | **Workshop screens without a Rust view:** 28 tooltip routes (`WorkshopItemsPanel`) have no screen emitting them; the Steam Workshop is out of scope, only captures exist. | `UIScripts/WorkshopItemsPanel*` | `crates/bibites-view/src/ui/menu/` (no `MenuView` yet) | A spec of its own if the screen is ever ported; the inventory test in `ui_runtime/tests.rs` lists the routes. |

---

## 4. Deliberate Divergences (Not Parity Bugs)

See [`DEVIATIONS.md`](DEVIATIONS.md) for full rationale:
- **Custom 2D physics solver vs Box2D:** Exact contact-level trajectories are intentionally not a bit-for-bit parity target; statistical/behavioral invariants are.
- **Starvation death timing (1-tick deferral):** Starvation deaths resolve at the start of the next tick rather than mid-organ update (~20–33 ms difference); kept to preserve bit-exact capture baselines unless an ecology test shows impact.
- **Collision contacts inside rigid grab groups:** Kept excluded from the solver to prevent velocity wind-up explosions seen in dense piles (re-confirmed in SPEC-026 D2: even with the `f64` weld matrix from SPEC-025, an overlapping rigid weld `|anchor| < r_a + r_b` and a solid non-penetration contact are mathematically infeasible in Gauss-Seidel and wind up warm-started impulses unconditionally).

---

## 5. Automated CI & Local Parity Coverage

- **CI (no `testdata/` required — runs on `windows-latest` and `ubuntu-latest`):**
  - [`crates/bibites-io/tests/synthetic_ci.rs`](../crates/bibites-io/tests/synthetic_ci.rs) — `.bb8`/`.bb8template`/`.bb8settings`/`.zip` migrations, negative health, eggs, animated zones, and 3×20 disk `.zip` + `.bb8state` v2 multi-chunk checkpoint/resume.
  - [`crates/bibites-io/tests/checkpoint_state.rs`](../crates/bibites-io/tests/checkpoint_state.rs) — `.bb8state` v1/v2 sidecar round-trip, corruption, and seed/base/settings rejection using `save_min.zip` fallback.
  - [`crates/bibites-io/tests/nan_positions.rs`](../crates/bibites-io/tests/nan_positions.rs) — `NaN`/`null` position and `d2Size` filtering.
  - [`crates/bibites-core/tests/synthetic_determinism.rs`](../crates/bibites-core/tests/synthetic_determinism.rs) — locked golden `u64` fingerprint (`13596153303087941477`), 1-thread vs 4-thread bit-exactness, and 3×40 `SimSnapshot` checkpoint/resume.
- **Local parity gate (requires `testdata/`):**
  - Run `powershell -ExecutionPolicy Bypass -File scripts\check.ps1 -WithParity`.
