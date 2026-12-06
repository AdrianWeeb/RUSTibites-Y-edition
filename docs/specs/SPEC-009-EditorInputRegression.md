# SPEC-009 — EditorInputRegression

- **Estado:** cerrada
- **Rama:** `feat/spec-009-editor-input-regression`
- **Ítem:** UI-P0-4 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Añadir pruebas de regresión de extremo a extremo con secuencias reales de ratón y teclado para el editor de cerebro y los paneles de linaje (clic en forma, pan, zoom), recorriendo el mismo camino que el host: construir el `UiFrame` → `route_ui_frame` → `App::handle_input`.
Referencia: `UIScripts/BibiteBrainEditor.cs`, `UIScripts/BrainEditorScroll.cs`, `UIReferences/LineagePanel/{LineageWindow,LineageMesh}.cs`, `UIScripts/LineageMeshPanel.cs`. Rust: `crates/bibites-view/src/editors/brain_editor_ui.rs` (`route_brain_pointer`, `editor_brain_frame`, `editor_brain_wheel`), `crates/bibites-view/src/lineage/`, `crates/bibites-view/src/panels/species_panel/mod.rs` (`lineage_input`), `crates/bibites-view/tests/integration.rs`.
**Fuera de alcance:** funcionalidad nueva; si los tests destapan fallos, cada uno se corrige aquí solo si es de entrada/puntero; el resto va al tablero.

## 2. Contratos
- **D1:** las pruebas inyectan eventos por la misma capa de entrada que usa el host (`route_ui_frame` + `handle_input` sobre el `UiFrame` real), no llamando a funciones internas del editor.
- **D2:** headless y deterministas (sin ventana ni temporización real).
- **D3:** los tests de esta spec son de caja negra (`tests/integration.rs`, solo API pública). Los helpers de prueba viven en ese archivo.

### Decisiones
1. **Capa de inyección (resuelta en la auditoría, etapa 1):** el borrador suponía que no existía. Sí existe: `route_ui_frame` (pública) es el enrutado del host y `host/tests.rs` ya la usa con `FrameInput` sintéticos. No hay arnés que crear ni refactor; la etapa 2 se reduce a helpers de test.
2. **Cobertura mínima (resuelta):** añadir nodo (Espacio → filtro → Enter, y clic en la lista), conectar (botón del panel + clic en el nodo destino, que es el flujo del juego), borrar nodo y conexión con la tecla Supr, Escape deshace lo último, pan/zoom del lienzo; en linaje: zoom con Ctrl+rueda, scroll, pan con botón derecho (también iniciado sobre una forma de la malla), clic en forma/nodo selecciona la especie, límites respetados. Quedan fuera deshacer global y selección múltiple: el editor del juego no tiene selección múltiple.

## 3. Pruebas
En `crates/bibites-view/tests/integration.rs`:
1. Editor de cerebro: añadir nodo (Espacio abre la lista, clic en un elemento), conectar desde el panel de un nodo hasta una salida, borrar conexión y nodo con Supr; Escape deshace; el cerebro resultante es el esperado.
2. Linaje (árbol y malla): Ctrl+rueda zoom dentro de límites; rueda scroll; arrastre con botón derecho hace pan y respeta límites; clic en forma/nodo selecciona la especie; un pan iniciado sobre una forma no selecciona.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de la capa de entrada y decisión 1 | `2114410` |
| 2 | Helpers de entrada de test (sin refactor) | `2114410` |
| 3 | Test 1 (editor de cerebro) y correcciones de entrada | `2114410` |
| 4 | Test 2 (linaje) y correcciones de entrada | `bbec832` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Etapas 1-3: `2114410`; etapa 4: `bbec832`.
Auditoría: la capa simulable ya existía (`route_ui_frame` + `App::handle_input`). Los dos tests nuevos no destaparon fallos de entrada. Único cambio de producción: `UiAssets::empty()` deja de ser `#[cfg(test)]` para los tests de caja negra. Sin sprites cargados el árbol solo registra la cabeza de cada nodo como clicable; el test elige cualquier forma visible.
Invariantes: sin archivos nuevos en `src/`; `check.ps1` exit 0.
