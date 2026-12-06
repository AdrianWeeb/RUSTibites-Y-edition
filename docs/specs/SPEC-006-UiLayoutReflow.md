# SPEC-006 — UiLayoutReflow

- **Estado:** cerrada (aprobada por el usuario el 2026-12-05: «redáctalo y procede»)
- **Rama:** `feat/spec-006-ui-layout-reflow`
- **Ítem:** UI-P0-1 de `docs/PARITY_REMAINING.md` (D23 de `docs/DEVIATIONS.md`)

## 1. Objetivo y alcance
Que el panel de ajustes del mundo (`DynamicSettingsPanel`) y el editor de escenarios (`ScenarioEditor`) se adapten a ventanas que no son 16:9 y a escalas de UI distintas de Normal como en el juego, en vez de mantener la composición fija de 1920×1080: las dos pantallas están hechas de nodos que el visor genera, y por eso `ui_layout::relayout` las deja fuera (`ui_runtime/mod.rs`, «keep the composition by anchors and shifts»).
Referencia (el tablero cita `SettingsPanel.cs`/`ScenarioEditor.cs`, que no existen): `UIScripts/UIPanels/DynamicSettingsPanel`, `UIScripts/SettingHandles/{ScenariosEditor,MenuDynamicSettingsManager}.cs`, `Utility/UIScaler.cs` (`canvas = ventana / (min(h/1080, w/1920) · UIScale)`), y la geometría de prefab en `assets/game/ui_layout.json` y `assets/game/ui_runtime_native.json.gz`. Rust: `ui/ui_layout.rs`, `ui/ui_runtime/{mod,compose}.rs`, `panels/dyn_panel/`, `editors/scenario_editor.rs`.
**Fuera de alcance:** otros paneles (ya los cubre `relayout`); rediseño visual; texto que envuelve distinto en otro ancho.

## 2. Contratos
- **D1 (decisión 1 resuelta):** el reflujo es el que resuelve `ui_layout::relayout` a partir de la captura (anclas, grupos de layout, `AutoHideAndExpandViewport`), no un reflujo propio. La verdad-terreno son los rectángulos del juego real a 2560×1080 y 1920×1200 (`assets/game/reference/layout_gt`, sesiones `main_world_dynamic_parameters` y `main_menu_scenario_editor`).
- **D2:** los nodos de cromo capturados de las dos pantallas toman su rectángulo del solucionador; los nodos generados (filas bajo `Content`) se colocan con una geometría de lista (`ListGeometry`) cuyo visor y barra de desplazamiento siguen el rectángulo resuelto del `Scroll View`.
- **D3:** todo control con zona de clic queda dentro del lienzo y dentro de su panel, y cada zona de clic coincide con lo dibujado.
- **D4:** el lienzo a 1920×1080 (escala Normal) no cambia: el reflujo no hace nada con un lienzo de la captura.
- **Resoluciones y escalas (decisiones 2 y 3 resueltas):** como el lienzo es `ventana / escala total`, cubren la escala de UI los mismos lienzos: se prueban 1920×1080, 2560×1080, 1920×1200 (verdad-terreno) y además 1600×900, 1280×720 y 1000×1000 (UI Scale > 1 o ventanas pequeñas; coherencia con el solucionador, sin verdad-terreno).

## 3. Pruebas
Todas sin `testdata/` (usan solo `assets/game/`).
1. **Verdad-terreno:** para cada tamaño con verdad-terreno, los rectángulos del cromo de ambas pantallas tras el reflujo coinciden con los del juego (< 1,5 px), y el visor/barra de la lista, el panel que traga clics y los botones derechos (Start/Back/Save) y de reto, donde el juego los pone.
2. **Contención:** en todos los lienzos de la sección 2, los clics de `dyn_panel::build_with_extras` y `scenario_editor::build` (todas las pestañas) quedan dentro del lienzo, y el visor de cada lista dentro del panel.
3. **Sin cambio a 1920×1080:** la geometría y los clics a 1920×1080 son los de antes (se comparan con las constantes de la captura).
4. Los tests de ventana existentes (`ui_runtime/tests.rs`) siguen en verde.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: dónde fija el visor 1920×1080 (`DYN_GEOMETRY`, `SCROLL_GEOMETRY`, botones del editor, vista previa) y comparación de `relayout` con la verdad-terreno de las dos pantallas | `b64a04f` |
| 2 | Panel de ajustes del mundo: geometría de lista y panel que traga clics siguen el lienzo + tests 1-3 | `28debbf` |
| 3 | Editor de escenarios: lista, botones derechos y de reto, vista previa de zonas + tests 1-3 | `28debbf` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md`, `docs/DEVIATIONS.md` (D23) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

`scripts\check.ps1` exit 0 (2026-12-05). Pruebas en `crates/bibites-view/src/ui/ui_runtime/reflow_tests.rs`: cromo de ambas pantallas contra el juego (> 90 % de los nodos dentro de 1,5 px; los deltas clave exactos), panel en el mundo (visor y zona de clic crecen `dh`, clics dentro del panel en las 4 primeras pestañas), editor (lista, botones Start/Back/Save y de reto, vista previa y estimación, clics dentro del lienzo en las 6 pestañas) y nada se mueve en 1920×1080.
Auditoría: la geometría de lista (`DYN_GEOMETRY`, `ANIMATION_GEOMETRY`, `SCROLL_GEOMETRY`, `WIDE_GEOMETRY`), el panel que traga clics (`PANEL`), los botones del editor y el cuadrado de la vista previa estaban fijos en 1920×1080. El ancho del panel en el mundo no cambia (1000, pegado a la derecha); en el editor la lista y la vista previa se reparten 0,6/0,4 del ancho de más (384/256 a 2560). La barra de desplazamiento de una lista que cabe sigue ocultándose por contenido, no por el solucionador.
Sin cubrir: ventanas con UI Scale > 1 sin verdad-terreno (contención de clics solo), popups del editor y el texto que envuelve distinto, fuera de alcance.
