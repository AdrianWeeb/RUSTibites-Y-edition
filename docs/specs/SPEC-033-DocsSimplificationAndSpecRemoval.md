# SPEC-033 — DocsSimplificationAndSpecRemoval

- **Estado:** en curso
- **Rama:** `fix/spec-033-docs-simplification`
- **Ítem:** — (mantenimiento y simplificación de documentación)

## 1. Objetivo y alcance

Simplificar y actualizar la documentación viva del proyecto y descartar por completo `docs/spec/` (las 5 especificaciones históricas de ingeniería inversa, ~615 KB), que ya fueron sustituidas por el código actual, la referencia decompilada en `Here/` y el flujo de specs numeradas en `docs/specs/`.

Alcance concreto:
1. **Descartar `docs/spec/`:** eliminar `docs/spec/README.md`, `01-brain-genetics.md`, `02-body-organs-physics.md`, `03-world-ecology.md` y `04-formats-settings.md`.
2. **Archivar documentos históricos/superados en `docs/archive/`:** mover `PARITY_AUDIT_SOURCE.md`, `PARITY_AUDIT_UI.md`, `ASSETS_UI.md`, `COMPATIBILITY.md`, `SAVE_COVERAGE.md` y `BENCHMARKS.md` a `docs/archive/` para reducir ruido en la raíz de `docs/` sin perder trazabilidad.
3. **Modernizar documentos raíz e índices:**
   - `README.md`: retirar los bloques históricos de releases `0.1.0`–`0.2.3` y el aviso obsoleto de 2026-11-03; reflejar el estado actual (6 crates, `SPEC-001`–`SPEC-032` cerradas, determinismo Faithful, CLI/visor y `scripts/check.ps1`) y enlaces válidos.
   - `docs/README.md`: índice simplificado de documentación viva, incorporando `AUDIT_VS_UPSTREAM.md`, `CHANGELOG.md` y `specs/README.md`, retirando `spec/` y los docs movidos a `archive/`.
   - `AGENTS.md` y `docs/specs/README.md`: retirar menciones a `docs/spec/` (singular).
   - `docs/AUDIT_VS_UPSTREAM.md`: conservarlo e integrarlo en el repositorio y en `docs/README.md`.
4. **Actualizar referencias en docs vivos:** limpiar menciones a `docs/spec/` y enlaces a archivos movidos a `docs/archive/` en `docs/ARCHITECTURE.md`, `docs/INTERFACES.md`, `docs/API.md`, `docs/USER_GUIDE.md`, `docs/PARITY_REMAINING.md` y cualquier otro `.md` vivo en `docs/`.
5. **Limpiar doc-comments en código y herramientas:** actualizar referencias rotas a `docs/spec/` en `crates/` (`bibites-core`, `bibites-io`, `bibites-cli`) y `tools/` (`braincheck`, `parity`), y retirar la ruta local `Z:\RUSTibites\Here` en `crates/bibites-core/src/lib.rs`, sin alterar ninguna lógica de simulación, E/S ni UI.

**Fuera de alcance:**
- Reescribir o borrar `docs/archive/`, `docs/design/` o las specs cerradas `docs/specs/SPEC-001`–`SPEC-032`.
- Cambiar código ejecutable, contratos de crates, formatos de guardado o pruebas de simulación.

## 2. Contratos

- **D1:** `docs/spec/` se elimina del repositorio; las referencias a especificaciones de comportamiento en docs vivos y comentarios pasan a señalar `Here/` (referencia C# 0.6.3.1), `docs/ARCHITECTURE.md`, `docs/INTERFACES.md` o `docs/specs/` según corresponda.
- **D2:** Los reportes/auditorías históricos (`PARITY_AUDIT_SOURCE.md`, `PARITY_AUDIT_UI.md`, `ASSETS_UI.md`, `COMPATIBILITY.md`, `SAVE_COVERAGE.md`, `BENCHMARKS.md`) se conservan en `docs/archive/` (no se borran) para preservar el historial técnico.
- **D3:** `docs/AUDIT_VS_UPSTREAM.md` permanece en `docs/` como resumen de cambios frente al upstream y se enlaza desde `docs/README.md`.
- **D4:** Cero cambios funcionales en `crates/`; solo doc-comments/comentarios, verificados con `scripts\check.ps1` (incluyendo `cargo test --locked` y `clippy -D warnings`).

## 3. Pruebas

- Verificación automática de enlaces/referencias: búsqueda en `README.md`, `AGENTS.md`, `docs/*.md`, `docs/specs/README.md`, `crates/` y `tools/` confirmando **0 referencias vivas** a `docs/spec/` (salvo el historial en `docs/archive/` y specs históricas ya cerradas) y **0 rutas locales** (`Z:\RUSTibites`).
- Comprobación de que `docs/spec/` no existe en el árbol de trabajo.
- `powershell -ExecutionPolicy Bypass -File scripts\check.ps1` termina con exit 0 (fmt, clippy `-D warnings`, todos los tests sintéticos y el fingerprint dorado intacto).

## 4. Etapas

| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Eliminar `docs/spec/` y mover documentos históricos a `docs/archive/` | — |
| 2 | Modernizar `README.md`, `docs/README.md`, `AGENTS.md`, `docs/specs/README.md`, incorporar `docs/AUDIT_VS_UPSTREAM.md` y actualizar referencias en docs vivos | — |
| 3 | Limpiar referencias a `docs/spec/` y ruta local en comentarios de `crates/` y `tools/`, y pasar `scripts\check.ps1` | — |

## 5. Criterio de cierre

- [ ] `docs/spec/` eliminado y documentos históricos movidos a `docs/archive/`
- [ ] Cero referencias vivas a `docs/spec/` en docs activos, `crates/` y `tools/`
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/CHANGELOG.md` actualizado
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro

- Borrador redactado el 2026-12-07; pendiente de aprobación del usuario antes de crear rama o modificar archivos.
