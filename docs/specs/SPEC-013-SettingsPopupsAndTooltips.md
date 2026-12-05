# SPEC-013 — SettingsPopupsAndTooltips

- **Estado:** borrador
- **Rama:** `feat/spec-013-settings-popups-tooltips`
- **Ítem:** UI-P1-2 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Completar: engranajes junto a *Show Grid* y *Show Experimental Background* (popups de opciones), tintes de hover en botones, tooltips de colocador/torres/panel del cerebro, desbordamiento del dropdown de comparación y popup de leyenda de Graphs.
Referencia: `ManagementScripts/TooltipSystem.cs`, `UIScripts/{TooltipTrigger,FollowLikeTooltip,PelletTooltipTrigger}.cs`, `UIReferences/{TooltipHandle,GraphTooltipTrigger,GraphsPanel}.cs`, `OneUseScripts/BackgroundManager.cs`, `UIPanels/DynamicSettingsPanel.cs` (el tablero cita `SettingsPanel.cs` y `TooltipManager.cs`, que no existen). Tintes: `ColorBlock` de `UI.Selectable` (valores en prefabs). Rust: `crates/bibites-view/src/ui/{tooltip.rs,dropdown.rs}`, `crates/bibites-view/src/panels/` (`placer_panel.rs`, `tower_panel.rs`, `inspector_brain.rs`, `settings_pages.rs`).
**Fuera de alcance:** contenido de los popups más allá de lo que el juego expone.

## 2. Contratos
- **D1:** textos de tooltip tomados del juego (C# o localización), sin redactar textos propios.
- **D2:** tintes de hover con los colores `ColorBlock` reales (normal/hover/pressed/disabled y `fadeDuration`).
- **D3:** los ajustes de los popups se guardan igual que los del juego.

### Decisiones abiertas
1. **Fuente de textos y colores:** ¿hay extracción de prefabs/localización disponible, o se toman de capturas?
2. **¿Dividir?** Propuesta: una spec con cinco etapas. ¿O separar tooltips/hover (transversal) de popups concretos?
3. **Dropdown de comparación:** ¿qué hace el juego al desbordar (scroll, recorte, apertura hacia arriba)? A confirmar con captura.

## 3. Pruebas
Headless en `crates/bibites-view/src/ui/ui_runtime/tests.rs`:
1. Engranajes: clic abre el popup, segundo clic/fuera lo cierra; los ajustes del popup se aplican.
2. Hover: color del botón en cada estado según D2.
3. Tooltips: texto resuelto para cada disparador del colocador, torres y cerebro.
4. Dropdown con más elementos que el alto disponible: comportamiento según decisión 3.
5. Leyenda de Graphs: abre/cierra y lista las series visibles.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de los cinco puntos y decisión 1 | — |
| 2 | Engranajes de *Show Grid* / *Experimental Background* (test 1) | — |
| 3 | Tintes de hover (test 2) | — |
| 4 | Tooltips (test 3) | — |
| 5 | Dropdown y leyenda de Graphs (tests 4-5) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
