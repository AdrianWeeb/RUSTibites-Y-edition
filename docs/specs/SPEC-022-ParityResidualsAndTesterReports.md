# SPEC-022 — ParityResidualsAndTesterReports

- **Estado:** cerrada (UI-P1-4 bloqueado por datos; ver registro)
- **Rama:** `fix/spec-022-parity-residuals`
- **Ítem:** CORE-P1-3, UI-P1-3 y UI-P1-4 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Cubrir los tres ítems de la sección 3 de `PARITY_REMAINING.md` que siguen abiertos y no tienen spec propia. Ninguno se puede cerrar con una captura del juego que no existe en el repositorio, así que cada uno se cierra por su propia vía:

- **UI-P1-3 (D28):** conectar el shader de sinapsis (`internals_shaders/synapse.rs`, `synapse_pixel`) al editor de cerebro. La sección D de `DEVIATIONS.md` dice que faltan la textura y las entradas del editor en `Here/`. Antes de implementar hay que comprobar si `assets/game/materials/SynapseMaterial.json` las aporta.
- **CORE-P1-3:** residuos de SPEC-010 (orden de `FixedUpdate` entre mordedor y víctima, huevos de muerte del mordido, cadáveres en `ColorKiller`/`RadTower`, conteo de candidatos de `ColorKiller`). La referencia es `Here/` (`BibiteBody.cs`, `ColorKiller.cs`, `RadioArea.cs`), no una captura. Solo se corrige lo que el C# confirme como distinto.
- **UI-P1-4:** reportes de testers sin reproducir (clics en el título a 2560×1440 en pantalla completa, lecturas de disco pesadas durante la simulación, ventana de especies ausente en Print Screen, crash `0xC0000005` en GTX 1050 Ti al arrancar). Primero se recogen datos; no se escribe ningún test de regresión sin reproducción.

**Fuera de alcance:** UI-P1-5 (pantallas de Workshop, sin portar); cambiar la fórmula de `zoom_to` (ya es la del juego, ver SPEC-017); optimización de rendimiento.

## 2. Contratos
- **D1 (UI-P1-4):** el diagnóstico usa lo que ya existe: `RUSTIBITES_INPUT_LOG=1` (`crates/bibites-view/src/host/mod.rs:776`) y el registro de arranque. `Make-Bug-Report.bat` existe en `tools/release/alpha/` (con `report.ps1`) y se empaqueta en la alfa; no hace falta crear otro.
- **D2 (UI-P1-3):** el shader se llama solo desde el editor de cerebro. El color de las conexiones (`synapse_colour`) no cambia hasta que el shader esté verificado con un test.
- **D3 (CORE-P1-3):** las diferencias se confirman contra el C#. Si un residuo no es distinto en el C#, se documenta como aceptado en `DEVIATIONS.md` y no se toca el núcleo.

## 3. Pruebas
- **UI-P1-3:** test de render sintético en `crates/bibites-view/src/render/tests.rs` con un grafo de dos neuronas fijo. Compara contra un PNG de referencia generado por la propia implementación y revisado a mano.
- **CORE-P1-3:** un test sintético por residuo en `crates/bibites-core/tests/`, con una escena mínima (dos bibites, un cadáver). Cada test fija el comportamiento que confirme `Here/`.
- **UI-P1-4:** ningún test hasta tener datos. Cuando haya un reporte reproducible, se añade un test de regresión dedicado en el mismo cambio que lo arregla.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 0 | UI-P1-4: pedir a los testers el log con `RUSTIBITES_INPUT_LOG=1`, la GPU y el driver. Anotar en esta spec qué se recibe. | sin datos (ver registro) |
| 1 | UI-P1-3: comprobar `SynapseMaterial.json` y `Here/` para la textura y las entradas. Si faltan, el ítem queda bloqueado y se documenta. Si están, conectar el shader y añadir el test de render. | cerrada: `synapse_texel` frente a `synapse_pixel`, azul corregido |
| 2 | CORE-P1-3: revisar en `Here/` cada residuo (cuatro casos). Test sintético por caso confirmado; los no confirmados pasan a `DEVIATIONS.md`. | `c0d58c0`, `b2bb672`, `0348c08`; conteo por collider = D29 |
| 3 | UI-P1-4: solo si la etapa 0 trae un caso reproducible. Si no, se deja abierto con nota. | no aplicable |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde, para los ítems cerrados
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados: cada ítem queda cerrado, bloqueado o abierto, con su motivo
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

Un ítem puede cerrarse como «bloqueado por datos» (UI-P1-4 sin reporte, UI-P1-3 sin textura en `Here/`) sin que la spec esté completa. Lo bloqueado se queda en el tablero con su motivo.

## 6. Registro
Hashes de etapa y notas de auditoría. Fusión en `develop`: `e0206d3` (la rama llevaba antes los commits de SPEC-021, fusionados en `1f4d3e8`). Aprobada por el usuario. Rama creada desde `fix/spec-021-bloom-shader-compile` (no desde `develop`): `develop` no tiene aún el cierre de SPEC-021 y su `README.md` de specs choca con el de esta rama.

- **Etapa 0 (UI-P1-4), sin datos:** el diagnóstico existe (`RUSTIBITES_INPUT_LOG=1`, `Make-Bug-Report.bat`, `report.ps1`, el log de `play.ps1`), pero no ha llegado ningún log, GPU ni driver de los cuatro reportes. Hasta que lleguen no hay nada que reproducir. Cuando llegue uno: log con `RUSTIBITES_INPUT_LOG=1` (clics del título a 2560×1440), GPU/driver y el zip de `Make-Bug-Report.bat` (crash `0xC0000005` en GTX 1050 Ti), y se abre una spec propia para ese caso.
- **Etapa 1 (UI-P1-3, D28), cerrada:** el shader es `Shader Graphs/synapseActivation` (`sharedassets1.assets`, `path_id` 82; UnityPy lo halla por `m_ParsedForm.m_Name`, no por `m_Name`). El DXBC no trae RDEF, pero el orden de propiedades del `m_ParsedForm` (`_MainTex`, `_Color`, `_unscaledTime`, `_absoluteStrength`, `_inputActivation`, `_Selected`, `_HighlightAmount`) da el cbuffer `UnityPerMaterial`: `cb1[0]` tamaño del `_MainTex` en texels (`.zw`), `cb1[1]` `_Color`, `cb1[2]` `(_unscaledTime, _absoluteStrength, _inputActivation, _Selected)`, `cb1[3].x` `_HighlightAmount`. El pase de píxel 4 solo lee `_Color`, `_Selected`, `_HighlightAmount` y el alfa del sprite de 12×7 (`synapse_0`); el tiempo, la fuerza y la activación no entran en él. El editor ya pinta las tiras con `species_panel::brain::rasterise`, que hacía a mano esa misma cuenta; se extrajo a `synapse_texel` y el test `the_strips_texel_colour_is_the_synapse_program_of_the_game` la compara con `synapse_pixel` (el programa del DXBC) en los 84 texels del sprite, con y sin resaltado y con dos tintes. Destapó un fallo real: el azul del resaltado era `0,011904` y el programa usa `0x3c435205` = `0,01192141` (error de 1,3e-5 por canal); corregido. No se llama a `synapse_pixel` por píxel: la trama de CPU es la misma cuenta y es más rápida; el sesgo `cb0[4].x` no se aplica (el sprite no tiene mip chain). D28 reescrita en `DEVIATIONS.md`.
- **Etapa 2 (CORE-P1-3), cerrada:** residuo «`ColorKiller`/`RadTower` saltan cadáveres», lado `ColorKiller`, **confirmado y corregido**: con `corpsesEnabled`, `Die` deja cuerpo y collider (`BibiteBody.cs:794-813`) y `GetBodyColor` solo lee los genes (`BibiteGenes.cs:567`), así que el cadáver es candidato; el láser dispara y `killed` suma, pero `Die` sobre un cuerpo muerto retorna al instante (`BibiteBody.cs:767-770`) y no hay muerte nueva. En Rust `step.rs` descartaba todo `view.dead`; ahora solo con cadáveres desactivados. Test `color_killer_scans_a_corpse_only_while_corpses_are_enabled` (falla sin el cambio, pasa con él). `RadTower` (`RadioArea.cs:31-72`), **confirmado y corregido**: el disparador guarda todo collider de `bibitePart` dentro del círculo, vivo o muerto, y `FixedUpdate` dosifica sus genes cada 0,5 s; Rust descartaba `view.dead` en `step_rad_towers` y ahora solo con cadáveres desactivados (test `a_rad_tower_doses_a_corpse_only_while_corpses_are_enabled`, falla sin el cambio). Huevos de muerte: el juego los pone dentro de `Die` (`BibiteEggLayingOrgan.OnDeathStatusChange`, antes de las ramas de cadáver, tragado y `ExplodeToMeat`); con cadáveres activados Rust los pone en el primer turno del cuerpo muerto (misma tick, orden de RNG distinto, no observable sin captura) y el test `a_dying_body_lays_its_completed_eggs_with_corpses_on` lo fija. **Brecha, cerrada en la etapa 2b:** con cadáveres desactivados o tragado, el cuerpo se quitaba en `die_now` y los huevos completos se perdían. Ahora `die_now` los pone antes de `Die` (mismo orden que el juego: evento, luego `ExplodeToMeat` o destrucción), bajo el límite de nacimientos (`birth_limit_hit`), y la energía de los huevos puestos sale de la pila de carne porque `extra` se calcula después. `lay_eggs_into` pone huevos desde los almacenes sin contexto de tick; `die_now`, `resolve_pending_deaths` y `resolve_bite` reciben el almacén de huevos y la población. Tests: `a_dying_body_lays_its_completed_eggs_with_corpses_off` (antes `#[ignore]`) y `a_swallowed_body_lays_its_completed_eggs_unless_the_birth_limit_is_reached`. Nota de fidelidad: el juego calcula la carne del tragado antes de `Swallow()` y esta incluye la energía de los huevos; se mantiene (el juego duplica esa energía, Rust igual). El conteo por collider de `ColorKiller` (un candidato por bibite en Rust, uno por collider en el juego) no se puede comprobar: cuántos colliders tiene un bibite en esa capa está en el prefab, que `Here/` no trae. Queda como D29 en `DEVIATIONS.md`. El orden de `FixedUpdate` entre mordedor y víctima no es observable desde el código (depende del orden de ejecución de Unity) y queda aceptado.
- **Etapa 3 (UI-P1-4), no aplicable:** sin reproducción no hay test de regresión que escribir ni arreglo que verificar; el ítem sigue abierto en el tablero con su motivo.
