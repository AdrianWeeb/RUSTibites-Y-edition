# SPEC-052 — LongRunTpsDecay

- **Estado:** borrador
- **Rama:** `fix/spec-052-long-run-tps-decay`
- **Ítem:** — (reporte del usuario: los tps caen en picada pasadas las 20/50 horas y siguen bajando, aunque haya pocos pellets y bibites)

## 1. Objetivo y alcance
Que el coste por tick **no dependa del tiempo transcurrido**: ni del tiempo simulado (20/50 horas de mundo) ni del tiempo de ejecución real. Se cubren las dos lecturas del reporte buscando estado que solo crece. El reporte se toma como evidencia: no hay etapa de «medir si ocurre»; la etapa 1 fija el defecto con un test que hoy falla.

### Hallazgos de la auditoría del código (sin ejecutar el visor)
Estado que **solo crece** con el tiempo del mundo y se recorre **en cada tick**, independiente de la población viva:

| # | Dónde | Qué crece | Coste por tick |
|---|---|---|---|
| H1 | `SpeciesRegistry.records` (`species.rs`) | Una entrada por especie jamás registrada. `species_tree_cleanup` solo poda las inactivas con ≤ `speciesPrunePointLimit` puntos (2 por defecto, a 5 min de mundo por punto): toda especie que vivió más de ~15 min de mundo se queda para siempre (réplica de vanilla). | `World::reconcile_species_counts` (`world/step.rs`, se llama **en cada tick**) recorre todos los `records` en `reconcile_counts_with`, además de montar `by_id`/`wild` desde los vivos. Crece con el tiempo de mundo, no con la población: encaja con «aunque haya pocos bibites». |
| H2 | `SpeciesRegistry::get` / `get_mut` | Búsqueda lineal (`iter().find`) sobre `records`. | Cada nacimiento, muerte, huevo y `add_energy` paga O(especies ever). |
| H3 | `log_stats_with` y `species_tree_cleanup` | `samples.iter().find` por registro (O(registros × muestras)) y `self.active.contains` por registro (O(registros × activas)). | Una vez cada 5 min de mundo: pico de un tick, que crece al cuadrado con las especies; visible como tirón periódico cada vez mayor. |
| H4 | `SpeciesLog` / `ZoneLog` (`species_log.rs`, `zone_log.rs`) | La última escala es `infinite` (`Vec` sin tope, como `infiniteData` de vanilla) y cada registro de especie añade un punto cada 5 min. | Memoria y guardado crecen sin tope; el coste por tick no, salvo que algo los recorra entero (ver H5). |
| H5 | `lineage_tree()` / `species_list()` en `app/sim_editors.rs` y `panels/species_panel/mod.rs` | Se reconstruyen enteros desde `records`. | Coste del hilo de UI/render que crece con las especies; solo afecta a los tps si comparte hilo o cerrojo con el tick (a confirmar en la etapa 1 leyendo el código, no midiendo). |

Revisado y descartado como causa (con el código a la vista): `DataLogger`/`LogLikeParallel` de estadísticas (anillos de tamaño fijo; el `infinite` solo existe con formato de tamaño 0, que `PARALLEL_DETAILED` no usa), `PoolTuner.switches` (tope `SWITCH_LOG = 32`), `PheromoneStore.removed` (se limpia en cada `dissipate`/`drain_removed`), `Clock` (tick `u64` y tiempo `f64`; el `f32` solo está en `time_secs_f32`, que no se usa en la simulación), `feeding_prev` (indexado por ranura, no por id).

**Lectura «tiempo de ejecución real»:** la auditoría no ha encontrado en el núcleo estado que crezca con el reloj de pared; los candidatos fuera del núcleo (historial de `PhaseTimings`/`tick_probe` con el log apagado, autosave, cola de acciones de UI, hilo de render) se revisan en la etapa 1 **leyendo el código**; si alguno acumula, se corrige en la etapa 3.

**Fuera de alcance:** cambiar la ecología o qué especies existen (Faithful bit a bit); recortar el historial `infinite` guardado en saves (cambia el formato y el contenido del `.bb8`: si se quisiera, se consulta antes); la física (SPEC-048, no se toca `physics/` ni `body/physics_bridge.rs`).

## 2. Contratos
- **D1:** `state_fingerprint` y los saves tras N ticks son idénticos antes y después, en serie y multihilo (Faithful bit-exacto). Si un arreglo cambiara el resultado, se para y se consulta.
- **D2:** el coste por tick de `reconcile_species_counts` es O(vivos + activas), no O(especies ever). Los contadores resultantes son los mismos que los del barrido completo (el test existente `#[cfg(test)] reference` se conserva como oráculo).
- **D3:** `SpeciesRegistry::get`/`get_mut` en O(1) con un índice id → posición, mantenido en cada alta, poda y restauración de checkpoint; el orden de `records` (orden registrado del juego) no cambia.
- **D4:** `log_stats_with` y `species_tree_cleanup` en O(registros) con tablas por id en lugar de búsquedas anidadas; mismo orden de empates (la ordenación estable se conserva).
- **D5:** el refresco de `lineage_tree`/`species_list` en la UI solo se rehace cuando cambia el registro (contador de versión), no por cuadro; sin cambio visible.
- **D6 (consulta, no incluida):** el historial `infinite` crece sin tope por fidelidad con vanilla; solo se toca con aprobación expresa.

## 3. Pruebas (sintéticas, sin `testdata/`)
- **T1 (falla hoy):** mundo pequeño con especies creadas artificialmente (registrar 5 000 especies extintas con > límite puntos, 20 vivos) y N ticks: el trabajo de `reconcile_species_counts` (contador de registros visitados expuesto con `cfg(test)`) no depende del número de especies extintas.
- **T2:** simulación acelerada de muchas horas de mundo con población baja (`World` pequeño, `advance_clock` con periodo de 5 min): el número de `records` visitados por tick y la longitud de `active` se mantienen acotados por la población; el coste por tick (conteo de operaciones, no tiempo de pared) a las 50 h no supera 1,1× el de la hora 1 con las mismas especies vivas.
- **T3:** `get`/`get_mut` con 10 000 registros: sin búsqueda lineal (el índice coincide con `iter().position` para todo id, antes y después de podar y de `restore_checkpoint`).
- **T4:** `log_stats_with` y `species_tree_cleanup` dan los mismos registros y la misma lista `active` que la implementación anterior (oráculo conservado) con 2 000 especies.
- **T5:** huella idéntica (`state_fingerprint`) tras 2 000 ticks con y sin el arreglo, serie y multihilo; save/load idéntico.
- **T6:** refresco de lineage en la UI: sin cambios en el registro, `lineage_tree` no se reconstruye entre cuadros (contador).
- Criterio de performance: `PhaseTimings` antes/después con el bench `--preset rich` y un registro sintético de miles de especies; sin regresión con registro pequeño.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Sonda de crecimiento `cfg(test)` (tamaños y registros visitados por componente) y tests T1-T2 que fallan hoy; lectura del código de los candidatos fuera del núcleo (autosave, acciones de UI, `PhaseTimings`, render) y resultado anotado en esta spec | — |
| 2 | H1/H2: índice id → posición en `SpeciesRegistry`; `reconcile_species_counts` O(vivos + activas) (T1-T3, T5) | — |
| 3 | H3: `log_stats_with` / `species_tree_cleanup` sin búsquedas anidadas (T4); acumuladores fuera del núcleo hallados en la etapa 1 | — |
| 4 | H5: refresco de lineage/especies por versión del registro (T6) | — |
| 5 | Cierre: `check.ps1`, hashes, `CHANGELOG.md`, índice | — |

Si una etapa se atasca se saca a su propia spec enlazada desde aquí.

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Antecedentes: SPEC-041 (cadáveres) y SPEC-042/046 (tps inconsistentes, tuner, niveles de coste) trataron el coste por población y por ritmo; ninguna miró estado que crece con el **tiempo de mundo**. SPEC-046 dejó sin explicar saltos de nivel del coste por tick; esta spec no los reclama.
Hashes de etapa y notas de auditoría: pendientes.
