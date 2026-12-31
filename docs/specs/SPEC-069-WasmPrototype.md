# SPEC-069: WasmPrototype

- **Status:** en curso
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
| 1 | Run a `.wasm` compiled from Rust | done, except on Windows itself |
| 2 | Measure and report | done, with stage 1 |

## 5. Closing criteria
- [ ] The six questions have answers
- [ ] Wasmtime confirmed or another runtime proposed

## 6. Record

Measured on 2026-12-31 in a Linux cloud container (4 cores of a shared Xeon at 2.10 GHz), Rust 1.101.0, Wasmtime 52.0.1 with only `runtime`, `cranelift` and `std`. The mod is a 30 KB `.wasm` compiled from Rust. **Not yet run on Windows itself** (question 1).

**1. `x86_64-pc-windows-gnu`: yes, pending the user's machine.** Cross-compiled from Linux with mingw-w64 and run under Wine 9: every check passes, and output and per-call fuel are identical to Linux. Neither the native `stable-x86_64-pc-windows-gnu` toolchain nor real Windows has been tried.

**2. Rust 1.101: yes**, with `rust-version = "1.101"`, on both targets.

**3. Cost of a call.** An empty call takes 11 to 15 ns, and a call from the mod to the game 2 to 4 ns. Batches include copying the data in and out. "Light" is one distance and one product per entity; "heavy" is 16 rounds of arithmetic with a branch. Range of the medians of three runs, with fuel on; the spread inside a run reached 25 % on the heavy rule.

| Rule | Batch | Native | Wasmtime | Wasmtime, NaN canonicalization off |
|---|---|---|---|---|
| light | 1 | 2.5-3.8 ns | 19-27 ns | 21-34 ns |
| light | 64 | 42-46 ns | 258-325 ns | 94-120 ns |
| light | 512 | 354-377 ns | 1.9-2.4 us | 0.6-0.7 us |
| heavy | 1 | 51-66 ns | 361-463 ns | 111-134 ns |
| heavy | 64 | 3.2-4.1 us | 25-27 us | 3.6-5.6 us |
| heavy | 512 | 32.6-33.0 us | 174-221 us | 35-38 us |

The last column comes from the `perf` profile, the others from `release`; the native column is the `release` one. Almost all the distance to native is NaN canonicalization, not WebAssembly. Batches pay for themselves: one entity per call costs about 20 ns each on the light rule, 512 per call about 4 ns.

**4. Limits.**
- Fuel (instruction count): no difference above the noise between fuel on and off. An endless loop stops with `OutOfFuel`: 100 million units last 6 to 9 ms.
- Memory: a 64 MiB cap stops a mod that asks for 4 GiB; the mod sees its allocation fail and traps.
- Stack: endless recursion ends in `StackOverflow`. A panic in the mod is a trap. All of them come back as errors with the game's `panic = "abort"`.
- Epochs (stopping by wall clock) cost about the same but depend on the machine's speed, so they are of no use here.

**5. Build and size**, clean build of a program with and without Wasmtime:

| Target and profile | Build time added | Executable added |
|---|---|---|
| Linux, `release` | 182 s | 9.6 MB |
| Linux, `perf` | 110 s | 11.8 MB |
| Windows GNU, `release` | 165 s | 9.3 MB |
| Windows GNU, `perf` | 93 s | 18.8 MB |

It adds about 80 crates. Compiling the mod when it is loaded takes 33 to 41 ms, and creating an instance 7 to 11 us.

**6. Same output: yes.** Eight sequences of 200 ticks, each tick fed with the last one's output, with sines, exponentials, NaN bits and a `HashMap` walk: same hash and same fuel in three rounds on 1, 2, 4 and 8 threads, and the same hash on Linux and Wine. The arithmetic batches are bit-equal to native.

**Conclusion:** Wasmtime is confirmed as far as this environment can tell; no other runtime is needed.

**What the next specs should take from this**
- **Fuel at load time depends on the system.** By default Windows charges for copying the mod's initial memory and Linux does not (documented by Wasmtime; seen here as 4,097 units). Set `memory_init_cow(false)` and give each call its own fuel, or a mod could fail on one system only. The first setting was not tried here.
- **Keep NaN canonicalization on** (SPEC-070): it is what makes a mod's NaN bits the same on every processor, and determinism is a rule of the framework. The price is 3 to 6 times on arithmetic-heavy mods: a heavy rule on 2,000 bibites takes about 0.8 ms a tick instead of 0.15 ms.
- Turn relaxed SIMD off, for the same reason.
- Starting values for the limits: 64 MiB of memory, 512 KiB of stack and 100 million units of fuel per call.
- Deliver events in batches (SPEC-072).
