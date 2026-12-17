# SPEC-046 — TickCostLevelDiagnostics

- **Estado:** en curso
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

## 4. Pruebas (sintéticas, sin `testdata/`)
- Formato de la línea de log: campos nuevos presentes en las tres rutas y ausentes con el log apagado.
- Con y sin instrumentación, `state_fingerprint` tras N ticks es idéntico (D3).
- El estado del tuner expuesto coincide con el del mundo tras un cambio de modo forzado.
- El resumen del script marca el nivel alto sobre un log sintético con un arranque a 1,6× y no marca uno a 1,2×; N fuera de 1-16 se rechaza.

## 5. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | D1 y D2: `-SimThread` en `play.ps1`; núcleo/CPU, tuner, ms por tick y fases en el log de las tres rutas | `fc6badc` |
| 2 | D4: script de repeticiones y resumen; captura de arranques por el usuario | — |
| 3 | Diagnóstico con los datos (D5 si hace falta); informe y spec de corrección enlazada | — |

## 6. Criterio de cierre
- [ ] Pruebas de la sección 4 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] Causa documentada (o descartada con datos) en esta spec; `docs/CHANGELOG.md` y `PARITY_REMAINING.md` al día si aplica
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 7. Registro
Hashes de etapa y notas de auditoría.

- **Etapa 1 (`fc6badc`):** `play.ps1 -Log -SimThread` pasa `--sim-thread` y lo anuncia; sin él quita `RUSTIBITES_SIM_THREAD` del entorno. Crate nuevo `bibites-sysprobe` (aísla el único `unsafe`, de solo lectura: `GetCurrentProcessorNumber`, `GetSystemCpuSetInformation` para la clase de eficiencia, `CallNtPowerInformation` para el reloj; `n/a` fuera de Windows). `app/tick_probe.rs`: cada ruta (`loop` en `advance`, `overlap` en `run_batch`, `sim-thread` en el worker) anota por tanda ticks, ns, CPU/núcleo, modo y coste por brazo del tuner y `PhaseTimings`; con el log apagado es una lectura atómica relajada por tanda (sin reloj, sin cerrojo). La línea por segundo añade `ticker: … | window: … | tuner: … | phases ms/tick: …`. Tests: formato en las tres rutas y ausente con el log apagado, fingerprint y ticks idénticos con y sin sonda, estado del tuner igual al del mundo tras forzar el nivel inicial (0-3), `-SimThread` en el lanzador, parseo de CPU sets. Notas: el reloj (`CurrentMhz`) es el que declara el SO por CPU lógica y puede ser el mismo para todas; la CPU de la ventana es la del instante del informe. Etapas 2-3 pendientes.
