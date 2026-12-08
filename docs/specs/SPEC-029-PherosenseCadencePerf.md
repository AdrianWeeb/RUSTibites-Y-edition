# SPEC-029 — PherosenseCadencePerf

- **Estado:** cerrada (sin cambios de código)
- **Rama:** `perf/spec-029-pherosense-cadence` (desde `develop`)
- **Ítem:** — (optimización diferida, fuera de la jornada actual de cacería de bugs)

## 1. Objetivo y alcance
Evaluar y, si produce ganancia medida en `PhaseTimings`, reducir la cadencia de muestreo de feromonas (`Pherosense`) para que no recalcule en cada tick físico (30 Hz) cuando el cerebro solo piensa cada `brain_tick_factor` ticks.

Referencia en `Here/`: [`BibiteBody.cs`](../../Here/BibitesAssembly/SimulationScripts/BibiteScripts/BibiteBody.cs) (`PherosenseAround()` llamado cada `FixedUpdate`) y [`Pherosense.cs`](../../Here/BibitesAssembly/SimulationScripts/BibiteScripts/Pherosense.cs) (`SensePeriod = 0.5f` y `progress` declarados pero sin usar).
Referencia en Rust: `crates/bibites-core/src/senses.rs` (`PheroSenses`, `pending_phero`) y `crates/bibites-core/src/world/step.rs`.

**Fuera de alcance:**
- Cacería actual de bugs vanilla (`SPEC-027`, `SPEC-028`).
- Cambios en la fórmula de acumulación o decaimiento de feromonas (Q2, Q4, Q6 de `docs/DEVIATIONS.md`).

## 2. Contratos
- **D1:** Antes de modificar código, medir el peso real de `Pherosense` en `PhaseTimings` sobre un escenario con feromonas activas (`bibites-cli bench --json` y escenario denso en manchas de feromonas). Si la ganancia potencial es despreciable, la spec se cierra o descarta sin introducir deriva.
- **D2:** Como cambiar la cadencia altera el instante exacto de muestreo respecto a 0.6.3.1, cualquier modo reducido (cada periodo del cerebro o cada `0.5 s` configurable) debe quedar claramente acotado (opt-in o documentado en `docs/DEVIATIONS.md`) manteniendo determinismo bit a bit entre 1 y 4 hilos.

## 3. Pruebas
- Benchmark `PhaseTimings` antes/después (ganancia medida en la fase de sentidos/feromonas).
- Test sintético de determinismo 1 vs 4 hilos y round-trip de checkpoints `.bb8state`.
- Test sintético de la cadencia elegida (actualización solo en ticks de cerebro o cada 0,5 s).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Medición base en `PhaseTimings` y diseño de cadencia | — |
| 2 | Implementación, tests y verificación de ganancia en `PhaseTimings` | — |

## 5. Criterio de cierre
- [ ] Ganancia medida en `PhaseTimings` documentada en el registro
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/DEVIATIONS.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Borrador creado al separar la cadencia de `Pherosense` de `SPEC-028` para la futura fase de optimización.
Cerrada sin cambios de código por decisión del usuario (D1): probado que reducir la cadencia de `Pherosense` no aporta beneficio medible que justifique introducir deriva respecto a 0.6.3.1.
