# SPEC-069: WasmPrototype

- **Status:** aprobada
- **Branch:** `feat/spec-069-wasm-prototype`
- **Milestone:** [M1](../modding/M1-FirstMod.md)

## 1. Goal and scope
Find out, before building on it, whether Wasmtime fits this project and what calling a mod costs. The code is thrown away: only the findings are kept, in section 6.
**Out of scope:** any change to the game crates; manifest, loading and API design.

## 2. Contracts
- **D1:** the prototype lives outside the workspace members and is never merged.
- **D2:** performance numbers inform the design; they do not veto WebAssembly mods.
- **D3:** the declared `rust-version` is raised from 1.85 to 1.101, so the current Wasmtime can be used (checked 2026-12-26: Wasmtime 52.0.1 requires Rust 1.98.0; 1.85 would limit it to 34.0.2). The change to `Cargo.toml` is [SPEC-076](SPEC-076-Rust1101.md), done before SPEC-070.

Questions to answer:
1. Does Wasmtime build and run with `stable-x86_64-pc-windows-gnu`?
2. Does it build with Rust 1.101 (D3)?
3. Cost of one call, and of batches of 1, 64 and 512 entities, against the same work in native Rust.
4. Overhead of instruction limits.
5. Build time and binary size added.
6. Same input, same output across runs and thread counts?

## 3. Tests
No tests kept. Measurements are repeated at least three times and reported with their spread.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | Run a `.wasm` compiled from Rust | - |
| 2 | Measure and report | - |

## 5. Closing criteria
- [ ] The six questions have answers
- [ ] Wasmtime confirmed or another runtime proposed

## 6. Record
