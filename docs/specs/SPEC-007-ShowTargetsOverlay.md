# SPEC-007 — ShowTargetsOverlay

- **Estado:** en curso
- **Rama:** `fix/spec-007-show-targets-overlay`
- **Ítem:** UI-P0-2 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Verificar y cerrar. El tablero dice que *Show Targets* no dibuja etiquetas, pero el puerto ya tiene el ajuste `ShowBibiteTargets` (`app/user_settings.rs:348`), el dibujo con las constantes de `WeightDisplay` (`panels/target_weights.rs`) y su conexión en `render/mod.rs:1192` (solo con bibite vivo seleccionado y FOV visible). Esta spec confirma contra `Here/.../SimulationScripts/Rendering/WeightDisplay.cs` y `SettingScripts/UserSettings.cs:391` que no queda hueco, fija la cobertura con tests y corrige el tablero. Si la auditoría o un test encuentra un hueco real, se corrige aquí.
**Fuera de alcance:** otros overlays del panel View; coincidencia píxel a píxel de la fuente (la fuente `Roboto-Bold SDF NoOutline` ya está portada).

## 2. Contratos
- **D1:** contenido, posición, umbral (`MIN_VISIBLE` 0,05), fundido y condición de visibilidad según `WeightDisplay.cs`.
- **D2:** el ajuste se guarda y restaura con la clave del juego `ShowBibiteTargets` (ya es así).
- **D3:** solo render; el fingerprint de simulación no cambia.
- **D4 (hueco de la etapa 1, aprobado):** alternar en el panel View *Show Targets*, *Show Selected Bibite Field Of View* y *Show Status Bars* escribe el ajuste en el archivo de usuario al instante (`VisibilityPanel` los escribe en `UserSettings`), reutilizando `store_save_option`. Hasta ahora solo se leían al arrancar.

## 3. Pruebas
En `crates/bibites-view/src/render/tests.rs` (y `panels/target_weights.rs` si ya tiene tests, sin duplicar):
1. Interruptor ON con bibite vivo seleccionado y FOV visible: hay etiqueta por cada objeto sobre el umbral, con peso y porcentaje correctos.
2. Interruptor OFF, FOV oculto, o sin selección/bibite muerta: ninguna etiqueta.
3. Ajuste persistido: alternar los tres interruptores en el panel View → el archivo de ajustes los guarda → recargar → mismo estado.
Solo se escribe el test que no exista ya.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de `WeightDisplay.cs` y `UserSettings.cs` frente a `target_weights.rs`, `render/mod.rs` y `user_settings.rs`; lista de huecos (probablemente ninguno) | pendiente |
| 2 | Tests que falten (1-3) y corrección de huecos, si los hay | — |
| 3 | Cierre: `PARITY_REMAINING.md` (UI-P0-2) y `CHANGELOG.md` | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

**Etapa 1 (auditoría).** Coinciden con `WeightDisplay.cs`/`FieldOfViewDisplay.cs`: umbral 0,05 sobre peso/máximo del canal, alpha = raíz de esa razón, texto (peso 2 decimales, porcentaje 1 decimal sobre la suma del canal), offsets por tipo (mín. 10), cadáver con dos filas, orden de bucle y visibilidad (solo bibite vivo seleccionado con FOV visible; `fov_targets` vacío si está muerto). Clave y valor por defecto de `ShowBibiteTargets` iguales a `UserSettings.cs:391`; se lee al arrancar (`host/mod.rs:664`).
Huecos: (1) el interruptor del panel View (`app/core.rs` `OverlayKind::*`) no escribe el ajuste: D4; (2) faltan tests de la condición de dibujo (ON/OFF, FOV oculto, sin selección/muerto) y de persistencia; (3) `PARITY_REMAINING.md` UI-P0-2 desactualizado.
