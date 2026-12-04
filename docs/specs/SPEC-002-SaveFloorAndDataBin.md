# SPEC-002 — SaveFloorAndDataBin

- **Estado:** aprobada
- **Rama:** `feat/spec-002-save-floor-databin`
- **Ítem:** CORE-P0-5 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Cerrar CORE-P0-5 (guardado/carga: parámetros de reto, regeneración de `data.bin` y suelo de versión `0.4.x`). La descripción del tablero está parcialmente desfasada; este borrador la contrasta con el código y con `Here/` y deja la etapa 1 para fijar qué queda de verdad.

**Verificado en `Here/` y en `crates/` (borrador, a reconfirmar en etapa 1):**
- **Suelo de versión.** `VersionTracker.cs`: `saveFilesChanges` llega hasta `0.3.0.0` y `0.4.0.0` con `canUpdateFromOlderVersion = false`; `CanUpdateFromVersion` solo rechaza lo anterior a `0.4` (y lo que rechace `BrainUpdater`). `SaveSystem.cs` l. 711-735: rechaza con error o avisa con "changes were made to the save files structure". Rust: `version::save_compat` ya replica el veredicto (`< 0.4` incompatible), pero el cargador aplica un suelo propio de `0.5`: `bundle.rs:565` y `lib.rs:1126` (`older than the supported floor 0.5`). Hueco: entre `0.4.0.0` y `0.5` el juego carga y el puerto rechaza.
- **Parámetros de reto.** `ChallengeParameters.cs` (`SaveState`/`LoadState`: `exit`, `scoringMetric`, `scoringArg`, `scoringHigh`, `star1-3`, `champion`). Rust ya los modela (`settings.rs`, `ChallengeParameters`; test `settings_i2.rs:56`). Falta confirmar el viaje completo `.bb8settings` → `World` → exportación sin pérdida (incluido `championSettings` y `isChallenge` de `scene`).
- **`data.bin`.** `SaveSystem.cs` l. 56-65: pila `DataLogger` → `BibiteTracker` → `GlobalLineageManager` (≥ `0.6.0.15`) → `ZoneManager` (≥ `0.6.0.10`); `DataLogger.SaveStateBin` = `progress: f32` + `nMinutes: i32` + pila (Graphs 7 grupos + `genesStreamGroup`). `DEVIATIONS.md` D11 y `datalog.rs`/`genes_log.rs`/`data_bin.rs` ya leen y regeneran Graphs, tracker, especies y zonas; D11 sigue diciendo que el flujo de genes y los bloques de saves antiguos "se conservan como se cargaron". Hay `GenesLog`, pero hay que verificar si la exportación lo regenera o lo copia (`bundle.rs:769` escribe `data_bin` tal cual).

**Fuera de alcance:** versiones `< 0.4` (el juego también las rechaza); `Here/` solo lectura; cambios de formato de `.bb8` más allá de lo que el juego escribe; capturas de pantalla del zip.

## 2. Contratos
- **D1 (propuesta):** el suelo de carga del puerto pasa de `0.5` a `0.4.0.0`, igual que `CanUpdateFromVersion`. Las migraciones de `migrate.rs` (cerebro `0.4.0.3`, genes, etc.) se aplican por umbral como hoy; lo que no se pueda migrar con fidelidad se rechaza con el mismo mensaje del juego, nunca se carga a medias. **Decisión abierta (1):** si la etapa 1 muestra que reproducir `0.4.x` exige datos que el puerto no puede verificar sin capturas de ese formato, el suelo se mantiene en `0.5` y se documenta como desviación en `DEVIATIONS.md` en lugar de cambiarlo.
- **D2 (propuesta):** `World` exporta los parámetros de reto tal como se cargaron (bit a bit en JSON canónico) y, si el usuario los edita en el editor de escenario, los reescribe con el esquema de `ChallengeParameters.SaveState`.
- **D3 (propuesta):** la exportación regenera `data.bin` completo desde el estado vivo (`DataLogger`, tracker, especies, zonas y flujo de genes) en el orden y con las versiones de la pila de `SaveSystem.cs`; solo se copian como se cargaron los bloques desconocidos de saves antiguos (D11). Con `data.bin` ausente o vacío se escribe uno nuevo válido, no se omite. **Decisión abierta (2):** alcance del flujo de genes (regenerar vs. mantener copia) según el hallazgo de etapa 1.
- **D4:** `data.bin` no afecta a la simulación: ninguna etapa cambia el fingerprint dorado ni el determinismo serial/multihilo.

## 3. Pruebas
Sintéticos (sin `testdata/`), en `crates/bibites-io/tests/synthetic_ci.rs` y `save_coverage.rs`:
1. **Suelo:** un bundle sintético con `version = "0.4.2.1"` carga (D1) y uno con `0.3.x` falla con el mensaje del juego; `save_compat` y el cargador coinciden para todo el rango `0.3`-`0.6.3.1`.
2. **Reto:** `.bb8settings` sintético con `challenge` completo (`exit`, métrica con argumento, `scoringHigh`, 3 estrellas, `champion`) → carga → exporta → recarga: igualdad estructural sin pérdida.
3. **`data.bin`:** mundo sintético con N ticks → exporta → recarga → exporta: bytes iguales (idempotencia); y `data.bin` regenerado ≠ copia cuando el estado vivo cambió (la historia crece, `nMinutes` y `progress` avanzan).
4. **Compat:** `data.bin` de un save con bloque desconocido se conserva sin pérdida (regresión de D11).
5. Migración `0.4.x` → actual sin pérdida de datos (solo si D1 se mantiene).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: suelo `0.4` vs `0.5` (cargador, `migrate.rs`, `BrainUpdater`), viaje de `ChallengeParameters` y qué bloques de `data.bin` se regeneran frente a se copian; resolver decisiones abiertas 1 y 2 y reescribir D1-D3 | — |
| 2 | Parámetros de reto: cierre de huecos del viaje carga/exportación + test 2 | — |
| 3 | Regeneración de `data.bin` (flujo de genes si procede) + tests 3-4 | — |
| 4 | Suelo de versión `0.4.x` y migraciones asociadas + tests 1 y 5 (o desviación documentada) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas (fingerprint dorado intacto; `bibites-io/src/` sin archivos masivos nuevos)
- [ ] `docs/PARITY_REMAINING.md` (CORE-P0-5, descripción corregida), `docs/DEVIATIONS.md` (D11) y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
