# SPEC-018 — BiologyBarsFlowGrowthAge

- **Estado:** cerrada
- **Rama:** `fix/spec-018-biology-bars`
- **Ítem:** — (reporte de tester, captura 1: barras del panel Biología)

## 1. Objetivo y alcance
Corregir tres fallos visuales de las barras del panel Biología que se ven en el reporte, y verificar cada uno contra `Here/` antes de tocar código.

1. **Flow: falta la marca negra central.** El relleno de `EnergyFlowInfo/CenterPoint` empieza en x=245 (`ui_runtime/compose.rs:669-670`), la misma coordenada del centro. Hipótesis: el relleno tapa la marca. Verificar en `Here/` el orden de dibujo y la marca del `RateSliderHandle`.
2. **Growth y age llegan al final del tubo** en lugar de pararse antes de su marca negra. El código usa `scaled_x(maturity / scale)` con `scale = max(1.25, valor)` (`panels/biology_view.rs:925-945`), así que con maturity=1 el relleno debería quedar al 80 %. Hay que reproducir con un bibite de maturity cercana a 1 y comparar con la vanilla.
3. **Flow: alineación.** El reporte pide relleno desde la izquierda. Vanilla crece desde el centro (comentario de `biology_view.rs:846`). Es un cambio de diseño, no un error: requiere aprobación explícita antes de implementarlo.

**Fuera de alcance:** tipografía general del panel (queda como nota aparte, reporte "inconsistent typesetting").

## 2. Contratos
- `bar_edit` y `flow_reach` son funciones puras de `(valor, escala)`. Sus salidas no cambian sin test nuevo.
- **D1:** la escala de growth y age la fija `Here/…/BiologyPanel.cs:265-267` (`InitProgressHandle(1.25, 1)` y `1.25 × umbral`). No se cambia sin evidencia de la vanilla.
- **D2:** si el punto 3 se aprueba, el centro del relleno de flow pasa a ser el borde izquierdo del track (x=16). Requiere aprobación.

## 3. Pruebas
- Paso 0 (antes de código): reproducir los tres casos con valores sintéticos y capturar `ComposedRect` de cada nodo. Registrar el resultado en la spec.
- Test de regresión para cada fallo (sin `testdata/`): `inspector_live_tests.rs` ya cubre `the_biology_bars_and_the_flow_follow_the_state_of_the_bibite`; añadir casos de maturity ≈ 1 y de flow ≈ 0.
- Criterio: marca visible en flow; relleno de growth/age ≤ marca cuando el valor es menor que 1.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 0 | Reproducir y confirmar causa de 1 y 2 con `Here/` (sin código) | — |
| 1 | Corregir el orden de dibujo o la marca de flow (si 1 se confirma) | `43b85f6` |
| 2 | Corregir la escala de growth/age (si 2 se confirma) | no aplica (sin defecto) |
| 3 | Alineación de flow (solo si D2 aprobado) | no aplica (D2 no aprobado) |

## 5. Criterio de cierre
- [x] Tests de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/CHANGELOG.md` actualizado
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
### Etapa 0 (lectura de `Here/`, sin código)
- **Flow, marca (punto 1):** en el árbol de `EnergyFlowInfo/CenterPoint` el orden es `PositiveFill, NegativeFill, PositiveRateText, NegativeRateText, divider` (`assets/game/ui_layout.json`). El `divider` es el último hermano: la vanilla lo dibuja **encima** de los rellenos, y `RateSliderHandle.UpdatePixelUnitRatio` lo deja de `2 × pixelLength` = 4 de ancho. `compose.rs` solo reescribe los rellenos y los textos; el `divider` conserva su rect capturado. Por lectura, el relleno no tapa la marca: la hipótesis del punto 1 **no se confirma** y falta ver la causa real (orden de emisión o tinte del `divider`).
- **Growth/age (punto 2):** `InfoSliderHandle.OnValueChange` sube la escala a `|valor| + max(|valor| / (1/bufferFactor − 1), bufferValue)` cuando `|valor| ≥ escala − max(escala × bufferFactor, bufferValue)`. En las barras `bufferFactor = bufferValue = 0` (`stats_values.rs:169`), así que la escala pasa a ser el valor y el relleno llega al final del tubo exactamente cuando el valor supera `1.25` (growth) o `1.25 × umbral` (age). Marca: `ScaledX(target) − 4 × pixelLength` = `scaled_x − 8`, igual que `bar_edit`. Rust coincide con la vanilla; la hipótesis del punto 2 **no se confirma** como defecto de fórmula.
- **Límite:** las texturas del juego no están extraídas en este equipo (`UiAssets::empty()` no dibuja imágenes), así que no hay captura de `ComposedRect` con imagen. Pendiente decidir si se reproduce con las texturas locales o se cierra con tests de fórmula.
- **Captura (etapa 0, revisada):** con la vanilla y RUSTibites abiertos, la vanilla muestra la marca negra del flow al centro; RUSTibites no la dibujaba. Causa: en la captura nativa `divider` es un `Image` sin sprite, color 0.149, `active_in_hierarchy: false`, sin rect propio, y `compose.rs` solo reescribía rellenos y textos. Growth y age: sin diferencia de fórmula frente a la vanilla (punto 2 sin defecto confirmado).
- **Etapa 1:** `FlowPart::Divider` (siempre visible, centrado en 245, 4 de ancho). Test `the_flow_bars_divider_is_a_part_of_the_bar_and_always_shows`.
- **D2 (flow desde la izquierda):** sin aprobación explícita; la etapa 3 no se toca.
