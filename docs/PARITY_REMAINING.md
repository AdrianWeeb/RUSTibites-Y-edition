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

---

## 2. P0 — Viewer & UI

| ID | Gap / Description | C# Reference (`Here/UIScripts*`) | Rust File(s) | Verification Criteria & Regression Test |
|---|---|---|---|---|

---

## 3. P1 — Secondary Parity, Visual Polish & Unreproduced Reports

| ID | Gap / Description | C# Reference (`Here/`) | Rust File(s) | Verification Criteria & Regression Test |
|---|---|---|---|---|
| **CORE-P1-3** | **Residual of SPEC-010 (accepted or unverified):** the exact Unity `FixedUpdate` order between a biter and its victim (Rust resolves bites after every turn, death at once); death eggs of a bitten victim laid on its next turn (same tick; only the RNG order differs) and, **fixed in SPEC-022 stage 2b**, the eggs of a body that bursts at once (corpses off, or swallowed) are laid inside `die_now` like the game's `OnDeathStatusChange`; `ColorKiller` skipping corpses is **fixed in SPEC-022** (the game keeps their colliders and `GetBodyColor` reads only the genes), `RadTower` skipping corpses is **fixed in SPEC-022** too (`RadioArea.cs` doses every collider in its circle); `ColorKiller` counts one candidate per bibite, the game one per collider (random rolls, 128 cap); the newborn *underfed* branch is unreachable in both (formula identical, tested). | `BibiteBody.cs`, `ColorKiller.cs`, `RadioArea.cs` | `crates/bibites-core/src/{body/tick.rs,world/step.rs}` | A spec of its own only if a capture shows a gap. |
| **UI-P1-3** (SPEC-014 y SPEC-017 cerradas; el 0,5 px del linaje no se confirma con la captura, ver SPEC-017) | **Visual shader polish:** Lineage tree zoomed-out fit 0.5 px offset, cause not identified (needs a game capture; the formula has no offset). Experimental background camera globals stay estimated (D27); synapse shader ported but not yet wired to the brain editor (D28). | Shaders (DXBC desensamblado con `tools/unity/shader_asm.py`), `LineageTreePanel.cs`, `SpriteGenerator.cs` | `crates/bibites-view/src/render/`, `crates/bibites-view/src/lineage/tree.rs` | Visual reference comparison against game screenshots (`tools/assets/`) and headless golden PNG checks in `crates/bibites-view/src/host/tests.rs`. |
| **UI-P1-4** | **Unreproduced tester reports (awaiting repro data):** Fullscreen 2560×1440 title button clicks (`RUSTIBITES_INPUT_LOG=1`), heavy disk reads during sim, species window missing in Print Screen, GTX 1050 Ti `0xC0000005` startup crash (`Make-Bug-Report.bat`). | N/A (host/driver/windowing) | `crates/bibites-view/src/host/window.rs`, `crates/bibites-view/src/app/` | Reproduce with diagnostic logs first, then add targeted regression test before closing. |
| **UI-P1-5** | **Workshop screens without a Rust view:** 28 tooltip routes (`WorkshopItemsPanel`) have no screen emitting them; the Steam Workshop is out of scope, only captures exist. | `UIScripts/WorkshopItemsPanel*` | `crates/bibites-view/src/ui/menu/` (no `MenuView` yet) | A spec of its own if the screen is ever ported; the inventory test in `ui_runtime/tests.rs` lists the routes. |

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
  - [`crates/bibites-core/tests/synthetic_determinism.rs`](../crates/bibites-core/tests/synthetic_determinism.rs) — locked golden `u64` fingerprint (`13596153303087941477`), 1-thread vs 4-thread bit-exactness, and 3×40 `SimSnapshot` checkpoint/resume.
- **Local parity gate (requires `testdata/`):**
  - Run `powershell -ExecutionPolicy Bypass -File scripts\check.ps1 -WithParity`.
