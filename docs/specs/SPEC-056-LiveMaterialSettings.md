# SPEC-056 — LiveMaterialSettings

- **Status:** cerrada (approved by the user on 2026-12-20)
- **Branch:** `claude/spec-056-live-material-settings-8479ee`
- **Item:** — (tester report, GitHub issue #4 "Hardcoded values in the code")

## 1. Goal and scope

Every material property the game reads at runtime comes from the live material (`MatterMaterialManager.Plant/Meat/Fat/Armor`, instances that `MatterMaterialSettings` rewrites on every settings change, `MatterMaterialSettings.cs` subscriptions and `UpdateMaterial`). RUSTibites must read the same values from `settings.materials`, never from the `MaterialParams` default constants. With default settings nothing changes, bit for bit.

### Audit against `Here/`

| # | RUSTibites | Game (`Here/`) | Verdict |
|---|---|---|---|
| A | `organs.rs` `bibite_bite_input`: `cohesiveness: MaterialParams::MEAT.cohesiveness` | `BibiteMouth.MaybeAttack` (`BibiteMouth.cs:547`): `cohesiveness = MatterMaterialManager.Meat.Cohesiveness` (live) | **Bug** (issue item 1). A changed meat cohesiveness is ignored when biting a living bibite or a corpse. |
| B | `body/tick.rs` `bibite_snapshot`: `meat_amount = corpse_meat_energy(egg + fat.amount * 30.0) / 10.0` | `BibiteMouth.cs:479`: `Meat.AmountOfEnergy(bibiteBody.totalEnergy)`; `totalEnergy` adds `fat.fatReserves.energy` = `amount * Fat.EnergyDensity` (`BibiteBody.cs:106-113`, `Matter.cs:108`) — both live | **Bug** (issue item 2), narrower than reported: the meat actually put in the predator's stomach (`resolve_swallow`, `tick.rs`) already reads `settings.materials.fat/meat.energy_density`. The constants only feed the swallow-whole *space check* (`try_swallow_bibite`: `meat + stomach > available_space`) and the `bibite_consumed_u2` statistic, so with changed densities a bibite may refuse a swallow it can make, or swallow more meat than it has room for. |
| C | `organs.rs` `Stomach::mass` → `StomachMaterial::params().mass_density` | `StomachContent.mass` = `amount * material.MassDensity` (`StomachContent.cs:17`), live | **Bug** (found in the sweep). The stomach mass feeds the rigid-body mass (`store.rs`, `OrganMasses.stomach`), so a changed plant/meat mass density does not change bibite mass or physics. |
| D | `organs.rs` `StomachContent::energy_gain_rate` → `params().energy_density` | `StomachContent.energyGainRate` (`StomachContent.cs:41`), live | **Bug**, display only: feeds `energy_flow_rate` (Biology panel Flow bar) and the stomach popup. Digestion itself already uses live params (`Stomach::update` takes them). |
| E | `bibites-view` `render/internals.rs` `StomachItem::energy_gain` and `panels/stomach_sim.rs` acid force use `params()` | `BiologyPanel.cs:376`: `400 * (c.material.MassDensity / 0.02 - 1)`, live | **Bug**, display only (same root as C/D). |

Already live, no change: pellet bites (`mouth.rs` reads `settings.materials.plant/meat.cohesiveness`), digestion and absorption (`Stomach::update`, `add_matter`), fat and armor mass/energy (`organ_material(&settings.materials.*)`), death/corpse energy (`physics_bridge.rs`), meat-from-bite amount (`tick.rs`, `/ settings.materials.meat.energy_density`), armor growth cost (`store.rs`, `armor_energy_density`), pellet table (`World::apply_settings` → `pellets.materials_mut()`). `BodySettings::default()` holds `armor_energy_density: 1.5` but every real path overwrites it from settings. The `Energy`, `Health` and `None` materials have no `MatterMaterialSettings` in the game, so their constants stay.

**Out of scope:** decay (`freshTime`, `decayRate`) — already handled by the pellet store; any setting that is not a material property.

## 2. Contracts

- **D1:** `StomachMaterial::params()` (which returns the default constants) is removed. `Stomach::mass` and `StomachContent::energy_gain_rate` / `Stomach::energy_gain_rate` take the live plant and meat `MaterialParams`, like `Stomach::update` already does. Removing the method makes the compiler find every remaining constant read, now and later.
- **D2:** `bibite_bite_input` takes the meat cohesiveness as a parameter; the caller in `body/mouth.rs` passes the live `meat.cohesiveness` it already builds.
- **D3:** `bibite_snapshot` computes `meat_amount` with the live fat and meat energy densities (same expression as `resolve_swallow`, so the check and the swallow agree bit for bit). The densities reach it through its callers (`snapshot_target` and the mouth-target scan), which have the settings or the pellet store.
- **D4:** default settings give results identical to today bit for bit: the live defaults equal the constants (`settings.rs` defaults == `MaterialParams::*`), so the golden fingerprints in `synthetic_determinism.rs` must not move.
- `MaterialParams::PLANT/MEAT/FAT/ARMOR` stay as named defaults for tests and fixtures.

## 3. Tests

All synthetic, no `testdata/`, each written first and failing before its fix:

- **A:** with `settings.materials.meat.cohesiveness` raised (e.g. 35 → 350), a bite on a bibite tears a smaller chunk than with the default; with the default, the chunk equals the current one bit for bit.
- **B:** prey whose meat fits in the predator's stomach only when the meat energy density is raised (or fat density lowered): the snapshot's `meat_amount` equals `resolve_swallow`'s amount bit for bit, and `try_swallow_bibite` flips from `NoSpace` to `Swallow`.
- **C:** a bibite with stomach contents: raising `settings.materials.meat.mass_density` raises `Stomach::mass` and the bibite's `derived.mass` after the next refresh; default unchanged.
- **D/E:** `energy_flow_rate` and the panel's `StomachItem::energy_gain` follow a changed meat energy density.
- The existing golden-fingerprint and checkpoint tests stay green and unchanged (D4).

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | A: live meat cohesiveness in bibite bites (`bibite_bite_input` + caller) | `8f2451a` |
| 2 | B: live fat/meat energy density in the swallow-whole snapshot | `36ffd79`, `55796c4` (test) |
| 3 | C/D/E: remove `StomachMaterial::params()`; stomach mass and energy gain rate take live params (core + Biology panel) | `a4a703d` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/PARITY_REMAINING.md` (if it applies) and `docs/CHANGELOG.md` updated
- [x] Status `cerrada` in `docs/specs/README.md`

## 6. Log

Stages: 1 `8f2451a`, 2 `36ffd79` + `55796c4`, 3 `a4a703d`. `check.ps1` exit 0, including the golden fingerprint tests unchanged (D4). `docs/PARITY_REMAINING.md` has no item for this. No new files in `src/` roots.
