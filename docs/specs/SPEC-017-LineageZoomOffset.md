# SPEC-017 — LineageZoomOffset

- **Estado:** cerrada (no se confirma el desfase de 0,5 px; ver registro)
- **Rama:** `fix/spec-017-lineage-zoom-offset`
- **Ítem:** UI-P1-3 (etapa 3 de SPEC-014, sacada a su propia spec)

## 1. Objetivo y alcance
El árbol de linaje alejado al ajustar (`LineageWindow.ZoomToScale`, `LineageTreePanel.PlaceTree`) en el juego queda desplazado 0,5 px respecto al de Rust. La fórmula de Rust (`lineage_view.rs::zoom_to`, `lineage_tree.rs::place`) coincide con C# línea a línea y no contiene ningún desfase, así que la causa estaría fuera de la fórmula: probablemente el redondeo de píxel de Unity al pintar el canvas.

Referencia: `Here/BibitesAssembly/UIScripts/UIReferences/LineagePanel/LineageWindow.cs` (`ZoomToScale`, línea 153) y `LineageTreePanel.cs` (`PlaceTree`, línea 210). Captura del juego: `1.png` de la sesión del 6 de diciembre (1280×720, zoom alejado, una especie «Basic bibite», count 1). Captura local, fuera del repositorio.

**Fuera de alcance:** cambiar la fórmula de ajuste (ya es la del juego).

## 2. Contratos
- **D1:** la fuente de la verdad es la captura del juego en el mismo estado (una especie, mismo zoom y tamaño de ventana). Sin esa captura en Rust no se puede medir el desfase.
- **D2:** la captura no registra el zoom exacto. Si el desfase y el zoom no se pueden separar con la captura, no se afirma ningún desfase.

## 3. Pruebas
1. Renderizar el árbol de Rust con el mismo estado y leer las filas de las líneas de rejilla con el método de la captura.
2. Test sintético: posición del ajuste alejado sin término de 0,5 px (`the_zoomed_out_fit_places_each_time_line_by_the_plain_formula`).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Medir las filas de la captura y compararlas con las de Rust | sin commit (test temporal retirado; ver registro) |
| 2 | Si hay desfase confirmado: localizar la causa en el pintado y corregir con test | no necesaria: no hay desfase confirmado |

## 5. Criterio de cierre
- [x] Medición de la etapa 1 registrada en esta spec
- [x] Test sintético de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0 (antes de la fusión)
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- **Creada al cerrar SPEC-014:** la etapa 3 no tenía causa identificada y necesitaba una medición en Rust.
- **Etapa 1 (medición, 1280×720):**
  - Marco: el viewport de Rust (`VIEW` en referencia, 1920×1080 de canvas a escala 2/3) coincide con la captura: borde superior en y≈33, inferior en y≈713,3. La línea «now» (altura 0) cae en esa y.
  - Filas de la captura, leídas con PIL en x=1230 (las mismas en x=40, 60 y 1250): 57, 90, 124, 138–139, 155, 173, 193, 214–215, 238, 263, 289, 317–318, 347–348, 379, 412–413, 429, 447, 467, 488, 511, 535, 561, 588, 617, 647, 679, 712.
  - Pendiente de ajuste lineal de esas filas frente a las alturas de `TimeAxis::height_of_point` (paso 75): pendiente 0,4442 px por unidad, equivalente a zoom 0,6663 con escala 2/3. Residuos dentro de ±0,4 px.
  - La captura no fija el zoom exacto (el alejado se obtiene del ajuste del juego). Con el zoom 2/3 y el redondeo de `software.rs::ui_rect` (un píxel se pinta si su centro cae en la línea), el desfase 0 coincide en 25 de 27 filas, el de +0,25 px en 27 de 27 y, con zoom 0,6663, el de +0,5 px en 27 de 27. El desfase y el zoom se compensan: la captura no separa un desfase de 0,5 px de un zoom distinto.
  - Las líneas de la captura son de cobertura parcial (45,45,64 y 65,65,85), mientras que los rectángulos de UI de Rust se pintan a color lleno: los colores no se pueden comparar, solo las filas.
  - Ninguna medición de Rust ni de la captura confirma el desfase. El zoom alejado de un árbol de una especie cae entre 0,35 y 1 según la antigüedad de la especie, y el de la captura (≈0,667) no se reproduce exacto con las especies de prueba.
- **Etapa 2:** no necesaria. Sin desfase confirmado no hay cambio de pintado ni de fórmula.
- **Test 2:** `the_zoomed_out_fit_places_each_time_line_by_the_plain_formula` (`crates/bibites-view/src/lineage/lineage_view.rs`): tras `zoom_to(min)` cada línea del eje cae en `bottom - pos - altura * zoom`, sin término de medio píxel.
- **Reabrir** solo con una captura del juego con el zoom anotado (o con el estado de la captura reproducido en Rust), para separar el desfase del zoom.
- **Commits:** etapa 1 `5120ccb`, fusión `ed25355`, cierre `81e67d4`.
