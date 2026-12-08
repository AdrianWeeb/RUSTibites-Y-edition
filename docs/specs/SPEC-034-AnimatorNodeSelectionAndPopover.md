# SPEC-034 — AnimatorNodeSelectionAndPopover

- **Estado:** cerrada
- **Rama:** `fix/spec-034-animator-node-popover`
- **Ítem:** — (reporte de usuario: selección de nodos y recorte de `PointEditor` en el editor de animadores)

## 1. Objetivo y alcance

Resolver dos fallos de usabilidad reportados en el editor de curvas del Settings Animator (`EditableLineGraph` / `PointEditor`, compartido por la pestaña Animation del mundo y el Scenario Editor):

1. **Clic en un nodo lo mueve en lugar de seleccionarlo:** en `Session::graph_press` (`crates/bibites-view/src/editors/animator_session.rs`), pulsar sobre un nodo arma `self.drag` inmediatamente sin umbral de arrastre ni desplazamiento relativo (`grab_offset`). En el mismo frame (tanto en `host/window.rs` del panel del mundo como en el Scenario Editor), `graph_drag` se ejecuta mientras `primary_down` está activo y teletransporta el nodo a la posición exacta del cursor aunque el usuario solo haya hecho clic dentro del radio de acierto (10 ref px) o haya tenido un micro-desplazamiento al soltar.
   - Referencia en `Here/`: `DraggableGraphPointsHandle.cs` (`OnPointerClick` selecciona vía `onPointSelected` sin mover; `OnBeginDrag`/`OnDrag` solo actúan tras el umbral de arrastre de Unity y desplazan de forma relativa con `eventData.delta / UIScaler.totalScale`) y `EditableLineGraph.cs` (`SelectPoint` / `OnDragHandleMoved`).
2. **El nodo inicial no se puede editar porque su `PointEditor` queda oculto tras el borde del marco:** en `paint_point_editor` (`crates/bibites-view/src/panels/dyn_panel/animator_cards_ui.rs`), la posición horizontal compara `cx > 960.0` (mitad de pantalla) y la vertical `cy < 540.0`, replicando literalmente `FollowLikeTooltip.cs` (`Screen.width / 2`). Como `DynamicSettingsPanel/AnimationsPanel` ocupa la mitad derecha de la pantalla (`viewport = [936, 150, 1904, 1064]`, `px0 ≈ 1011 > 960`), para el nodo inicial (`x = 0`, `cx ≈ 1011`) el popover de 280 px abre hacia la izquierda (`left = cx - 10 - 280 ≈ 721`), quedando 215 px fuera del borde izquierdo del viewport y recortado por la máscara del scroll.

**Fuera de alcance:** cambios en la simulación (`bibites-core`/`bibites-io`), en el formato de `SettingsChanger` o en los presets/cálculos de curvas de `animators.rs`.

## 2. Contratos

- **D1 (umbral de arrastre y `grab_offset`):** `Session::drag` pasa a almacenar `PointDrag` con `animator`, `point`, `rect`, `press_local`, `grab_offset` y `dragging: bool`. Mientras la distancia desde `press_local` en píxeles de referencia no supere `POINT_DRAG_THRESHOLD_REF_PX = 5.0`, `graph_drag` no modifica `changer.points`. Una vez superado el umbral (`dragging = true`), el destino se calcula como `local - grab_offset` acotado a `[0, size]`, evitando saltos al iniciar el arrastre. Al soltar tras un clic sin arrastre, el nodo queda seleccionado (`self.point = Some((index, point))`) con sus coordenadas `(x, y)` intactas.
- **D2 (posicionamiento de `PointEditor` dentro del viewport):** `point_editor_origin(point_pos, size, viewport)` decide el lado preferido respecto al centro del viewport (`0.5 * (vx0 + vx1)` en X y `0.5 * (vy0 + vy1)` en Y) con separación de `10.0` ref px y luego acota `left` a `[vx0, (vx1 - width).max(vx0)]` y `top` a `[vy0, (vy1 - height).max(vy0)]`. Así `PointEditor` (280×113 lineal o 280×142 con easing) queda siempre 100 % dentro del viewport en ambos editores (panel derecho del mundo y panel izquierdo del Scenario Editor) y bajo cualquier scroll o reflow.
- **Invariantes:** `bibites-core` y `bibites-io` sin cambios; cero archivos nuevos en la raíz de `src/`; el contrato de selección persistente tras un arrastre (verificado por los tests existentes en `sprite_renderer_tests.rs`) se mantiene.

## 3. Pruebas

Tests sintéticos (sin `testdata/`):
1. `clicking_a_node_selects_without_moving_even_off_center_and_under_jitter`: pulsar un nodo descentrado dentro del radio de 10 ref px, llamar a `graph_drag` en el mismo punto y con un jitter ≤ 5 ref px, y soltar; comprobar que `point` queda seleccionado y `(x, y)` es idéntico bit a bit al original.
2. `dragging_a_node_past_threshold_moves_smoothly_without_initial_jump`: arrastrar un nodo más allá de `POINT_DRAG_THRESHOLD_REF_PX` comprobando que se mueve de forma relativa al `grab_offset` y actualiza `changer.points`.
3. `point_editor_stays_inside_viewport_for_initial_and_edge_nodes`: comprobar `point_editor_origin` y el layout real de `paint_point_editor` (en `ANIMATION_GEOMETRY` del mundo y en `SCROLL_GEOMETRY` del Scenario Editor) para el nodo inicial (`x = 0`), nodos derechos y nodos cerca de los bordes superior/inferior: el rectángulo completo `[left, top, left + 280, top + height]` y sus hits quedan 100 % dentro del viewport.

## 4. Etapas

| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Umbral de arrastre y `grab_offset` en `Session` (`animator_session.rs`) + tests sintéticos | `16b2a61` (fmt `3ade5c2`) |
| 2 | Posicionamiento de `PointEditor` relativo y acotado al viewport (`animator_cards_ui.rs`) + tests sintéticos | `3cdcd5c` |

## 5. Criterio de cierre

- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/CHANGELOG.md` actualizado (`PARITY_REMAINING.md` no aplica)
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro

- Auditoría inicial completada contra `Here/BibitesAssembly/UIScripts/UIReferences/Graphs/DraggableGraphPointsHandle.cs`, `EditableLineGraph.cs` y `FollowLikeTooltip.cs`.
- Etapa 1 (`16b2a61`, rustfmt `3ade5c2`): `PointDrag` + `POINT_DRAG_THRESHOLD_REF_PX = 5.0` + `grab_offset` en `crates/bibites-view/src/editors/animator_session.rs`; tests `clicking_a_node_selects_without_moving_even_off_center_and_under_jitter` y `dragging_a_node_past_threshold_moves_smoothly_without_initial_jump`.
- Etapa 2 (`3cdcd5c`): `point_editor_origin` relativo y acotado a `ctx.geometry.viewport` + `[ctx.view_top, ctx.view_bottom]` en `crates/bibites-view/src/panels/dyn_panel/animator_cards_ui.rs`; test `point_editor_stays_inside_viewport_for_initial_and_edge_nodes`.
- Gate `scripts\check.ps1` exit 0 (fmt, clippy `-D warnings`, suite completa). Cero cambios en `bibites-core`/`bibites-io`.
