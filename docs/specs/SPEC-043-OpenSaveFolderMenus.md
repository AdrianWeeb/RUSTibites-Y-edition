# SPEC-043 — OpenSaveFolderMenus

- **Estado:** aprobada (aprobada por el usuario el 2026-12-15)
- **Rama:** `fix/spec-043-open-save-folder` (desde `develop`)
- **Ítem:** — (reporte del usuario: no se pueden abrir las carpetas de saves desde varios menús)

## 1. Objetivo y alcance
Que «abrir carpeta» funcione, o diga por qué no, desde **todos** los menús que lo ofrecen.

Lo leído hoy:
- Hay dos implementaciones de lanzamiento: `app/core.rs:2317 open_folder_in_os` (`explorer`/`open`/`xdg-open`, resultado descartado con `let _ =`) y `bibites-io/src/storage.rs:1155 open_in_file_manager` (devuelve `Result`, con `/select,` para archivos). La primera no la usa la segunda.
- Solo hay dos puntos de llamada: `ControlCommand::OpenFolder` (`app/core.rs:2006`, carpeta `Scenarios`) y `MenuCommand::OpenFolder` / `LibraryOpenFolder` (`ui/menu/actions.rs:1754` y `:1854`, `Scenarios` y `Bibites`, filtradas con `.is_dir()` y mensaje de estado si no existe).
- No hay ningún «abrir carpeta» para la carpeta de **partidas guardadas** (`Savefiles`, `SaveController.cs:27`), que es la de vanilla `persistentDataPath/Savefiles`.
- Un fallo de `spawn()` se traga sin mensaje: el botón «no hace nada».

Hipótesis a confirmar: (1) falta el botón/comando en menús de saves; (2) `data_roots.first()` / `library_root` no apuntan a donde están los saves del usuario; (3) el error de `explorer` se descarta; (4) rutas relativas/UNC con `\\?\` que `explorer` no abre.

**Pendiente del usuario:** lista exacta de menús donde falla (Load/Save de partida, Library, Scenarios, Workshop…) y qué ocurre al pulsar (nada, mensaje, explorer vacío).

**Fuera de alcance:** rediseño de menús; cambiar dónde se guardan los saves.

## 2. Contratos
- **D1:** una sola función de lanzamiento (la de `bibites-io` que devuelve `Result`); la otra se elimina o delega.
- **D2:** un fallo se muestra en la línea de estado del menú; nunca se traga.
- **D3:** las rutas se normalizan (sin prefijo `\\?\`) antes de lanzar el explorador.
- **D4:** mapa menú → carpeta documentado (equivalencias con `Here/`).

## 3. Pruebas
Sintéticas (sin abrir ventanas: el lanzador se inyecta o se reduce a «qué programa y qué argumentos»):
- Cada comando de abrir carpeta de cada menú resuelve a la carpeta esperada (T1).
- Carpeta inexistente → mensaje de estado, sin pánico (T2).
- Fallo de spawn → mensaje de estado (T3).
- Normalización de ruta Windows (T4).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Inventario de menús y reproducción (T1-T3 fallando) | — |
| 2 | Corrección: lanzador único, mensajes, carpeta `Savefiles` donde falte | — |
| 3 | Cierre y documentación | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`
