# Specs de RUSTibites

Punto de entrada por sesión. Método y reglas: `AGENTS.md`. Plantilla: [`template/SPEC-000-Template.md`](template/SPEC-000-Template.md).

**Foco actual:** `SPEC-050` cerrada e integrada en `develop` (2026-12-19, merge `71de294`; sin cambio de comportamiento: el techo de calibrar por etapa es ≤ 4 %, bajo D5; queda la anulación por etapa de `RUSTIBITES_GATES`). Fin del bloque de optimización de física/pool (`SPEC-048` a `SPEC-050`, todas integradas). Sin specs en curso; siguiente: bloque 5 (features, lista por dar del usuario) o un reporte nuevo. Antes: `SPEC-049` cerrada e integrada en `develop` (2026-12-19, merge `b4c7119`: `x-order` −48 % a −52 % en serie). Antes: `SPEC-048`, `SPEC-051` y `SPEC-052` cerradas e integradas en `develop` (2026-12-19, merges `d95da09`, `3e74a0c` y `04b7a54`; `check.ps1` exit 0). `SPEC-049` cerrada en la rama `perf/spec-049-carried-x-order` (2026-12-19, commits `3db10e4`, `ce62591` y el de cierre; orden en x arrastrado por `tag`: `x-order` −24 a −52 %, `state_fingerprint` idéntico). Siguiente: `SPEC-050` (borrador, espera aprobación). `SPEC-052`: el recuento de especies por tick ya no recorre las extintas; índice por id y log/poda sin búsquedas anidadas). Antes: `SPEC-051` cerrada e integrada en `develop` (2026-12-19: el pool de rayon pide núcleos rápidos en cada hilo; reloj monótono para el cuadro de la ventana). Antes: `SPEC-049` en borrador (siguiente, espera aprobación; luego `SPEC-050`). `SPEC-048` cerrada en rama `perf/spec-048-physics-bridge-island-cost` (2026-12-18, etapas 1-3: temporizadores anidados de traspaso e islas; ningún candidato de D4 pasa D2, `state_fingerprint` idéntico). Antes: `SPEC-047` cerrada e integrada en `develop` (2026-12-18, merge `355573d`; 2026-12-17: botón de refrescar el preview del guardado visible y con clic correcto; el hilo de ticks ya no cae en núcleos E; seguir un bibite sigue costando ~14 % de tps, sin spec propia). Antes: `SPEC-046` cerrada e integrada en `develop` (2026-12-17, merge `6abbe3d`, etapas 1-3: diagnóstico del coste por tick; el nivel alto a ritmo bajo es un efecto del ritmo, el modo lento de `--sim-thread` no se reprodujo y no hay defecto de código atribuible). Antes: `SPEC-045` cerrada e integrada en `develop` (2026-12-17, merge `fa23b9b`: UI Scale ya cambia el HUD en reposo). Antes: `SPEC-044` cerrada (2026-12-17, etapas 1-3: ritmo estable y freno de sondeos). Antes: todo integrado en `develop` (2026-12-17). Bloques 0-4 hechos. `SPEC-040` y `SPEC-042` cerradas (2026-12-17). Siguiente: bloque 5, features (lista por dar del usuario). `SPEC-043` cerrada (2026-12-17, bloque 3 de errores de interfaz); `SPEC-041` cerrada (2026-12-16). `SPEC-001`–`SPEC-039` cerradas. Una etapa o spec por chat.

| Spec | Título | Estado | Ítem de `PARITY_REMAINING.md` |
|---|---|---|---|
| [SPEC-001](SPEC-001-SlowMotionSteps.md) | SlowMotionSteps | cerrada | CORE-P0-3 |
| [SPEC-002](SPEC-002-SaveFloorAndDataBin.md) | SaveFloorAndDataBin | cerrada | CORE-P0-5 |
| [SPEC-003](SPEC-003-EarlyContactImpulse.md) | EarlyContactImpulse | cerrada | CORE-P0-1 |
| [SPEC-004](SPEC-004-BibiteGrabJoints.md) | BibiteGrabJoints | cerrada | CORE-P0-2 |
| [SPEC-005](SPEC-005-SenseInputPrecision.md) | SenseInputPrecision | cerrada | CORE-P0-4 |
| [SPEC-006](SPEC-006-UiLayoutReflow.md) | UiLayoutReflow | cerrada | UI-P0-1 |
| [SPEC-007](SPEC-007-ShowTargetsOverlay.md) | ShowTargetsOverlay | cerrada | UI-P0-2 |
| [SPEC-008](SPEC-008-InspectorLiveBindings.md) | InspectorLiveBindings | cerrada | UI-P0-3 |
| [SPEC-009](SPEC-009-EditorInputRegression.md) | EditorInputRegression | cerrada | UI-P0-4 |
| [SPEC-010](SPEC-010-WorldToolsEdgeSystems.md) | WorldToolsEdgeSystems | cerrada | CORE-P1-1 |
| [SPEC-011](SPEC-011-PelletRotationAndSpawnSpecies.md) | PelletRotationAndSpawnSpecies | cerrada | CORE-P1-2 |
| [SPEC-012](SPEC-012-SliderHandleCapture.md) | SliderHandleCapture | cerrada | UI-P1-1 |
| [SPEC-013](SPEC-013-SettingsPopupsAndTooltips.md) | SettingsPopupsAndTooltips | cerrada | UI-P1-2 |
| [SPEC-014](SPEC-014-VisualShaderPolish.md) | VisualShaderPolish | cerrada | UI-P1-3 |
| [SPEC-015](SPEC-015-TooltipCoverage.md) | TooltipCoverage | cerrada | — (fallo nuevo) |
| [SPEC-016](SPEC-016-ScenarioSaverPreview.md) | ScenarioSaverPreview | cerrada | — (fallo nuevo) |
| [SPEC-017](SPEC-017-LineageZoomOffset.md) | LineageZoomOffset | cerrada | UI-P1-3 (etapa 3 de SPEC-014, sin desfase confirmado) |
| [SPEC-018](SPEC-018-BiologyBarsFlowGrowthAge.md) | BiologyBarsFlowGrowthAge | cerrada | — (reporte de tester, barras) |
| [SPEC-019](SPEC-019-BrainDiagramSynapseCheck.md) | BrainDiagramSynapseCheck | cerrada | — (reporte de tester, cerebro) |
| [SPEC-020](SPEC-020-LoadedSavePhysicsCost.md) | LoadedSavePhysicsCost | cerrada | — (reporte de tester, rendimiento) |
| [SPEC-021](SPEC-021-BloomShaderCompile.md) | BloomShaderCompile | cerrada | — (fallo nuevo, halo de Red Death por software) |
| [SPEC-022](SPEC-022-ParityResidualsAndTesterReports.md) | ParityResidualsAndTesterReports | cerrada | CORE-P1-3, UI-P1-3 (UI-P1-4 sigue abierto sin datos) |
| [SPEC-023](SPEC-023-LargeWorldPerformance.md) | LargeWorldPerformance | cerrada | — (reporte del usuario, rendimiento 2k–10k; cerrada sin cambio de código, D2) |
| [SPEC-024](SPEC-024-DrawBatchClamp.md) | DrawBatchClamp | cerrada | — (fallo nuevo, recorte de lotes en macroquad) |
| [SPEC-025](SPEC-025-GrabWeldLaunchAndEditorPreview.md) | GrabWeldLaunchAndEditorPreview | cerrada | — (reporte del usuario, lanzamientos y previews) |
| [SPEC-026](SPEC-026-DenseBroadphaseAndGrabCollision.md) | DenseBroadphaseAndGrabCollision | cerrada | — (reporte del usuario, colisiones densas y agarres) |
| [SPEC-027](SPEC-027-VanillaBugfixesSafe.md) | VanillaBugfixesSafe | cerrada | — (cacería de bugs vanilla sin impacto en ecología) |
| [SPEC-028](SPEC-028-VanillaSimBugfixes.md) | VanillaSimBugfixes | cerrada | — (cacería de bugs vanilla: `Phero3Heading` y color más cercano) |
| [SPEC-029](SPEC-029-PherosenseCadencePerf.md) | PherosenseCadencePerf | cerrada | — (cerrada sin cambios: sin beneficio medido, D1) |
| [SPEC-030](SPEC-030-CwdAssetsAndSaveNBibites.md) | CwdAssetsAndSaveNBibites | cerrada | — (reporte del usuario: CWD del `.exe` y `nBibites` en saves) |
| [SPEC-031](SPEC-031-ScenarioSaverFormPolish.md) | ScenarioSaverFormPolish | cerrada | — (reporte del usuario: Save Scenario wrap, `ResetToPreview` y preview) |
| [SPEC-032](SPEC-032-FertilityBackgroundGridParity.md) | FertilityBackgroundGridParity | cerrada | — (UI Preferences / Background: color picker, fertilidad, fondo y grilla) |
| [SPEC-033](SPEC-033-DocsSimplificationAndSpecRemoval.md) | DocsSimplificationAndSpecRemoval | cerrada | — (simplificación de documentación y descarte de `docs/spec/`) |
| [SPEC-034](SPEC-034-AnimatorNodeSelectionAndPopover.md) | AnimatorNodeSelectionAndPopover | cerrada | — (reporte de usuario: clic vs arrastre de nodos y recorte de `PointEditor`) |
| [SPEC-035](SPEC-035-SlowMotionModeToggle.md) | SlowMotionModeToggle | cerrada | — (reporte de usuario: sin pasos extra por debajo de 1x, modo vanilla opcional) |
| [SPEC-036](SPEC-036-TickCatchupBursts.md) | TickCatchupBursts | cerrada | — (reporte de usuario: picos de tps sin bajada de fps; cerrada sin corrección, no se reprodujo) |
| [SPEC-037](SPEC-037-TickThroughputBaseline.md) | TickThroughputBaseline | cerrada | — (petición del usuario: máximo tps estable y determinista) |
| [SPEC-038](SPEC-038-TesterTextAndOrganHover.md) | TesterTextAndOrganHover | cerrada | `916b821` (reportes de tester: iconos de órganos, etiqueta de spawner, edición de texto, animador) |
| [SPEC-039](SPEC-039-CanvasAnchoredPanels.md) | CanvasAnchoredPanels | cerrada | — (reporte del usuario: la GUI falla con otras resoluciones y aspect ratios) |
| [SPEC-040](SPEC-040-UiEditorAuditPerfAndTextInput.md) | UiEditorAuditPerfAndTextInput | cerrada (etapas 1-4; la 5 no se ejecutó, ver la spec) | — (reporte del usuario: bajón de tps con las UI de edición y entrada de texto sin fluidez) |
| [SPEC-041](SPEC-041-CorpseTpsAudit.md) | CorpseTpsAudit | cerrada | — (reporte del usuario: los cadáveres se comen los tps) |
| [SPEC-042](SPEC-042-TpsConsistencyAndRunProfile.md) | TpsConsistencyAndRunProfile | cerrada (etapas 1-4b) | — (reporte del usuario: tps inconsistentes y receta de ejecución) |
| [SPEC-043](SPEC-043-OpenSaveFolderMenus.md) | OpenSaveFolderMenus | cerrada | — (reporte del usuario: no abre carpetas de saves desde varios menús) |
| [SPEC-044](SPEC-044-TickBurstAfterStall.md) | TickBurstAfterStall | cerrada | — (reporte del usuario: pico de tps a x20–x50 y caída; tps estables y menos coste por tick) |
| [SPEC-045](SPEC-045-UiScaleNotApplying.md) | UiScaleNotApplying | cerrada | — (reporte del usuario: el ajuste UI Scale no cambia nada) |
| [SPEC-046](SPEC-046-TickCostLevelDiagnostics.md) | TickCostLevelDiagnostics | cerrada | — (SPEC-023 etapa 8: modo lento intermitente de --sim-thread y saltos de nivel del coste por tick en el modo por defecto) |
| [SPEC-047](SPEC-047-FollowTpsAndSaverRefresh.md) | FollowTpsAndSaverRefresh | cerrada | — (reporte del usuario: tps al seguir un bibite; botón de refrescar el preview al guardar escenario) |
| [SPEC-048](SPEC-048-PhysicsBridgeAndIslandCost.md) | PhysicsBridgeAndIslandCost | cerrada | — (petición del usuario: optimizar la física en Faithful; traspaso mundo↔física y coste por isla) |
| [SPEC-049](SPEC-049-CarriedXOrder.md) | CarriedXOrder | cerrada | — (petición del usuario: orden en x arrastrado entre ticks en la búsqueda de pares, tras SPEC-048) |
| [SPEC-050](SPEC-050-PerStagePoolGates.md) | PerStagePoolGates | cerrada | — (petición del usuario: cada etapa usa el pool solo donde gana en esta máquina; tras SPEC-048 y 049) |
| [SPEC-051](SPEC-051-NotificationTpsSpike.md) | NotificationTpsSpike | cerrada | — (reporte del usuario: una notificación de Windows dispara los tps; los fps no cambian) |
| [SPEC-052](SPEC-052-LongRunTpsDecay.md) | LongRunTpsDecay | cerrada | — (reporte del usuario: los tps caen sin parar pasadas las 20/50 horas, con pocos bibites y pellets) |

UI-P1-4 (informes de testers sin reproducir) sigue sin spec propia: SPEC-022 no encontró datos de reproducción; se abre cuando los haya.

## Plan por bloques (desde 2026-12-16, a petición del usuario)

El usuario ordena el trabajo por bloques; cada bloque usa specs existentes o abre las suyas.

| Bloque | Contenido | Specs | Estado |
|---|---|---|---|
| 0 | Integrar todo en `develop` | — | hecho (2026-12-16) |
| 1 | Caída de tps al abrir paneles o seguir un bibite; tps inconsistentes | `SPEC-040` etapa 4 (`21d399c`), `SPEC-042` etapa 4 (`7c7144b`) | hecho |
| 2 | Cadáveres y física: fugas de tps | `SPEC-041` etapas 3-7 | hecho (2026-12-16) |
| 3 | Errores de interfaz: abrir carpetas, miniatura de «Save Scenario», escala 0,5 con la ventana maximizada | `SPEC-043` | hecho (2026-12-17) |
| 4 | Física de contacto (coste de `solve`/`narrowphase` en islas grandes) y pool tuner | `SPEC-042` etapa 4b (`5a644a0`) | hecho (2026-12-17) |
| 5 | Features (lista por dar del usuario) | — | siguiente |

Sin specs en curso. `SPEC-040` etapa 5 (barrido de bugs de UI en editores) no se ejecutó: se abre spec nueva cuando haya un reporte. Límite anotado en `SPEC-043`: la pestaña Brain del Bibite Editor no crece con un lienzo más alto.

Estados: `borrador` → `aprobada` → `en curso` → `cerrada`.
