# SPEC-008 — InspectorLiveBindings

- **Estado:** cerrada
- **Rama:** `feat/spec-008-inspector-live-bindings`
- **Ítem:** UI-P0-3 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Que cada valor del inspector nativo (grafo del cerebro, flujos y sliders de Biology, estadísticas de bibite y de huevo, barras de estado) siga al estado de simulación del objeto seleccionado, y que lo demuestre una batería de tests **sintéticos** (sin `testdata/`) que hoy no existe.
Referencia C#: `UIScripts/UIPanel.cs` (`Update()` llama a `UpdatePanel()` cada frame), `UIScripts/UIPanels/BiologyPanel.cs` (`UpdateBodySection`), `UIScripts/{BrainPanel,BrainPanelCommon}.cs`, `UIScripts/BibiteStatsPanel.cs` (`UpdateBibiteStats`/`UpdateEggStats`), `UIScripts/InfoHandles/*SliderHandle.cs`. (El tablero cita `EggStatsPanel.cs` y `panels/biology.rs`, que no existen.)
Rust: `crates/bibites-view/src/ui/ui_runtime/{compose,tests}.rs` (`live_inspector_text`, `live_text`), `panels/{biology_view,biology_popups,inspector_brain,stats_values}.rs`.
**Fuera de alcance:** edición desde el inspector; la ruta no nativa.

## 2. Contratos
- **D1:** cada subelemento lee del estado de simulación del objeto seleccionado en cada frame de UI, con el mismo formato numérico que el C#.
- **D2:** cambiar la selección (bibite → otra bibite → huevo → nada) nunca deja valores del objeto anterior (texto, relleno de barras, escalas por selección, diagrama).
- **D3:** solo lectura del estado; no cambia el fingerprint.

### Decisiones (resueltas)
1. **Inventario:** se cierra con todos los subelementos (la auditoría muestra que casi todos ya son vivos; el trabajo es probarlos y corregir lo que falle).
2. **Frecuencia:** cada frame de UI (`UIPanel.Update` → `UpdatePanel`, verificado en C#). Sin caché por N frames.

## 3. Auditoría (etapa 1)
Textos activos bajo `BibitePanels/` y `statusbars/` en las capturas nativas `default_world_{inspector,biology,brain,genes}`:
| Subelemento | Fuente viva | Estado previo |
|---|---|---|
| Stats de bibite (13 filas) y de huevo (8 nodos), barras del huevo | `stats_values::{text,egg_slider}` | vivo; test solo con `testdata/` (se omite en silencio sin él) |
| Barras de estado (texto y relleno) | `stats_values::status_bar_{texts,ratios}` | vivo; mismo caso |
| Biology: salud/energía (texto y relleno), crecimiento, edad, marcadores, flujo | `compose::live_inspector_text`, `biology_view::{bar_edit,flow_*}` | vivo; test `the_biology_bars_and_the_flow_follow_the_state_of_the_bibite` (`inspector_live_tests.rs`) |
| Cerebro: Nodes/Connections, distancia, neuronas (valor vivo) | `live_inspector_text`, `inspector_brain::draw` | vivo; test de hover sintético existente |
| Genes: valor, diferencia, distancia | `live_inspector_text` | vivo |
Hallazgo: no quedan «marcadores estáticos» por cablear en las rutas auditadas; la brecha real es la **falta de pruebas ejecutables sin `testdata/`** y D2, no verificado. Cualquier fallo que los tests nuevos destapen se corrige en la misma spec.

## 4. Pruebas
En `crates/bibites-view/src/ui/ui_runtime/inspector_live_tests.rs` (6 tests), con un fixture sintético (mundo inicial `LoadedWorld::load(None, …)` + la captura nativa versionada; si la captura falta, el test falla, no se omite):
1. Bibite seleccionada: cambiar salud/energía/madurez/edad/flujo/estadísticas en el estado → texto y rellenos renderizados cambian igual (Stats, Biology, barras de estado).
2. Cerebro: cambiar el valor de una neurona → el diagrama y los contadores siguen al estado.
3. Huevo seleccionado: progreso de eclosión, energía almacenada y estadísticas siguen al estado.
4. Cambio de selección bibite → otra bibite → huevo → nada sin valores residuales (D2).

## 5. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Spec y auditoría (esta sección 3) | `4e3edac` |
| 2 | Fixture sintético + test 1 (Stats, Biology, barras de estado) | `4e3edac` |
| 3 | Test 2 (cerebro) | `4e3edac` |
| 4 | Tests 3-4 (huevo y D2) + correcciones | `4e3edac` |

## 6. Criterio de cierre
- [x] Tests sintéticos de la sección 4 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 7. Registro
Etapas 1-4 en un solo commit `4e3edac` (solo tests y spec; los tests no destaparon fallos: no se tocó código de producción). `scripts\check.ps1` verde. El test de neurona viva sigue en `inspector_brain.rs` (hover).
