# SPEC-024 — DrawBatchClamp

- **Estado:** cerrada
- **Rama:** `fix/spec-024-draw-batch-clamp` (desde `develop`)
- **Ítem:** — (fallo nuevo, hallado en la etapa 7 de SPEC-023)

## 1. Objetivo y alcance
Que la ventana pinte todas las entidades de la escena, por muchas que haya en pantalla.

Causa: macroquad recorta cada `draw_mesh` a la capacidad de su lote (10.000 vértices y 5.000 índices por defecto; `run_window` no la cambia) y avisa con `geometry() exceeded max drawcall size, clamping`. `render/gpu.rs` envía mallas mayores: bibites hasta `BIBITE_BATCH_MAX_VERTICES` = 60.000 y puntos hasta `DOT_BATCH_MAX_POINTS` = 16.000 (96.000 índices). Lo que excede no se dibuja: de un lote de puntos solo salen los primeros 833. El renderizador por software de `--screenshot` no recorta.

**Fuera de alcance:** optimizar el dibujo, cambiar el nivel de detalle, el ajuste `Minimum FPS` y el reparto de ticks por cuadro.

## 2. Contratos
- **D1:** se reducen los lotes propios para que quepan en la capacidad por defecto, en vez de ampliar la de macroquad: no cambia la configuración de la ventana ni el resto del dibujo.
- **D2:** el índice es el límite que manda (6 por cuadrado). Un lote lleva como máximo 832 cuadrados: 3.328 vértices y 4.992 índices, estrictamente por debajo de los límites, porque macroquad avisa también al igualarlos.
- **D3:** un sprite con la cola doblada (6 tiras) no se parte entre dos lotes.
- **D4:** el orden de dibujo y el aspecto no cambian; la simulación no se toca.

## 3. Pruebas
- Test sintético: los topes de ambos lotes, en vértices e índices, quedan por debajo de `macroquad::conf::Conf::default()`. Falla antes del cambio.
- Test sintético: con más puntos que un lote, el reparto cubre todos, en orden, y ningún trozo pasa del tope.
- Test sintético: la regla de vaciado del lote de bibites, con sprites de 1 y de 6 tiras, nunca supera el tope.
- Verificación local opcional: ventana con un mundo grande sin avisos `max drawcall`, comparada con `--screenshot`.
- Coste: `draw scene` y fps antes y después con `RUSTIBITES_LOG_FRAMES` (`docs/PROFILING.md`). Se espera que suba, porque ahora se pinta todo; se informa, sin umbral.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Topes de lote, tests y medida del coste de dibujo | `e53213a` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0 (en verificación final de lote)
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/CHANGELOG.md` actualizado
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Etapa 1 (`e53213a`): `DRAW_BATCH_MAX_QUADS = 832` (3.328 vértices, 4.992 índices) en `render/gpu.rs` y regla de vaciado `should_flush_bibite_batch` que comprueba vértices e índices antes de añadir un sprite de 1 o 6 tiras. Tests sintéticos `batch_caps_stay_strictly_below_macroquad_defaults`, `dot_batch_chunking_covers_all_points_in_order_within_cap` y `bibite_batch_flush_rule_never_exceeds_cap_or_splits_bent_tail_sprite` en verde. Verificación local en ventana opcional.
