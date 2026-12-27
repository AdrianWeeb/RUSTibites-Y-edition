# SPEC-038 — TesterTextAndOrganHover

- **Estado:** cerrada (aprobada por el usuario el 2026-12-11)
- **Rama:** `fix/spec-038-tester-text-and-organ-hover` (desde `develop`)
- **Ítem:** — (reportes de tester del 2026-12-10: pestañas de órganos, etiqueta de spawners, edición de texto, animador)

## 1. Objetivo y alcance
Corregir cuatro reportes de un tester sobre la interfaz. Cada uno se verificó leyendo el código:

**A. Pestañas de órganos del panel Biology sin hover.** La columna de iconos (estómago, huevo, mandíbulas, cuerpo, grasa) está a la derecha del dibujo interno, entre `PICTURE.x + 305` y `PICTURE.x + 374` (`biology_view.rs`: `PICTURE`, y el comentario «`Section` de 374 de ancho»). `organ_at` solo reconoce puntos dentro de `PICTURE` (305 de ancho), así que la columna nunca abre un pop-up.
- *En el juego:* `BiologyPanel.OnPointerMove` (`Here/…/UIPanels/BiologyPanel.cs` l. 999-1045) solo consulta el mapa de secciones de `interns`, y los nodos de los iconos (`Section/More holder/more{Stomach,Womb,Mouth,Fat,Body}`, `ui_runtime_native.json.gz`) solo tienen `Image` y `LayoutElement`, sin `OnHoverShow`: en vanilla tampoco abren nada. Es una **mejora sobre vanilla**, no paridad.

**B. No se puede escribir la etiqueta propia de un spawner.** En el editor de bibites por defecto, el campo «Tag» es `Kind::Text`, de solo lectura (`editors/bibite_editor.rs` l. 40 y 65).
- *En el juego:* `BibiteSettingsHandle` lo edita con un `StringFieldHandle(settings.customTag)` (`BibiteSettingsHandle.cs` l. 52 y 59). Es **paridad**: el visor se quedó corto.

**C. Edición de texto.** Dos causas:
1. **Sin repetición de teclas:** todo el visor lee Backspace, flechas, Inicio, Fin y Supr con `is_key_pressed` (`host/window.rs` l. 1225 y 2812-2817). macroquad 0.4.16 solo marca `keys_pressed` cuando `repeat == false` (`macroquad/src/lib.rs` l. 696-701): mantener pulsada la tecla borra un solo carácter. `TMP_InputField` sí repite.
2. **Dos editores de texto:** el formulario de guardado del Scenario Editor del menú (`ui/menu/editor.rs`: `editor_type`, `editor_backspace`, `editor_enter`) usa `push`/`pop` sobre `save_name`/`save_description`, sin cursor, sin flechas, sin selección y sin Supr. El `ScenarioSaver` del mundo y el resto de campos ya usan `text_field::Caret`.
- *Sin reproducir:* «no puedo editar la descripción de mis escenarios». El enfoque por clic está cableado (`MenuCommand::EditorFocus(1)`); la etapa 3 lo reproduce con un test antes de tocarlo. Si la causa es otra, se anota aquí.

**D. Animador (clic mueve el nodo; el nodo inicial queda tras el borde).** Ya lo corrigió SPEC-034 (`Merge fix/spec-034-animator-node-popover`, 2026-12-09), pero ese merge no está en `main` (snapshot público del 2026-11-26). El tester usa casi con seguridad una versión sin la corrección. Aquí solo se añade el test que falta: el `PointEditor` dentro del panel en lienzos que no son 16:9 (el panel se mueve con `dyn_panel_offset`).

**Fuera de alcance:** el anclaje general de paneles al lienzo (SPEC-039), `bibites-core` y `bibites-io`.

## 2. Contratos
- **D1 (A):** cada icono de la columna (`More holder`: celdas de 30×30 en `x = PICTURE.x + 344 … 374`, con `y` desde el borde superior del dibujo en 0, 40, 80, 120 y 160, en este orden: estómago, huevo, boca, grasa y cuerpo) abre, al pasar el ratón, el mismo pop-up que su órgano. Los huecos de 10 px entre iconos no abren nada. Comportamiento por defecto, **sin ajuste** (decisión del usuario del 2026-12-11).
- **D2 (B):** `CUSTOM_TAG` pasa a ser un campo de texto editable con `text_field::Caret`, máximo `TAG_MAX_CHARS`, como el del placer, en la lista del mundo y en el Scenario Editor del menú. Un clic en el campo lo enfoca; cada tecla escribe la etiqueta propia de `BibiteSpawn` al momento (`StringFieldHandle`: `onValueChanged → SetValue`), y Enter, Escape o un clic fuera solo quitan el foco. *Deshacer, verificado el 2026-12-11:* los demás campos del spawner no entran en el `UndoStack` del visor (solo `Settings` y `Zone`), así que la etiqueta tampoco; llevar el spawner entero al deshacer sería otra spec. `SPAWNED` sigue siendo de solo lectura.
- **D3 (C1):** un único `KeyRepeat` en `host/` se suscribe a los eventos de miniquad (`utils::register_input_subscriber`) y da, para Backspace, Supr, ←, →, Inicio y Fin, «pulsada este cuadro, contando las repeticiones del SO». `FrameInput` usa ese valor en vez de `is_key_pressed`. El ritmo de repetición es el del sistema operativo, no uno inventado.
- **D4 (C2):** el formulario de guardado del Scenario Editor del menú usa `text_field::edit` con su propio `Caret`, como `ScenarioSaver`. Se borran `editor_backspace` y los `push`/`pop`.
- **D5:** ningún cambio toca `bibites-core`: el `state_fingerprint` tras N ticks no cambia.

## 3. Pruebas
Tests sintéticos (sin `testdata/`):
1. `organ_legend_cells_open_the_organ_popups`: cada celda de la columna devuelve su `Organ`; los huecos y lo que queda fuera de la columna, `None`.
2. `spawner_custom_tag_is_editable`: en el mundo y en el Scenario Editor del menú, clic en el campo `CUSTOM_TAG`, escribir, ← y Backspace cambian la etiqueta de la fila; Enter quita el foco y la etiqueta se queda.
3. `os_key_repeat_counts_as_a_press`: un `KeyDown { repeat: true }` sintético produce una pulsada de Backspace; un `keys_down` sin eventos, ninguna.
4. `menu_scenario_save_form_moves_caret_and_selects`: en el formulario del menú, ←, →, Mayús+←, Ctrl+A, Supr y escribir sobre una selección dan el texto esperado en nombre y descripción.
5. `menu_scenario_description_takes_focus_and_typing`: clic en la descripción y escribir la cambia (reproduce el reporte; si pasa sin cambios, se anota).
6. `point_editor_stays_inside_shifted_panel_on_wide_and_tall_canvases`: a 2560×1080, 1920×1200 y 1440×810 (UI Scale 1,33), el `PointEditor` del nodo inicial cae dentro del panel ya desplazado.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | A: hover de la columna de iconos + test 1 | `7d6d95e` |
| 2 | B: etiqueta propia editable en el spawner + test 2 | `113cc5d` |
| 3 | C: `KeyRepeat` y formulario del menú con `Caret` + tests 3-5 | `60e9015` |
| 4 | D: test 6 (y corrección si falla) | `916b821` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/CHANGELOG.md` actualizado (`PARITY_REMAINING.md`: B es paridad; A es mejora)
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- Auditoría inicial (solo lectura) del 2026-12-11: causas A, B, C1 y C2 confirmadas en el código; C «descripción» sin reproducir; D cubierta por SPEC-034 y pendiente de publicar.
- Etapa 1 (`7d6d95e`): `legend_organ` en `crates/bibites-view/src/panels/biology_view.rs`, consultada por `hovered_organ` antes que el mapa del dibujo; geometría y orden leídos de `ui_runtime_native.json.gz` (`Section/More holder`). Sin ajuste (D1). Test `organ_legend_cells_open_the_organ_popups`. Gate `scripts\check.ps1` exit 0.
- Etapa 2 (`113cc5d`): `UiAction::BibiteTagEdit(row)` en las dos vistas del spawner (`layout_bibite_cards_in_sim` del mundo y la lista apilada del Scenario Editor del menú, `emit_info` devuelve ahora su caja para el clic). Mundo: `App::spawn_tag_edit` + `edit_spawn_tag` (dueño de cursor 3) escriben `world.bibite_spawns[i].tag` en cada tecla; Enter, Escape y un clic fuera quitan el foco; la barra espaciadora no pausa mientras tiene el foco. Menú: `EditorState::tag_edit` comparte `name_caret` y entra en `type/backspace/key/paste_into_field`. `TAG_MAX_CHARS` pasa a `text_field`. Corregido de paso: `edit_species_tag` ponía a 0 el dueño del cursor de **cualquier** campo en cada cuadro sin etiqueta de especie abierta, y el cursor de otro campo (nombre de zona, etiqueta del spawner) volvía al final; ahora solo suelta el suyo. *Observado, sin tocar (para la etapa 3):* la barra espaciadora tampoco mira `tag_edit` ni `zone_name_edit` en `App::handle_input`. Tests `spawner_custom_tag_is_editable` (mundo) y `spawner_custom_tag_is_editable_in_the_menu_editor`. Gate `scripts\check.ps1` exit 0.
- Etapa 3 (`60e9015`): `host/key_repeat.rs` (`KeyRepeat`, suscrito con `register_input_subscriber`; `begin_frame` al inicio de cada cuadro del bucle de `window.rs`) da Backspace, Supr, ←, →, Inicio y Fin con las repeticiones del SO; lo usan `FrameInput` (`backspace`, `key_*`) y el formulario de guardado del menú. `camera_home` (Inicio) y `kill_target` (Supr) siguen con `is_key_pressed`: una orden no debe repetirse. Formulario del menú: `EditorState::save_carets` (un `Caret` por campo), `editor_type/backspace/caret_key/paste/next_field/enter` y `EditorFocus` pasan por `text_field::edit`; se borraron los `push`/`pop`. Ahora también pega con Ctrl+V (antes no) y dibuja el cursor donde está (`SaverForm.caret`, el del mundo también). Tests `os_key_repeat_counts_as_a_press`, `menu_scenario_save_form_moves_caret_and_selects` y `menu_scenario_description_takes_focus_and_typing`. **Test 5: pasó sin tocar el enfoque por clic** (`EditorFocus(1)` + escribir cambia la descripción): el reporte «no puedo editar la descripción» no se reproduce en la lógica; la causa probable era el formulario sin cursor ni teclas (C2) o la versión del tester. Corregido de paso lo observado en la etapa 2: la barra espaciadora ya no pausa mientras se escribe la etiqueta de especie ni el nombre de una zona (`tag_edit`, `zone_name_edit` en `App::handle_input`; comprobación añadida al test de la etiqueta). Gate `scripts\check.ps1` exit 0.
- Etapa 4 (`916b821`): test `point_editor_stays_inside_shifted_panel_on_wide_and_tall_canvases` en `ui/ui_runtime/tests.rs`: con un animador y su nodo inicial elegido, los campos de tiempo y valor del `PointEditor` caen entre los bordes del panel desplazado (`PANEL` + `dyn_panel_offset`) y dentro del lienzo a 2560×1080, 1920×1200 y 1440×810. **Pasó sin cambios de código**: la corrección de SPEC-034 ya cubría los tres lienzos; queda como test de regresión. Usa el volcado `assets/game/ui_runtime_native.json.gz` y el atlas (se salta si faltan, como el resto de los tests de `ui_runtime`) y un mundo sintético, sin `testdata/`.
- Cierre: tests 1-6 en verde; `scripts\check.ps1` exit 0; invariantes auditadas (sin archivos planos nuevos en `src/`, `host/window.rs` 3199 y `ui/ui_runtime/mod.rs` 3366 líneas, bajo el tope; `bibites-core` y `bibites-io` sin cambios respecto a `develop`, D5). `PARITY_REMAINING.md` no cambia: no tenía entradas de estos puntos. Pendiente fuera de la spec: publicar `develop` en `main`, porque D (animador) ya está corregido por SPEC-034 pero el snapshot público no lo tiene.
