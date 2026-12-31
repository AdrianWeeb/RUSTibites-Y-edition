# Specs de RUSTibites

Punto de entrada por sesión. Método y reglas: `AGENTS.md`. Plantilla: [`template/SPEC-000-Template.md`](template/SPEC-000-Template.md).

**Current focus:** `SPEC-069` (WASM prototype): measured on Linux and Wine, waiting for a run on the user's Windows machine. `SPEC-077` (single owner and regional physics) and `SPEC-079` (Save Scenario form) closed on 2026-12-28. Approved and waiting: `SPEC-076` (Rust 1.101). Both belong to milestone M1 of the [modding framework](../modding/README.md).

**Previous focus (2026-12-19 to 2026-12-21):** `SPEC-053` to `SPEC-060`: the long-run TPS collapse (an animated drag woke resting pellets and corpses), reliable benchmarks, save version stamps, tester reports and the cost of resting corpses in crowded worlds; all closed and integrated in `develop`.

**Foco anterior:** release `0.3.0` (2026-12-19), con `SPEC-001`–`SPEC-052` cerradas e integradas en `develop`. Ganancias medidas del bloque de rendimiento: `SPEC-047` (el hilo de ticks pide núcleo rápido) y `SPEC-049` (orden en x arrastrado entre ticks); `SPEC-051` y `SPEC-052` son correcciones sin medir en una partida real; `SPEC-048` y `SPEC-050` no dieron ganancia (instrumentos y anulación por etapa de `RUSTIBITES_GATES`). Sin specs en curso; pendiente sin spec: seguir un bibite cuesta ~14 % de tps. Siguiente: bloque 5 (features, lista por dar del usuario) o un reporte nuevo. Detalle por spec en `docs/CHANGELOG.md`. Una etapa o spec por chat.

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
| [SPEC-055](SPEC-055-SaveStampsPresentVersion.md) | SaveStampsPresentVersion | cerrada | — (found while measuring SPEC-053: `run --save` kept the old scene version) |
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
| [SPEC-053](SPEC-053-AnimatedSettingsWakeStorm.md) | AnimatedSettingsWakeStorm | cerrada | — (user report: TPS collapse as simulated time goes by; an animated drag wakes every resting pellet) |
| [SPEC-054](SPEC-054-ReliableTestsAndBenchmarks.md) | ReliableTestsAndBenchmarks | cerrada | — (user request: tests and benchmarks that catch the TPS collapse of long games and print accurate figures; after SPEC-053) |
| [SPEC-056](SPEC-056-LiveMaterialSettings.md) | LiveMaterialSettings | cerrada | — (tester report, issue #4: hardcoded material constants ignore the live material settings) |
| [SPEC-057](SPEC-057-ForeignCursorClip.md) | ForeignCursorClip | cerrada | — (tester report, issue #5: other windowed games cannot confine the cursor while RUSTibites is open) |
| [SPEC-058](SPEC-058-BlindVision.md) | BlindVision | cerrada | — (tester report: some bibites see nothing in their field of view; ghost spatial-hash entries fill the 128-slot vision buffer) |
| [SPEC-059](SPEC-059-SleepingCorpseBridgeWalk.md) | SleepingCorpseBridgeWalk | cerrada | — (user report: low TPS in crowded worlds; sleeping corpses still walk the physics bridge arrays) |
| [SPEC-060](SPEC-060-RestingCorpseTurnCost.md) | RestingCorpseTurnCost | cerrada | — (user report: low TPS in crowded worlds; per-corpse turn, hash refresh and summaries of resting corpses) |
| [SPEC-061](SPEC-061-SimulationPagePerformanceOptions.md) | SimulationPagePerformanceOptions | cerrada | — (user request: performance options on the Simulation page, off by default, applied after a restart) |
| [SPEC-063](SPEC-063-SingleMeatPileOnDeath.md) | SingleMeatPileOnDeath | cerrada | — (tester report, issue #9: with corpses off a death leaves 3-5 full meat pellets) |
| [SPEC-064](SPEC-064-UiScaleAndResolution.md) | UiScaleAndResolution | cerrada | — (user report: UI Scale and Screen Resolution do nothing in the title menu, and panels lose their proportions at other scales) |
| [SPEC-065](SPEC-065-ClicksUnderScreens.md) | ClicksUnderScreens | cerrada | — (user report: a click under an open title-menu screen reaches the title's buttons) |
| [SPEC-066](SPEC-066-OneSaveFolder.md) | OneSaveFolder | cerrada | — (user report: the saves folder and the list of saves change from one time to the next) |
| [SPEC-067](SPEC-067-NoCorpsesInSaves.md) | NoCorpsesInSaves | cerrada | — (user report: loading a save brings back hundreds of corpses; the Load card counts them) |
| [SPEC-068](SPEC-068-ExperimentalBackground.md) | ExperimentalBackground | cerrada | — (user report: the experimental background has nothing to do with the original game's; the Red Death bloom had the same fault) |
| [SPEC-069](SPEC-069-WasmPrototype.md) | WasmPrototype | en curso | — (user request: modding framework, [M1](../modding/README.md)) |
| [SPEC-070](SPEC-070-ModLoadingSandbox.md) | ModLoadingSandbox | borrador | — (user request: modding framework, [M1](../modding/README.md)) |
| [SPEC-071](SPEC-071-FirstModApiAndKit.md) | FirstModApiAndKit | borrador | — (user request: modding framework, [M1](../modding/README.md)) |
| [SPEC-072](SPEC-072-ModEvents.md) | ModEvents | borrador | — (user request: modding framework, [M2](../modding/README.md)) |
| [SPEC-073](SPEC-073-ModWorldReading.md) | ModWorldReading | borrador | — (user request: modding framework, [M2](../modding/README.md)) |
| [SPEC-074](SPEC-074-ModCommands.md) | ModCommands | borrador | — (user request: modding framework, [M2](../modding/README.md)) |
| [SPEC-075](SPEC-075-ModTestingAndReference.md) | ModTestingAndReference | borrador | — (user request: modding framework, [M2](../modding/README.md)) |
| [SPEC-076](SPEC-076-Rust1101.md) | Rust1101 | aprobada | — (user request: modding framework, [M1](../modding/README.md)) |
| [SPEC-077](SPEC-077-SingleOwnerRegionalPhysics.md) | SingleOwnerRegionalPhysics | cerrada | — (user request: change the data architecture for speed, physics first) |
| [SPEC-078](SPEC-078-EggRigidBodyInSaves.md) | EggRigidBodyInSaves | cerrada | — (save parity gap found by `SPEC-077`: a moving egg stops after saving and loading) |
| [SPEC-079](SPEC-079-ScenarioSaverForm.md) | ScenarioSaverForm | cerrada | — (tester report: the Save button of the Save Scenario form does nothing) |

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
