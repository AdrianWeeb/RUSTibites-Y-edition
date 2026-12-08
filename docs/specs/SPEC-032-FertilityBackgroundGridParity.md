# SPEC-032 — FertilityBackgroundGridParity

- **Estado:** cerrada
- **Rama:** `feat/spec-032-fertility-background-grid`
- **Ítem:** Paridad UI/Render de *UI Preferences* y *Background* (previo a publicación de fork)

## 1. Objetivo y alcance

Cerrar las brechas de paridad en las preferencias de **Fertilidad**, **Fondo** y **Grilla** de `Settings → Graphics` (`UI Preferences` y `Background`) y su reflejo en vivo en el renderizado del mundo, contrastado contra `Here/`:

- **Referencias en `Here/`:**
  - `SettingScripts/UserSettings.cs`: `FertilityColor` (`allowAlphaChange = true`, default `#0B8000FF`), `BackgroundColor` (`allowAlphaChange = false`, default `#000030`), `ShowGrid`, `GridStep1` (10..1000, log10), `GridLineWidth1` (1..10), `GridColor1` (`allowAlphaChange = true`, `#FFFFFF40`), `GridStep2` (10..100, log10), `GridLineWidth2` (1..25), `GridColor2` (`allowAlphaChange = true`, `#FFFFFF66`), `ShowTexture`, `TextureColor` (`allowAlphaChange = false`, `#333343`).
  - `UIScripts/SettingHandles/SettingsColorPicker.cs` + `HSVPicker`: modal de selección de color (cuadrado SV + barra Hue + barra Alpha condicional a `allowAlphaChange` + código hex `#RRGGBBAA` / `#RRGGBB` + contraste de texto negro/blanco según `HSV.V > 0.5` + Submit/Enter y Cancel/Escape).
  - `UIScripts/SettingHandles/UserSettingsManager.cs`: `UpdateFertilityColor` (`Shader.SetGlobalColor("_FertilityColor", val)` con RGBA completo) y `graphicsOptions` (`LogIntSettingSlider` base 10 para `GridStep1` y `GridStep2`).
  - `UIScripts/SettingHandles/SubSettingsGroupHandle.cs`: interacción del engranaje (`editSubSettingsButton`), cierre al apagar el maestro y `ResetValue`.
  - `OneUseScripts/BackgroundManager.cs`: `UpdateBackgroundColor`, `UpgradeBackgroundLines`, `UpdateTexture`, `UpdateTextureColor`, `UpdateLineThresholds`, `UpdateLinesAlpha`.

- **Brechas concretas ya detectadas en `crates/bibites-view`:**
  1. **Color Picker no implementado:** pulsar `ColorDisplay` en cualquier ajuste de color (`Fertility Color`, `Background Color`, `Fine Grid Color`, `Coarse Grid Color`, `Texture Color`) emite `MenuCommand::Unavailable(4)` (`ui_runtime/compose.rs:2284`).
  2. **Swatch de `ColorDisplay` desincronizado / teñido erróneo:** en captura real del visor, `Fertility Color` (`#0B8000`) muestra borde verde oscuro pero relleno interior naranja; hay que auditar el árbol de nodos de `ColorPicker(Clone)` en el dump nativo para teñir el nodo correcto (`colorDisplay`) y no solo el contenedor.
  3. **Formato hex y contraste de texto (`SettingsColorPicker.cs:89-97`):** `user_settings.rs:854` decide `#RRGGBB` vs `#RRGGBBAA` por `color[3] == 255` en lugar de `allowAlphaChange`, y el color del texto hex no cambia a negro/blanco según `HSV.V > 0.5`.
  4. **Alfa de `Fertility Color` descartado en el render:** `host/mod.rs:651-652` copia solo `[r, g, b]` a `assets.background.zone_base`, ignorando `fertility[3]` pese a que `FertilityColor.allowAlphaChange = true` y `UserSettingsManager.UpdateFertilityColor` pasa `Color` RGBA al shader.
  5. **Sliders lineales en lugar de logarítmicos en `Grid Options`:** `GridStep1` (`10..1000`) y `GridStep2` (`10..100`) usan `Kind::Int` lineal en `user_settings.rs`, mientras `UserSettingsManager.cs:188,191` usa `LogIntSettingSlider(..., 10f)`.
  6. **Sincronización in-world ↔ `UserSettings`:** auditar que alternar `Show Grid` / `Show Fertility` desde el panel `VisibilityPanel` en el mundo y modificar colores/grilla/fondo en Settings actualicen el render en vivo y persistan en `UserSettings` sin reiniciar.

**Fuera de alcance:**
- Reescribir los globales de cámara estimados del shader experimental de parallax (D27 en `DEVIATIONS.md`).
- Cambios en `bibites-core` o en la simulación determinista (el fingerprint dorado no debe cambiar).
- Formularios ajenos a *UI Preferences* / *Background* (p. ej. *Save Scenario*, cubierto en `SPEC-031`).

## 2. Contratos

- **D1 (`allow_alpha` explícito en `Def`):** `Kind::Color` distingue `allow_alpha: bool` (`Fertility Color`, `Fine Grid Color`, `Coarse Grid Color` = `true`; `Background Color`, `Texture Color` = `false`). `UserSettings::display` formatea `#RRGGBBAA` siempre que `allow_alpha == true` y `#RRGGBB` cuando `false` (`SettingsColorPicker.cs:89-95`).
- **D2 (Contraste de texto):** El texto del código hex en `ColorPicker(Clone)` usa negro `[0, 0, 0, 255]` si `max(r, g, b) / 255.0 > 0.5` (`HSV.V > 0.5`) y blanco `[255, 255, 255, 255]` en caso contrario (`SettingsColorPicker.cs:96-97`).
- **D3 (Modal `SettingsColorPicker`):** Al pulsar `ColorDisplay` se abre un modal activo en `MenuState` con:
  - Selector 2D de Saturación/Valor (SV) y barra de Tono (Hue), arrastrables con ratón.
  - Barra de Alfa visible únicamente si `allow_alpha == true`.
  - Entrada/edición de código hex (`#RRGGBB` o `#RRGGBBAA`) y vista previa del color actual.
  - Botones `Submit` (y tecla `Enter`) que aplican y persisten en `UserSettings`, y `Cancel` (y tecla `Escape`) que restauran el color previo y cierran el modal.
  - Desaparece `MenuCommand::Unavailable(4)` para `ColorDisplay`.
- **D4 (Propagación de alfa en fertilidad):** `BackgroundStyle::zone_base` pasa a conservar RGBA (`[u8; 4]`) y el renderizado de `ZoneDisc` / vista previa de zonas multiplica la opacidad de zona por `fertility_alpha / 255.0` (verificando en Etapa 1 la fórmula exacta del shader `PelletSpawnPoint` en `Here/` / `render/internals_shaders/`).
- **D5 (Escala logarítmica de grilla):** `Fine Grid Step` (`10..1000`) y `Coarse Grid Step Factor` (`10..100`) usan mapeo logarítmico base 10 en fracción ↔ valor (`LogIntSettingSlider`), conservando clamps y persistencia `PlayerPrefs`/TOML.
- **D6 (Aislamiento):** Cero cambios en `bibites-core` ni en `bibites-io`.

## 3. Pruebas

- Tests sintéticos en `crates/bibites-view` (sin `testdata/`):
  1. `color_display_formats_hex_by_allow_alpha_and_picks_hsv_v_contrast`: verifica `#RRGGBBAA` vs `#RRGGBB` y color de texto negro/blanco en bordes `V <= 0.5` y `V > 0.5`.
  2. `color_picker_swatch_tints_fill_node_without_orange_residual`: verifica en el `UiFrame` emitido para `Settings → Graphics` que `Fertility Color` (`#0B8000FF`) y `Background Color` (`#000030`) tiñen el rectángulo de muestra con el color vivo exacto.
  3. `color_picker_modal_edits_submits_cancels_and_respects_allow_alpha`: abre el modal en `Fertility Color` (con alfa) y `Background Color` (sin alfa), arrastra SV/Hue/Alpha, comprueba `Cancel`/`Escape` (restaura) y `Submit`/`Enter` (persiste en `UserSettings`).
  4. `grid_step_sliders_use_log10_scale_and_update_background_style`: verifica que fracción `0.5` en `Fine Grid Step` (`10..1000`) da `100` y en `Coarse Grid Step Factor` (`10..100`) da ~`32`, y que `apply_grid` y `push_game_grid` aplican pasos, grosores, colores y `UpdateLinesAlpha`.
  5. `fertility_alpha_and_background_texture_propagate_to_scene`: verifica que `Fertility Color` con alfa parcial escala la opacidad de `ZoneDisc`, que `Background Color` y `Texture Color` + `Show Experimental Background` llegan a `BackgroundCells` / fondo, y que los toggles del `VisibilityPanel` sincronizan con `UserSettings`.

## 4. Etapas

| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría exacta del árbol `ColorPicker(Clone)` en el dump nativo, `PelletSpawnPoint` (alfa de `_fertilityColor`), `BackgroundManager` y `VisibilityPanel` ↔ `UserSettings` | (auditoría en registro) |
| 2 | Corrección del swatch `ColorDisplay`, formato `#RRGGBBAA`/`#RRGGBB`, contraste `HSV.V`, alfa de `Fertility Color` en render y sliders `LogInt` de `Grid Options` | `46c0ca7` |
| 3 | Implementación del modal interactivo `SettingsColorPicker` (SV, Hue, Alpha condicional, Hex, Submit/Cancel, Enter/Escape) y sincronización en vivo con el mundo | `ec87256` |
| 4 | Tests sintéticos completos, `scripts\check.ps1` y cierre de spec | `5e181ec` |

## 5. Criterio de cierre

- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro

- **Etapa 1 (auditoría):**
  - En `assets/game/ui_runtime_native/main_menu_settings_graphics.json.gz`, `ColorPicker(Clone)/ColorDisplay` es el marco/botón blanco (`Button_UI`) y su hijo `ColorDisplay/colorImage` es el relleno interior (`size_delta: (-8, -8)`, `flatMat`), que en el dump venía teñido de naranja (`#E79B00FF`). `compose.rs` estaba tiñendo `ColorDisplay` en vez de `colorImage`.
  - `ColorDisplay/colorvalue` aplica contraste negro si `HSV.V > 0.5`, blanco si `<= 0.5` (`SettingsColorPicker.cs:96-97`), y formatea `#RRGGBBAA` si `allowAlphaChange == true` o `#RRGGBB` si `false` (`SettingsColorPicker.cs:89-95`).
  - `UserSettingsManager.UpdateFertilityColor` pasa RGBA completo a `_FertilityColor`; `assets.background.zone_base` pasa a `[u8; 4]` y escala la opacidad de `ZoneDisc`, zonas rectangulares y vistas previas (`position.rs`, `zone_preview.rs`) por `base[3] / 255.0`.
  - `UiAction::ToggleOverlay` en `app/core.rs` no persistía `Show Grid`, `Show Fertility`, `Show Ruler` ni `Show Pheromones` en `UserSettings`; se conectó `store_save_option` igual que `StatusBars`, `FieldOfView` y `Targets`.
- **Etapas 2–4:** implementadas en `46c0ca7`, `ec87256` y `5e181ec`. `scripts\check.ps1` exit 0 (`1007 passed` en `bibites-view`, 0 fallos, cero cambios en `bibites-core`/`bibites-io`).
