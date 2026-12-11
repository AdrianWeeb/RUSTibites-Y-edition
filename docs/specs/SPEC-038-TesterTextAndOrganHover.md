# SPEC-038 — TesterTextAndOrganHover

- **Estado:** en curso (aprobada por el usuario el 2026-12-11)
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
- **D2 (B):** `CUSTOM_TAG` pasa a ser un campo de texto editable con `text_field::Caret`, máximo `TAG_MAX_CHARS`, como el del placer. Escribe la etiqueta propia de `BibiteSpawn` y entra en el deshacer (`Ctrl+Z`) si los demás campos del spawner ya entran (sin verificar). `SPAWNED` sigue siendo de solo lectura.
- **D3 (C1):** un único `KeyRepeat` en `host/` se suscribe a los eventos de miniquad (`utils::register_input_subscriber`) y da, para Backspace, Supr, ←, →, Inicio y Fin, «pulsada este cuadro, contando las repeticiones del SO». `FrameInput` usa ese valor en vez de `is_key_pressed`. El ritmo de repetición es el del sistema operativo, no uno inventado.
- **D4 (C2):** el formulario de guardado del Scenario Editor del menú usa `text_field::edit` con su propio `Caret`, como `ScenarioSaver`. Se borran `editor_backspace` y los `push`/`pop`.
- **D5:** ningún cambio toca `bibites-core`: el `state_fingerprint` tras N ticks no cambia.

## 3. Pruebas
Tests sintéticos (sin `testdata/`):
1. `organ_legend_cells_open_the_organ_popups`: cada celda de la columna devuelve su `Organ`; los huecos y lo que queda fuera de la columna, `None`.
2. `spawner_custom_tag_is_editable_and_undoable`: escribir, borrar y deshacer en el campo `CUSTOM_TAG` cambia `custom_tag` y vuelve atrás.
3. `os_key_repeat_counts_as_a_press`: un `KeyDown { repeat: true }` sintético produce una pulsada de Backspace; un `keys_down` sin eventos, ninguna.
4. `menu_scenario_save_form_moves_caret_and_selects`: en el formulario del menú, ←, →, Mayús+←, Ctrl+A, Supr y escribir sobre una selección dan el texto esperado en nombre y descripción.
5. `menu_scenario_description_takes_focus_and_typing`: clic en la descripción y escribir la cambia (reproduce el reporte; si pasa sin cambios, se anota).
6. `point_editor_stays_inside_shifted_panel_on_wide_and_tall_canvases`: a 2560×1080, 1920×1200 y 1440×810 (UI Scale 1,33), el `PointEditor` del nodo inicial cae dentro del panel ya desplazado.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | A: hover de la columna de iconos + test 1 | `7d6d95e` |
| 2 | B: etiqueta propia editable en el spawner + test 2 | — |
| 3 | C: `KeyRepeat` y formulario del menú con `Caret` + tests 3-5 | — |
| 4 | D: test 6 (y corrección si falla) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/CHANGELOG.md` actualizado (`PARITY_REMAINING.md`: B es paridad; A es mejora)
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- Auditoría inicial (solo lectura) del 2026-12-11: causas A, B, C1 y C2 confirmadas en el código; C «descripción» sin reproducir; D cubierta por SPEC-034 y pendiente de publicar.
- Etapa 1 (`7d6d95e`): `legend_organ` en `crates/bibites-view/src/panels/biology_view.rs`, consultada por `hovered_organ` antes que el mapa del dibujo; geometría y orden leídos de `ui_runtime_native.json.gz` (`Section/More holder`). Sin ajuste (D1). Test `organ_legend_cells_open_the_organ_popups`. Gate `scripts\check.ps1` exit 0.
