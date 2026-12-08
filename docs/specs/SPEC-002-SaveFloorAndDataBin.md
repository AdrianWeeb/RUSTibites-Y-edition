# SPEC-002 — SaveFloorAndDataBin

- **Estado:** cerrada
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
- **D1:** el suelo de carga baja de `0.5` a `0.4.0.0` (el de `VersionTracker.CanUpdateFromVersion`) en `bundle.rs:565` y `lib.rs:1126`, y `ensure_supported` deja de rechazar `0.4.x`. Se implementan las migraciones que el juego aplica por debajo de `0.5` y que el puerto no tiene (ver registro, etapa 1): `pelletSpawner` → zonas (`< 0.5a4`) y `plantGrowth` → `pelletGrowth` (`< 0.5.0.6`). La migración del cerebro `0.4.0.3` ya existe. Una `0.4.x` cuyo JSON no traiga los campos esperados falla con error explícito, nunca se carga a medias. Sin capturas `0.4.x`, la verificación es sintética a partir de las fórmulas del C#; si la etapa 4 descubre que el formato de bibites/huevos `0.4` exige datos no derivables de `Here/`, el suelo se queda en `0.5` y se documenta en `DEVIATIONS.md`.
- **D2:** los parámetros de reto ya se leen y escriben (`settings.rs` 1047-1141, esquema de `ChallengeParameters.SaveState`) y viajan en `settings_file` del bundle base; `WorldContents` no los lleva, así que un mundo sin bundle base los pierde. Se verifica el viaje `World` → exportación → recarga y se arregla solo lo que falle (p. ej. llevar `challenge` en `WorldContents` si el test 2 lo exige).
- **D3:** el flujo de genes ya se regenera (`DataLogger.save_state_bin` lo escribe; `spawner.rs:944` lo alimenta), por lo que la decisión abierta (2) se resuelve: no hay trabajo de genes. El hueco real es el de saves anteriores a `0.6.0.9` / `0.6.0.15` / `0.6.0.10`: `data_bin_for_save` reemplaza bloques por posición (`replace_block` devuelve `None` si faltan) y deja el resto en su formato antiguo, mientras el juego escribe siempre la pila completa en formato actual. Se escribe `data.bin` completo (`data_bin::assemble`) desde el estado vivo para cualquier save cargado, y solo los bloques desconocidos de una pila ya actual se conservan.
- **D4:** `data.bin` no afecta a la simulación: ninguna etapa cambia el fingerprint dorado ni el determinismo serial/multihilo.

## 3. Pruebas
Sintéticos (sin `testdata/`), en `crates/bibites-io/tests/synthetic_ci.rs` y `save_coverage.rs`:
1. **Suelo:** un bundle sintético con `version = "0.4.2.1"` carga (D1) y uno con `0.3.x` falla con el mensaje del juego; `save_compat` y el cargador coinciden para todo el rango `0.3`-`0.6.3.1`.
2. **Reto:** `.bb8settings` sintético con `challenge` completo (`exit`, métrica con argumento, `scoringHigh`, 3 estrellas, `champion`) → carga → exporta → recarga: igualdad estructural sin pérdida.
3. **`data.bin`:** mundo sintético con N ticks → exporta → recarga → exporta: bytes iguales (idempotencia); y `data.bin` regenerado ≠ copia cuando el estado vivo cambió (la historia crece, `nMinutes` y `progress` avanzan).
4. **Compat:** `data.bin` de un save con bloque desconocido se conserva sin pérdida (regresión de D11).
5. Migración `0.4.x` → actual sin pérdida de datos (incluye `pelletSpawner` con 1 y varios centros, y `plantGrowth`).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: suelo `0.4` vs `0.5`, viaje de `ChallengeParameters` y bloques de `data.bin` regenerados frente a copiados; decisiones resueltas y D1-D3 reescritas | `36d6922` |
| 2 | Parámetros de reto: cierre de huecos del viaje carga/exportación + test 2 | `b76bc46` |
| 3 | Regeneración de `data.bin` para saves anteriores a `0.6.0.15` + tests 3-4 | `84f0d84` |
| 4 | Suelo `0.4.0.0`, migraciones `pelletSpawner` y `plantGrowth` + tests 1 y 5 (o desviación documentada) | `cef19c1` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas (fingerprint dorado intacto; sin archivos nuevos en `src/`; `bundle.rs` sigue bajo ~3500 LOC de producción)
- [x] `docs/PARITY_REMAINING.md` (CORE-P0-5, descripción corregida), `docs/DEVIATIONS.md` (D11) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
### Etapa 1 — auditoría (sin cambios de código)
| Tema | En C# (`Here/`) | En Rust | Hallazgo / acción |
|---|---|---|---|
| Suelo | `VersionTracker.CanUpdateFromVersion`: solo rechaza `< 0.4` (`0.4.0.0` y `0.3.0.0` con `canUpdateFromOlderVersion = false`); `BrainUpdater.CanUpdateFromVersion` | `version::save_compat` ya igual; cargador con suelo propio `0.5` (`bundle.rs:565`, `lib.rs:1126`, comentario "tier T2") | hueco `0.4.x`; baja el suelo (D1) |
| `pelletSpawner` → zonas | `SaveSystem.cs` l. 750-770 (`< 0.5a4`): radio y centros (`/ SimulationSize`) → zonas `Zone n`, más zona "global" si hay > 1 centro (`radiusRelative = 1`, `fertility = -1.5`) | no existe (sin coincidencias de `pelletSpawner` en `crates/`) | migración nueva (etapa 4) |
| `plantGrowth` | `SerializationHelper.cs` l. 323 (`< 0.5.0.6`): `pelletGrowth = plantGrowth.Value` | no existe | migración nueva (etapa 4) |
| Cerebro `0.4.0.3` | `BrainUpdater.cs` l. 442 | `migrate.rs` l. 125 (+28/+4 entradas) | ya cubierto |
| Marcadores `0.4.2.1`, `0.5.0.1`, `0.5.0.4` | solo aparecen en `saveFilesChanges` (aviso "changes were made"), sin código asociado | `save_compat` devuelve `Updated` | sin trabajo |
| Reto | `ChallengeParameters.SaveState/LoadState` | `settings.rs` 1047-1141; `settings_i2.rs` cubre la carga; el JSON de guardado se reescribe desde `settings_file` del bundle base | `WorldContents` no lleva `challenge` (D2) |
| `data.bin`: Graphs, tracker, especies, zonas | pila de `SaveSystem.Start` | regeneradas (`data_bin_for_save`, `step.rs` 1170) | cubierto (D11) |
| `data.bin`: genes | `DataLogger.genesStreamGroup` | `datalog.rs` 660-700 lo guarda y `spawner.rs:944` lo alimenta | cubierto; `PARITY_REMAINING.md` y D11 desfasados |
| `data.bin` de saves antiguos | el juego escribe siempre la pila actual | bloques reemplazados por posición; el resto queda en formato antiguo | hueco (D3, etapa 3) |

`PARITY_REMAINING.md` (CORE-P0-5) y `DEVIATIONS.md` D11 se corrigen al cerrar la spec.

### Etapa 2 — parámetros de reto
- `challenge: Option<ChallengeParameters>` en `WorldContents`, `World` y `ScenarioData` (`bibites-core`). `bibites-io` lo rellena al cargar save y escenario y lo escribe en `settings_file` al exportar ambos; antes solo sobrevivía si la exportación partía del bundle original.
- Test 2 `challenge_parameters_survive_world_export_round_trip` (`synthetic_ci.rs`): rojo antes del cambio, verde después. Gate `scripts\check.ps1` exit 0.

### Etapa 3 — `data.bin` completo al exportar
- `World::data_bin_for_save` (`world/step.rs`): si el `data.bin` cargado se puede enmarcar, escribe siempre los cuatro bloques (Graphs, tracker, especies, zonas) desde el estado vivo, como la pila de `SaveSystem.Start`, y conserva solo los bloques más allá del cuarto. Antes reemplazaba por posición y dejaba sin escribir los bloques que el save antiguo no tenía.
- Sin `data.bin` cargado y sin historia no se escribe ninguno (como hoy): el juego lo admite (`SaveSystem.cs` l. 862, `if (array != null)`), por lo que no se cumple el "se escribe uno nuevo válido" del borrador.
- Un `data.bin` que el núcleo no puede enmarcar se devuelve intacto, no se pierde.
- Test (`world/tests.rs`) `a_save_from_an_older_stack_exports_the_whole_current_stack` (tests 3-4 de la sección 3, a nivel de núcleo): rojo antes (2 bloques) y verde después; cubre pila antigua de 2 bloques, idempotencia (recarga y reescritura igual) y bloque desconocido conservado.

### Etapa 4 — suelo `0.4.0.0` y migraciones
- `version::ensure_loadable` (nuevo) aplica `save_compat`: solo rechaza lo anterior a `0.4`, con el mensaje del juego ("incompatible with the present version"). Lo usan `load_save_bundle` (`bundle.rs`) y `ensure_supported` (`lib.rs`, plantillas y `.bb8`), que mantiene su rechazo de versiones posteriores a la actual. Los suelos propios `0.5` desaparecen. `read_scenario_card` conserva `0.5.1` (el juego oculta los escenarios anteriores, `ScenarioItemReference.cs` l. 41).
- `migrate_before_0_5` (`bundle.rs`): `< 0.5a4`, `scene.pelletSpawner` → zonas (zona global `radiusRelative = 1`, `fertility = -1.5` si hay más de un centro, luego `Zone n` con radio y posición `/ SimulationSize`); falta de `pelletSpawner` o de sus campos es error explícito. `< 0.5.0.6`, `plantGrowth` → `pelletGrowth` (leído de `independents` o de la raíz, como `settingsJSON["independents"] ?? settingsJSON`).
- Decisión abierta (1) resuelta en el sentido de bajar el suelo: el formato de bibites y huevos `0.4` pasa por las migraciones de genes y cerebro que ya existen (`migrate.rs`, umbral `0.4.0.3`). No hay captura `0.4.x` que lo confirme: la verificación es sintética (`crates/bibites-io/tests/save_floor.rs`), a partir de las fórmulas del C#; las desviaciones posibles son las de arriba. Una `0.4.x` real con otro formato de entidad fallaría con error explícito, no se cargaría a medias.
- Tests (`save_floor.rs`): suelo coherente con `save_compat` para `0.3.0.0`…`0.6.3.1` (test 1); `pelletSpawner` con 1 y 2 centros, sin spawner y desde `0.5a4` (test 5); `plantGrowth` por debajo y por encima de `0.5.0.6` (test 5). Rojos antes del cambio (suelo `0.5`, sin migraciones), verdes después.
