# SPEC-063 — SingleMeatPileOnDeath

- **Status:** cerrada (2026-12-26; drafted and approved by the user on 2026-12-26)
- **Branch:** `fix/spec-063-single-meat-pile-on-death` (from `develop`)
- **Item:** — (tester report, GitHub issue #9 "Corpses off, dead bibites burst into 3-5 full sized meat pellets rather than 1")

## 1. Goal and scope

With corpses off, a death leaves **one** meat pellet with the body's energy and **one** spill of its stomach. Today it can leave three to five of each, every one with the full amount, so a death creates energy out of nothing. In the reporter's world, scavengers evolved to exploit it.

**Cause.** RUSTibites copies a bug of the original game on purpose:

- `BibiteBody.Die` calls `ExplodeToMeat` at once when `corpsesEnabled` is off, but `Object.Destroy` only takes effect at the end of the frame, and the `destroyed` guard is set in `OnDestroy`.
- Until then, every `Hurting` of the dead body below zero health calls `ExplodeToMeat` again. `UseEnergy` reaches `Hurting` whenever the energy pool cannot cover the cost, so after the metabolism spend that kills, the fat organ, the muscles, the healing, the egg layer and a pheromone puff can each burst the body once more.
- The port counts those hurts in `BodyState::death_hurts` and repeats the pile and the spill that many times in `resolve_death` (`body/tick.rs`) and `die_now` (`body/physics_bridge.rs`). It was added after measuring the game (`docs/archive/PARITY_REMAINING_LOG.md`, batch of 2026-11-11).

The user decided on 2026-12-26 to leave the game's behaviour here, with no option to bring it back.

**Out of scope:**
- Worlds with corpses on: a corpse already bursts once (`explode_corpse` removes the body on the spot).
- The energy of the pellet, its position jitter and the minimum pellet size.
- Worlds already saved: pellets that exist stay as they are.

## 2. Contracts

- **D1 (one burst per death):** `resolve_death` and `die_now` spawn at most one meat pile and spill the stomach at most once, whatever killed the bibite and however many hurts it took in that tick. The rules that leave no pile stay (energy under the minimum pellet size, a body without finite numbers).
- **D2 (the death still stands):** `death_hurts` has a second use that must survive: `> 0` marks a lethal spend even if the healing of the same turn brings the health back up (the glitch save of 2026-11-13). Only that yes/no meaning is left, so the counter becomes a `bool`, `lethal_hurt`, reset at the same places.
- **D3 (intentional deviation):** new entry D33 in `docs/DEVIATIONS.md`, active by default and without a flag, like D30. It names the cost: worlds with corpses off hold less meat than the original game's, and their evolution differs from earlier builds.
- **D4 (nothing else moves):** with corpses on, results are identical bit for bit, so the golden fingerprints do not change. With corpses off, serial and multithreaded runs still match each other.

## 3. Tests

All synthetic, written first and failing before the fix where marked:

- **A (fails today):** `a_starving_body_without_corpses_bursts_once_per_energy_spend_of_the_frame`, which demands the bug, is replaced: the same starving adult leaves exactly one meat pellet, holding the energy of its body.
- **B (fails today):** the same with plant and meat in the stomach: one body pellet plus one pellet per stomach material, with the amounts it held.
- **C (fails today):** a bibite bitten several times in the tick it dies, through the bite path, leaves one pile.
- **D (guard for D2):** a lethal spend followed by a healing that restores the health still kills. If an existing test already covers it, it is named in the log instead.
- **E:** a world with corpses off gives the same fingerprint with 1 and 4 threads.
- The golden fingerprints, the checkpoint tests and `death_without_corpses_spawns_meat_and_event` stay green and unchanged.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Tests A to E, D1 and D2 in both death paths, D33 in `docs/DEVIATIONS.md` | `aa8f8fd` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/DEVIATIONS.md` and `docs/CHANGELOG.md` updated (`docs/PARITY_REMAINING.md` has no item for this)
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

Closed on 2026-12-26. Stage 1 `aa8f8fd`; `scripts\check.ps1` exit 0.

- Tests A, B and C failed before the change for the stated cause: the starving adult of the test left five equal body pellets, and five spills of each stomach material.
- Test D is the existing `a_bibite_out_of_energy_dies_whatever_its_want2heal_output_is` (Want2Heal NaN). Checked by removing the `lethal_hurt` condition from `pass_b_post`: the test fails.
- Test E is `deaths_without_corpses_are_bit_identical_serial_and_multithreaded`: whole checkpoints, 1 and 4 threads, with starving and bitten bibites. It is a guard; it does not depend on the change.
- No golden fingerprint changed.
- Left as it is, as in the game: with corpses off, a bibite swallowed whole leaves its meat pile and the eater also gets its meat.
