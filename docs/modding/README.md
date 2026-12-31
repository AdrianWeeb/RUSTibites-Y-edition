# Modding framework

A framework that other authors use to write mods for RUSTibites. The product is the framework, not any particular mod.

A mod is a folder with a manifest and WebAssembly logic. Authors write Rust first; the game runs the compiled `.wasm` in a sandbox (Wasmtime, to be confirmed by SPEC-069). Priorities: performance, stability and modding capability.

## Milestones

Approved 2026-12-26. Each one ends when an outside author can use what it adds from its documentation alone. A `0.x` preview for authors follows M2.

| Milestone | An outside author can | Specs |
|---|---|---|
| [M1](M1-FirstMod.md) | Write a mod, drop it in `mods/` and see it load in the log | 069, 070, 071 |
| [M2](M2-Behaviour.md) | React to events, read data and request changes | 072, 073, 074, 075 |
| [M3](M3-Content.md) | Declare new content and formulas in the manifest | to be defined |
| [M4](M4-Coexistence.md) | Publish versions and depend on other mods | to be defined |
| [M5](M5-ReplaceableSystems.md) | Replace engine systems, vision first | to be defined |
| [M6](M6-Api10.md) | Rely on the mod continuing to work | to be defined |

## Rules decided for the framework

| # | Topic | Rule | Applies from |
|---|---|---|---|
| 1 | Disabling a mod | Its data goes dormant with no effect. Offspring inherit dormant genes as exact copies. | M3 |
| 2 | Mods working together | Shared properties. Dependencies are required or optional; the game says what is missing. | M4 |
| 3 | Determinism | Required, unless the mod declares otherwise; the game then warns. | M1 |
| 4 | Conflicting commands | Combined by operation type (sets, then adds, then multiplies). The player can reorder mods. | M2 (reordering: M4) |
| 5 | Modding without code | The manifest holds values and simple formulas. The rest is WebAssembly. | M3 |
| 6 | Versions | A world opens with the mod version it was saved with. The player updates when they want. | M1 (record), M4 |
| 7 | Vision scope | A mod may replace filtering and summarizing. The nearby search stays in the engine. | M5 |
| 8 | Vision clashes | Vision is one piece with one active mod; the player picks. | M5 |
| 9 | A mod fails | Its commands from that call are dropped, the world pauses and names the mod; the CLI stops with an error. | M1 |

Performance never vetoes a mod: the game shows each mod's cost and the player decides. A world without mods pays nothing and gives bit-for-bit the same results.
