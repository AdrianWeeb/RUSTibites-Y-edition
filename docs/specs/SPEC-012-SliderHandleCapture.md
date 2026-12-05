# SPEC-012 — SliderHandleCapture

- **Estado:** en curso
- **Rama:** `fix/spec-012-slider-handle-capture`
- **Ítem:** UI-P1-1 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Que pulsar el tirador de un slider no lo haga saltar al puntero (como el `Slider` de Unity, que guarda el desplazamiento de la pulsación) y que soltar el botón fuera de la ventana suelte el slider, en zonas, materiales, bibites por defecto, torres, colocador de pellets, genes y editor de cerebro.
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
| 1 | Auditoría: inventario de sliders afectados y cómo calcula cada uno el valor al pulsar | — |
| 2 | Función compartida de offset + aplicación en todos los paneles (tests 1-2) | — |
| 3 | Liberación fuera de ventana (test 3) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
