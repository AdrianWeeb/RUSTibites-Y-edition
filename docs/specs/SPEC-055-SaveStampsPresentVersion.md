# SPEC-055 — SaveStampsPresentVersion

- **Status:** cerrada (approved by the user on 2026-12-20)
- **Branch:** `fix/spec-055-save-stamps-present-version`
- **Item:** — (found on 2026-12-20 while measuring long-run TPS for SPEC-053; independent of it)

## 1. Goal and scope

A save written by `bibites_io::save_world_contents` must carry the present game version (`version::PRESENT`, `"0.6.3.1"`), because the brains it writes are always in the present layout (33 inputs).

### Root cause

`save_world_contents` → `save_bundle_from_contents` → `scene_to_json` writes `contents.scene.version` as is. A world that came from an older file or from a scenario (observed: `"0.6"` from the Default scenario) keeps that string while its brains are already current. On reload without the `.bb8state` sidecar, `migrate_brain` (`crates/bibites-io/src/lib.rs`, via `migrate.rs`) sees the old version and migrates the brains a second time: the outputs shift by one node (Accelerate reads 0, its value lands in Rotate). The bibites spin in place and starve.

`rustibites run <save>.zip --save out.zip` (`crates/bibites-cli/src/engine.rs`, `run`) is the writer that hits it. The viewer is safe because `crates/bibites-view/src/app/importer.rs` sets `contents.scene.version = PRESENT` by hand before saving; saves made by the game window carry 0.6.3.1.

### Other writers (audit)

All callers of `save_bundle_from_contents` / `save_world_contents`: `bibites-cli` `run --save` (defective), `examples/make_body_fixtures.rs` (inherits the version of fixtures it builds), `bibites-io` `storage.rs` (the in-app save manager, also unprotected), tests, and `compat_fixtures.rs` (builds bundles directly). All of them write current-layout brains, so none has a legitimate reason to keep an older version.

**Out of scope:** `write_save_bundle` called with a bundle that was loaded and is rewritten untouched (it keeps its raw brains and version, correct as is); scenario writers; the `.bb8state` sidecar.

## 2. Contracts

- **D1:** the fix goes in the shared function (`save_bundle_from_contents`, so `save_world_contents` and the save manager are covered), not in the CLI: `scene_to_json` and the bundle's parsed `version` use `version::PRESENT`, with or without a `base` scene (the contents' brains are current in both cases). One place, no writer can forget it. The manual line in `importer.rs` becomes redundant and is removed.
- **D2:** `WorldContents.scene.version` stays a plain string and is not mutated by saving; only the written JSON changes.
- Saves already written with the wrong version are not repaired by the loader (it cannot tell a migrated brain from an old one); re-save from a run with the fix.

## 3. Pruebas

- `bibites-io` test, synthetic, no `testdata/`: build a world with a current-layout brain, set `contents.scene.version = "0.6"`, `save_world_contents`, reload with `load_world_contents` (no sidecar); nodes and synapses of every bibite must be identical to the originals, and the written `scene.bb8scene` must read `"0.6.3.1"`. Written first; it must fail before the fix.
- Existing suites unchanged (bit-exact fingerprint unaffected: no simulation code touched).

## 4. Etapas

| Stage | Description | Commit |
|---|---|---|
| 1 | Failing test, then the fix in `save_bundle_from_contents`; drop the redundant line in `importer.rs` | `22b07b3` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/CHANGELOG.md` updated
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

Stage 1: `22b07b3`. `check.ps1` exit 0. No simulation code touched.
