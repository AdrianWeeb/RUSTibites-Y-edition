# RUSTibites Tooling (`tools/`)

Auxiliary Python and PowerShell scripts for asset extraction, parity verification, round-trip checks, benchmarking, profiling, and release packaging. None of these tools are required to build or run the Rust workspace (`cargo build` / `cargo test`).

## Python Environment Setup

Dependencies are declared in [`pyproject.toml`](pyproject.toml) as optional extras so you only install what you need:

```bash
python -m venv .venv
# Windows PowerShell: .venv\Scripts\Activate.ps1
# Unix/macOS:         source .venv/bin/activate

pip install -e "tools/[assets,parity,plots]"
```

| Extra | Packages | Used by |
|---|---|---|
| `assets` | `Pillow`, `UnityPy`, `lz4`, `numpy` | `tools/unity/`, `tools/assets/`, `tools/ui/`, `tools/release/extract_art.py` |
| `parity` | `httpx`, `numpy` | `tools/parity/`, `tools/roundtrip/`, `tools/braincheck/` |
| `plots` | `matplotlib`, `numpy`, `scipy` | `tools/parity/`, `tools/bench/` analysis scripts |

## Environment Variables (Portability)

Scripts that interact with a local installation of *The Bibites* or `BibitesAPI` read environment variables instead of machine-specific paths:

- `BIBITES_DATA_DIR`: Path to the user data directory (defaults to `%LOCALAPPDATA%Low\The Bibites\The Bibites` on Windows) or game `The Bibites_Data` directory for Unity asset extractors.
- `BIBITES_API_HOME`: Path to a local `BibitesAPI` checkout (defaults to `~/BibitesAPI`).

## Supported Subdirectories

| Directory | Purpose |
|---|---|
| `tools/release/` | Release packaging (`build_alpha.ps1`, `package.ps1`, `extract_art.py`, `art_map.json`). |
| `tools/ui/` | UI runtime atlas generation, biology popup codegen, and font/layout helpers. |
| `tools/unity/` | Read-only UnityPy extractors for sprites, shaders, tooltips, and UI trees from *The Bibites* game data. |
| `tools/roundtrip/` | Save/scenario/template round-trip and compatibility verification against the game runtime. |
| `tools/assets/` | Reference screenshot capture and UI behavior comparison scripts. |
| `tools/parity/` | Headless simulation and UI parity harnesses against reference captures. |
| `tools/bench/` | Benchmark runner scripts (`run_matrix.ps1`, `run_cluster.ps1`, `run_phases.ps1`, `env.ps1`). |
| `tools/profiling/` | CPU profiling helper (`profile.ps1`). |
| `tools/viewer/` | Viewer launch helper (`launch.ps1`). |
| `tools/braincheck/` | Brain tick diffing and validation helpers. |
| `tools/compat/`, `tools/evolve/`, `tools/fuzz/`, `tools/perf/` | Focused helper scripts for compatibility, evolution runs, fuzzing, and perf checks. |

## Archived Tooling (`tools/archive/`)

Historical one-off experiments, superseded parity rounds, and machine-specific benchmark/profiling outputs live under `tools/archive/`:

- `tools/archive/parity_round2/` — closed round-2 scenario capture experiments.
- `tools/archive/bd_contacts/` — historical body/pellet contact and meat-eating diagnostic scripts.
- `tools/archive/experiments/` — one-off ecology and dense-world experiments (`run_round57.ps1`, etc.).
- `tools/archive/bench_results/` — historical benchmark run snapshots.
- `tools/archive/profiling_results/` — historical profiling run snapshots.

## Heavy Compressed UI Assets & Git LFS

Two large compressed JSON assets are currently tracked directly in Git:

- `tools/ui/ui_runtime_atlas.json.gz` (~61.7 MB)
- `assets/game/ui_runtime.json.gz` (~52.9 MB)

For future repository maintenance, moving these two files to **Git LFS** (`git lfs track "tools/ui/ui_runtime_atlas.json.gz" "assets/game/ui_runtime.json.gz"`) or generating them on demand from the game install is recommended. Note that migrating existing blobs out of past commits requires a coordinated history rewrite (`git lfs migrate import`), so it is intentionally deferred until explicitly approved.
