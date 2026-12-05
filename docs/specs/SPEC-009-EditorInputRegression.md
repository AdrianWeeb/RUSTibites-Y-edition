# SPEC-009 — EditorInputRegression

- **Estado:** borrador
- **Rama:** `feat/spec-009-editor-input-regression`
- **Ítem:** UI-P0-4 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Añadir pruebas de regresión de extremo a extremo con secuencias reales de ratón y teclado para el editor de cerebro y los paneles de linaje (pan al pulsar una forma, pan/zoom).
Referencia: `UIScripts/BibiteBrainEditor.cs`, `UIScripts/BrainEditorScroll.cs`, `UIReferences/LineagePanel/{LineageWindow,LineageMesh}.cs`, `UIScripts/LineageMeshPanel.cs`. Rust: `crates/bibites-view/src/editors/brain_editor.rs`, `crates/bibites-view/src/lineage/{lineage_mesh_view,lineage_view,lineage_tree}.rs`, `crates/bibites-view/tests/integration.rs`.
**Fuera de alcance:** funcionalidad nueva; si los tests destapan fallos, cada uno se corrige aquí solo si es de entrada/puntero; el resto va al tablero.

## 2. Contratos
- **D1:** las pruebas inyectan eventos por la misma capa de entrada que usa el host (no llamando a funciones internas del editor), para cubrir el enrutado real.
- **D2:** headless y deterministas (sin ventana ni temporización real).

### Decisiones abiertas
1. **Capa de inyección:** macroquad no ofrece inyección de eventos; ¿existe ya una abstracción de entrada en `host/` que se pueda simular, o hay que crearla (posible refactor estructural, que iría en su propio commit)?
2. **Cobertura mínima:** ¿basta añadir/conectar/borrar nodo + pan/zoom de linaje, o se incluyen deshacer, selección múltiple y atajos de teclado?

## 3. Pruebas
En `crates/bibites-view/tests/integration.rs`:
1. Editor de cerebro: añadir nodo, conectar dos nodos arrastrando, borrar nodo y conexión con teclado; el genoma/cerebro resultante es el esperado.
2. Linaje: clic en forma → pan al nodo; rueda → zoom; arrastre → pan; límites respetados.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de la capa de entrada y decisión 1 | — |
| 2 | Arnés de entrada simulada (si hace falta, commit propio de refactor) | — |
| 3 | Tests 1-2 y correcciones de entrada que destapen | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
