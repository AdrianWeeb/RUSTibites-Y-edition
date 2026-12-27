# SPEC-020 — LoadedSavePhysicsCost

- **Estado:** cerrada
- **Rama:** `perf/spec-020-loaded-save-physics`
- **Ítem:** — (reporte de tester, captura 2: rendimiento tras reload 0.3x → 0.8x)

## 1. Objetivo y alcance
Explicar y, si procede, reducir el coste por tick de un save cargado. Medido con `bench --scenario` (300 ticks, 16 hilos):

| Fase (ms/tick) | Save (6748 bibites) | Mundo fresco (6748) |
|---|---|---|
| sensing | 3,27 | 0,25 |
| pheromones | 0,68 | 0 |
| physics → solve | 6,59 | 0,75 |
| physics → build-eggs+held | 1,60 | 0 |
| **Total** | **≈22,7** | **≈5,3** |

El save termina con 10 630 pellets; el mundo fresco, con 289. La diferencia se explica por ese número. No hay coste del reload por sí mismo en las fases medidas.

**Decisión previa (D1):** los ~10 000 pellets, ¿son estado real de la partida o acumulación indebida? El reporte no lo dice. Si son reales, el objetivo es rendimiento. Si se acumulan sin límite, es un bug de la simulación.

**Fuera de alcance:** cambios de comportamiento de los pellets (su ciclo de vida lo fija la vanilla; ver `Here/`).

## 2. Contratos
- Ningún cambio altera el estado de simulación en modo Faithful (determinismo bit a bit, invariante de `AGENTS.md`).
- Una optimización solo se acepta con ganancia medida en `PhaseTimings` antes/después.

## 3. Pruebas
- Paso 0: contar pellets por tipo y estado (dormidos/despiertos) del save, y comparar con la partida si el usuario puede confirmar el número. Ya medido: 5242 dormidos, 5391 despiertos en el arranque.
- Si D1 = estado real: test sintético con 10 000 pellets dormidos y medición de `solve` y `sensing`; objetivo: reducir la fase dominante sin cambiar el resultado (hash de estado igual).
- Si D1 = bug: test que reproduce la acumulación (pellets que no se retiran) y su corrección.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 0 | Confirmar con el usuario si ~10 000 pellets es el estado real de la partida | — |
| 1a | Si es estado real: optimizar `solve` y `sensing` con pellets dormidos (medido) | — |
| 1b | Si es bug: corregir la acumulación y su test | — |

## 5. Criterio de cierre
- [x] D1 decidida y documentada
- [x] Tests de la sección 3 en verde
- [x] Hash de estado igual antes/después (Faithful)
- [x] `scripts\check.ps1` exit 0
- [x] `docs/CHANGELOG.md` actualizado
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
**Etapa 0 (cerrada).** Save del reporte: `6n1pnb.zip` (6748 bibites, 441 huevos, `simTPS` 30).
- **D1 = estado real.** `pellets.bb8scene` del propio save trae 10 358 pellets (9885 libres, 473 en zonas de árboles/río/sabana; 8709 de carne y 1649 de planta). Los escribió el juego: no hay acumulación indebida de la simulación de RUSTibites. Si la partida del tester los acumuló sin límite es comportamiento vanilla (fuera de alcance).
- Medición headless del mismo save (`bench --scenario`, 300 ticks, 16 hilos, perf): 45,7 ticks/s = 1,52x el tiempo real (`simTPS` 30). La simulación no es el cuello de botella del 0,8x reportado; el resto es coste de la ventana (dibujo), fuera de esta spec.
- Los pellets dormidos ya se sacan del paso de física (`pellet_sleep.rs`); lo que queda es el coste de los ~5400 despiertos, que la vanilla también simula. Una optimización adicional sin ganancia necesaria y con riesgo para el determinismo no se justifica.
- Etapas 1a y 1b no aplican. Sin código ni tests nuevos; sin cambio de hash de estado.
