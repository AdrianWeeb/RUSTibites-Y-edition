# SPEC-023 — LargeWorldPerformance

- **Estado:** en curso
- **Rama:** `perf/spec-023-large-world-performance`
- **Ítem:** — (reporte del usuario: mundos de 2k–10k bibites no se sostienen a x2, x5 y x10)

## 1. Objetivo y alcance
Subir los tps del modo Faithful en mundos de 2k–10k bibites y mantener estables tps y fps en la ventana.

Objetivos con `simTPS` = 20 (x2 = 40 tps, x5 = 100, x10 = 200):

| Mundo | Medido (informativo) | Objetivo |
|---|---|---|
| 2k evolucionado | sin medir | x5 |
| Blood Ocean (≈3,7k bibites, ≈2,5k plantas) | 35–50 tps | x2 estable; mejora relativa ≥ 1,3x |
| 10k | 60–100 tps (sintético) | mejora relativa ≥ 1,3x |

x10 con 10k bibites evolucionados no es objetivo de esta spec.

Medidas previas (i7-13620H, 6P + 4E, 16 hilos lógicos, perfiles `perf` y `release`). Varían hasta 3x entre rondas porque el visor estaba abierto, así que solo orientan; la etapa 1 las repite:

- Blood Ocean: 1 hilo y 16 hilos rinden casi igual. `physics` es más lenta en paralelo (≈13,9 ms) que en serie (≈10,5 ms) en la misma ronda.
- `physics → solve` es la etapa más cara (≈5–7 ms por tick).
- `sensing` no mejora con hilos (≈3 ms) ni con `RUSTIBITES_GATES=scaled:25`. Causa desconocida.
- `release`, `target-cpu=native` y `--fast-math` no dan mejora medible. `perf`, `release` y `native` producen el mismo `state_fingerprint`.

Sin referencia nueva en `Here/`: no cambia ningún comportamiento de simulación.

**Fuera de alcance:** modo rápido con deriva (solver por coloreado, menos iteraciones, sensing escalonado), GPU, cambios de dibujo del visor y valores por defecto de `simTPS`. Si hacen falta, van en su propia spec.

## 2. Contratos
- **D1:** Faithful sigue bit a bit, en serie y multihilo. Cada etapa conserva el `state_fingerprint` previo.
- **D2:** una optimización solo entra con ganancia medida en `PhaseTimings` con el protocolo de la etapa 1. Ganancia mínima: 10 % en la fase que toca, sin empeorar más de 3 % el total de ningún mundo de referencia. Si no, se descarta y se anota en el registro.
- **D3:** los mundos reales (`.zip`) son referencia local y no se commitean. Los tests usan mundos sintéticos.
- **D4:** los contadores de diagnóstico no cambian el estado y no cuestan nada medible cuando no se leen.
- **D5:** el solver no se paraleliza dentro de una isla, porque cambiaría el orden de cálculo y rompería D1.
- **D6:** PGO requiere descargar `llvm-tools`; solo con permiso del usuario.

## 3. Pruebas
- **Protocolo de medida:** visor y apps pesadas cerrados; plan de energía de rendimiento; 5 ejecuciones alternando antes/después; se informa mediana y rango; 1 hilo, 6 hilos y automático. En mundos sintéticos se compara siempre la misma repetición, porque cada una usa otra semilla.
- **Determinismo:** siguen en verde `every_parallel_stage_is_bit_identical_to_serial`, `parallel_sensing_is_bit_identical_to_serial` y `parallel_stages_are_bit_identical_to_serial_in_a_dense_pile`.
- Cada etapa que paralelice algo nuevo añade un test sintético serie contra pool que ejercite ese camino (islas con agarres, turnos de boca y de agarre, sensing con muchos pellets).
- La etapa 5 añade un test de que el cambio de disposición del registro conserva el `state_fingerprint` y el round-trip de guardado en un mundo sintético.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Medición: protocolo en `docs/PROFILING.md`, mundos de referencia sintéticos densos de 2k, 5k y 10k en `bench`, y contadores de tamaño de islas, bibites con sensing pendiente y desglose de `sensing` | — |
| 2 | Escalado de `physics`: elegir serie o pool por etapa (`x-order`, `build-eggs+held`, copias) y revisar el número de hilos en CPU híbrida | — |
| 3 | Escalado de `sensing`: causa raíz con los contadores de la etapa 1 y parche | — |
| 4 | Turnos de pass-b en orden denso (boca y agarre, ≈21 % en Blood Ocean): al pool los que no comparten estado | — |
| 5 | Registro de bibite (≈2 KB): separar datos calientes y fríos para `body`, `sensing` y el puente de física | — |
| 6 | Solver: según el histograma de islas, reducir el coste de armarlas y resolver juntas las pequeñas; si domina una isla gigante, se documenta y se cierra sin código | — |

Una etapa por sesión. Las etapas 2–6 se reordenan según lo que mida la etapa 1. Si una se atasca, pasa a su propia spec.

## 5. Criterio de cierre
- [ ] Tests de la sección 3 en verde
- [ ] `state_fingerprint` igual antes y después en los mundos de referencia, en serie y multihilo
- [ ] Tabla antes/después con el protocolo de la sección 3 en el registro, indicando qué objetivos de la sección 1 se alcanzan
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/BENCHMARKS.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
