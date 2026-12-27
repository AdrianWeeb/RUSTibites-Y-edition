# SPEC-076: Rust1101

- **Status:** aprobada
- **Branch:** `feat/spec-076-rust-1101`
- **Milestone:** [M1](../modding/M1-FirstMod.md)

## 1. Goal and scope
Raise the declared minimum Rust from 1.85 to 1.101, so mod loading can use the current Wasmtime (Wasmtime 52.0.1 requires Rust 1.98.0; 1.85 would limit it to 34.0.2; checked 2026-12-26).
**Out of scope:** adding Wasmtime or any other dependency; updating `Cargo.lock` versions; the edition; new language features; `third_party/`.

## 2. Contracts
- **D1:** `rust-version = "1.101"` in `[workspace.package]`; every crate keeps inheriting it.
- **D2:** `docs/ARCHITECTURE.md` and `docs/USER_GUIDE.md` state the same version.
- **D3:** building from source needs Rust 1.101 or newer. Players who run a released build see no change.
- **D4:** Clippy warnings that the higher minimum brings up are fixed without changing behaviour. `Cargo.lock` stays as it is.
- **D5:** Faithful stays bit-exact, serial and multi-thread.

## 3. Tests
No new tests. The existing suites pass on Rust 1.101 with no expected value or threshold changed.

## 4. Stages
| Stage | Description | Commit |
|---|---|---|
| 1 | Update the toolchain, raise `rust-version`, update the two documents, fix new warnings | - |

## 5. Closing criteria
- [ ] `rustc --version` reports 1.101 or newer on the machine that runs the gate
- [ ] `scripts\check.ps1` exit 0
- [ ] `AGENTS.md` invariants audited
- [ ] `docs/CHANGELOG.md` updated
- [ ] State `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Record
