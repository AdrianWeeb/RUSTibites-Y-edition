# RUSTibites modding framework: design draft

*2026-12-21. For discussion. No code and no spec yet.*

> Historical draft. The current plan is in [modding/README.md](modding/README.md).

## Goal

Let anyone write mods for RUSTibites, from a new material up to replacing how bibites see. Priorities: performance, stability and modding capability.

Assumes SPEC-053, 059 and 060 are finished. Work goes to the fork first; bringing it into the main repository is planned together afterwards.

## Agreed scope

**Approach:** a mod is a folder with a manifest and optional WebAssembly logic. The manifest declares what it can; WebAssembly handles conditions and anything that looks at other entities.

| # | Topic | Decision | Cost accepted |
|---|---|---|---|
| 1 | Disabling a mod | Its data goes dormant with no effect. Offspring inherit dormant genes as exact copies. | Heavier saves |
| 2 | Mods working together | Shared properties on materials and other entries. Dependencies are required or optional; the game says what is missing. | Authors must document their properties |
| 3 | Determinism | Required, unless the mod declares otherwise; the game then warns. | Those runs cannot be reproduced |
| 4 | Conflicting commands | Combined by operation type (adds, then multiplies). The player can reorder mods. | Not everything combines |
| 5 | Modding without code | The manifest holds values and simple formulas. The rest is WebAssembly. | A formula language to design |
| 6 | Versions | A world opens with the mod version it was saved with. The player updates when they want. | Old versions must keep working |
| 7 | Vision scope | A mod may replace filtering and summarizing. The nearby search stays in the engine. | No custom search |
| 8 | Vision clashes | Vision is one piece with one active mod; the player picks. | Two vision mods cannot coexist |
| 9 | A mod fails | Its commands from that call are dropped, the world pauses and names the mod. | Unattended runs stop |

## Proposed, not agreed yet

- **Registries:** fixed lists (materials, genes, neurons) become extendable; each entry has a permanent name for saving and a number assigned at load.
- **Base game:** with no mods active, results stay bit for bit the same.
- **Isolation:** no disk, network or clock access for mods; randomness comes from the engine.
- **Budgets:** instruction and memory limits per call. Instructions are counted, not timed, so every PC stops at the same point.
- **Slow mods:** warn only, showing each mod's time.
- **Speed:** WebAssembly is called per batch, never per bibite.
- **Missing version:** a shared world keeps that mod's data dormant and names the version needed.
- **Migrations:** a new major version declares how to convert old data.

Build order:

| Phase | What is built | Done when |
|---|---|---|
| 0. Safety net | State fingerprints, performance baseline, throwaway WebAssembly prototype | Any change is detected and the cost of WebAssembly is known |
| 1. Registries | Fixed lists become extendable, one system at a time | Same results, no measurable slowdown |
| 2. Loader | Manifest, dependencies, versions, saved mod list | A data-only mod installs by copying a folder |
| 3. Replaceable vision | A contract for filtering and summarizing | The original vision runs through it unchanged |
| 4. Rules | Events, commands, limits | A failing mod does not corrupt the world |
| 5. Batch logic | WebAssembly over groups of bibites | Meets the budget set by the prototype |
| 6. Authors | Kit, template, tests without opening the game | Someone new builds a mod without reading the engine |

## To be defined

- [ ] Which real case breaks one of the nine decisions?
- [ ] WebAssembly cost in vision. The answer may change decisions 5 and 7.
- [ ] Does Wasmtime work with the GNU toolchain and Rust 1.85? Not verified.
- [ ] The WebAssembly host needs `unsafe` code (separate crate) and dynamic dispatch per batch. `bibites-core` forbids the first and the architecture the second.
- [ ] From which API version are old mods guaranteed to keep working?
- [ ] Author tooling: template, tests, error messages.
- [ ] Mod settings screens, icons and sprites.

Worlds with mods are not expected to open in the original game.
