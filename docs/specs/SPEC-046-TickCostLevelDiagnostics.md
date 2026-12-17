# SPEC-046 — TickCostLevelDiagnostics

- **Estado:** cerrada
- **Rama:** `feat/spec-046-tick-cost-diagnostics`
- **Ítem:** — (SPEC-023 etapa 8: modo lento intermitente de `--sim-thread`; y saltos de nivel del coste por tick vistos en el modo por defecto)

## 1. Objetivo y alcance
Poder **diagnosticar** los cambios de nivel del coste por tick con un solo arranque afectado, **en los dos modos** (`--sim-thread` y el modo por defecto con ticks solapados). El log por segundo debe decir en qué núcleo corre el hilo que ticka, qué decide el pool tuner y cuánto cuesta el tick en ese hilo. La corrección, si la causa se encuentra, va en una spec nueva enlazada desde esta.

Antecedentes:
- SPEC-023 etapa 8: en 1 de 8 arranques con `--sim-thread`, tick de 15 ms (63-74 tps) frente a 9 ms durante toda la ejecución; no volvió en 34 arranques ni en 30 `bench`. No se registró el estado del pool tuner.
- Log por defecto del 2026-12-17 (2,5 M de ticks, un solo arranque): µs por tick y bibite entre 1,0 y 3,5 a trozos (p. ej. 1,8 → 3,2 → 1,7 con ~500 bibites; 3,2-3,5 con ~920) y **sin ningún cambio de modo del pool** después del tick 139 k. Estimación a partir de `join` / ticks por cuadro, no medida por fase.

**Fuera de alcance:** arreglar la causa; cambiar el reparto de ticks (SPEC-044) o el tuner (SPEC-042).

## 2. Hipótesis a separar
1. El pool tuner se queda en un modo peor (SPEC-042 4b mitigó la re-medición; sin comprobar contra este caso).
2. El hilo que ticka cae en un núcleo de eficiencia (CPU híbrida i7-13620H; el visor no fija prioridad ni afinidad).
3. Competencia entre hilo de ticks, ventana y pool.
4. Estado de energía/frecuencia de la CPU.
5. Cambio real de carga del mundo (más contactos o pellets) que la estimación por bibite no recoge; se descarta con el coste por fase de `PhaseTimings` en el log.

## 3. Contratos
- **D1:** `scripts\play.ps1 -Log` admite `-SimThread`; el log lleva la ruta (`loop`, `overlap` o `sim-thread`), ya existente.
- **D2:** con `RUSTIBITES_LOG_FRAMES=1` cada línea añade, para el hilo que ticka y para el de la ventana: índice de CPU y si es núcleo P o E (donde el SO lo diga); modo del pool tuner y coste medido por brazo; ticks y ms por tick del hilo que ticka; frecuencia de la CPU; coste por fase de `PhaseTimings`. En plataformas sin soporte el campo sale como `n/a`.
- **D3:** la instrumentación no cambia `state_fingerprint` ni el ritmo de ticks (Faithful bit-exacto, serial y multihilo) y no cuesta nada con el log apagado.
- **D4:** `scripts\tick_cost_runs.ps1 -Runs N` (N de 1 a 16, por defecto 4) repite N arranques con el mismo mundo y motor, en el modo elegido, y deja un resumen por arranque (µs por tick, núcleo, modo del tuner) y una marca de «nivel alto» cuando un arranque supera 1,4× la mediana de los demás.
- **D5 (opcional, tras capturar):** experimentos de control con flags de depuración: fijar afinidad a núcleos P, forzar el tuner a un modo.

- **D6 (añadido tras la primera captura):** `tick_cost_runs.ps1 -Speed X` fija la velocidad inicial del motor (`--speed X`). La marca de nivel alto solo compara arranques de la misma velocidad: cada velocidad se lanza en una invocación aparte.

## 4. Pruebas (sintéticas, sin `testdata/`)
- Formato de la línea de log: campos nuevos presentes en las tres rutas y ausentes con el log apagado.
- Con y sin instrumentación, `state_fingerprint` tras N ticks es idéntico (D3).
- El estado del tuner expuesto coincide con el del mundo tras un cambio de modo forzado.
- El resumen del script marca el nivel alto sobre un log sintético con un arranque a 1,6× y no marca uno a 1,2×; N fuera de 1-16 se rechaza.

## 5. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | D1 y D2: `-SimThread` en `play.ps1`; núcleo/CPU, tuner, ms por tick y fases en el log de las tres rutas | `fc6badc` |
| 2 | D4: script de repeticiones y resumen (`tick_cost_runs.ps1`, análisis en `tick_cost_analysis.ps1`); captura de arranques por el usuario | etapa 2: `9bd8ef1`; captura: pendiente |
| 3 (`5dd77ef`) | Experimento de velocidad fija (ver registro: x1, x5, x20 y x60, en las dos rutas) y diagnóstico con los datos (D5 si hace falta); informe y spec de corrección enlazada | — |

## 5b. Cómo capturar los arranques (usuario)
Un arranque abre el visor de verdad, lo deja el tiempo pedido y lo cierra solo. No toques la ventana mientras corre (ni la muevas, minimices o cambies de pestaña): el objetivo es ver el coste del tick en reposo.

1. Cierra otros programas pesados. Misma máquina, mismo estado de energía (enchufado y plan de energía igual) en todos los arranques.
2. Modo por defecto, 4 arranques de 60 s con el mismo mundo:
   `powershell -ExecutionPolicy Bypass -File scripts\tick_cost_runs.ps1 -Runs 4 -Seconds 60 -Save ruta\al\mundo.zip`
3. Modo `--sim-thread`, mismo mundo: igual añadiendo `-SimThread`.
4. Recomendado: 4 arranques por modo (hasta 16 con `-Runs`); si un modo no muestra nivel alto en 4, repetir otra tanda a otra hora. 60 s dan ~60 muestras por arranque; con `-Seconds 120` el nivel alto intermitente se ve mejor.
5. Cada tanda deja `target\tick-cost\<fecha>\run-NN.log` y `summary.txt`. Para resumir logs ya existentes: `scripts\tick_cost_runs.ps1 -Analyze a.log,b.log`. Sin lanzar nada: `-DryRun`.

Qué mirar en el resumen (una línea por arranque):
- `us/tick`: coste medio ponderado por ticks; `HIGH LEVEL` = más de 1,4× la mediana de los demás arranques (no se marca con 1 arranque). `us/tick/bibite` descarta que sea solo la población.
- `ticker cpu N [P x%, E y%]`: núcleo del hilo que ticka y qué parte de los segundos estuvo en P o E (hipótesis 2). Un arranque alto con E alto apunta a ella.
- `tuner modo (x% de los segundos)`: brazo del pool al que se quedó (hipótesis 1); comparar el del arranque alto con los normales.
- `top phases`: las tres fases que más cuestan; si en el arranque alto todas suben por igual es el reloj/núcleo (hipótesis 2 o 4), si sube una sola es carga del mundo (hipótesis 5). Las 17 fases por segundo siguen en el log.

## 6. Criterio de cierre
- [x] Pruebas de la sección 4 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] Causa documentada (o descartada con datos) en esta spec; `docs/CHANGELOG.md` y `PARITY_REMAINING.md` al día si aplica
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 7. Registro
Hashes de etapa y notas de auditoría.

- **Etapa 1 (`fc6badc`):** `play.ps1 -Log -SimThread` pasa `--sim-thread` y lo anuncia; sin él quita `RUSTIBITES_SIM_THREAD` del entorno. Crate nuevo `bibites-sysprobe` (aísla el único `unsafe`, de solo lectura: `GetCurrentProcessorNumber`, `GetSystemCpuSetInformation` para la clase de eficiencia, `CallNtPowerInformation` para el reloj; `n/a` fuera de Windows). `app/tick_probe.rs`: cada ruta (`loop` en `advance`, `overlap` en `run_batch`, `sim-thread` en el worker) anota por tanda ticks, ns, CPU/núcleo, modo y coste por brazo del tuner y `PhaseTimings`; con el log apagado es una lectura atómica relajada por tanda (sin reloj, sin cerrojo). La línea por segundo añade `ticker: … | window: … | tuner: … | phases ms/tick: …`. Tests: formato en las tres rutas y ausente con el log apagado, fingerprint y ticks idénticos con y sin sonda, estado del tuner igual al del mundo tras forzar el nivel inicial (0-3), `-SimThread` en el lanzador, parseo de CPU sets. Notas: el reloj (`CurrentMhz`) es el que declara el SO por CPU lógica y puede ser el mismo para todas; la CPU de la ventana es la del instante del informe. Etapas 2-3 pendientes.
- **Etapa 2 (`9bd8ef1`):** `scripts\tick_cost_runs.ps1 -Runs N` (1-16, por defecto 4; fuera de rango sale con código 2) lanza N arranques con `Invoke-RustibitesViewer`, que gana `-Seconds` (cierra el visor al terminar: cierra la ventana y fuerza a los 5 s) y `-LogPath`; log por arranque en `target\tick-cost\<fecha>\`. El análisis vive aparte en `scripts\tick_cost_analysis.ps1` (funciones puras que parsean la línea `ticker: … | tuner: … | phases …`; media ponderada por ticks, núcleo y tipo más frecuentes, modo del tuner, tres fases dominantes, nivel alto = coste > 1,4 × mediana de los demás); `-Analyze` resume logs existentes y `-DryRun` imprime los comandos. Tests sintéticos en `crates/bibites-view/tests/tick_cost_runs.rs`: 1,6× marcado y 1,2× no, un solo arranque nunca marcado, log vacío / sin línea nueva / ausente sin romper, N fuera de 1-16 rechazado, un comando por arranque con el modo elegido. No se lanzó el visor real ni benches; el cierre temporizado se probó a mano con un ejecutable falso. Captura de datos por el usuario y etapa 3 pendientes.

- **Primera captura (2026-12-17, 4 arranques por modo, 60 s, `Drifting Scenario.zip`).** Los arranques marcados «alto» (2 y 4 por defecto, 2 con `--sim-thread`; 1,5-1,9× la mediana) son justo los que corrieron a x1: ~1.000 ticks en 50 s, frente a 25.000-31.000 en los demás (x20-x60, velocidad que no fijó el script). A x1 ≈ 2,4 ms/tick, a velocidad alta ≈ 1,5 ms/tick (la proporción de 1,6× de SPEC-023). Ocurre en las dos rutas; los arranques lentos corrieron en núcleos P al 100 %; el tuner estuvo en `inline` sin cambios y con `inline` como brazo más barato; las fases suben juntas (1,3-1,6×). El campo de MHz marcó 1520/2400 casi siempre, también en los rápidos: no informa. Hipótesis nueva (no demostrada): a ritmo bajo el hilo ticka y duerme ~50 ms, y el coste por tick sube por el estado de la CPU y la caché fría entre ticks. La marca de nivel alto de la etapa 2 mezclaba velocidades distintas (de ahí D6). Un segundo con 44 ticks a 15,7 ms/tick en el arranque 1 por defecto queda por mirar.
- **Experimento de la etapa 3:** mismo mundo, `-Speed` 1, 5, 20 y 60, en las dos rutas, 3 arranques de 40 s por celda. Se espera, si la hipótesis del ritmo es cierta, un coste por tick que baja al subir la velocidad y se estabiliza al saturar; si no baja, la hipótesis se descarta.
- **Experimento de velocidad fija (2026-12-17, `Drifting Scenario.zip`, 3 arranques de 40 s por celda, ms/tick medio).** Modo por defecto: x1 2,29 · x5 1,95 (1,62-2,17) · x20 1,39 · x60 1,36; dentro de cada celda la dispersión es de ±5 % salvo x5. El coste por tick baja ~1,7× al subir el ritmo y se estabiliza al saturar: la hipótesis del ritmo se confirma en esta ruta (en reposo entre ticks el coste sube; el efecto es de ritmo, no una avería). `--sim-thread`: x1 1,90 · x5 1,69-2,43 · x20 1,97 · x60 1,53-2,00 (13.340-18.152 ticks en 30 s frente a ~19.000 del modo por defecto). A velocidad saturada es entre 1,1× y 1,5× más lento que el modo por defecto y su dispersión entre arranques es 5× mayor (x60: 1,53/1,79/2,00; x5: 1,69/2,43/2,36), con las fases subiendo juntas (physics 0,71-0,92 frente a 0,62). Descartado con datos: núcleo E (todos los arranques en P), tuner atascado (`inline` en todos, sin cambios, y es el brazo más barato), compartir núcleo físico con el hilo de la ventana (coste igual con y sin compartirlo), frecuencia (el campo de MHz no varía). Conclusión provisional: (1) el «nivel alto» a x1 es el efecto del ritmo y no un fallo; (2) `--sim-thread` tiene un coste por tick mayor y más variable que el modo por defecto a velocidad saturada, que es el modo lento de SPEC-023; su causa sigue sin demostrar. Candidatas para la spec de corrección: el hilo de ticks compite con el trabajo de publicar escenas y con la ventana, o la variación de colocación del hilo entre arranques. Un experimento siguiente (otra spec o D5): `--sim-thread` a x60 con la publicación de escenas desactivada y con afinidad fijada.
- **D5 implementado (`5dd77ef`):** `RUSTIBITES_DEBUG_NO_PUBLISH=1` (el worker ticka y no construye snapshots; `SimThread::set_no_publish`) y `RUSTIBITES_DEBUG_PIN_CPU=N` (el worker se fija a la CPU lógica N con `bibites_sysprobe::pin_current_thread`, que dice en stderr si lo logró); `tick_cost_runs.ps1 -NoPublish -PinCpu N`. Tests: sin publicar hay ticks y ningún snapshot y vuelve a publicar al permitirlo; un hilo fijado se queda en su CPU y una CPU absurda se rechaza; los controles llegan al entorno del visor solo si se piden. `scripts\check.ps1` exit 0.
- **Experimento D5 (2026-12-17, `--sim-thread`, x60, 3 arranques de 40 s por celda, ms/tick medio):** base 1,37 (1,34-1,42) · sin publicar 1,29 (1,28-1,30) · fijado a la CPU 4 1,42 (1,38-1,48) · ambos 1,65 (1,52-1,86) · modo por defecto 1,35 (1,24-1,50). Lectura: publicar escenas cuesta ~6 % de la tanda (en la franja del 2-12 % de SPEC-023) y no explica 1,5-2,0 ms; fijar el hilo no ayuda y combinado empeora (se quita al SO la libertad de moverlo); **el modo lento no apareció en esta tanda**: la base de `--sim-thread` a x60 dio 1,34-1,42, igual que el modo por defecto, mientras en la tanda anterior de la misma sesión había dado 1,53-2,00.
- **Cierre y diagnóstico.** (1) Los «niveles altos» a ritmo bajo son un efecto del ritmo, reproducible y medido (x1 ≈ 2,3 ms, saturado ≈ 1,36 ms en modo por defecto): no es una avería ni requiere código. (2) El modo lento de `--sim-thread` a velocidad saturada se vio en una tanda (1,5-2,0 ms, 5× más dispersión que el modo por defecto) y no en la siguiente con el mismo código y mundo; con el modo por defecto también hubo un arranque a 1,50. Eso apunta a una variación a nivel de máquina entre tandas (como el cambio de nivel de series enteras de SPEC-042) y no a un defecto de `--sim-thread`. Descartado con datos: núcleo E, tuner atascado, núcleo compartido con la ventana, frecuencia (el campo de MHz no discrimina), publicación de escenas como causa principal, afinidad. Sin demostrar: qué cambia a nivel de máquina entre tandas (carga de fondo, plan de energía, térmica). Límites: un solo mundo, una sola máquina, 3 arranques por celda. **Siguiente paso, si el modo lento reaparece:** capturar con `tick_cost_runs.ps1` y mirar a la vez la carga de fondo y el plan de energía; las herramientas están listas. No se abre spec de corrección: no hay un defecto de código atribuible.
