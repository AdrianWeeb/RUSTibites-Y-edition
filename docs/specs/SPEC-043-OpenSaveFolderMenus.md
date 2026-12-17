# SPEC-043 — OpenSaveFolderMenus

- **Estado:** cerrada (2026-12-17; aprobada por el usuario el 2026-12-15; alcance ampliado el 2026-12-17 al bloque 3 de errores de interfaz, a petición del usuario)
- **Rama:** `fix/spec-043-bloque-ui` (desde `develop`)
- **Ítem:** — (reporte del usuario: no se pueden abrir las carpetas de saves desde varios menús)

## 1. Objetivo y alcance
Que «abrir carpeta» funcione, o diga por qué no, desde **todos** los menús que lo ofrecen.

Lo leído hoy:
- Hay dos implementaciones de lanzamiento: `app/core.rs:2317 open_folder_in_os` (`explorer`/`open`/`xdg-open`, resultado descartado con `let _ =`) y `bibites-io/src/storage.rs:1155 open_in_file_manager` (devuelve `Result`, con `/select,` para archivos). La primera no la usa la segunda.
- Solo hay dos puntos de llamada: `ControlCommand::OpenFolder` (`app/core.rs:2006`, carpeta `Scenarios`) y `MenuCommand::OpenFolder` / `LibraryOpenFolder` (`ui/menu/actions.rs:1754` y `:1854`, `Scenarios` y `Bibites`, filtradas con `.is_dir()` y mensaje de estado si no existe).
- No hay ningún «abrir carpeta» para la carpeta de **partidas guardadas** (`Savefiles`, `SaveController.cs:27`), que es la de vanilla `persistentDataPath/Savefiles`.
- Un fallo de `spawn()` se traga sin mensaje: el botón «no hace nada».

Hipótesis a confirmar: (1) falta el botón/comando en menús de saves; (2) `data_roots.first()` / `library_root` no apuntan a donde están los saves del usuario; (3) el error de `explorer` se descarta; (4) rutas relativas/UNC con `\\?\` que `explorer` no abre.

**Reporte del usuario (2026-12-16, con capturas):** «el open saves files button no sirve de nada»: el botón de la carpeta de la lista de partidas (`LoadGamePanel`, tooltip «Open Saves Folder»).

Causa hallada (2026-12-17): ese botón (`LoadGamePanel/.../SettingToggle/Button`) estaba mapeado a `MenuCommand::ImportFiles`, que solo escribe «Drop a .zip… onto the window» en la línea de estado; vanilla llama `LoadGamePanel.OpenSaveFolder` (`explorer /root,<SavePath>`, `LoadGamePanel.cs:206`). Además la carpeta de partidas de respaldo del menú es relativa (`saves`, `testdata/real/saves`), y `explorer` con una ruta relativa no abre lo esperado.

**Alcance ampliado (bloque 3, mismo reporte):**
- **B2. Botón para recargar la miniatura en el popup «Save Scenario» del editor de escenarios del menú.** El prefab `ScenarioSaver` es el mismo en el menú y en la partida y lleva `ResetToPreview` (`ScenarioSaver.RefreshToScreenshot`). El menú lo dibujaba con `refresh: None`, así que el botón no aparecía. En el menú, la «captura» es la vista previa de zonas, que se vuelve a dibujar con los ajustes actuales.
- **B3. Escala de interfaz 0,5 con la ventana maximizada.** En las capturas, el círculo de la vista previa del editor de escenarios se sale de su marco y las estadísticas quedan bajo él, y el Bibite Editor no ocupa la altura de la ventana. El diagnóstico y la corrección se registran en la etapa 3.

**Fuera de alcance:** rediseño de menús; cambiar dónde se guardan los saves.

## 2. Contratos
- **D1:** una sola función de lanzamiento (la de `bibites-io` que devuelve `Result`); la otra se elimina o delega.
- **D2:** un fallo se muestra en la línea de estado del menú; nunca se traga.
- **D3:** las rutas se normalizan (sin prefijo `\\?\`) antes de lanzar el explorador.
- **D4:** mapa menú → carpeta documentado (equivalencias con `Here/`).
- **D5:** el popup «Save Scenario» muestra el botón de recargar la miniatura en el menú y en la partida.
- **D6:** con escala de interfaz 0,5 y cualquier tamaño de ventana, la vista previa del editor de escenarios queda dentro de su marco y los editores ocupan el lienzo como en vanilla.

## 3. Pruebas
Sintéticas (sin abrir ventanas: el lanzador se inyecta o se reduce a «qué programa y qué argumentos»):
- Cada comando de abrir carpeta de cada menú resuelve a la carpeta esperada (T1).
- Carpeta inexistente → mensaje de estado, sin pánico (T2).
- Fallo de spawn → mensaje de estado (T3).
- Normalización de ruta Windows (T4).
- El botón de la lista de partidas abre la carpeta de partidas, no importa archivos (T5).
- El popup «Save Scenario» del menú dibuja `ResetToPreview`, y pulsarlo vuelve a dibujar la miniatura (T6).
- Escala 0,5: la vista previa queda dentro de su marco (T7).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Carpetas: lanzador único, mensajes, botón de la lista de partidas a `Savefiles` (T1-T5) | `90a3800` |
| 2 | B2: recargar la miniatura en el popup «Save Scenario» del menú (T6) | `0470021` |
| 3 | B3: escala 0,5 con la ventana maximizada (T7) | `d8c605a` |
| 4 | Cierre y documentación | (este commit) |

### Registro

**Etapa 1.**
- El botón junto a «Include autosaves» de la lista de partidas, que es la misma en el menú y en la partida, llama ahora a `MenuCommand::OpenSavesFolder`. Abre la carpeta `Savefiles` de la primera carpeta de datos que la tenga; si ninguna la tiene, abre la carpeta que lee la lista.
- Hay un solo lanzador, `app::open_folder_in_os`, sobre `bibites_io::storage::open_in_file_manager`.
- Antes de lanzar, la ruta se hace absoluta y se le quita el prefijo `\\?\` (D3).
- Si la carpeta falta o el lanzador falla, se dice en la línea de estado (D2).
- Scenarios abre la primera carpeta de datos que tenga escenarios.
- Mapa de menús a carpetas (D4):

| Botón | Carpeta |
|---|---|
| Load Game | `Savefiles` (`LoadGamePanel.OpenSaveFolder`) |
| Scenarios | `Scenarios` (`ScenarioSelectorPanel.OpenSaveFolder`) |
| Library | `Bibites` (`BibiteTemplateSelectorPanel.OpenSaveFolder`) |
| `ControlCommand::OpenFolder` de la partida | `Scenarios` de su almacenamiento |

**Etapa 2.**
- El formulario del menú pasa `refresh: Some(MenuCommand::EditorRefreshPreview)`, así que el botón `ResetToPreview` aparece, como en la partida.
- Pulsarlo vuelve a dibujar la vista previa de zonas del borrador con los colores del jugador (`take_save_picture`, compartido con «Save Scenario»).

**Etapa 3.** Tres causas en el código:
1. Las zonas se dibujaban sobre `ZonePreview` entero. En vanilla, `ZonePreview.OnParentRectTransformChange` las dimensiona con su padre `BackGround/Zones`, que es `sizeDelta (-24, -24)`: 12 px dentro del marco. Ahora se dibujan en `EditorReflow::zones_square`.
2. Las líneas de estimación seguían el lienzo solo en horizontal. Con un lienzo alto (escala 0,5: unos 4111 × 2160), la vista previa baja y las líneas quedaban dentro del cuadrado. Ahora bajan con `estimation_dy`, contrastado con las medidas del juego en 1920 × 1200 y 2560 × 1080.
3. La caché del editor de escenarios y la del panel de ajustes de la partida solo miraban el tamaño de la ventana. Al cambiar la escala de interfaz se veía el editor de la escala anterior; ahora la clave incluye la escala.

Además, el Bibite Editor (diseño fijo de 1080 colgado arriba, SPEC-039) deja vacío lo que sobra por debajo en un lienzo más alto. Ahora crecen hacia abajo:
- la lista de genes, con una fila más por cada 60 de alto (34 de 35 con escala 0,5) y su barra;
- el marco de la columna derecha y la descripción.

La pestaña Brain conserva su lienzo de 1080: su geometría (`brain_editor_ui::EDITOR`) es fija. Queda anotado como límite, fuera de este alcance.

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas (sin archivos nuevos; `template_editor_ui.rs` y `ui_runtime/mod.rs` bajo el tope)
- [x] `docs/CHANGELOG.md` actualizado (`docs/PARITY_REMAINING.md` no aplica: errores de interfaz, sin paridad de simulación)
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`
