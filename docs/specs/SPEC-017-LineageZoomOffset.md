# SPEC-017 — LineageZoomOffset

- **Estado:** borrador
- **Rama:** `fix/spec-017-lineage-zoom-offset`
- **Ítem:** UI-P1-3 (etapa 3 de SPEC-014, sacada a su propia spec)

## 1. Objetivo y alcance
El árbol de linaje alejado al ajustar (`LineageWindow.ZoomToScale`, `LineageTreePanel.PlaceTree`) en el juego queda desplazado 0,5 px respecto al de Rust. La fórmula de Rust (`lineage_view.rs::zoom_to`, `lineage_tree.rs::place`) coincide con C# línea a línea y no contiene ningún desfase, así que la causa está fuera de la fórmula: probablemente el redondeo de píxel de Unity al pintar el canvas.

Referencia: `Here/BibitesAssembly/UIScripts/UIReferences/LineagePanel/LineageWindow.cs` (`ZoomToScale`, línea 153) y `LineageTreePanel.cs` (`PlaceTree`, línea 210). Captura del juego: `1.png` de la sesión del 6 de diciembre (1280×720, zoom alejado, una especie «Basic bibite»; las líneas de rejilla salen de 1 px en las filas 57, 90, 124, 138–139, 155, …).

**Fuera de alcance:** cambiar la fórmula de ajuste (ya es la del juego).

## 2. Contratos
- **D1:** la fuente de la verdad es la captura del juego en el mismo estado (una especie, mismo zoom y tamaño de ventana). Sin esa captura en Rust no se puede medir el desfase.

## 3. Pruebas
1. Renderizar el árbol de Rust con el mismo estado y leer las filas de las líneas de rejilla con el método de la captura.
2. Test sintético: posición del ajuste alejado sin desfase de 0,5 px, o con el desfase documentado si el juego lo tiene de verdad.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Renderizar el estado de la captura en Rust y medir las filas de las líneas | — |
| 2 | Si hay desfase: localizar la causa en el pintado (píxel, redondeo de canvas) y corregir con test | — |

## 5. Criterio de cierre
- [ ] Medición de la etapa 1 registrada en esta spec
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- Creada al cerrar SPEC-014: la etapa 3 no tenía causa identificada y necesitaba una medición en Rust que no se hizo.
