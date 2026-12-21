# SPEC-058 — BlindVision

- **Status:** cerrada (approved by the user on 2026-12-20)
- **Branch:** `claude/spec-058-blind-vision-7957a2`
- **Item:** — (tester report, Discord, epsiloncygni, Nov 26 build)

## 1. Goal and scope

Tester report: "some bibites, for some reason, can't see anything within their field of view". The screenshot shows a selected bibite whose vision cone covers several bibites and pellets while its brain's vision inputs read nothing. Only a few bibites in the world have it; another one "could only see some things briefly and couldn't see most objects". Large world (~8000 bibites), 20 tps, Brain Update Factor 1X, Decay Update Factor 5X, Vision Lookup Factor 5X, Vision Sensing Factor 1X, Minimum Pellet Size 100 mu².

Every bibite must see what is in its cone, as the game does.

### Root cause

The spatial hash (`crates/bibites-core/src/world/spatial.rs`) keeps one entry per handle slot and class; `slot_maps[class][slot]` points at it. `SpatialHash::insert` (and `update`, which inserts when the handle is absent) only checks whether the *same handle* is present. When a newer generation of a slot arrives while the older generation's entry is still in the hash, the slot map is overwritten and the older entry stays in its cell: unreachable through the slot map, so neither `remove`, `retain` nor `sync_bibite_hash` can ever find it again. It is a permanent ghost at the dead bibite's last position.

This happens every time a bibite is removed and its slot is reused within the same tick, before the end-of-tick `sync_all_hashes` (`world/spawner.rs`, `tick`):

1. Phase 5b `step_body`: a bibite is removed from the store (corpse fully eaten or decayed, swallowed whole, `body/tick.rs` and `body/stomach.rs` `remove` calls); its slot goes to the store's free list.
2. Phase 6 `step_eggs`: an egg hatches, `BibiteStore::insert_record` pops that slot (generation + 1) and `register_bibite` calls `hash.insert` with the new handle → ghost. The spawner (`step_spawner`) and the physics bridge removals have the same window.
3. Phase 14 `sync_bibite_hash`: the removal log names the dead id, but `handle_at_slot` now returns the newborn, which is live, so nothing is removed.

Ghosts accumulate wherever bibites die and hatch in the same tick, which in an 8000-bibite world is every few ticks, concentrated at feeding and breeding hotspots. They do not move and never leave.

How ghosts blind a bibite: `fov_lookup_cache` (`FieldOfView.FindSeenEntities`, `FieldOfView.cs:43-63`) runs one overlap query into the game's 128-slot buffer, shared by pellets and bibites. Our query (`query_rotated_box` / `query_circle_unsorted`) walks the cells in row order and stops at 128 hits. Ghosts are bibite-class entries, so for any bibite whose brain uses a bibite input (or herding: omnivores in the report) they take buffer slots, and are then dropped when the cache is resolved (`bibites.get` of a dead generation is `None`). A bibite whose box overlaps a pile of 128+ ghosts scanned before the real targets gets an empty candidate list: blind. When it turns, the box covers other cells, so it sees "some things briefly". The Vision Lookup Factor is not the cause (it only spaces the lookups); the 128 cap is the game's and stays.

The game does not have the bug: a destroyed Unity object's colliders leave `Physics2D` with it.

Side effect: ghosts also grow the cells every hash query walks (mouth, grab, sensing), a long-run cost that fits the SPEC-053 TPS reports; this spec fixes the cause but does not measure that.

**Pellets, eggs, pheromones:** the same `insert` rule covers them. Pellets are mostly hashed through `sync_pellet_hash`, which removes gone pellets before inserting, but `zone.rs` inserts zone pellets directly; the fix in `insert` closes that window too.

**Out of scope:** the 128-slot cap and the row-order of our overlap query (the game's own cap; its Box2D tree order is not reproduced, unchanged here); the Vision Lookup/Sensing cadence (checked against `BibiteBody` counters, matches the game).

## 2. Contracts

- **D1:** the fix goes in `SpatialHash::insert`: if `slot_maps[class][slot]` points at an entry with a different handle (an older generation of the slot), that entry is removed first (`remove_entry`), then the new one is inserted. One place covers every caller (`register_bibite`, `update`, zone pellets, eggs, pheromones). Invariant: every entry in a cell is reachable from its class slot map, so `hash.len()` equals the live entities hashed.
- **D2:** checkpoints (`CHECKPOINT_HASH_TAG`, also restored from a save's `.bb8state` sidecar) store the hash layout as is, ghosts included, so a world saved by an affected build would stay blind after the fix. `restore_checkpoint_bytes` drops the entries not reachable from their slot map (same removal as D1) after rebuilding the layout. A ghost-free checkpoint restores byte-identical, as today.
- **D3:** Faithful determinism: serial and multithreaded results stay identical (all hash writes are on the tick thread, as now). Trajectories change versus earlier builds wherever ghosts were in a query, which is the bug being fixed (the game has none); `state_fingerprint` reference values in tests are updated only if one moves, with the cause noted.

## 3. Tests

Synthetic, no `testdata/`, in `crates/bibites-core/src/world/tests.rs`; both written before the fix and failing on the current code:

- `a_new_generation_in_a_hash_slot_drops_the_old_entry`: insert generation 0 of a slot, then generation 1 elsewhere (and generation 2 through `update`); `len()` is 1 and a query at the older position finds nothing. Fails today (`len` 2).
- `a_slot_reused_in_the_tick_it_was_freed_leaves_no_ghost_that_blinds_vision`: 8 omnivore viewers (starter brain plus a `BibiteCloseness` synapse), Vision Lookup Factor 5; in front of each, 200 bibites die and a newborn far away takes each freed slot before the sync (the body → eggs → sync order of a tick); a plant 6 units ahead of each viewer. Over one lookup period (5 brain ticks, each viewer's lookup at a different tick) every viewer must have its plant in its lookup cache and `plant_closeness > 0`; the hash holds exactly one entry per live bibite and pellet; serial and 4 threads give identical senses and `state_fingerprint`. Fails today: the viewers are blind.
- Stage 2: a checkpoint captured from a hash with a ghost (built by hand, as the old code made them) restores without it; a ghost-free checkpoint round-trips byte-identical (existing test).
- Existing suites green, including `parallel_sensing_is_bit_identical_to_serial` and the sync-vs-full-pass checks.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Failing tests, then D1 in `SpatialHash::insert` | `9e00fb2` |
| 2 | D2: drop unreachable entries when restoring a hash checkpoint | `d5f5d4e` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/CHANGELOG.md` updated (`PARITY_REMAINING.md`: no item; add a note only if a residual is found)
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

- Stages: `9e00fb2` (D1), `d5f5d4e` (D2).
- Invariants: the change stays in `world/spatial.rs` and its tests; no new files under `src/`; all hash writes stay on the tick thread (serial = multithreaded, checked by the new test with 4 threads). No existing `state_fingerprint` reference moved.
- `PARITY_REMAINING.md`: no item and no residual.
