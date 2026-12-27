# RUSTibites

![RUSTibites icon](assets/icon/rustibites_256.png)

An open-source, **bit-exact deterministic**, high-speed reimplementation of
[The Bibites](https://thebibites.com/) `0.6.3.1` — the artificial-life evolution
simulator — written in Rust.

RUSTibites reimplements the simulation (NEAT brains, genes, bodies, organs,
ecology, evolution, saves/scenarios) and includes an optional 2D viewer
(`bibites-view`). In default **Faithful** mode, simulation is bit-exact across
single-threaded, multi-threaded, and checkpoint/resume runs.

## Current Status

- **Version `0.3.0` (2026-12-19):** `SPEC-001`–`SPEC-052` closed. Only two
  performance gains are measured (`SPEC-047`, `SPEC-049`); the rest of the
  recent specs are fixes not measured in a real game or instruments (see
  [docs/CHANGELOG.md](docs/CHANGELOG.md)).
- **Parity (`SPEC-001`–`SPEC-032`):** all P0 core, format, and viewer/UI parity
  gaps are closed against *The Bibites* `0.6.3.1` (see
  [docs/PARITY_REMAINING.md](docs/PARITY_REMAINING.md) and
  [docs/CHANGELOG.md](docs/CHANGELOG.md)).
- **Determinism:** locked golden `u64` state fingerprint, bit-exact serial vs.
  multi-threaded execution, and bit-exact `.bb8state` checkpoint/resume verified
  in CI without external game files.
- **Change audit vs. upstream:** see
  [docs/AUDIT_VS_UPSTREAM.md](docs/AUDIT_VS_UPSTREAM.md) for a full crate-by-crate
  summary of changes since the public snapshot.
- **Out of scope:** Steam integration (achievements/Workshop online/leaderboards),
  audio/UI sounds, and online services.

## Quick Start

Build and run the quality gate (see [docs/INSTALL.md](docs/INSTALL.md) for
Windows GNU toolchain requirements and [docs/USER_GUIDE.md](docs/USER_GUIDE.md)
for the full CLI guide):

```powershell
# Format, clippy (-D warnings), and synthetic test suite (no testdata/ needed)
powershell -ExecutionPolicy Bypass -File scripts\check.ps1

# Build headless CLI
cargo build --release -p bibites-cli
target\release\rustibites.exe help

# Synthetic benchmark (works without testdata/)
cargo run --profile perf -p bibites-cli -- bench --bibites 2000 --ticks 300 --seed 12345 --json
```

With local game data in `testdata/` (gitignored):

```powershell
target\release\rustibites.exe info testdata\real\Default.zip
target\release\rustibites.exe check testdata\real\Default.zip
target\release\rustibites.exe run testdata\real\Default.zip --ticks 600 --seed 12345 --stats json --save target\my_run.zip
```

## 2D Viewer (`bibites-view`)

`crates/bibites-view` provides a windowed 2D viewer and deterministic headless
screenshot renderer (`--screenshot`), with the main menu, scenario/gene/brain
editors, live inspector (Stats/Genes/Biology/Brain), lineage tree/grid,
settings/color picker, and world tools:

Play and measure only with an optimised build (`--release`, or `--profile perf`): a `debug` viewer is several times slower
and prints a warning on start. The standard run (profile, threads, tick mode, `Minimum FPS`, frame log) is in
[`docs/PROFILING.md`](docs/PROFILING.md#standard-run-spec-042-the-one-recipe-to-play-and-to-measure).

```powershell
# Open title/main menu (release, all cores; the one normal way to play)
powershell -ExecutionPolicy Bypass -File scripts\play.ps1

# Load a save or scenario directly (-Log, -Perf, -FastMath, -DryRun also available)
powershell -ExecutionPolicy Bypass -File scripts\play.ps1 -Save testdata\real\Default.zip

# Debug build, only for debugging (its tps do not count)
powershell -ExecutionPolicy Bypass -File scripts\debug.ps1

# Deterministic headless screenshot (no GPU/display required)
cargo run --release -p bibites-view -- --screenshot target\viewer.png --frames 90
```

Controls, CLI flags, and troubleshooting: [docs/VIEWER.md](docs/VIEWER.md).

## Visual Parity & Game Assets

**No picture, sprite, texture, font, or sound from The Bibites is included in
this repository.** To use game-faithful sprites, extract them locally from your
own copy of the game with `tools/release/extract_art.py` (output goes to
`assets/game/`, gitignored). Without extracted art, the viewer falls back to its
built-in procedural renderer. See [docs/ASSETS.md](docs/ASSETS.md).

**Licensing of extracted metadata.** The RUSTibites *code* is dual-licensed
MIT/Apache-2.0. The repository holds metadata extracted from the game (layouts,
sprite rectangles, material values, parameter tables, UI text under
`assets/game/*.json`, `*.gz`, `*.csv`, and `tools/ui/`); that metadata remains
the property of The Bibites' original creator and is not covered by those
licenses. See `assets/game/README.md` and `assets/game/LICENSE-ASSETS.txt`.

## Workspace Layout

```text
Cargo.toml                  Workspace manifest (7 crates)
crates/bibites-core/        Pure simulation core (body/, world/, physics/, brain/, organs, senses)
crates/bibites-io/          .bb8 / .bb8template / .bb8settings / .zip / .bb8state I/O & migrations
crates/bibites-cli/         Headless runner, capture tool, and benchmark harness
crates/bibites-view/        2D viewer, native UI runtime, editors, and headless screenshotter
crates/bibites-brainsort/   Brain topology sorting helper
crates/bibites-prefetch/    Optional cache prefetch & SSE2 broadphase helpers
crates/bibites-sysprobe/    Read-only OS probes (CPU, P/E core class) for the viewer's frame log
docs/                       Active documentation (see docs/README.md)
scripts/check.ps1           Unified fmt + clippy + test gate
Here/                       Local read-only decompiled 0.6.3.1 C# reference (gitignored)
```

## Documentation

Full index: [docs/README.md](docs/README.md). Key entry points:

- [User Guide](docs/USER_GUIDE.md) — CLI workflows, saving, templates, settings, and determinism.
- [Install Guide](docs/INSTALL.md) — building from source and Windows linker setup.
- [Viewer Guide](docs/VIEWER.md) — controls, runtime UI, and headless screenshots.
- [Architecture](docs/ARCHITECTURE.md) — 7-crate workspace graph, SoA layout, determinism, and performance.
- [Interfaces](docs/INTERFACES.md) — cross-module contracts.
- [API Tour](docs/API.md) — Rust library usage for `bibites-core` and `bibites-io`.
- [Parity Board](docs/PARITY_REMAINING.md) & [Deviations](docs/DEVIATIONS.md) — residual gaps and intentional divergences.
- [Specs Index](docs/specs/README.md) & [Changelog](docs/CHANGELOG.md) — spec-driven workflow and milestone history.
- [Audit vs. Upstream](docs/AUDIT_VS_UPSTREAM.md) — consolidated summary of changes vs. `stormehardy/RUSTibites`.

## Legal

- No pictures, sprites, sounds, fonts, or game code from The Bibites are
  included or redistributed (only the extracted metadata described above). This
  repository is an independent reimplementation written in Rust.
- Importing data from The Bibites requires a legally obtained copy of the game.
- The Bibites is the work of its authors; this project is not affiliated with or
  endorsed by them.
- **Project icon:** `assets/icon/` is the project's icon (hand-edited by the
  project owner, based on The Bibites' icon with a red pellet reading "RUST")
  and is not covered by the MIT/Apache-2.0 license below.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or
  <http://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
