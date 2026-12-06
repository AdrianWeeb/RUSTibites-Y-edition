# SPEC-023 — LargeWorldPerformance

- **Estado:** en curso
- **Rama:** `perf/spec-023-large-world-performance`
- **Ítem:** — (reporte del usuario: mundos de 2k–10k bibites no se sostienen a x2, x5 y x10)

## 1. Objetivo y alcance
Subir los tps del modo Faithful en mundos de 2k–10k bibites y mantener estables tps y fps en la ventana.

Objetivos con `simTPS` = 20 (x2 = 40 tps, x5 = 100, x10 = 200):

| Mundo | Línea base (etapa 1, tps) | Objetivo |
|---|---|---|
| 2k sintético denso | 237 | x5 (cumplido) |
| Blood Ocean (≈3,7k bibites, ≈2,5k plantas) | 122–128 | x2 estable (cumplido); mejora relativa ≥ 1,3x |
| 10k sintético denso | 138–141 | mejora relativa ≥ 1,3x |

x10 con 10k bibites evolucionados no es objetivo de esta spec.

Las medidas que acompañaban a la primera redacción (Blood Ocean 35–50 tps, hilos sin efecto, `sensing` sin escalado) estaban contaminadas por el visor abierto y quedan anuladas por la línea base de la sección 6.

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
| 1 | Medición: protocolo en `docs/PROFILING.md`, mundos de referencia sintéticos densos de 2k, 5k y 10k en `bench`, y contadores de tamaño de islas, bibites con sensing pendiente y desglose de `sensing` | `3b31bd0` |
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
**Etapa 1 (cerrada).** `bench --pellets`, etapas `due-list` / `hash-refresh` / `query+apply` de `sensing`, `World::load_stats` y protocolo en `docs/PROFILING.md`.

Línea base: i7-13620H (6P + 4E, 16 hilos lógicos), perfil `perf`, visor cerrado, mediana de 5 (rango).

| Mundo | 1 hilo | 6 hilos | 16 hilos |
|---|---|---|---|
| 2k + 10k pellets | 221 (217–222) | 244 (178–247) | 237 (236–238) |
| 5k + 10k pellets | 129 (127–131) | 213 (182–215) | 203 (198–207) |
| 10k + 20k pellets | 65 (63–66) | 138 (136–139) | 141 (133–143) |
| Blood Ocean | 80 (80–80) | 128 (76–129) | 122 (75–127) |

`state_fingerprint` igual en 1, 6 y 16 hilos en los cuatro mundos.

Lo que decide las etapas siguientes (una ejecución por caso):

- **`physics` es la fase mayor** (47–64 % del tick). En 2k denso tarda más con 16 hilos (2,83 ms) que con 1 (2,45 ms).
- **No hay islas gigantes:** la mayor tiene 7 cuerpos en los sintéticos y 56 en Blood Ocean (2,8 % de los cuerpos en islas). El solver se puede repartir por islas.
- **`sensing` sí escala** (Blood Ocean 1,40 → 0,93 ms; 2k denso 1,15 → 0,49 ms), y casi todo es `query+apply`. La etapa 3 pierde prioridad.
- Orden propuesto: 2, 6, 4, 5, 3.
