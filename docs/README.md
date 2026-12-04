# RUSTibites Documentation Index

This is the single live index for active project documentation. Historical audits, superseded round reports, and milestone snapshots are kept under [`archive/`](archive/).

## Getting Started & Usage

| Document | Purpose |
|---|---|
| [`USER_GUIDE.md`](USER_GUIDE.md) | End-user guide: running simulations, saving, templates, scenarios, and viewer basics. |
| [`INSTALL.md`](INSTALL.md) | Building from source, portable releases, and Windows linker requirements for `bibites-view`. |
| [`VIEWER.md`](VIEWER.md) | 2D viewer controls, headless screenshots, runtime UI, and troubleshooting. |
| [`API.md`](API.md) | Rust library API tour across `bibites-core` and `bibites-io`. |

## Architecture & Subsystem Specs

| Document | Purpose |
|---|---|
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | Engineering contract: 6-crate workspace graph, module ownership, SoA layout, determinism, and performance baseline. |
| [`INTERFACES.md`](INTERFACES.md) | Cross-module contracts (genome, senses, body/world bridge, settings). |
| [`spec/README.md`](spec/README.md) | Reverse-engineered subsystem specifications (`01-brain-genetics`, `02-body-organs-physics`, `03-world-ecology`, `04-formats-settings`). |
| [`design/`](design/) | Focused design notes (`CHECKPOINT_STATE.md`, `FEEDING_METRICS.md`, `SOA_STORE.md`, `UI_ASSET_MAP.md`, `UI_LAYOUT.md`, `UI_PARITY.md`, `ZONE_COLOUR.md`). |

## Formats, Compatibility & Parity

| Document | Purpose |
|---|---|
| [`COMPATIBILITY.md`](COMPATIBILITY.md) | Supported *The Bibites* versions and migration rules. |
| [`SAVE_COVERAGE.md`](SAVE_COVERAGE.md) | Section-by-section save/scenario round-trip fidelity matrix. |
| [`DEVIATIONS.md`](DEVIATIONS.md) | Accepted divergences (e.g., custom 2D solver vs Box2D) and reproduced game quirks. |
| [`PARITY.md`](PARITY.md) | Ground-truth capture protocol, schema, and comparison profiles. |
| [`PARITY_AUDIT_SOURCE.md`](PARITY_AUDIT_SOURCE.md) | Core/source parity audit against decompiled C# reference. |
| [`PARITY_AUDIT_UI.md`](PARITY_AUDIT_UI.md) | Viewer/UI parity audit against native game runtime. |
| [`PARITY_REMAINING.md`](PARITY_REMAINING.md) | Remaining parity gaps and tracking board. |

## Assets, Rendering & Performance

| Document | Purpose |
|---|---|
| [`ASSETS.md`](ASSETS.md) | Game asset extraction policy and sprite manifest rules. |
| [`ASSETS_UI.md`](ASSETS_UI.md) | UI sprite/atlas extraction notes. |
| [`UI_RUNTIME_NATIVE.md`](UI_RUNTIME_NATIVE.md) | Native runtime UI layout and rendering architecture. |
| [`TMP_FONTS.md`](TMP_FONTS.md) | TextMeshPro SDF font pipeline notes. |
| [`BENCHMARKS.md`](BENCHMARKS.md) | Benchmark methodology, throughput matrices, and parallel scaling history. |
| [`PROFILING.md`](PROFILING.md) | CPU profiling workflow. |

## CI & Testing Policy

| Document | Purpose |
|---|---|
| [`CI.md`](CI.md) | GitHub Actions workflows and how to reproduce checks locally. |
| [`TESTING_POLICY.md`](TESTING_POLICY.md) | Canonical test scenarios and skip-if-absent policy. |
| [`HEADLESS_POLICY.md`](HEADLESS_POLICY.md) | Headless engine boundaries and viewer isolation rules. |

## Archive

Superseded historical reports (round-2 parity captures, milestone checklists, older UI action audits, and early performance diagnoses) are preserved in [`archive/`](archive/) for reference.
