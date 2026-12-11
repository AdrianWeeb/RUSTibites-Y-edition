# SPEC-039 — CanvasAnchoredPanels

- **Estado:** aprobada (por el usuario el 2026-12-11)
- **Rama:** `fix/spec-039-canvas-anchored-panels` (desde `develop`)
- **Ítem:** — (reporte del usuario: la GUI falla con otras resoluciones y aspect ratios)

## 1. Objetivo y alcance
Que todos los paneles se vean y respondan bien en cualquier ventana y con cualquier UI Scale, no solo a 1920×1080.

### Modelo (verificado leyendo el código)
- `UiFrame::scaler` (`ui/mod.rs` l. 1678) = `min(h/1080, w/1920).max(0,5) × UIScale`, como `UIScaler.totalScale` del juego (`UserSettings.cs` l. 17). Por tanto el lienzo en px de referencia es `ventana / escala` y **solo mide 1920×1080 en 16:9 con UI Scale 1**:
  - 2560×1080 (21:9) → lienzo 2560×1080: sobra ancho.
  - 1920×1200 (16:10) → 1920×1200; 1024×768 (4:3) → 1920×1440: sobra alto.
  - 1920×1080 con UI Scale 1,33 → ≈1440×810: **falta** lienzo. Todo lo anclado a 1080 o 1920 queda fuera de la pantalla.
- SPEC-006 resolvió los paneles hechos de nodos capturados (`ui_layout::relayout`, anclas, `dyn_panel_offset`). Dejó fuera los paneles **dibujados a mano**, que fijan posiciones en px de referencia.

### Inventario inicial (código de producción, sin contar tests)
| Archivo | Defecto | Efecto |
|---|---|---|
| `panels/hud.rs` l. 1789 y 2317 | `s = width / 1920` (ventana de gráficas y su leyenda) | Ignora el alto y el UI Scale: en 21:9 crece ×1,33 y se sale por abajo; en 4:3 queda pequeña |
| `panels/hud.rs` l. 1533 y 1840 | Centro en `540`; fondo `1920×1020` | Descentrado y sin cubrir el lienzo fuera de 16:9 |
| `panels/placer_panel.rs` l. 146 y 308 | `top = 1080 - …` (anclado abajo) | Flota en 16:10/4:3; se corta con UI Scale > 1 |
| `panels/save_dialog.rs` l. 289-290 | Centrado en `(1920, 1080)/2` | Descentrado; se puede salir con UI Scale > 1 |
| `editors/template_editor_ui.rs` l. 318 y 678 | Título centrado en `960`; gráfica en `x = 1470` | Descentrado en 21:9 y fuera de la pantalla con UI Scale > 1 |
| `panels/gene_analysis.rs` l. 29-38 | `BODY`/`PLOT`/`SLIDER` de pantalla completa fijos (`y` hasta 1022) | Cortado con UI Scale > 1; sin usar el ancho extra |
| `app/core.rs` l. 723-724 | Zona de rueda del inspector con `screen.y / 1080` | Mal en 4:3 (debe usar `scaler`) y sin UI Scale |
| `panels/inspector_brain.rs` l. 144, `species_panel/brain.rs` l. 410 | `1080 - 350 × escala` | Por comprobar contra el C#: puede ser una peculiaridad del juego (paridad) |
| `host/window.rs` l. 1315 | Vídeo del menú escalado con `sx ≠ sy` | Se deforma fuera de 16:9; por comprobar si Unity hace lo mismo (`RawImage` estirada) |

La etapa 1 completa el inventario con todos los paneles que llaman a `UiFrame::scaler` (los que no consultan `canvas_size()` son los sospechosos: `challenge_end`, `tower_panel`, `error_popup`, `warning_popup`, `tooltip`, `selection_ui`, `species_panel/position` y otros).

**Fuera de alcance:** los paneles que ya resuelve `relayout` (SPEC-006); el texto que envuelve distinto; cambios de diseño.

## 2. Contratos
- **D1:** un único helper en `ui/` (`CanvasAnchor`) convierte un rectángulo de la captura 1920×1080 más su ancla (esquinas, bordes, centro; las del prefab cuando existen en `ui_layout.json`) al lienzo actual. Ningún panel vuelve a escribir `1920.0`, `1080.0`, `960.0` ni `540.0` fuera de ese helper y de los tests.
- **D2:** el ancla de cada panel es la del prefab del juego cuando está en la captura; si no lo está, se elige la que deja el panel donde el jugador lo espera y se anota en el registro.
- **D3:** a 1920×1080 con UI Scale 1, todo queda igual que hoy, píxel a píxel y clic a clic (sin regresiones).
- **D4:** contención: en cada lienzo de la matriz, todo rectángulo dibujado y toda zona de clic de cada panel quedan dentro del lienzo, y cada zona de clic coincide con lo dibujado.
- **D5:** matriz de lienzos (la de SPEC-006 más 4:3): 1920×1080, 2560×1080, 1920×1200, 1024×768, 1600×900, 1280×720, 1000×1000, y 1920×1080 con UI Scale 0,75 y 1,33.
- **D6:** ningún cambio toca `bibites-core`.

## 3. Pruebas
Tests sintéticos (sin `testdata/`, solo `assets/game/`):
1. `every_hand_drawn_panel_fits_every_canvas`: recorre los paneles del inventario en la matriz D5 y comprueba D4.
2. `hand_drawn_panels_are_unchanged_at_the_capture_canvas`: D3, comparando con la geometría actual a 1920×1080.
3. Un test por panel corregido con su ancla (p. ej. el placer toca el borde inferior en 1920×1200).
4. `scripts\check.ps1` detecta constantes nuevas `1920.0`/`1080.0` fuera de `ui/` y de los tests (aviso o error, a decidir en la etapa 1).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría completa: inventario de todos los paneles, ancla de cada uno según el prefab y test 1 en rojo como línea base | — |
| 2 | `CanvasAnchor` + HUD de gráficas, placer y diálogo de guardado + tests 2-3 | — |
| 3 | Editor de plantillas, análisis de genes, zona de rueda del inspector y resto del inventario | — |
| 4 | Pop-ups, tooltips y avisos (`error_popup`, `warning_popup`, `tooltip`) + aviso del gate (test 4) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/CHANGELOG.md` actualizado (`PARITY_REMAINING.md` si algún ancla es de paridad)
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- Auditoría inicial (solo lectura) del 2026-12-11: modelo del lienzo e inventario de la sección 1. Verificación en la app real (sin capturas del juego): opcional, en local.
