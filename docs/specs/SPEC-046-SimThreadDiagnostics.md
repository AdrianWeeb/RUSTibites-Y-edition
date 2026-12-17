# SPEC-046 — SimThreadDiagnostics

- **Estado:** borrador
- **Rama:** `feat/spec-046-sim-thread-diagnostics`
- **Ítem:** — (SPEC-023 etapa 8: modo lento intermitente de `--sim-thread` sin causa conocida)

## 1. Objetivo y alcance
Poder **diagnosticar** el modo lento intermitente de `--sim-thread` con un solo arranque lento: el log por segundo debe decir en qué núcleo corre el hilo de simulación, qué decide el pool tuner y cuánto cuesta el tick en ese hilo. La corrección, si la causa se encuentra, va en una spec nueva enlazada desde esta.

Antecedentes: SPEC-023 etapa 8 vio, en 1 de 8 arranques, un tick de 15 ms (63-74 tps) frente a 9 ms durante toda la ejecución; no volvió en 34 arranques ni en 30 `bench`. Causa sin determinar; no se registró el estado del pool tuner. Un log por defecto (2026-12-17) mostró saltos de nivel de 1,7-2x en µs/tick/bibite con población parecida y sin cambios de modo del pool, es decir, el fenómeno puede no ser exclusivo de `--sim-thread`.

**Fuera de alcance:** arreglar la causa; cambiar el reparto de ticks (SPEC-044) o el tuner (SPEC-042).

## 2. Hipótesis a separar
1. El pool tuner se queda en un modo peor (SPEC-042 4b mitigó la re-medición, sin comprobar contra este caso).
2. El hilo cae en un núcleo de eficiencia (CPU híbrida i7-13620H; no hay prioridad ni afinidad de hilos en el visor).
3. Competencia entre hilo de simulación, ventana y pool.
4. Estado de energía/frecuencia de la CPU.

## 3. Contratos
- **D1:** `scripts\play.ps1 -Log` admite `-SimThread` (la variable `RUSTIBITES_SIM_THREAD=1` ya existe); el log de ese arranque lleva la ruta `sim-thread`.
- **D2:** con `RUSTIBITES_LOG_FRAMES=1` cada línea añade, solo en plataforma que lo soporte y sin coste fuera del log: núcleo e índice de CPU del hilo de simulación y del de la ventana (y si es P o E donde el SO lo diga), modo y coste medido por brazo del pool tuner, ticks y ms por tick del hilo de simulación, frecuencia de la CPU.
- **D3:** la instrumentación no cambia `state_fingerprint` ni el ritmo de ticks (Faithful bit-exacto, serial y multihilo) y no cuesta nada con el log apagado.
- **D4:** un script `scripts\sim_thread_runs.ps1` repite N arranques con el mismo mundo y motor y deja un resumen (µs/tick medio, núcleo, modo del tuner) por arranque, para reconocer uno lento.
- **D5 (opcional, tras capturar):** experimentos de control con flags de depuración: fijar afinidad a núcleos P, forzar el tuner a un modo.

## 4. Pruebas (sintéticas, sin `testdata/`)
- Formato de la línea de log: campos nuevos presentes en la ruta `sim-thread` y ausentes con el log apagado.
- Con y sin instrumentación, `state_fingerprint` tras N ticks es idéntico (D3).
- El estado del tuner expuesto coincide con el del mundo tras un cambio de modo forzado.
- El resumen del script se calcula bien sobre un log sintético.

## 5. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | D1 y D2: `-SimThread` en `play.ps1`; núcleo/CPU, tuner y ms por tick del hilo en el log | — |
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
