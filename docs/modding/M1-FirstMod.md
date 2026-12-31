# M1: first mod

**Goal:** an outside author writes a mod, drops it in `mods/` and sees it load in the log.

**Out of scope:** events, reading the world, commands, new content, dependencies, mod settings screens.

| Order | Spec | Delivers |
|---|---|---|
| 1 | [SPEC-069](../specs/SPEC-069-WasmPrototype.md) | Throwaway prototype: does Wasmtime fit, and what does it cost |
| Before 070 | [SPEC-076](../specs/SPEC-076-Rust1101.md) | Minimum Rust raised to 1.101 for the current Wasmtime |
| 2 | [SPEC-070](../specs/SPEC-070-ModLoadingSandbox.md) | Loading, sandbox, limits, failures, log, mods and their state recorded in the saved world |
| 3 | [SPEC-071](../specs/SPEC-071-FirstModApiAndKit.md) | First API (log, state, randomness), Rust template, example mod, author guide |

**Done when:** someone who did not build the framework creates a mod by following only the guide, and a hostile mod pauses the world without damaging it.
