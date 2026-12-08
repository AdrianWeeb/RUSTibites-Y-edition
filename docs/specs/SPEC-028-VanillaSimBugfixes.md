# SPEC-028 — VanillaSimBugfixes

- **Estado:** cerrada
- **Rama:** `fix/spec-028-vanilla-sim-bugfixes` (desde `develop`)
- **Ítem:** — (cacería de bugs vanilla en simulación)

## 1. Objetivo y alcance
Corregir de forma directa dos bugs inequívocos heredados de *The Bibites* 0.6.3.1 en evolución y visión:

1. **`Phero3Heading` no puede evolucionar (`Here/BibitesAssembly/SimulationScripts/BibiteScripts/NEATBrain.cs:920-928`, `crates/bibites-core/src/brain/mod.rs:3147-3157`):** `add_synapse` elige entradas en `[0, N_INPUTS - 1)` (réplica de `Random.Range(0, NInputs - 1)` en Unity, límite superior exclusivo), por lo que el índice `32` (`Input::Phero3Heading`) jamás puede ser elegido por mutación (antes Q8/Q10 en `docs/DEVIATIONS.md`).
2. **Color del bibite más cercano devuelve el último visto (`Here/BibitesAssembly/SimulationScripts/BibiteScripts/FieldOfView.cs:222-231`, `crates/bibites-core/src/senses.rs:1054-1057, 1106-1109`):** `dist2Bibite` nunca se actualiza en vanilla y en Rust `add_bibite` sobrescribe `target_color` sin comparar `view.distance <= self.closest_distance`.

**Fuera de alcance:**
- Cadáveres en 4 pellets (`WorldObjectsSpawner.cs:239`, `pellet.rs:1459`): se conserva el comportamiento de 1 pellet para no alterar el balance de carroñeros ni multiplicar pellets de carne en física.
- Cadencia de `Pherosense` (30 Hz vs periodo de cerebro / 0,5 s): separada en [`SPEC-029`](SPEC-029-PherosenseCadencePerf.md) para la fase de optimización.
- Fixes sin impacto en simulación/ecología ([`SPEC-027`](SPEC-027-VanillaBugfixesSafe.md)).

## 2. Contratos
- **D1:** Ambos fixes van activos por defecto (sin flag). Se documentan como desviaciones intencionales en `docs/DEVIATIONS.md` (retirando Q8/Q10) y se actualiza el fingerprint dorado de `crates/bibites-core/tests/synthetic_determinism.rs` si cambia.
- **D2:** En `Brain::add_synapse`, la selección aleatoria de entrada usa `rng.usize_below(N_INPUTS)` (`0..33`), haciendo elegible `Input::Phero3Heading` (índice 32).
- **D3:** En `FovSensor` (`add_bibite` y su variante interna), solo se actualiza `self.closest_distance = view.distance` y `self.target_color = color` (cuando `is_ready`) si `view.distance <= self.closest_distance` (en empate de distancia, favorece el posterior si está listo).
- **D4:** Determinismo bit a bit entre 1 y 4 hilos y round-trip exacto de checkpoints `.bb8state`.

## 3. Pruebas
- **A (`Phero3Heading`):** test sintético con N llamadas a `add_synapse` bajo semilla fija comprobando que el índice `32` (`Input::Phero3Heading`) se selecciona con frecuencia esperada (`~1/33`) y que todas las entradas `0..N_INPUTS` son alcanzables.
- **B (Color del más cercano):** test sintético en `FovSensor` con dos bibites visibles (uno cercano rojo y otro más lejano azul, añadidos en ambos órdenes): `target_color` devuelve siempre el color del más cercano; en empate de distancia, se conserva la semántica `<=` con `is_ready`.
- **C (Determinismo):** `synthetic_determinism.rs` (1 vs 4 hilos y checkpoint/resume) en verde con el nuevo fingerprint dorado anotado en el registro.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | `Phero3Heading` evolvable en `brain/mod.rs` + test | `ea6b3e6` |
| 2 | Color del bibite más cercano en `senses.rs` + actualización de `DEVIATIONS.md` y fingerprint | `98a63ba` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0 (en verificación final de lote)
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/DEVIATIONS.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Etapa 1 (`ea6b3e6`): `Brain::add_synapse` selecciona en `[0, N_INPUTS)` (`add_synapse_can_select_phero3_heading_and_all_inputs`).
Etapa 2 (`98a63ba`): `FovSensor` comprueba y actualiza `closest_distance` (`<=`) antes de fijar `target_color` (`nearest_bibite_color_ignores_farther_bibites_regardless_of_order`); `DEVIATIONS.md` actualizado con D30 (cierra Q8 y el off-by-one de Q10). Fingerprint dorado de `synthetic_determinism.rs` intacto (`13596153303087941477`), 1 vs 4 hilos bit-exacto; golden de 64 generaciones `birth_path_golden::EXPECTED_HASH` en `species.rs` actualizado a `0x46a3_fa54_32e8_a896` (antes `0x1deb_4e72_9188_fe19`) al incluir `Phero3Heading` en el muestreo de `add_synapse`.
