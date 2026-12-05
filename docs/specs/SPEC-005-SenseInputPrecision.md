# SPEC-005 — SenseInputPrecision

- **Estado:** borrador
- **Rama:** `fix/spec-005-sense-input-precision`
- **Ítem:** CORE-P0-4 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Llevar las entradas de visión (FOV) a ≥ 99 % de coincidencia exacta de cercanía frente a capturas del juego en vivo, explicar el ~1 de cada 8 ticks con diferencia de último dígito/ULP y verificar en vivo las entradas de energía, saciedad, velocidad y velocidad angular.
Referencia: `Here/.../BibiteScripts/FieldOfView.cs`, cálculo de entradas en el cerebro (`NEATBrain`/`BibiteBody`, a localizar en etapa 1). Rust: `crates/bibites-core/src/senses.rs`, `crates/bibites-core/src/world/fov.rs`; herramienta `crates/bibites-cli/examples/sense_vs_game.rs`.
**Fuera de alcance:** el redondeo de rotación del propio save (pérdida de precisión al guardar, no del cálculo); nuevas entradas.

## 2. Contratos
- **D1:** el cálculo replica el orden de operaciones y los tipos (`float` de 32 bits, `Mathf`, `Vector2`) del C#; nada de `mul_add` ni reordenaciones que cambien el redondeo.
- **D2:** la verificación es local (`scripts\check.ps1 -WithParity`, requiere `testdata/`). Cada causa raíz encontrada se fija además con un test sintético con los valores de entrada del tick que fallaba.
- **D3:** si una diferencia viene de `Mathf.Atan2`/`Sqrt` de Unity (implementación nativa distinta de libm), se replica la función o se documenta en `DEVIATIONS.md`; no se relaja el umbral.

### Decisiones abiertas
1. **Capturas en vivo:** ¿quién y cómo genera las capturas nuevas (versión del juego, mod/instrumentación, escenarios)? Sin ellas la etapa 3 no se puede cerrar.
2. **Umbral:** ¿≥ 99 % exacto es suficiente para cerrar, o el objetivo es 100 % con las diferencias restantes documentadas una a una?
3. **Funciones matemáticas de Unity:** si la causa es `Mathf` nativo, ¿se acepta replicar en software (más lento en Faithful) o se documenta como desviación?

## 3. Pruebas
1. Sintéticos en `crates/bibites-core/src/senses.rs` (tests del módulo): un caso por causa raíz encontrada, con entradas exactas y salida esperada bit a bit.
2. Local: `sense_vs_game` ≥ 99 % de coincidencia exacta de cercanía FOV (decisión 2); energía/saciedad/velocidad/velocidad angular comparadas y documentadas.
3. Fingerprint dorado: si cambia, se regenera y se anota.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: clasificar las discrepancias actuales de `sense_vs_game` (por tipo de objeto, distancia, ángulo, tick) y localizar el cálculo de entradas en `Here/` | — |
| 2 | Corrección de las causas de ULP de FOV + tests sintéticos | — |
| 3 | Verificación en vivo de energía/saciedad/velocidad/velocidad angular (decisión 1) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0 y `-WithParity` con el umbral acordado
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
