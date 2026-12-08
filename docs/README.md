# RUSTibites Documentation Index

Single live index for active project documentation. Historical audits, superseded reports, and older benchmark/compatibility snapshots live under [`archive/`](archive/).

## Getting Started & Usage

| Document | Purpose |
|---|---|
| [`USER_GUIDE.md`](USER_GUIDE.md) | End-user guide: running simulations, saving, templates, scenarios, and CLI usage. |
| [`INSTALL.md`](INSTALL.md) | Building from source, portable releases, and Windows toolchain requirements for `bibites-view`. |
| [`VIEWER.md`](VIEWER.md) | 2D viewer controls, headless screenshots, runtime UI, and troubleshooting. |
| [`API.md`](API.md) | Rust library API tour across `bibites-core` and `bibites-io`. |

## Architecture & Design

| Document | Purpose |
|---|---|
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | Engineering contract: 6-crate workspace graph, module ownership, SoA layout, determinism, and performance baseline. |
| [`INTERFACES.md`](INTERFACES.md) | Cross-module contracts (genome, senses, body/world bridge, settings). |
| [`design/`](design/) | Focused design notes (`CHECKPOINT_STATE.md`, `FEEDING_METRICS.md`, `SOA_STORE.md`, `UI_ASSET_MAP.md`, `UI_LAYOUT.md`, `UI_PARITY.md`, `ZONE_COLOUR.md`). |

## Parity, Specs & History

| Document | Purpose |
|---|---|
| [`specs/README.md`](specs/README.md) | Active spec-driven workflow (`SPEC-001`–`SPEC-033`), status index, and current focus. |
| [`PARITY_REMAINING.md`](PARITY_REMAINING.md) | Consolidated parity tracking board and remaining low-priority residuals. |
| [`DEVIATIONS.md`](DEVIATIONS.md) | Accepted divergences (e.g., custom 2D solver vs. Box2D) and reproduced game quirks. |
| [`PARITY.md`](PARITY.md) | Ground-truth capture protocol, schema, and comparison profiles against the installed game. |
| [`CHANGELOG.md`](CHANGELOG.md) | Milestone history with closed specs and commit hashes. |
| [`AUDIT_VS_UPSTREAM.md`](AUDIT_VS_UPSTREAM.md) | Consolidated audit of changes relative to the upstream `stormehardy/RUSTibites` snapshot. |

## Assets, Rendering & Performance

| Document | Purpose |
|---|---|
| [`ASSETS.md`](ASSETS.md) | Game asset extraction policy and sprite manifest rules. |
| [`UI_RUNTIME_NATIVE.md`](UI_RUNTIME_NATIVE.md) | Native runtime UI layout and rendering architecture. |
| [`TMP_FONTS.md`](TMP_FONTS.md) | TextMeshPro SDF font pipeline notes. |
| [`PROFILING.md`](PROFILING.md) | CPU profiling workflow and `PhaseTimings` analysis. |

## CI & Testing Policy

| Document | Purpose |
|---|---|
| [`CI.md`](CI.md) | GitHub Actions workflows and how to reproduce checks locally (`scripts/check.ps1`). |
| [`TESTING_POLICY.md`](TESTING_POLICY.md) | Canonical test scenarios and skip-if-absent policy for local `testdata/`. |
| [`HEADLESS_POLICY.md`](HEADLESS_POLICY.md) | Headless engine boundaries and viewer isolation rules. |

## Archive

Superseded historical reports (including round-2 parity captures, early source/UI parity audits, historical benchmark/compatibility/save-coverage snapshots, and milestone checklists) are preserved in [`archive/`](archive/) for reference.
