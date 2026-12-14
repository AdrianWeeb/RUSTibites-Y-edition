# SPEC-023 — LargeWorldPerformance

- **Estado:** cerrada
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
| 2 | Escalado de `physics`: elegir serie o pool por etapa (`x-order`, `build-eggs+held`, copias) y revisar el número de hilos en CPU híbrida | medida, sin código (D2); `x-order` descartada |
| 3 | Escalado de `sensing`: causa raíz con los contadores de la etapa 1 y parche | medida, sin código (D2) |
| 4 | Turnos de pass-b en orden denso (boca y agarre, ≈21 % en Blood Ocean): al pool los que no comparten estado | medida, sin código (D2) (`5b4f60d`) |
| 5 | Registro de bibite (≈2 KB): separar datos calientes y fríos para `body`, `sensing` y el puente de física | medida, sin código (D2) (`6357039`) |
| 6 | Solver: según el histograma de islas, reducir el coste de armarlas y resolver juntas las pequeñas; si domina una isla gigante, se documenta y se cierra sin código | medida, sin código (D2) (`7f4cbb9`) |
| 7 | Medición del visor (pedida por el usuario, se hace tras la 3): `RUSTIBITES_LOG_FRAMES` con Blood Ocean y el mundo `Test` a x2, x5, x10 y x100, con la vista inicial y con el mundo entero. Solo mide; un cambio de dibujo requiere ampliar el alcance antes | medida, sin código (`605a179`) |
| 8 | Pérdida de tps con `--sim-thread` en Blood Ocean (71–114 contra 101–125): medir la causa y, si hay un parche que cumpla D2 en tps de la ventana sin bajar los fps, aplicarlo; sin cambiar lo que se dibuja | medida, sin código; modo lento intermitente sin causa |

Una etapa por sesión. Las etapas 2–6 se reordenan según lo que mida la etapa 1. Si una se atasca, pasa a su propia spec.

## 5. Criterio de cierre
- [x] Tests de la sección 3 en verde
- [x] `state_fingerprint` igual antes y después en los mundos de referencia, en serie y multihilo
- [x] Tabla antes/después con el protocolo de la sección 3 en el registro, indicando qué objetivos de la sección 1 se alcanzan
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PROFILING.md` y `docs/CHANGELOG.md` actualizados (`docs/BENCHMARKS.md` no existe: las medidas viven en `PROFILING.md` y en la sección 6)
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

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

**Etapa 2 (medida; ningún cambio llega al umbral de D2).** Medianas de 3 a 5 ejecuciones con perfil `perf`.

- **Hilos:** entre 4 y 16 la diferencia queda dentro del ruido en los cuatro mundos (la mayor: Blood Ocean, 126 tps con 8 hilos y 109 con 16).
- **Afinidad** (2k denso): fijar el proceso a los núcleos P con 6 hilos da 235 tps y 2,91 ms de `physics`, contra 212 y 3,12 sin fijar. Un 7 % en la fase.
- **Umbrales serie/pool** (`RUSTIBITES_GATES`: `fixed`, `pooled:0`–`2`, `scaled:50` y `200`): ninguno mejora `physics` un 10 % de forma repetible.
- **`build-eggs+held`** (≈0,33 ms sin huevos ni agarres): es la búsqueda de pellets dormidos tocados (≈0,25 ms, que en 2k suele ir en serie) y la mezcla en serie de los promovidos (≈0,04–0,07 ms).
- **`x-order`** (prototipo, sin commitear): ordenar claves enteras en el camino serie reduce la etapa a la mitad (2k: 0,257 → 0,116 ms con 1 hilo). Usar el pool solo desde 8.192 cuerpos hace lo mismo con 3 hilos. En `physics` supone −4 % con 1 hilo y −1 a −6 % con 3; el único caso por encima del umbral fue 1k + 5k pellets con 6 hilos (−22 %), que no es mundo de referencia. Con 4 hilos o más y 4.000 cuerpos o más decide la rejilla y no cambia.
- **Deriva térmica:** tras una hora de medidas la misma ejecución de 2k con 1 hilo bajó de 221 a 179 tps. Las comparaciones valen solo alternando antes y después; las cifras absolutas de la etapa 1 son de máquina fría.

**Etapa 3 (descartada sin código).** `sensing` no tiene un defecto de escalado; lo que no baja con más hilos es trabajo limitado por memoria.

- **2k denso:** 1,15 → 0,34 ms con 3 hilos; con más hilos queda igual (200 bibites pendientes por tick).
- **Blood Ocean** (≈2.900 pendientes por tick): 1,61 ms con 1 hilo, 0,85–0,90 con 3 a 6. Con 6 hilos: lista de pendientes ≈0,10 ms, `hash-refresh` ≈0,19, cálculo en paralelo ≈0,37 (1,7 ms de trabajo sumado) y escritura en los registros ≈0,25–0,30.
- **Escritura en serie en vez del pool:** 0,26 contra 0,30 ms con 6 hilos, un 4 % de la fase. Liberar las cachés de visión antiguas no pesa.
- **`hash-refresh` en el pool** (prototipo: actualizar en sitio y dejar en serie los que cambian de celda): 0,49 contra 0,18 ms, peor. Una variante que no recorra toda la rejilla exigiría `unsafe`; no se probó.
- Lo que queda (lista de pendientes, hash y escritura) son accesos a registros y entradas dispersos: es materia de la etapa 5.

**Etapa 7 (medida, sin código).** Visor en perfil `perf`, ventana 1920x1080 en pantalla de 145 Hz, `RUSTIBITES_LOG_FRAMES=1`, una ejecución de 20 s por caso, mediana de las líneas de un segundo tras el arranque. `Test` = 212 bibites y 17k pellets.

| Mundo y vista | Velocidad | fps / tps (por defecto) | fps / tps con `--sim-thread` |
|---|---|---|---|
| Blood Ocean, mundo entero | x2 | 116 / 41 | 145 / 40 |
| Blood Ocean, mundo entero | x5 | 46 / 101 | 145 / 71 |
| Blood Ocean, mundo entero | x10, x100 | 5 / 125 | 145 / 71 |
| Blood Ocean, vista inicial | x5 | 99 / 101 | 145 / 74 |
| Blood Ocean, vista inicial | x10, x100 | 5 / 121 | 145 / 74 y 114 |
| `Test`, ambas vistas | x2, x5, x10 | 145 / 40, 101, 201 | 145 / igual |
| `Test`, ambas vistas | x100 | 6 / 1.650–1.695 | 145 / 1.610–1.630 |

- **Los 5 fps los fija un ajuste:** el visor hereda `Minimum FPS = 5` de las preferencias del juego instalado (el valor propio es 15). Cuando la velocidad pedida no cabe, el cuadro espera lotes de ticks de hasta 190 ms (`join`).
- **Con `Minimum FPS = 30`:** Blood Ocean x10 37 fps / 110 tps, x100 34 / 119; `Test` x100 32 / 1.595. De 5 a 33–37 fps a cambio de un 5–12 % de tps.
- **Dibujo y escena no son el cuello:** juntos suman 7 ms o menos por cuadro; el resto es esperar a los ticks.
- **`--sim-thread`** mantiene 145 fps; las cifras bajas de tps de la tabla (71–74) son un modo lento intermitente, no su coste normal (etapa 8).
- **Fallo de dibujo (fuera de alcance):** macroquad recorta cada lote a 10.000 vértices y 5.000 índices (`geometry() exceeded max drawcall size`), y `gpu.rs` junta hasta 60.000 vértices de bibites y 16.000 puntos. Con muchas entidades en pantalla la ventana deja sin pintar parte de ellas; confirmado comparando con `--screenshot`. Los tiempos de `draw scene` de arriba son por tanto menores que los de un dibujo completo.

**Etapa 8 (medida, sin código).** Blood Ocean, visor instrumentado con contadores temporales en el hilo de simulación (no commiteados).

- **Coste propio de `--sim-thread`, pequeño:** construir y copiar la imagen ocupa un 2 % del hilo con la vista inicial y un 12 % con el mundo entero. El tick cuesta lo mismo que en el modo por defecto (≈9 ms).
- **En su modo normal no pierde tps a x5:** 145 fps y 101 tps en ambas vistas. A x100, 105–121 tps contra 112–120 por defecto.
- **Modo lento intermitente:** en algunos arranques el tick cuesta 15 ms (≈63–74 tps) durante toda la ejecución. Apareció en la matriz de la etapa 7 y en 1 de 8 arranques repetidos; no volvió en 34 arranques posteriores ni en 30 ejecuciones de `bench`. La línea base de la etapa 1 ya mostraba un mínimo de 75 tps sin visor.
- **Causa del modo lento:** sin determinar; no se capturó con el estado del repartidor de hilos registrado.
- **Ruido de la máquina:** durante estas medidas corría `zig build test` de otro proyecto.

**Etapa 4 (medida; descartada sin código ni prototipo).** Blood Ocean, perfil `perf`, 16 hilos, contadores temporales no commiteados.

- **Ya está en el pool casi todo:** el 21 % de la etapa es la proporción de turnos en orden denso, no de tiempo. De ellos, la cabeza va en el barrido (99,9 %) y el final en el pool (89 %); en serie quedan las instantáneas de la boca y el mordisco (≈780 turnos).
- **Tiempo:** `pass-b` 0,77 ms, de los que el tramo en serie son 0,46 ms (≈0,6–1,0 µs por turno).
- **Sin estado compartido** (solo bibites en la boca, sin tragar, soltar, vomitar ni emitir): 41 % de los turnos y 43 % del tiempo del tramo, ≈0,2 ms. El resto escribe en pellets, números aleatorios o estómago.
- **Techo:** ≈12 % de `body` (1,7 ms) sin contar ningún sobrecoste, ≈2 % del tick. Repartirlo exige otra pasada para las instantáneas, otra sobre los registros y mezclar las colas de mordiscos en orden denso, así que no llega al 10 % de D2. Es una estimación: no se hizo prototipo.
- **Ruido:** la misma ejecución dio entre 77 y 122 tps (navegador y un proceso `python` activos); las proporciones se mantuvieron.
- **Hueco de pruebas:** el atajo `mouth_is_idle` del barrido está apagado con `cfg(test)`, así que los tests unitarios serie contra pool no lo ejercitan.

**Etapa 5 (medida; descartada sin código ni prototipo).** `bench` sintético de 5k + 10k pellets, perfil `perf`, medianas de una ejecución por caso (1, 6 y 16 hilos), más lectura del código. Sin Blood Ocean en esta máquina.

- **El registro ya está separado:** `BibiteRecord` mide 1.856 B (29 líneas), `repr(C, align(64))`, con las líneas 0-1 para lo que el puente de física lee y escribe por bibite y tick, el marcador de hueco (`SlotMarker`) en una línea caliente, el espejo `BibitePose` de 64 B por bibite y los datos fríos al final (`print_the_layout_of_a_bibite_record` imprime el mapa). La etapa pedía hacer algo que ya está hecho.
- **`sensing`** (0,44–0,54 ms de 5,8 ms con 6 y 16 hilos; 1,69 ms con 1): `query+apply` es el 70–78 %; la lista de pendientes y el hash suman ≈0,12 ms. La escritura toca `senses` (líneas 17-18), `steering` (15-16), `fov_seen` (27, con su vector en el montón) y el `id` (1), y ya va por tramos de ranuras en orden. Techo de mover esos tres campos a otro vector: ≈0,2 ms (unos 3 % del tick), que se cobraría a los lectores (`brains`, `tick.rs`, `fov.rs`, `checkpoint.rs`) y es menor que el ruido entre ejecuciones (hasta ±25 % en la etapa 4). Es una estimación: no se hizo prototipo.
- **`sweep` de `body`** (0,79–0,84 ms con 6 y 16 hilos): no es acceso disperso, es el turno completo de cada bibite (`pass-a`, cerebro, cabeza de `pass-b` y cierre de los ociosos) con el registro ya en L1; el coste es cálculo, no líneas de caché.
- **`pass-b` en serie** y **`build-bibites`** (0,35–0,41 ms): leen las líneas calientes 0-3 y el espejo; sin campo frío mal colocado que mover.
- **Conclusión (D2):** ningún candidato llega al 10 % de la fase que tocaría, y mover `senses`/`steering`/`fov_seen` exigiría la prueba de `state_fingerprint` y de ida y vuelta de guardado de la sección 3 sin ganancia que la justifique. Esa prueba solo se añade si algún día se hace el cambio.

**Etapa 6 (medida; descartada sin código).** `bench` sintético (2k + 10k pellets y 10k + 20k pellets), perfil `perf`, una ejecución por caso con 1 y 16 hilos. Contadores temporales de tiempo en `solve_soft_step` (armar / resolver / cierre), no commiteados.

- **Camino medido:** los mundos sintéticos no tienen agarres ni soldaduras y `fine_steps` vale 1, así que usan `solve_soft_step` (`solver.rs`), no `fine_steps` (`islands.rs`, que solo corre con varios pasos finos, agarres o soldaduras). `solve_soft_step` ya reutiliza sus 14 buffers entre ticks (SPEC-037, etapa 3) y ya reparte las islas en tramos de 8 (`ISLANDS_PER_CHUNK`) detrás de la puerta `island_constraints`: «resolver juntas las pequeñas» ya está hecho.
- **Islas** (2k denso): 387 por pasada con 836 cuerpos; la mayor, 4,7 cuerpos de media y 7 como máximo. Sin isla gigante.
- **Tiempo por llamada** (µs):

| Mundo | Hilos | Armar | Resolver | Cierre |
|---|---|---|---|---|
| 2k + 10k pellets | 1 | 62 | 385 | 16 |
| 2k + 10k pellets | 16 | 75 | 299 | 21 |
| 10k + 20k pellets | 1 | 169 | 882 | 55 |
| 10k + 20k pellets | 16 | 176 | 441 | 56 |

- **Armar** es el 13-15 % de la función y ≈1,5 % (2k) a ≈2,5 % (10k) del tick. Quitarlo entero no llega al 10 % de la fase `solve`, y reducirlo a la mitad da ≈5-7 %. **Resolver** es el 80-85 % y es cálculo dentro de la isla: D5 impide partirlo. El pool ya lo baja un 22 % (2k) y un 50 % (10k).
- **`solve` con 16 hilos contra 1:** tres ejecuciones dieron 0,77 / 0,54, 0,52 / 0,42 y 0,66 / 0,73 ms. Es ruido (deriva térmica de la etapa 2), no una regresión del reparto: sin candidato para las puertas.
- **No medido:** Blood Ocean (sin el `.zip` en esta máquina). Un mundo con agarres usa `fine_steps`, que arma con ≈30 asignaciones nuevas por tick y no reutiliza buffers como `solve_soft_step`. Si su coste es relevante en un mundo real con agarres, es un candidato de otra etapa; los sintéticos no lo ejercitan.
- **Conclusión (D2):** ningún candidato llega al 10 % de la fase `solve` en los mundos medidos; sin cambio de código, `state_fingerprint` intacto.

### Cierre
Las ocho etapas se midieron y ninguna dio un parche que cumpla D2 (10 % de su fase); el código de simulación no cambió y `state_fingerprint` queda intacto. Los objetivos de la sección 1 marcados como cumplidos ya lo estaban en la línea base; los de mejora relativa ≥ 1,3x no se alcanzan y se descartan por D2.

**Caída de tps en sesiones largas (reporte del usuario, sin reproducir).** Con un autosave de 10 h cargado en el CLI, 12 tramos encadenados (≈190 000 ticks, estado persistido entre tramos) no muestran degradación sostenida (493–741 ticks/s con ruido). El motor no tiene una fuga medible. La hipótesis que queda es el gobernador de `Minimum FPS` (`time_keeper::min_fps_scale`, port de `TimeController.CheckMinFPS`): al recargar la escala del motor vuelve al objetivo y el gobernador la baja hasta el punto que sostiene el fps mínimo (la etapa 7 ya halló `Minimum FPS = 5` heredado del juego). Sin un `frames.log` de la sesión larga no se confirma; si el usuario lo aporta, se abre una spec propia.
