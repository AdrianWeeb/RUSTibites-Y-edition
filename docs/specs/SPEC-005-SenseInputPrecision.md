# SPEC-005 — SenseInputPrecision

- **Estado:** cerrada (aprobada por el usuario el 2026-12-05: «redáctala y procede»)
- **Rama:** `fix/spec-005-sense-input-precision`
- **Ítem:** CORE-P0-4 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Dejar demostrado, sin capturas del juego, que las entradas de sentidos del cerebro (`NEATBrain.UpdateSenses`) se calculan con la fórmula, el orden de operaciones y el redondeo del C#: las de visión (FOV) y las de cuerpo (energía, vida, saciedad, velocidad, velocidad angular, agarre, daño recibido, huevos). Corregir cada diferencia que la auditoría encuentre y fijarla con un test sintético.
Referencia: `Here/.../BibiteScripts/FieldOfView.cs` (`FindSeenEntities`, `ComputeSenses`, `TargetIsInView`), `NEATBrain.cs` (`UpdateSenses`), `BibitePropulsion.cs` (`UpdateOrgan`), `BibiteStomach.cs` (`fullness`). Rust: `crates/bibites-core/src/senses.rs`, `world/fov.rs`, `math.rs` (`unity`), `body/store.rs` (`InternalSenseSource`), `body/params.rs`.
**Fuera de alcance:** el redondeo de la rotación del propio save (se guarda en grados; no es un fallo del cálculo); entradas nuevas; la comparación con capturas (verificación local opcional, `sense_vs_game`, no requisito de cierre — `AGENTS.md`).

## 2. Contratos
- **D1:** el cálculo replica el orden de operaciones y los tipos del C# sobre Mono (una expresión se evalúa en `double` y se redondea a `float` donde se guarda o pasa), como ya hace `math::unity`; nada de `mul_add` ni reordenaciones.
- **D2:** el cierre se apoya en tests sintéticos sin `testdata/`. Cada causa raíz encontrada lleva su test con los valores de entrada que la provocan.
- **D3 (decisión 3 resuelta):** `Mathf.Cos/Sin/Acos` ya se evalúan como `(float)Math.X((double)f)` (`unity::cos`, `unity::sin`, `Vector2.Angle`); se mantiene, no se replica ninguna función nativa más.
- **D4 (decisiones 1 y 2 resueltas):** no hay capturas nuevas. El umbral «≥ 99 % exacto» deja de ser criterio de cierre; `sense_vs_game` queda como verificación local opcional y, si se ejecuta, su resultado se anota en el registro.

## 3. Pruebas
1. `senses::tests::fast_view_tests_equal_the_literal_game_test`: 60 000 casos pseudoaleatorios (ángulos de visión de 20° a 360°, mitad de ellos pegados al borde del cono, radios de objeto hasta 60) donde `target_in_view` y `FovSensor::test_in_view` (con rechazos tempranos) igualan bit a bit una transcripción literal de `TargetIsInView` sin rechazos. Exige además que se cubran la rama dentro del cono y la del borde del cono.
2. `body::tests::brain_body_inputs_follow_the_games_raw_ratios`: la entrada de energía y la de vida son `Amount / MaxAmount` sin suelo ni guarda (energía negativa, sobrecarga, máximo 0); `attacked_dmg_brain_input` conserva NaN como `Mathf.Min`.
3. Fingerprint dorado: si cambia, se regenera y se anota.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría FOV: `FindSeenEntities`/`ComputeSenses`/`TargetIsInView` contra Rust; test de equivalencia de las rutas rápidas con la transcripción literal | `f60073d` |
| 2 | Auditoría de las entradas de cuerpo contra `UpdateSenses`/`UpdateOrgan`; corrección de energía/vida/daño recibido + test | `f1100f8` |
| 3 | Cierre: gate, `PARITY_REMAINING.md`, changelog, índice | (commit de docs) |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
### Auditoría (2026-12-05)
Coinciden con el C#, sin cambio: orden de acumulación de los canales (pellets → cadáveres → bibitas, canal de carne con pellets antes que cadáveres), peso (`Pow(1.05f - d/R, 2)` con el cuadrado exacto en `double`, términos de ángulo y tamaño de las tres variantes), `PelletIsHeld` (nunca coincide), color del último bibite visible con gen listo (`dist2Bibite` no se asigna nunca), contadores `/4`, concentración (`1 - min(|v|/R, 1)` y `2·SignedAngle/viewAngle`), manada, `Vector2.Angle/SignedAngle/magnitude/normalized/Rotate`, `transform.up` por cuaternión, `SignedVelocity`/`NormalizedVelocity`, `AngularVelocity = ω·(180/π)/360`, saciedad `totalAmount/area`, `nHeld`, `eggs`.
Rechazos tempranos de `FovSensor::test_in_view`: demostrados seguros (distancia al borde `d·sin(θ−α)` frente a `r + 10⁻³·d`, margen de 0,1 % en la tangente) y comprobados por el test 1.
Diferencias halladas y corregidas:
- Entrada 0 (`EnergyRatio`) usaba `Matter.fullness` (suelo en 0 y 0 con máximo 0); el cerebro lee `Amount / MaxAmount` crudo. Entrada 2 (`LifeRatio`) con la guarda de máximo 0. Solo se distinguen con energía negativa en un save o máximos nulos.
- Entrada 7 (`AttackedDamage`): `f32::min` convertía NaN en 1 y la expresión `2f * dmg / health` se hacía en `float`; ahora `Mathf.Min` y `double`.
`scripts\check.ps1` exit 0 (2026-12-05). Sin verificar (sin capturas): la constante `DEG_TO_RAD_FACTOR` (`(float)Math.PI / 180f` sin redondear) se mantiene como la midió el autor el 2026-11-19; la velocidad angular de un save no se guarda.
