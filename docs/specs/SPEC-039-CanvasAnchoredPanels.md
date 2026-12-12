# SPEC-039 — CanvasAnchoredPanels

- **Estado:** cerrada (aprobada por el usuario el 2026-12-11; etapas 1-4 hechas el 2026-12-12)
- **Rama:** `fix/spec-039-canvas-anchored-panels` (desde `develop`)
- **Ítem:** — (reporte del usuario: la GUI falla con otras resoluciones y aspect ratios)

## 1. Objetivo y alcance
Que todos los paneles se vean y respondan bien en cualquier ventana y con cualquier UI Scale, no solo a 1920×1080.

### Modelo (verificado leyendo el código)
- `UiFrame::scaler` (`ui/mod.rs` l. 1678) = `min(h/1080, w/1920).max(0,5) × UIScale`, como `UIScaler.totalScale` del juego (`UserSettings.cs` l. 17). Por tanto el lienzo en px de referencia es `ventana / escala` y **solo mide 1920×1080 en 16:9 con UI Scale 1**:
  - 2560×1080 (21:9) → lienzo 2560×1080: sobra ancho.
  - 1920×1200 (16:10) → 1920×1200; 1024×768 (4:3) → 1920×1440: sobra alto.
  - 1920×1080 con UI Scale 1,33 → ≈1440×810: **falta** lienzo. Todo lo anclado a 1080 o 1920 queda fuera de la pantalla.
- SPEC-006 resolvió los paneles hechos de nodos capturados (`ui_layout::relayout`, anclas, `dyn_panel_offset`). Dejó fuera los paneles **dibujados a mano**, que fijan posiciones en px de referencia.

### Inventario inicial (código de producción, sin contar tests)
| Archivo | Defecto | Efecto |
|---|---|---|
| `panels/hud.rs` l. 1789 y 2317 | `s = width / 1920` (ventana de gráficas y su leyenda) | Ignora el alto y el UI Scale: en 21:9 crece ×1,33 y se sale por abajo; en 4:3 queda pequeña |
| `panels/hud.rs` l. 1533 y 1840 | Centro en `540`; fondo `1920×1020` | Descentrado y sin cubrir el lienzo fuera de 16:9 |
| `panels/placer_panel.rs` l. 146 y 308 | `top = 1080 - …` (anclado abajo) | Flota en 16:10/4:3; se corta con UI Scale > 1 |
| `panels/save_dialog.rs` l. 289-290 | Centrado en `(1920, 1080)/2` | Descentrado; se puede salir con UI Scale > 1 |
| `editors/template_editor_ui.rs` l. 318 y 678 | Título centrado en `960`; gráfica en `x = 1470` | Descentrado en 21:9 y fuera de la pantalla con UI Scale > 1 |
| `panels/gene_analysis.rs` l. 29-38 | `BODY`/`PLOT`/`SLIDER` de pantalla completa fijos (`y` hasta 1022) | Cortado con UI Scale > 1; sin usar el ancho extra |
| `app/core.rs` l. 723-724 | Zona de rueda del inspector con `screen.y / 1080` | Mal en 4:3 (debe usar `scaler`) y sin UI Scale |
| `panels/inspector_brain.rs` l. 144, `species_panel/brain.rs` l. 410 | `1080 - 350 × escala` | Por comprobar contra el C#: puede ser una peculiaridad del juego (paridad) |
| `host/window.rs` l. 1315 | Vídeo del menú escalado con `sx ≠ sy` | Se deforma fuera de 16:9; por comprobar si Unity hace lo mismo (`RawImage` estirada) |

La etapa 1 completa el inventario con todos los paneles que llaman a `UiFrame::scaler` (los que no consultan `canvas_size()` son los sospechosos: `challenge_end`, `tower_panel`, `error_popup`, `warning_popup`, `tooltip`, `selection_ui`, `species_panel/position` y otros).

**Fuera de alcance:** los paneles que ya resuelve `relayout` (SPEC-006); el texto que envuelve distinto; cambios de diseño.

## 2. Contratos
- **D1:** un único helper en `ui/` (`CanvasAnchor`) convierte un rectángulo de la captura 1920×1080 más su ancla (esquinas, bordes, centro; las del prefab cuando existen en `ui_layout.json`) al lienzo actual. Ningún panel vuelve a escribir `1920.0`, `1080.0`, `960.0` ni `540.0` fuera de ese helper y de los tests.
- **D2:** el ancla de cada panel es la del prefab del juego cuando está en la captura; si no lo está, se elige la que deja el panel donde el jugador lo espera y se anota en el registro.
- **D3:** a 1920×1080 con UI Scale 1, todo queda igual que hoy, píxel a píxel y clic a clic (sin regresiones).
- **D4:** contención: en cada lienzo de la matriz, todo rectángulo dibujado y toda zona de clic de cada panel quedan dentro del lienzo, y cada zona de clic coincide con lo dibujado.
- **D5:** matriz de lienzos (la de SPEC-006 más 4:3): 1920×1080, 2560×1080, 1920×1200, 1024×768, 1600×900, 1280×720, 1000×1000, y 1920×1080 con UI Scale 0,75 y 1,33.
- **D6:** ningún cambio toca `bibites-core`.

## 3. Pruebas
Tests sintéticos (sin `testdata/`, solo `assets/game/`):
1. `every_hand_drawn_panel_fits_every_canvas`: recorre los paneles del inventario en la matriz D5 y comprueba D4.
2. `hand_drawn_panels_are_unchanged_at_the_capture_canvas`: D3, comparando con la geometría actual a 1920×1080.
3. Un test por panel corregido con su ancla (p. ej. el placer toca el borde inferior en 1920×1200).
4. `scripts\check.ps1` detecta constantes nuevas `1920.0`/`1080.0` fuera de `ui/` y de los tests (aviso o error, a decidir en la etapa 1).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría completa: inventario de todos los paneles, ancla de cada uno según el prefab y test 1 en rojo como línea base | `33dd305` |
| 2 | `CanvasAnchor` + HUD de gráficas, placer y diálogo de guardado + tests 2-3 | `1e5f92d` |
| 3 | Editor de plantillas, análisis de genes, zona de rueda del inspector y resto del inventario | `68bfdf1` |
| 4 | Pop-ups, tooltips y avisos (`error_popup`, `warning_popup`, `tooltip`) + aviso del gate (test 4) | `181fab0` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/CHANGELOG.md` actualizado (`PARITY_REMAINING.md` si algún ancla es de paridad: ninguna lo es)
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- Auditoría inicial (solo lectura) del 2026-12-11: modelo del lienzo e inventario de la sección 1. Verificación en la app real (sin capturas del juego): opcional, en local.
- **Etapa 1 (2026-12-11), verificación en `Here/` y `ui_layout.json`:**
  - `Utility/UIScaler.cs`: `CanvasScaler.scaleFactor = totalScale = ScreenResolutionFactor × UIScale`, con `ScreenResolutionFactor = min(alto/1080, ancho/1920)` en automático. Es un lienzo de tamaño `ventana / totalScale` (no de referencia fija): confirma el modelo de la sección 1.
  - Anclas del prefab (D2), de `assets/game/ui_layout.json` (anchor min/max, pivote, posición):

    | Panel | Ancla del prefab | Decisión |
    |---|---|---|
    | `PlacerPanels` | (0,0)-(0,0), pivote (0,0), pos (10,10) | abajo‑izquierda: el borde inferior pegado al lienzo (`BOTTOM_GAP` ya es ese margen) |
    | `StatsPanel/GenesPage` (gráficas y genes) | (0,1)-(0,1), pivote (.5,.5), 1920×1020 fijo | arriba‑izquierda; el fondo oscuro cubre el lienzo entero (los 1920×1020 no estiran) |
    | `Save Game Panel` / `SavesList` | estirado / (0,1) | fuera de las zonas dibujadas a mano (captura) |
    | `SaveBibitePopUp` (diálogo de guardado) | (.5,.5)-(.5,.5), 320×453,26 | centro del lienzo |
    | `ChallengeEndPopup` | (.5,.5), 640,4×389,4 | centro del lienzo |
    | `TooltipCanvas/AchievementPopup` | (1,0), pivote (1,0), pos (−13,13) | abajo‑derecha (ya lo hace `achievements.rs`) |
    | `ScenarioSaver`, `ExpandedBrainPanel` | estirados (0,0)-(1,1) | cubren el lienzo |
    | Editor de plantillas (`BibiteEditor`) | no es un prefab propio de la captura: título al centro, gráfica a la derecha | título: centro; gráfica: borde derecho (D2, a anotar en la etapa 3) |
    | `app/core.rs` zona de rueda | no es un panel: usa `screen.y / 1080` | pasa a `scaler` (etapa 3) |
  - Constantes de referencia (`1920`, `1080`, `960`, `540`) fuera de tests, además del inventario inicial: `dyn_panel/mod.rs` (`REFERENCE_HEIGHT`, `PANEL`, ya cubierto por `relayout`/SPEC-006), `host/headless.rs` (controles a 1920×1080, solo CLI), `ui/menu_video.rs` l. 62 (σ del desenfoque, no es un panel), `species_panel/mod.rs` l. 183 (`bar_button_in(index, 1920.0)`, por revisar en la etapa 3), `editors/brain_editor.rs` l. 23 (`SCREEN`, por revisar en la etapa 3), `ui/ui_layout.rs` (`CAPTURE_CANVAS`, el único lugar legítimo).
  - Sospechosos de la sección 1 que ya consultan `canvas_size()` o el `scaler` (sin constante propia): `challenge_end`, `tower_panel`, `error_popup`, `warning_popup`, `tooltip`, `selection_ui`, `species_panel/position`. La etapa 4 los comprueba con su propio test; la etapa 1 no encontró en ellos constantes de referencia.
  - **Línea base del test 1** (`ui/canvas_audit_tests.rs`, marcado `#[ignore]` hasta que las etapas 2-4 lo pongan en verde; correr con `cargo test -p bibites-view every_hand_drawn -- --ignored`). Falla en 5 de los 45 casos (5 paneles × 9 lienzos; el diálogo de guardado ya cabe en todos, aunque descentrado):
    - gráficas @ 2560×1080: fondo `[0,80,2560,1440]` (crece ×1,33 y se sale por abajo, 5352 elementos fuera)
    - análisis de genes @ 2560×1080: 35 elementos fuera por la misma `width / 1920`
    - placer de bibites y de pellets @ 1920×1080 UI Scale 1,33: arriba del lienzo (`top = 1080 − …`) → rectángulos hasta y = 1423 en una ventana de 1080
    - editor de plantillas @ 1920×1080 UI Scale 1,33: 56 elementos fuera por la derecha (gráfica en `x = 1470`)
  - Límite conocido del test 1: solo mide contención (D4, primera mitad). Que un panel esté bien anclado (borde inferior en 1920×1200, centro en 2560×1080) y que la zona de clic coincida con lo dibujado lo comprueban los tests por panel de las etapas 2-4. El nodo inicial del `PointEditor` (SPEC-038 etapa 4) no se toca.
- **Etapa 2 (2026-12-11):** `ui/canvas_anchor.rs` (`CanvasAnchor`): `new` (escala del UI) y `fitted` (escala que no deja el 1920×1080 de la captura más ancho que la ventana). `shift = (canvas − captura) × ancla`; en el lienzo de la captura es exactamente 0 (D3, comprobado bit a bit).
  - **Placer** (bibites y pellets): ancla (0, 1) del prefab `PlacerPanels`; el borde inferior queda a `BOTTOM_GAP` de la ventana en 1920×1200, 1024×768 y UI Scale 1,33.
  - **Diálogo de guardado:** ancla (.5, .5) del prefab `SaveBibitePopUp`.
  - **Gráficas y análisis de genes** (D2, decisión mía): el prefab `GenesPage` es de 1920×1020 fijo anclado arriba‑izquierda, pero así dejaría la página pegada a la izquierda en 21:9. Se cuelga del **centro del borde superior** (.5, 0), con el fondo oscuro llenando la ventana y `fitted` para que con UI Scale > 1 (donde el juego se desborda) la página se encoja en vez de salirse (D4). El análisis de genes se dibuja en coordenadas de captura y se traslada con `UiFrame::translate_from` (ya existente); sus *tips* se desplazan a mano porque `translate_from` no mueve `frame.tips`.
  - **Entrada que seguía a 1920:** `graphs_legend_hovered` (ahora recibe el alto) y el deslizador de genes (`graphs_gene_canvas_x`) convertían el cursor con `width / 1920` o `scaler`; ahora usan la misma ancla. Encontrado de paso: el tooltip de barra comparaba `app.cursor.y` sin el desplazamiento (corregido).
  - **Tests:** `hand_drawn_panels_are_unchanged_at_the_capture_canvas` (test 2: huella FNV de draws + zonas + acciones de 7 paneles, tomada antes de tocar el código); test 3: `the_placers_hang_from_the_bottom_edge_of_every_canvas`, `the_save_dialog_stays_in_the_middle_of_every_canvas`, `the_graphs_page_hangs_from_the_top_middle_and_its_background_fills_the_window`, `the_legend_button_and_the_gene_slider_follow_the_page_to_where_it_is`, más 3 tests de `CanvasAnchor`.
  - **Línea base (`-- --ignored`):** de 5 fallos quedó 1: el editor de plantillas @ 1920×1080 UI Scale 1,33 (etapa 3). Pendiente de la etapa 3 del inventario: constante `540` del menú de pausa en `hud.rs` (`draw_extra_panels`).
- **Etapa 3 (2026-12-12):**
  - **Editor de plantillas** (D2, decisión mía; el prefab `BibiteEditor` no está en la captura): toda la ventana se cuelga del **centro del borde superior** (.5, 0) con `CanvasAnchor::fitted` (`template_editor_ui::place`), no por separado título al centro y gráfica a la derecha como anotó la etapa 1: la gráfica vive dentro de la columna derecha y moverla sola la separaría de su marco. El fondo y la zona que bloquea el mundo cubren la ventana; lo demás se dibuja en coordenadas de captura y se traslada con `UiFrame::translate_from` (los *tips* a mano). El *drawer* recibe el puntero ya sin el desplazamiento, para los *hover*.
  - **Entrada del editor:** la pestaña Brain (`editor_brain_press/hold/drag_to/release/wheel/frame`) y los deslizadores de genes y del cerebro convierten el cursor con el mismo `place` (`App::editor_point`; `slider_x` y `press_slider` leen `slider_canvas`, que es el del editor mientras está abierto).
  - **Zona de rueda del inspector** (`app/core.rs`): `inspector_wheel_zone` usa `UiFrame::scaler` (alto y ancho y UI Scale), ya no `screen.y / 1080`.
  - **Menú de pausa** (`hud.rs`, la constante `540` pendiente de la etapa 2): `CanvasAnchor::new(.5, .5)`, centro del lienzo.
  - **Análisis de genes:** ya anclado en la etapa 2 junto a las gráficas (no requirió más cambios).
  - **Revisado y sin cambios** (el inventario de la etapa 1 los marcaba "por revisar"): `species_panel/mod.rs` `bar_button` (código muerto, `allow(dead_code)`; el panel usa `bar_button_in` con el ancho del lienzo), `editors/brain_editor.rs` `SCREEN` (tamaño de pantalla con que `FillEditor` coloca los nodos iniciales, dato de paridad que no es un panel) y `inspector_brain`/`species_panel/brain` `1080 − 350 × escala` (el comentario cita `(1080 − 350 totalScale) / UIScale` del C#: peculiaridad del juego, paridad). `host/window.rs` (vídeo del menú) queda para la etapa 4 por ser aviso/decoración, no panel.
  - **Tests:** test 1 sin `ignore` y ampliado con la pestaña Brain del editor y el menú de pausa (`later_panels_in`; 9 paneles × 9 lienzos, verde); test 3: `the_template_editor_hangs_from_the_top_middle_of_every_canvas`, `the_editor_pointer_follows_the_editor_to_where_it_is`, `the_pause_menu_stays_in_the_middle_of_every_canvas`, `the_inspectors_wheel_zone_follows_the_ui_scaler`. El test 2 (D3) sigue en verde sin cambiar sus hashes.
- **Etapa 4 (2026-12-12):**
  - **Pop-ups y tooltips: sin cambios de código.** `error_popup::emit` y `warning_popup::emit` ya se centran en la ventana en píxeles (`width / 2`, `height / 2`) y el prefab los ancla al centro (D2); `tooltip::place` abre el cuadro hacia el lado con sitio según el cursor y la mitad de la ventana. El test 1 los cubre ahora en los 9 lienzos (error y aviso con la escala 1,35 del `Popuholder`, el tooltip con el cursor en las cuatro esquinas y el centro): todo cabe, así que la etapa se queda en tests. `challenge_end`, `tower_panel`, `selection_ui` y `species_panel/position` consultan `canvas_size()`/`scaler` y no tienen constantes de referencia (etapa 1); no se tocaron.
  - **Test 1** (`every_hand_drawn_panel_fits_every_canvas`): 18 paneles × 9 lienzos en verde. Test 3: `the_popups_stay_in_the_middle_of_every_canvas_and_a_tooltip_keeps_to_its_side_of_the_pointer`.
  - **Test 4 (aviso del gate):** `scripts/reference_constants.ps1`, llamado desde `scripts/check.ps1` entre clippy y los tests. Cuenta los literales `1920`/`1080`/`960`/`540` por archivo de `bibites-view/src` fuera de `ui/` y de los tests (hasta el primer `#[cfg(test)]`, sin comentarios) y avisa (`Write-Warning`, **no falla**: decisión de la etapa 1, «aviso o error, a decidir») si un archivo pasa de su línea base en `scripts/reference_constants.baseline` (se reescribe con `-Update` tras revisar). Comprobado con un archivo de prueba con un literal: avisa. La línea base son los usos que quedan, todos legítimos: `host/headless.rs` (controles del CLI a 1920×1080), `panels/dyn_panel/mod.rs` (`relayout`, SPEC-006), `species_panel/*` (`Drawer.canvas` por defecto y sondas), `editors/template_editor_ui.rs` y `panels/hud.rs` (coordenadas de captura *dentro* del panel ya anclado: el `960` del título y el `540` de la sección del menú de pausa se desplazan con el ancla; D1 se cumple en el sentido de que ningún panel decide su sitio en la ventana con ellas) y `host/window.rs`.
  - **Vídeo del menú** (`host/window.rs` l. 1315): sin cambios. Se estira a la ventana con el margen (2, 1) de la captura, como una `RawImage` con anclas estiradas; `VideoTexture` no está en `ui_layout.json`, así que **no pude verificar las anclas del prefab**. No es un panel dibujado a mano; queda como observación.
  - **Invariantes de `AGENTS.md`:** `bibites-core` sin cambios (D6); ningún archivo plano nuevo en la raíz de `bibites-view/src` (`canvas_anchor.rs` está en `ui/`, `canvas_audit_tests.rs` en `ui/`); ningún archivo supera ~3500 LOC de producción por mis cambios (lo comprobado: `canvas_anchor.rs` ~120, el resto crecieron en decenas de líneas); Faithful no se toca (solo interfaz); sin `Here/`, `testdata/` ni PNG en los commits; sin `git push`.
