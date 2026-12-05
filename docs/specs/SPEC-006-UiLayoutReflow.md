# SPEC-006 — UiLayoutReflow

- **Estado:** borrador
- **Rama:** `feat/spec-006-ui-layout-reflow`
- **Ítem:** UI-P0-1 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Que el panel de ajustes dentro del mundo y el editor de escenarios se adapten como en Unity a ventanas que no son 16:9 y a escalas de UI mayores que Normal, en vez de mantener la composición fija de 1920×1080.
Referencia: el tablero cita `SettingsPanel.cs` y `ScenarioEditor.cs`, que no existen en `Here/`; los equivalentes son `UIScripts/UIPanels/DynamicSettingsPanel.cs`, `UIScripts/SettingHandles/{ScenariosEditor,MenuDynamicSettingsManager}.cs` y `SettingSliderSizeUpdater.cs`, más el `CanvasScaler` de la escena (modo y `matchWidthOrHeight`, a confirmar en etapa 1). Rust: `crates/bibites-view/src/ui/{ui_runtime,unity_layout.rs,panel_layout.rs}`, `crates/bibites-view/src/editors/scenario_editor.rs`, `crates/bibites-view/src/panels/settings_pages.rs`.
**Fuera de alcance:** otros paneles (si la etapa 1 encuentra el mismo fallo en más paneles, se abre spec aparte); rediseño visual.

## 2. Contratos
- **D1:** se replica el modelo de `RectTransform` (anclas, pivotes, `LayoutGroup`/`ContentSizeFitter`) que use el C#/escena, no un reflow propio.
- **D2:** a cualquier resolución soportada, todo control con hit-target queda dentro del viewport y los hit-targets coinciden con lo dibujado.
- **D3:** la composición a 1920×1080, escala Normal, no cambia (píxel a píxel frente al golden actual).

### Decisiones abiertas
1. **Datos de layout:** el layout de Unity vive en la escena/prefab, no en el C#. ¿Hay extracción de prefabs (assets) disponible, o se mide con capturas del juego a las tres resoluciones?
2. **Resoluciones objetivo:** ¿bastan `1920x1080`, `2560x1080` y `1920x1200` más escalas Normal/Large, o se añaden 4:3 y 1280×720?
3. **Escala de UI:** ¿qué escalas de UI del juego hay que cubrir (lista exacta de valores)?

## 3. Pruebas
Headless en `crates/bibites-view/src/ui/ui_runtime/tests.rs`:
1. Para cada resolución × escala de la decisión 2/3: bounds de todos los controles de ajustes y editor de escenarios dentro del viewport.
2. Hit-test: el centro de cada control resuelve a ese control.
3. Golden 1920×1080 Normal sin cambios (D3).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: anclas/escala reales de ambos paneles (decisión 1) y dónde fija el puerto 1920×1080 | — |
| 2 | Panel de ajustes en el mundo + tests 1-3 | — |
| 3 | Editor de escenarios + tests 1-3 | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
