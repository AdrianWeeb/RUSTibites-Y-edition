# Specs de RUSTibites

Punto de entrada por sesión. Método y reglas: `AGENTS.md`. Plantilla: [`template/SPEC-000-Template.md`](template/SPEC-000-Template.md).
`docs/spec/` (singular) contiene las specs históricas por módulo y no se mezcla con este índice.

**Foco actual:** lote 1 cerrado (SPEC-002, SPEC-003, SPEC-007, SPEC-011, SPEC-012, SPEC-013 y SPEC-015), SPEC-001, SPEC-004, SPEC-005, SPEC-006, SPEC-008, SPEC-009, SPEC-010, SPEC-014, SPEC-017, SPEC-018, SPEC-019, SPEC-020 y SPEC-021 cerradas. SPEC-022 cerrada. SPEC-023 en curso (etapa 1 cerrada; etapas 2, 3 y 4 descartadas sin código; etapa 7, medida del visor, hecha; quedan 6 y 5). Una etapa o spec por chat.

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
| [SPEC-023](SPEC-023-LargeWorldPerformance.md) | LargeWorldPerformance | en curso | — (reporte del usuario, rendimiento 2k–10k) |

UI-P1-4 (informes de testers sin reproducir) sigue sin spec propia: SPEC-022 no encontró datos de reproducción; se abre cuando los haya.

Estados: `borrador` → `aprobada` → `en curso` → `cerrada`.
