# SPEC-015 — TooltipCoverage

- **Estado:** cerrada
- **Rama:** `fix/spec-015-tooltip-coverage`
- **Ítem:** fallo nuevo (sin ID en `docs/PARITY_REMAINING.md`; se añade al cerrar si queda algún hueco)

## 1. Objetivo y alcance
Reporte: no hay tooltips al crear/editar un escenario, y probablemente tampoco en otras pantallas; en la simulación activa sí.
Causa ya localizada: `editors/scenario_editor.rs` (~1423) hace `hits.extend(list.hits)` pero descarta `list.tips` de `dyn_panel::layout_list`; solo se propagan los tips del creador de animadores (~1493). El resto de las filas (Sim, Energy, Zonas, Bibites, Materiales) nunca llega a `frame.tips`.
Alcance: (1) corregir el editor de escenarios; (2) auditar **todas** las pantallas y paneles con `TooltipTrigger` en las escenas (`tooltip_data.rs`, generado por `tools/unity/extract_tooltips.py`) contra lo que emite su constructor de frame en Rust, y corregir los huecos de cableado.
Referencia (C# en `Here/`): `ManagementScripts/TooltipSystem.cs`, `UIScripts/{TooltipTrigger,FollowLikeTooltip}.cs`. Rust: `crates/bibites-view/src/ui/{tooltip,ui_runtime/mod,ui_runtime/compose,ui_runtime/menu_panels}.rs`, `editors/scenario_editor.rs`, `panels/dyn_panel/`, `host/window.rs` (`draw_menu_tooltip`, `build_editor_frame`).
**Fuera de alcance:** tooltips que el juego no tenga; textos propios; retardo/fundido (SPEC-013); pruebas de entrada del editor de cerebro y linaje (UI-P0-4, siguen en SPEC-009).

## 2. Contratos
- **D1:** textos y rutas salen de `tooltip_data.rs`; un control sin entrada ahí no tiene tooltip en el juego y no se inventa (sin tooltip = paridad).
- **D2:** una fila o control con tooltip en el juego lo muestra en cada pantalla donde exista, con la misma geometría de hover que su `hits` (el rectángulo del nombre de la fila, como `dyn_panel` en la simulación).
- **D3:** el arreglo no cambia el cálculo de `tips` de `dyn_panel`; solo reutiliza `list.tips` en el editor de escenarios, con la misma escala que sus `hits`.
- **D4 (resuelta):** la auditoría cubre todas las rutas de `tooltip_data.rs`, agrupadas por pantalla; cada hueco se clasifica en «cableado» (se corrige aquí), «sin entrada» (paridad) o «spec aparte» (se anota en el tablero).

## 3. Pruebas
Headless, sin `testdata/`, en `ui/ui_runtime/tests.rs`:
1. Editor de escenarios: cada pestaña (Sim, Energy, Zonas, Bibites, Materiales, Animaciones) emite `frame.tips` con título y texto del juego para sus filas con tooltip, y el rectángulo coincide con el de la fila (antes: vacío salvo el creador de animadores).
2. Una prueba por pantalla auditada con hueco de cableado: la ruta capturada resuelve su tooltip en el frame de esa pantalla.
3. Inventario: las rutas de `tooltip_data.rs` sin pantalla Rust que las emita quedan listadas en el registro; solo las «cableado» fallan la prueba.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría (inventario por pantalla y clasificación de huecos), sin código | `9905c9e` |
| 2 | Arreglo del editor de escenarios (`list.tips`) y prueba 1 | `ddb929c` |
| 3 | Huecos de cableado del resto de pantallas y pruebas 2-3 | `96f7cd0` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` (huecos que queden) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

### Etapa 1 — auditoría (sin código)
`tooltip_data.rs` tiene 312 rutas. Método: (a) agrupar por pantalla de la escena; (b) contrastar con cada constructor de frame; (c) cruzar todas las rutas con las capturas `assets/game/ui_runtime_native/*.json.gz` (las 312 existen en alguna captura; las rutas con espacio final, p. ej. `ZonesTabButton `, `Alive Children/Button `, `Reload `, son nombres reales de la escena). Hay **un único** punto que da tooltip a los nodos capturados: `emit_tip` (`ui/ui_runtime/compose.rs:941`, por ruta exacta), y cada pantalla manual añade los suyos con `tooltip::find` o `DynTip`.

| Pantalla (prefijo de ruta) | Rutas | Constructor | Estado |
|---|---|---|---|
| Layer0 (pausa, play, 4 botones superiores, `timePanel`) | 7 | nodos capturados → `emit_tip` | cubierta |
| Layer1 `BibiteButtons`, `StatsPanel`, `BiologyPanel`, `GenesPanel`, `BrainPanel` | 49 | nodos capturados + `gene_analysis` | cubierta |
| Layer1 `Right Panels/DynamicSettingsPanel` (pestañas, Zonas, Bibites, Animaciones) | 17 | `dyn_panel` (`tips`) + `emit_tip` | cubierta |
| Layer1 `UtilityPanels` (torres, Color Selector, Selection) | 17 | `tower_panel` + `emit_tip` | cubierta (SPEC-013) |
| Layer1 `QuickStatsHolder/ChallengeInfo/ResetChallenge` | 1 | `panels/challenge_tracker.rs:334` | **cableado**: busca `UI/MainUI/Layer1/...` y la ruta real es `UICanvas/MainUI/Layer1/...`; `find` devuelve `None`, nunca se muestra |
| TopLayer `Popuholder/ChallengeEndPopup/.../Continue As Sim` | 1 | `panels/challenge_end.rs:441` | **cableado**: mismo prefijo erróneo (`UI/MainUI/TopLayer/...` en vez de `UICanvas/MainUI/TopLayer/...`) |
| TopLayer `Save Game Panel` (`Delete Save`, `Warning` del `replacementIndicator`) | 2 | `panels/save_panel.rs` | **sin entrada (paridad)**: ambos triggers tienen `isUITooltip = false`, así que el juego nunca los muestra (etapa 3: reclasificado, no se cablea) |
| TopLayer `LoadGamePanel`, `SettingsPanel/.../Reset Warnings` | 7 | sesión capturada → `emit_tip` | cubierta |
| Layer2 `AncestralLineagePanel` (paneles de especie + barra superior) | 29 | `species_panel`, `lineage_graph`, `lineage_settings` | cubierta; la barra superior (Mesh, Tree, Settings, `displayed`) se confirma en el test 3 |
| Layer2 `ExpandedBrainPanel` | 9 | `expanded_brain_ui` | cubierta |
| Layer2 `BibiteSelector/BibiteEditor` y `UI/BibiteSelector/BibiteEditor` | 64 | `template_editor_ui`, `brain_editor_ui` | cubierta |
| Layer2 / UI `BibiteSelector/SelectionPanel` (biblioteca) | 26 | sesión capturada → `emit_tip` | cubierta |
| Layer2 / UI `ScenarioSaver` | 8 | `emit_saver_form` (nodos capturados) | cubierta; se confirma en el test 3 |
| Layer2 `StatsPanel/GenesPage/TimeSlider` | 1 | `gene_analysis` | cubierta |
| `UI/NewGameScenarios` | 14 | `challenge_menu` + `emit_tip` | cubierta (SPEC-013) |
| `UI/WelcomeScreen` (Logros, Créditos) | 5 | sesión capturada → `emit_tip` | cubierta |
| `UI/ScenarioEditor/Settings Tuner/Holder/Panels` (filas Sim, Energy, Zonas, Bibites, Materiales) | filas generadas, no están en `tooltip_data` (textos de `item_help_data`/`setting_ui_data`) | `scenario_editor.rs:~1423` descarta `list.tips` | **cableado** → etapa 2 |
| `UI/ScenarioEditor/Settings Tuner` (pestañas laterales, Add/Remove All, Back, Save, Start) | 20 | nodos capturados → `emit_tip` | cubierta; se confirma en el test 1 |
| `UI/WorkshopItemsPanel` y `Layer2/WorkshopItemsPanel` | 28 | ninguno (no hay `MenuView` de Workshop; solo existen capturas) | **spec aparte**: pantalla inexistente; se anota en `PARITY_REMAINING.md` |

**Resumen de huecos:** cableado = 3 (editor de escenarios, `ResetChallenge`, `Continue As Sim`); spec aparte = 1 (Workshop, 28 rutas: 14 por cada raíz `UI/` y `UICanvas/`); sin entrada (paridad) = 1 (Save Game Panel, `isUITooltip = false`).
**Plan:** etapa 2 = editor de escenarios + test 1. Etapa 3 = los tres prefijos/paneles restantes (`challenge_tracker`, `challenge_end`, `save_panel`) con el test 2, y el test 3 de inventario (rutas sin pantalla emisora = Workshop; las «cableado» fallan).

### Cierre
Hashes: `c0801fa` (en curso), `9905c9e` (etapa 1), `ddb929c` (etapa 2), `96f7cd0` (etapa 3). `scripts\check.ps1` exit 0.
Pruebas: `the_scenario_editors_rows_carry_their_tooltips` (1; falla sin el arreglo), `the_retry_buttons_tooltip_resolves` y `the_continue_buttons_tooltip_resolves` (2), `every_tooltip_route_is_a_captured_node_and_only_the_workshop_has_no_screen` (3). Los dos botones del HUD de desafíos no están en ninguna captura: se dibujan en Rust y su test comprueba la ruta.
Huecos que quedan: Workshop (28 rutas, sin pantalla Rust), anotado en `docs/PARITY_REMAINING.md` (UI-P1-5).
