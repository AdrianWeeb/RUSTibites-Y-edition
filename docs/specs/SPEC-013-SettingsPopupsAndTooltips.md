# SPEC-013 — SettingsPopupsAndTooltips

- **Estado:** cerrada
- **Rama:** `feat/spec-013-settings-popups-tooltips`
- **Ítem:** UI-P1-2 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Completar: engranajes junto a *Show Grid* y *Show Experimental Background* (subpaneles de opciones), tintes de hover en botones, tooltips de colocador/torres/panel del cerebro, desbordamiento del dropdown de comparación y leyenda de Graphs.
Referencia (C# en `Here/`): `UIScripts/SettingHandles/{UserSettingsManager,SubSettingsGroupHandle}.cs`, `UIScripts/SettingHandles/References/SubSettingToggleMasterReference.cs`, `OneUseScripts/BackgroundManager.cs`, `SettingScripts/UserSettings.cs`, `ManagementScripts/TooltipSystem.cs`, `UIScripts/{TooltipTrigger,FollowLikeTooltip,PelletTooltipTrigger}.cs`, `UIScripts/UIReferences/{TooltipHandle,GraphTooltipTrigger,GraphsPanel,GraphLegendItem,DataStreamLinesGraph}.cs`, `UIScripts/{MyDropdown,RealDropdown,TogglesDropdown}.cs`. El tablero citaba `SettingsPanel.cs` y `TooltipManager.cs`, que no existen (corregido). Tintes: `ColorBlock` de `UI.Selectable` (valores en prefabs). Rust: `crates/bibites-view/src/ui/{tooltip,dropdown}.rs`, `crates/bibites-view/src/data/tooltip_data.rs`, `crates/bibites-view/src/app/user_settings.rs`, `crates/bibites-view/src/panels/` (`placer_panel.rs`, `tower_panel.rs`, `inspector_brain.rs`, `settings_pages.rs`, `hud.rs`).
**Fuera de alcance:** contenido de los subpaneles más allá de lo que el juego expone.

## 2. Contratos
- **D1:** textos de tooltip tomados del juego (`tooltip_data.rs`, generado de las escenas por `tools/unity/extract_tooltips.py`), sin redactar textos propios.
- **D2:** tintes de hover con los colores `ColorBlock`. La extracción solo guarda `transition: ColorTint`, no los colores ni `fadeDuration`: se usan los valores por defecto de Unity (highlighted/selected 0.961, pressed 0.784, disabled 0.784 a medio alfa), marcados `ASSUMPTION` (constante con ese nombre en el test). `fadeDuration` queda sin paridad hasta tener un extractor del `ColorBlock` (spec aparte si se decide).
- **D3:** los ajustes de los subpaneles se guardan igual que los del juego (`UserSettings`: `ShowGrid`, `GridStep1/2`, `GridLineWidth1/2`, `GridColor1/2`, `ShowTexture`, `TextureColor`).

### Decisiones resueltas
1. **Fuente de datos:** comprobable en CI sin `testdata/` ni capturas: textos de tooltip, valores por defecto y composición de los grupos (`UserSettings.cs`, `UserSettingsManager.cs`), retardo 0.5 s / fundido 0.25 s / límite 80 caracteres, y qué botones usan `ColorTint`. Solo de captura/prefab: `ColorBlock` real, `fadeDuration`, posición y tamaño del subpanel (`SubSettingsGroupPrefab`) → `ASSUMPTION`.
2. **División:** una sola spec con cinco etapas. Si la etapa 3 se atasca por falta de datos de `ColorBlock`, se saca a su propia spec (con el extractor).
3. **Desbordamiento del dropdown:** el comportamiento no está en `Here/` (`MyDropdown` solo activa/desactiva `template`; la geometría es del prefab). Se mantiene el scroll con barra ya implementado; el invertido hacia arriba de `dropdown.rs` queda `ASSUMPTION`.

### Hallazgos de la revisión
- Los engranajes no están en `VisibilityPanel`: son `SubSettingsGroupHandle(ShowGrid)` ("Grid Options", 6 ajustes) y `SubSettingsGroupHandle(ShowTexture)` ("Texture Options", `TextureColor`) en Ajustes → Graphics → UI Preferences → Background. `editSubSettingsButton` alterna un `SubSettingsPanel` dentro del grupo; se cierra solo al apagar el toggle maestro; `ResetAllButton` restaura los valores por defecto. No es un popup flotante.
- Los tooltips de `TooltipTrigger`/`PelletTooltip` ya existen en `ui/tooltip.rs`; falta auditar qué disparadores de colocador, torres y cerebro carecen de entrada.
- El dropdown ya hace scroll con barra y se invierte en el borde (`dropdown.rs`, test existente).
- La leyenda de Graphs es `GraphLegendItem` (cuadro de color, etiqueta, tooltip con título y descripción) dentro de `DataStreamLinesGraph`, mostrada solo para las curvas seleccionadas; no es un popup. Por verificar si `hud.rs::draw_graphs` la dibuja.

## 3. Pruebas
Headless en `crates/bibites-view/src/ui/ui_runtime/tests.rs`:
1. Engranajes: el clic alterna el subpanel; se cierra al apagar el maestro; "Reset" restaura los valores por defecto de `UserSettings.cs`; los ajustes se aplican y se guardan (D3).
2. Hover: color del botón en cada estado según D2 (`ASSUMPTION`).
3. Tooltips: texto resuelto para los disparadores de colocador, torres y cerebro que falten o cambien tras la auditoría.
4. Dropdown con más elementos que el alto disponible: scroll con barra (verificable); invertido `ASSUMPTION`.
5. Leyenda de Graphs: lista las curvas seleccionadas con color, etiqueta y descripción.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de los cinco puntos (inventario y huecos) | `6382971` (sin código) |
| 2 | Engranajes y subpaneles de *Show Grid* / *Experimental Background* (test 1) | `7d64a14` |
| 3 | Tintes de hover (test 2) | `60d4a4f` |
| 4 | Tooltips (test 3) | `be39703` |
| 5 | Dropdown y leyenda de Graphs (tests 4-5) | `f45925b` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` (UI-P1-2, con referencias corregidas) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
- **Etapa 1 (auditoría):** gear sin acción (`GroupEdit`, `SubPanel` sin renderizar); hover solo en `save_panel::button_tint`; entradas de tooltip de colocador ausentes (por confirmar en etapa 4); dropdown y leyenda de Graphs ya implementados.
- **Etapa 2 (`7d64a14`):** `ui/ui_runtime/sub_settings.rs` coloca el `SubPanel` abierto (cabecera 60, filas clonadas de las de la página, paso 60, relleno 20: ASSUMPTION, capturado cerrado) y baja lo de debajo; `MenuCommand::SettingSub/SettingSubReset`; `MenuState::sub_open` (la altura del scroll crece con ellos); cierra al apagar el maestro. Test: `the_gears_of_show_grid_and_the_experimental_background_open_and_close_their_sub_panels`. Botones Reset/Close de la cabecera: el código ya los coloca (Reset a la izquierda, Close a la derecha, `sub_settings.rs`:196-197). Pendiente solo la comprobación visual frente al juego.
- **Etapa 3:** `UiFrame::tint_hovered` (highlighted 245/255, ASSUMPTION D2; `tint_pressed` ya existía y comparte `tint_state`); `host/window.rs` lo aplica al puntero sin botón pulsado. Excluye bloqueadores, gráficas, sliders y nodos arrastrables. `fadeDuration` sin paridad. Test: `a_button_under_the_pointer_is_drawn_in_each_state_of_unitys_default_colour_block`.
- **Etapa 4:** auditoría: el colocador no tiene `TooltipTrigger` en las escenas (cero entradas en `tooltip_data.rs`: sin tooltip es paridad); la pestaña Brain del inspector ya resuelve "Sort Nodes" y la distancia a la especie por el árbol capturado (test `the_inspector_brain_tab_resolves_the_games_tooltips_without_testdata`); faltaban las torres y el Color Selector, dibujados a mano en `tower_panel.rs`: ahora los rótulos de fila y los de los interruptores llevan su tooltip (`tip_path`). Test: `the_row_labels_of_the_tower_panels_resolve_the_games_tooltips` (en `tower_panel.rs`, junto a los demás de su panel).
- **Etapa 5:** dropdown y leyenda ya estaban implementados y con test sintético (sin `testdata/`): `the_rows_stack_inside_the_list_and_a_long_list_scrolls_with_a_scrollbar` y `the_list_hangs_under_the_dropdown_and_flips_above_at_the_screen_edge` (`ui/dropdown.rs`; el invertido sigue `ASSUMPTION`, el juego no lo define en `Here/`) y `the_legend_shows_while_the_pointer_rests_on_the_button_or_the_legend` (`panels/hud.rs`), al que se añade la comprobación del color de cada curva en su muestra. Sin cambios de producción.
