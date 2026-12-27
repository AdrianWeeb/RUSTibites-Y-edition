# SPEC-047 — FollowTpsAndSaverRefresh

- **Estado:** cerrada
- **Rama:** `fix/spec-047-follow-tps-saver-refresh`
- **Ítem:** — (reporte del usuario: tps distintos en la misma sim al seguir un bibite; botón de refrescar el preview al guardar un escenario)

## 1. Objetivo y alcance
Dos errores reportados por el usuario (se tratan como confirmados, no se abre etapa de «medir si ocurre»):

**A. Seguir un bibite baja los tps.** Misma simulación, mismo x100: con el panel de información abierto y nada seleccionado, 641 tps (x32,05 sim/real, 30 fps); con un bibite seleccionado y seguido (inspector abierto, cono de visión dibujado), 474 tps (x23,69, 28 fps). −26 % de tps con los mismos fps.

**B. Guardar escenario: el botón de refrescar el preview (`ResetToPreview`) está roto y medio oculto.** En el formulario de guardado (editor de escenarios del menú y `ScenarioSaver` del mundo) solo asoma un trozo del botón en la esquina superior izquierda del marco del preview.

**Fuera de alcance:** el modo `--sim-thread` y el pool tuner (SPEC-042, SPEC-046); el botón «Upload new image» (sigue oculto, SPEC-016 D2); cambiar el contenido de la captura del preview.

## 1b. Auditoría (lectura de código, 2026-12-17)

### A. Por qué seguir un bibite cuesta tps
- Con la sim en el modo por defecto (ticks solapados), los ticks solo corren **a partir de `dispatch_overlapped_ticks`**, que se llama después de `advance`, `rebuild_scene` y `build_or_reuse_ui_frame` (`host/window.rs` ~1735-1772). Solo el dibujo y la espera de la pantalla corren a la vez que los ticks. Todo lo que el cuadro hace antes del reparto es **tiempo en serie**: a velocidad saturada los tps son ≈ ticks por cuadro / duración del cuadro, así que cada ms en serie baja los tps en proporción.
- SPEC-040 etapa 4 y SPEC-042 etapa 4 arreglaron la **contabilidad** (el hueco de los ticks y la regla de Minimum FPS ya no cuentan el tiempo de la UI: `note_ui_time`), pero ese tiempo sigue siendo tiempo de reloj en serie. No arreglaron el coste: por eso el síntoma vuelve.
- `App::watching_only` (`app/sim_editors.rs:19`) exige `selected.is_none()` y `!follow_selected`: con un bibite seleccionado o seguido el mundo nunca pasa al hilo de la sim, aunque se use `--sim-thread`.
- Trabajo extra en serie que solo existe con un bibite seleccionado y seguido (candidatos, por orden de sospecha; la etapa 1 los separa):
  1. UI: el inspector (varias pestañas, barras, valores que cambian cada tick) invalida `build_or_reuse_ui_frame` en cada cuadro y se reconstruye entero antes del reparto.
  2. Escena: `build_scene` (`render/mod.rs` ~984, ~1194) añade el cono de visión (`push_view_cone`) y, con Show Targets, `world.fov_targets(id)` y sus etiquetas; la cámara seguida se mueve cada cuadro, lo que fuerza a rehacer la selección de visibles.
  3. `advance`: `collect_selection` (cada 0,2 s, barato) y `sync_inspector_brain` (relayout solo al cambiar el objetivo): descartados como causa principal.
- Lo que **no** se sabe por lectura: cuántos ms aporta cada candidato. Por eso la etapa 1 deja ese reparto en `PhaseTimings`/`frame.log` y la etapa 2 corrige lo que domine.

### B. Por qué el botón sale roto y medio oculto
- `emit_saver_form` (`ui/ui_runtime/mod.rs` ~2291-2420) coloca `ResetToPreview` en `refresh_rect = [preview_x + 2, content_top + 38.1, 26, 26]`, dentro del marco del preview, y lo dibuja con el resto de la capa (`frame.draws.extend(layer.draws)`).
- **Después** empuja el `UiDraw::Pixels` de la captura (inset de 10 unidades dentro del marco, 380×380), que queda **encima** del botón: solo se ve la franja de 8 unidades que sobresale por la izquierda. Es el «(» del screenshot.
- El área de clic (`hit`, id `first + 4`) sí existe y ocupa el mismo rectángulo, pero el usuario no ve dónde pulsar. En el editor del menú, además, `EditorRefreshPreview` recoge el mismo escenario y produce una imagen idéntica (el test `the_save_form_of_the_scenario_editor_takes_its_picture_again` lo exige): sin cambio visible parece roto aunque funcione.
- SPEC-031 D2 ocultó el botón solo cuando `refresh == None`; nunca se comprobó el orden de dibujo con la captura puesta.

## 2. Contratos
- **D1 (orden de dibujo, B):** el botón de refrescar se dibuja **después** de la textura de la captura y entero, dentro del marco del preview y sin tapar la imagen más de lo que la ocupa su icono. Posición y tamaño: los del prefab de `Here/` (`ResetToPreview`) si el rect del prefab es visible; si no, esquina superior derecha del marco. Verificar en `Here/` antes de implementar.
- **D2 (clic, B):** el área de clic coincide con el rectángulo dibujado, con cualquier `UIScale` y relación de aspecto.
- **D3 (efecto visible, B):** al pulsarlo la captura se rehace con el estado actual (el escenario del editor o el mundo en pausa) y la textura cambia de identidad; el formulario sigue abierto. Si el resultado es idéntico, el botón muestra su estado pulsado (`tint_pressed`) al menos un cuadro: no hay otro feedback nuevo.
- **D4 (tps, A):** seleccionar y seguir un bibite no recorta los tps más de **un 5 %** frente a la misma sim sin selección y con el mismo panel abierto (medido por `PhaseTimings`/`frame.log` antes y después, regla de optimización de `AGENTS.md`).
- **D5 (Faithful, A):** ningún cambio altera `state_fingerprint` (serial y multihilo); solo cambia qué se construye en el visor y cuándo. Si alguna corrección exige una aproximación visual (p. ej. cono de visión con menos segmentos), va tras flag opt-in.
- **D6 (alcance de A):** el trabajo en serie de la UI y de la escena de un bibite seguido se reduce a lo que cambia (reutilizar el marco de UI del inspector entre cuadros mientras sus valores no cambien en pantalla; no rehacer lo estático). No se mueve el reparto de ticks (SPEC-044).

## 3. Pruebas (sintéticas, sin `testdata/`)
- **B1:** con captura puesta, en el frame de `emit_saver_form` el último `UiDraw` que cubre el rectángulo del botón es el botón, no la textura (a `UIScale` 1,0 y 0,75, y a 16:9 y 4:3).
- **B2:** el rect de `hit` del botón está contenido en el rect dibujado y no se solapa con el hit de otro control; ocurre igual en el saver del mundo y en el del editor del menú.
- **B3:** `EditorRefreshPreview` y `ScenarioSaver(ACTION_REFRESH)` rehacen la captura tras cambiar el escenario/mundo (la imagen nueva difiere de la anterior) y mantienen el formulario abierto.
- **A1:** con un mundo sintético y un modelo de máquina (`model_tick_secs`/`model_beside_secs`), cuadros con bibite seguido y sin él dan los mismos ticks por cuadro cuando el coste de UI/escena en serie es el mismo; y el tiempo en serie del cuadro seguido se registra por fase.
- **A2:** el marco de UI del inspector se reutiliza entre dos cuadros sin cambios visibles y se reconstruye cuando cambia un valor mostrado.
- **A3:** `state_fingerprint` tras N ticks idéntico con y sin selección/seguimiento (D5).
- Criterio numérico (A): bench de cuadros con `RUSTIBITES_LOG_FRAMES=1`, mismo mundo, seguido vs. sin seguir: fases `advance`/`scene`/`ui` y tps antes y después en la sección 6.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | B: orden de dibujo y posición del botón de refrescar, clic, feedback + tests B1-B3 | etapa 1 (ver registro) |
| 2 | A: reparto del coste en serie de un cuadro con bibite seguido (`frame.log` por fase, comparación seguido/no seguido) y tests A1 | — |
| 2b | A: flag de ventana `--follow-first` (selecciona y sigue al primer bibite vivo) + A/B de 2 arranques con `frame.log` (fases `advance`/`scene`/`ui`/`draw`/`present`/`join`) con la máquina libre | etapa 2b (ver registro) |
| 3a | A: el hilo de ticks no debe caer en núcleos E (prioridad/QoS de hilo en `bibites-sysprobe`, sin afinidad) + A/B antes/después | etapa 3a (ver registro) |
| 3b | A: coste en serie del cuadro seguido (UI del inspector + ~1,7 ms sin atribuir) + tests A2-A3 y medición antes/después | — |

Si la etapa 3 resulta ser mayor de lo previsto (p. ej. llevar la selección al hilo de la sim), se saca a su propia spec enlazada desde esta, y esta cierra con lo que sí corrigió.

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde (B1/B2 y la sonda; A2/A3 no se escribieron, ver cierre)
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` (si aplica) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

- **Etapa 1:** el botón se dibuja en una segunda pasada sobre la captura (esquina superior derecha del marco; `Here/` no tiene rect de `ResetToPreview`, se usó el plan B de D1) y el clic usa el rectángulo dibujado (con UI Scale 0,75 antes no coincidía). Test `saver_form_draws_reset_to_preview_over_the_picture` (B1/B2). B3 solo cubierto por el test existente de SPEC-043; D3 sin feedback propio (el tinte de pulsado general ya aplica). `check.ps1` exit 0.
- **Etapa 2 (medición en proceso, 2026-12-17):** sonda `ui/ui_runtime/follow_cost_probe.rs` (`#[ignore]`; `cargo test --release -p bibites-view follow_cost_probe -- --ignored --nocapture --test-threads=1`): mundo de 800 bibites, 300 cuadros por estado con un tick entre cuadros, mediana en µs de `rebuild_scene` y `build_frame` (1920×1080). Máquina compartida con otro chat (sin otro `rustibites`/`cargo` activo durante la medición; carga base ~43 %).

  | Estado | escena | UI |
  |---|---|---|
  | nada seleccionado, panel Information | 22 | 156–165 |
  | seleccionado + seguido, pestaña Stats | 11 | 990 |
  | … Genes | 10 | 754 |
  | … Brain | 11 | 737 |

  Lectura: seguir un bibite añade **0,6–0,85 ms** de trabajo en serie por cuadro (UI del inspector, que no se reutiliza), y la escena no sube. A 30 fps eso es ~2-3 % de un cuadro de 33 ms: **no explica** −26 % de tps (≈8 ms por cuadro). Los candidatos 1 y 2 de §1b quedan como contribución menor (se corregirá la UI del inspector solo si compensa), no como causa principal. El núcleo no sabe de la selección (`bibites-core` no la referencia), así que el coste de un tick no cambia: la diferencia está en cuántos ticks caben por cuadro o en el coste del dibujo/presentación del cuadro seguido. Eso no se ve sin ventana: falta un A/B con `frame.log` en el visor real (hace falta un flag de ventana para seleccionar y seguir al primer bibite al arrancar, y una partida del usuario; ver etapa 2b).

- **Etapa 2b (A/B en ventana real, 2026-12-17, `Drifting Scenario.zip`, x100, 3 arranques de 40 s por tanda, máquina sin otros procesos del proyecto; `tick_cost_runs.ps1 [-FollowFirst]`).**
  - Núcleo del hilo que ticka: en **2 de 6 arranques cayó en un núcleo E** (cpu 13 y 15) y el tick costó el doble: 1.323-1.455 µs/tick frente a 670-690 µs en núcleos P. Pasó igual sin seguir (2 de 3) y siguiendo (1 de 3): **no depende del seguimiento**. Es la causa de «misma sim, distintos tps» (primer punto del reporte) y reabre la hipótesis 2 de SPEC-046 (allí no se vio; aquí sí).
  - Seguimiento en núcleo P (ticks/cuadro iguales, 42): sin seguir 33,9 fps, ui 0,32 ms, 1.437 tps; siguiendo 29,8 fps, **ui 2,15 ms** (+1,8 ms, 6 veces lo de la sonda: el inspector real con barras y texto cuesta más que el de la sonda), 1.240 tps (**−14 %**). El tiempo de los ticks (`join` ≈ 28 ms) no cambia; el cuadro se alarga ~4 ms, de los que la UI explica 1,8 y ~1,7 ms más no están en ninguna columna del log. Mecanismo: los ticks por cuadro están acotados por el hueco, así que todo ms en serie se suma al cuadro y baja los tps en proporción.
  - Conclusión: **dos causas**: (1) el hilo de ticks cae en núcleos E (hasta 2× de coste, independiente del seguimiento); (2) seguir cuesta ~2 ms de UI en serie + ~1,7 ms sin atribuir por cuadro (−14 % en P). Etapa 3 corrige las dos: (3a) pedir al SO que el hilo de ticks no vaya a núcleos de eficiencia; (3b) bajar el coste de la UI del inspector y atribuir los ~1,7 ms.

- **Etapa 3a:** `bibites_sysprobe::prefer_fast_cores()` (prioridad por encima de lo normal y sin limitación de velocidad de ejecución del hilo; es una petición, no una afinidad) se llama al arrancar el hilo de `tick_overlap` y el de `sim_thread`; `RUSTIBITES_DEBUG_NO_FAST_CORES=1` la omite para comparar. Test `the_thread_can_ask_for_a_fast_core`. **A/B (6 arranques de 30 s por tanda, `Drifting Scenario.zip`, x100, sin seguir):** con la petición, 6 de 6 en núcleo P, 678-710 µs/tick; sin ella, 5 de 6 en núcleo E (69-81 % del tiempo), 1.038-1.156 µs/tick (+50 %), 1 en P (773 µs). `check.ps1` exit 0.

- **Cierre (2026-12-17):** cerrada por decisión del usuario con la etapa 3b sin hacer. Resuelto: B (botón del preview) y la variación de tps entre arranques (hilo de ticks en núcleos E, 3a). **No cumplido:** D4 (seguir un bibite no recorta más del 5 %): en núcleo P sigue en −14 % (UI del inspector +1,8 ms por cuadro y ~1,7 ms sin atribuir); tests A2/A3 y la reutilización del marco de UI del inspector (D6) no se hicieron. Sin spec de continuación abierta; la sonda `follow_cost_probe` y `--follow-first` / `-FollowFirst` quedan para retomarlo.
