# SPEC-012 — SliderHandleCapture

- **Estado:** cerrada
- **Rama:** `fix/spec-012-slider-handle-capture`
- **Ítem:** UI-P1-1 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Que pulsar el tirador de un slider no lo haga saltar al puntero (como el `Slider` de Unity, que guarda el desplazamiento de la pulsación) y que soltar el botón fuera de la ventana suelte el slider, en zonas, materiales, bibites por defecto, torres, colocador de pellets, genes, editor de cerebro, vista de cerebro expandido y Scenario Editor del menú (H1 y H2 de la auditoría, incorporados por decisión del usuario).
Referencia: Unity `UI.Slider` (`OnPointerDown`: si el clic cae en el tirador, guarda el offset), `UIScripts/SliderDragHandler.cs`, `UIScripts/SettingHandles/*Slider.cs`. Rust: no hay widget común; los sliders viven en `panels/dyn_panel/`, `editors/{zone_editor,bibite_editor,brain_editor_ui,animators}.rs`, `lineage/lineage_settings.rs` y el manejo en `app/sim_editors.rs` (`slider_moved`). La etapa 1 inventaría los afectados.
**Fuera de alcance:** estilo visual; unificar los sliders en un widget único (decisión: no).

## 2. Contratos
- **D1 (decisión: parche por sitio):** una única función pequeña y compartida calcula el offset de pulsación y el valor al arrastrar; cada panel la llama. No se reescriben los paneles.
- **D2 (decisión: liberar al volver o al perder foco):** macroquad no captura el ratón. Si el botón se suelta fuera de la ventana, el slider se libera en el primer frame en que el puntero vuelve con el botón suelto o al perder el foco. Sin código específico de plataforma.
- **D3:** pulsar la pista (no el tirador) sigue saltando al punto, como Unity.

## 3. Pruebas
En `crates/bibites-view/src/app/tests.rs` y los tests del módulo de cada panel:
1. Pulsar el tirador sin arrastrar no cambia el valor; arrastrar Δx cambia el valor según Δx, no según la posición absoluta.
2. Pulsar la pista salta al punto.
3. Botón soltado fuera de la ventana → slider liberado al volver el puntero o al perder foco.
Un caso del test 1 por cada panel afectado.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: inventario de sliders afectados y cómo calcula cada uno el valor al pulsar | `7f66b36` |
| 2 | Función compartida de offset + aplicación en todos los paneles (tests 1-2) | `c298983` (alcance ampliado en `5a0e977`) |
| 3 | Liberación fuera de ventana (test 3) | `6dde315` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

### Etapa 1 — auditoría (sin cambios de código)
Referencia: `Here/` solo trae `SliderDragHandler.cs` (eventos begin/end drag) y `SettingSlider.SetValueFromSlider`; `UnityEngine.UI.Slider.OnPointerDown` es del motor (no está decompilado). Contrato usado: pulsar el tirador guarda el offset, pulsar la pista salta.

**Ya con offset de pulsación (no se tocan, salvo reutilizar la función):**
| Slider | Sitio |
|---|---|
| Ajustes del menú y TPS | `ui/menu/actions.rs` (`slider_grab`, `HeldSlider`) |
| Velocidad de tiempo, panel dinámico y ajustes de linaje (`DynSlide`) | `app/sim_editors.rs` (`begin_slider_hold`, `slider_moved`, `*_slider_grab`), `host/window.rs` |
| Pestaña Position (especies) y tiempo de Gene Analysis | `species_panel/position.rs`, `panels/gene_analysis.rs` (`Drag{grab}` propio, lógica duplicada) |

**Sin offset (saltan al puntero al pulsar):**
| Slider | Pulsación / arrastre |
|---|---|
| Torres | `app/core.rs` `tool_slide` |
| Colocador de pellets | `app/tools_hud.rs` `pellet_slide` |
| Zonas, grupos y animadores | `app/tools_hud.rs` `zone_slide` → `animator_actions.rs` `animator_slide` |
| Materiales | `app/tools_hud.rs` `material_slide` |
| Bibites por defecto | `app/tools_hud.rs` `bibite_slide` |
| Genes del Bibite Editor | `app/sim_editors.rs` `editor_gene_press/slide` |
| Editor de cerebro (peso, sesgo, act) | `editors/brain_editor_ui.rs` `editor_brain_hold`, `BrainDrag::Slider` |

**Hallazgos (fuera del texto original de la spec):**
- H1: los sliders del Scenario Editor del menú (`editors/scenario_editor.rs` `Drag::{Setting,Zone,Material,Bibite}`, `drag_to`; animadores en `scenario_editor/anim.rs`) saltan todos, incluido `Setting`, que en juego sí tiene offset.
- H2: la vista de cerebro expandido (`editors/expanded_brain_ui.rs` `expanded_slide`, `ExDrag::Slider`) salta.
- H3: `slider_grab_on` (`ui/menu/mod.rs`) usa un tirador de ±15 px de referencia; el editor de cerebro anota un tirador de 20 pt: comprobar el semiancho de cada panel en la etapa 2.
- H4: no hay ninguna detección de foco ni de ratón dentro de la ventana en el código; cada arrastre se suelta solo con `!primary_down` (etapa 3).

### Etapa 2 — offset de pulsación
- Función compartida: `menu::slider_grab_at` (offset de una pulsación según dónde está el tirador) y `menu::slider_follow` (no se mueve hasta que el puntero lo hace), en `ui/menu/mod.rs`. En juego, `App::press_slider` guarda el offset y `App::slider_x` da la posición del arrastre; `speed_slide` y `dyn_slide` pasan a usarlo.
- Paneles con offset ahora: torres, pellets, zonas/grupos/plantillas/animadores, materiales, bibites por defecto, genes, editor de cerebro, cerebro expandido y Scenario Editor (`EditorState::hold_slider`). Dónde está el tirador lo dice cada panel (`app/slider_hold.rs`, `editor_brain_slider_fraction`, `expanded_slider_fraction`, `EditorState::drag_handle`).
- Tests (tests 1-2): `app/slider_hold_tests.rs` (`check_slider`: pulsar el tirador no mueve, arrastrar Δx mueve según Δx, pulsar la pista salta) con un caso por panel: torre, pellets, zona, material, bibite, animador, gene, cerebro, cerebro expandido y Scenario Editor (ajuste y material).
- Sin tocar: Position y Gene Analysis (su `Drag{grab}` propio ya cumplía; la duplicación queda como deuda anotada).

### Etapa 3 — suelta fuera de la ventana
- Macroquad/miniquad no da captura ni evento de foco o de salida del puntero (en Windows no hay `SetCapture`), así que el botón soltado fuera no llega nunca. Lo único observable es una pulsación nueva mientras el botón sigue contando como mantenido: es una suelta perdida. `host/button_guard.rs` (`ButtonGuard`) lo detecta en `gather_input`: entrega un frame con el botón arriba (todos los arrastres se sueltan sin moverse) y la pulsación en el frame siguiente; una suelta que llegue entretanto se conserva.
- Menús (leen el ratón ellos mismos): `MenuState::release_stale_sliders` suelta los sliders de ajustes y del Scenario Editor al llegar una pulsación.
- Límite (D2 no cumplido a la letra): sin evento de foco ni de re-entrada, el slider se libera con la **primera pulsación al volver**, no antes. Mientras el puntero vuelve con el botón suelto y sin pulsar, el slider sigue siguiéndolo. Resolverlo exige un evento de plataforma que macroquad 0.4 no expone.
- Tests (test 3): `host/tests.rs` — `a_slider_held_when_the_button_is_let_go_outside_the_window_is_released_on_the_next_press` y `the_button_guard_leaves_ordinary_clicks_alone`.

### Cierre
`scripts\check.ps1` exit 0. Hashes: pasa a en curso `23c4b54`, etapa 1 `7f66b36`, alcance `5a0e977`, etapa 2 `c298983`, etapa 3 `6dde315`.
