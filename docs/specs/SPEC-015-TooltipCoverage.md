# SPEC-015 — TooltipCoverage

- **Estado:** en curso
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
| 1 | Auditoría (inventario por pantalla y clasificación de huecos), sin código | — |
| 2 | Arreglo del editor de escenarios (`list.tips`) y prueba 1 | — |
| 3 | Huecos de cableado del resto de pantallas y pruebas 2-3 | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` (huecos que queden) y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
