# SPEC-022 — ParityResidualsAndTesterReports

- **Estado:** en curso
- **Rama:** `fix/spec-022-parity-residuals`
- **Ítem:** CORE-P1-3, UI-P1-3 y UI-P1-4 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Cubrir los tres ítems de la sección 3 de `PARITY_REMAINING.md` que siguen abiertos y no tienen spec propia. Ninguno se puede cerrar con una captura del juego que no existe en el repositorio, así que cada uno se cierra por su propia vía:

- **UI-P1-3 (D28):** conectar el shader de sinapsis (`internals_shaders/synapse.rs`, `synapse_pixel`) al editor de cerebro. La sección D de `DEVIATIONS.md` dice que faltan la textura y las entradas del editor en `Here/`. Antes de implementar hay que comprobar si `assets/game/materials/SynapseMaterial.json` las aporta.
- **CORE-P1-3:** residuos de SPEC-010 (orden de `FixedUpdate` entre mordedor y víctima, huevos de muerte del mordido, cadáveres en `ColorKiller`/`RadTower`, conteo de candidatos de `ColorKiller`). La referencia es `Here/` (`BibiteBody.cs`, `ColorKiller.cs`, `RadioArea.cs`), no una captura. Solo se corrige lo que el C# confirme como distinto.
- **UI-P1-4:** reportes de testers sin reproducir (clics en el título a 2560×1440 en pantalla completa, lecturas de disco pesadas durante la simulación, ventana de especies ausente en Print Screen, crash `0xC0000005` en GTX 1050 Ti al arrancar). Primero se recogen datos; no se escribe ningún test de regresión sin reproducción.

**Fuera de alcance:** UI-P1-5 (pantallas de Workshop, sin portar); cambiar la fórmula de `zoom_to` (ya es la del juego, ver SPEC-017); optimización de rendimiento.

## 2. Contratos
- **D1 (UI-P1-4):** el diagnóstico usa lo que ya existe: `RUSTIBITES_INPUT_LOG=1` (`crates/bibites-view/src/host/mod.rs:776`) y el registro de arranque. `Make-Bug-Report.bat` no está en el repositorio; si hace falta, se crea en esta spec, no se da por existente.
- **D2 (UI-P1-3):** el shader se llama solo desde el editor de cerebro. El color de las conexiones (`synapse_colour`) no cambia hasta que el shader esté verificado con un test.
- **D3 (CORE-P1-3):** las diferencias se confirman contra el C#. Si un residuo no es distinto en el C#, se documenta como aceptado en `DEVIATIONS.md` y no se toca el núcleo.

## 3. Pruebas
- **UI-P1-3:** test de render sintético en `crates/bibites-view/src/render/tests.rs` con un grafo de dos neuronas fijo. Compara contra un PNG de referencia generado por la propia implementación y revisado a mano.
- **CORE-P1-3:** un test sintético por residuo en `crates/bibites-core/tests/`, con una escena mínima (dos bibites, un cadáver). Cada test fija el comportamiento que confirme `Here/`.
- **UI-P1-4:** ningún test hasta tener datos. Cuando haya un reporte reproducible, se añade un test de regresión dedicado en el mismo cambio que lo arregla.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 0 | UI-P1-4: pedir a los testers el log con `RUSTIBITES_INPUT_LOG=1`, la GPU y el driver. Anotar en esta spec qué se recibe. | — |
| 1 | UI-P1-3: comprobar `SynapseMaterial.json` y `Here/` para la textura y las entradas. Si faltan, el ítem queda bloqueado y se documenta. Si están, conectar el shader y añadir el test de render. | parcial: entradas halladas, faltan cbuffer y textura (ver registro) |
| 2 | CORE-P1-3: revisar en `Here/` cada residuo (cuatro casos). Test sintético por caso confirmado; los no confirmados pasan a `DEVIATIONS.md`. | parcial: `ColorKiller`, `RadTower` y huevos de muerte corregidos; sin revisar el conteo por collider |
| 3 | UI-P1-4: solo si la etapa 0 trae un caso reproducible. Si no, se deja abierto con nota. | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde, para los ítems cerrados
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados: cada ítem queda cerrado, bloqueado o abierto, con su motivo
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

Un ítem puede cerrarse como «bloqueado por datos» (UI-P1-4 sin reporte, UI-P1-3 sin textura en `Here/`) sin que la spec esté completa. Lo bloqueado se queda en el tablero con su motivo.

## 6. Registro
Hashes de etapa y notas de auditoría. Aprobada por el usuario. Rama creada desde `fix/spec-021-bloom-shader-compile` (no desde `develop`): `develop` no tiene aún el cierre de SPEC-021 y su `README.md` de specs choca con el de esta rama.

- **Etapa 0 (UI-P1-4):** sin datos de testers todavía. Pendiente de la persona: pedir el log con `RUSTIBITES_INPUT_LOG=1`, la GPU y el driver de cada reporte.
- **Etapa 1 (UI-P1-3, D28), parcial:** la premisa de D28 era incompleta. Las entradas del editor **sí están en `Here/`**: `UISynaps.cs` fija `_Color` (`GetColorGradiant`), `_absoluteStrength` (`|peso|`), `_Selected` y `_HighlightAmount` (diferencias entre especies) en `SetValue`/`SetDifferent`, y `_inputActivation` (`|nodeIn.value|`) solo en tiempo real (`Update`); `UnscaledTimeMaterialAnimator.cs` fija `_unscaledTime`. Los valores por defecto del material (`_Strength` 5,67, etc.) están en `assets/game/materials/SynapseMaterial.json`. Sigue faltando (a) la disposición del cbuffer del pase 4 (qué propiedad cae en qué `cbN[i].c`), cuyo volcado necesita `shader_asm.py` con el `path_id` del shader (no localizado por nombre con UnityPy en `sharedassets0/1/2`, `resources` ni `globalgamemanagers`), y (b) qué textura es `_MainTex` (`m_PathID=44` de `sharedassets1.assets`; hoja `synapse.png` en el manifiesto). Además el editor pinta las conexiones con una trama de CPU (`rasterise_synapses`), así que conectar el shader exige cambiar ese rasterizador. No se toca código hasta tener (a) y (b).
- **Etapa 2 (CORE-P1-3), parcial:** residuo «`ColorKiller`/`RadTower` saltan cadáveres», lado `ColorKiller`, **confirmado y corregido**: con `corpsesEnabled`, `Die` deja cuerpo y collider (`BibiteBody.cs:794-813`) y `GetBodyColor` solo lee los genes (`BibiteGenes.cs:567`), así que el cadáver es candidato; el láser dispara y `killed` suma, pero `Die` sobre un cuerpo muerto retorna al instante (`BibiteBody.cs:767-770`) y no hay muerte nueva. En Rust `step.rs` descartaba todo `view.dead`; ahora solo con cadáveres desactivados. Test `color_killer_scans_a_corpse_only_while_corpses_are_enabled` (falla sin el cambio, pasa con él). `RadTower` (`RadioArea.cs:31-72`), **confirmado y corregido**: el disparador guarda todo collider de `bibitePart` dentro del círculo, vivo o muerto, y `FixedUpdate` dosifica sus genes cada 0,5 s; Rust descartaba `view.dead` en `step_rad_towers` y ahora solo con cadáveres desactivados (test `a_rad_tower_doses_a_corpse_only_while_corpses_are_enabled`, falla sin el cambio). Huevos de muerte: el juego los pone dentro de `Die` (`BibiteEggLayingOrgan.OnDeathStatusChange`, antes de las ramas de cadáver, tragado y `ExplodeToMeat`); con cadáveres activados Rust los pone en el primer turno del cuerpo muerto (misma tick, orden de RNG distinto, no observable sin captura) y el test `a_dying_body_lays_its_completed_eggs_with_corpses_on` lo fija. **Brecha, cerrada en la etapa 2b:** con cadáveres desactivados o tragado, el cuerpo se quitaba en `die_now` y los huevos completos se perdían. Ahora `die_now` los pone antes de `Die` (mismo orden que el juego: evento, luego `ExplodeToMeat` o destrucción), bajo el límite de nacimientos (`birth_limit_hit`), y la energía de los huevos puestos sale de la pila de carne porque `extra` se calcula después. `lay_eggs_into` pone huevos desde los almacenes sin contexto de tick; `die_now`, `resolve_pending_deaths` y `resolve_bite` reciben el almacén de huevos y la población. Tests: `a_dying_body_lays_its_completed_eggs_with_corpses_off` (antes `#[ignore]`) y `a_swallowed_body_lays_its_completed_eggs_unless_the_birth_limit_is_reached`. Nota de fidelidad: el juego calcula la carne del tragado antes de `Swallow()` y esta incluye la energía de los huevos; se mantiene (el juego duplica esa energía, Rust igual). Sin revisar: el conteo por collider (necesita el prefab, no está en `Here/`); el orden de `FixedUpdate` entre mordedor y víctima no es observable desde el código (depende del orden de ejecución de Unity) y queda aceptado.
- **Etapa 3 (UI-P1-4):** sin iniciar, depende de la etapa 0.
