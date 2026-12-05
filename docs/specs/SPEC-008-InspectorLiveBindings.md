# SPEC-008 — InspectorLiveBindings

- **Estado:** borrador
- **Rama:** `feat/spec-008-inspector-live-bindings`
- **Ítem:** UI-P0-3 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Que el inspector nativo muestre valores vivos en los subelementos que hoy enseñan marcadores estáticos de captura: valores del grafo del cerebro, flujos y sliders de Biology y estadísticas del huevo.
Referencia: `UIScripts/UIPanels/BiologyPanel.cs`, `UIScripts/{BrainPanel,BrainPanelCommon}.cs`, `UIScripts/UIEgg.cs` (el tablero cita `EggStatsPanel.cs`, que no existe), `UIScripts/InfoHandles/*SliderHandle.cs`. Rust: `crates/bibites-view/src/ui/ui_runtime/`, `crates/bibites-view/src/panels/{biology_view,biology_popups,inspector_brain,stats_values}.rs` (el tablero cita `panels/biology.rs`, que no existe).
**Fuera de alcance:** edición desde el inspector; la ruta no nativa (si sigue existiendo).

## 2. Contratos
- **D1:** cada subelemento lee del estado de simulación del objeto seleccionado en cada frame de UI, con el mismo formato numérico (decimales, unidades) que el C#.
- **D2:** cambiar la selección (bibite → otra bibite → huevo → nada) nunca deja valores del objeto anterior.
- **D3:** solo lectura del estado; no cambia el fingerprint.

### Decisiones abiertas
1. **Inventario:** la etapa 1 lista cada marcador estático; ¿se cierra la spec con todos o se priorizan (grafo del cerebro primero)?
2. **Frecuencia de refresco:** ¿cada frame, o al ritmo de refresco del panel en Unity si este actualiza cada N frames (a confirmar en C#)?

## 3. Pruebas
En `crates/bibites-view/src/ui/ui_runtime/tests.rs`:
1. Bibite seleccionada: cambiar energía/órganos/actividad de neuronas en el estado → texto y sliders renderizados cambian igual.
2. Huevo seleccionado: progreso de eclosión y estadísticas siguen al estado.
3. Cambio de selección sin valores residuales (D2).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: inventario de marcadores estáticos y su fuente en C# | — |
| 2 | Grafo del cerebro + test 1 (parte cerebro) | — |
| 3 | Biology (flujos, sliders) + test 1 | — |
| 4 | Huevo + tests 2-3 | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
