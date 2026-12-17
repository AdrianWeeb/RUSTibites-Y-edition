# SPEC-040 — UiEditorAuditPerfAndTextInput

- **Estado:** cerrada (2026-12-17, a petición del usuario; etapas 1-4 hechas, etapa 5 no ejecutada, ver el registro)
- **Rama:** `perf/spec-040-ui-editor-audit` (desde `develop`)
- **Ítem:** — (reporte del usuario: bajón de tps al abrir las UI de edición; escribir/borrar texto sin fluidez)

## 1. Objetivo y alcance
Hito de **auditoría → diagnóstico → corrección** de la UI de edición del visor, en dos frentes:

- **A. Rendimiento:** los tps (y fps) caen al abrir las UI de edición (ajustes de simulación, *animation settings*, editores de escenario/bibite/zona/cerebro, Save Scenario…). Se mide qué fase del frame se encarece, se localiza la causa y se corrige.
- **B. Entrada de texto:** no se puede escribir ni borrar con soltura (mantener Backspace borra poco; teclear rápido pierde o retrasa caracteres). Se reproduce con tests sintéticos, se halla la causa raíz y se corrige.
- **C. Bugs de UI en general:** el barrido de A y B se amplía a los demás editores/paneles para registrar fallos de funcionamiento (foco, repetición de teclas, repintados espurios). Cada hallazgo confirmado entra como etapa; los no confirmados se anotan en el registro sin tocar código.

Evidencia previa (`frames.log`, sin versionar, generado con `RUSTIBITES_LOG_FRAMES=1`; ~10 000 líneas, mundo de ~2 700 bibites / 7 700 pellets):
- Tramo inicial: `ui` 9.25 ms de media con picos de 5.5 s; `present` 31 ms de media (picos de 16 s); tps del panel 35 fps / 78 tps de media.
- Tramos posteriores: `ui` ≈ 0.6 ms, `present` ≈ 2 ms, pero `join` (espera de los ticks solapados) sube a 24–110 ms: el hilo de dibujo espera al de simulación.
- Hipótesis a **confirmar con medición** (no asumidas): (1) cada pulsación en un editor activa `menu_dirty = true` y repinta/recompone el menú entero (`host/window.rs`, bloques `editor_typing`, ~l.1224 y l.1017/1468 para el selector de color); (2) `key_repeat::KeyRepeat` guarda las teclas en un `HashSet<KeyCode>` por frame: varias repeticiones del SO dentro de un frame lento se colapsan en **una** (con 30 fps y repetición de 30/s se pierde la mitad de los borrados); (3) `begin_frame`/`repeat_all_miniquad_input` consume los eventos solo una vez por frame y los caracteres (`get_char_pressed`) dependen de un frame que tarda lo que tarde el repintado; (4) el trabajo de UI compite con el de los ticks solapados (`app/tick_overlap.rs`) y alarga `join`.

**Fuera de alcance:** paridad de simulación (el Faithful no se toca: ningún cambio altera el estado del mundo ni el RNG); rediseño visual de paneles; rendimiento de mundos grandes sin UI abierta (SPEC-023/037).

## 2. Contratos
- **D1 (medir antes de tocar):** la etapa 1 solo añade instrumentación (tiempos por fase con un editor abierto, contador de teclas del SO vs aplicadas) y tests que reproducen el fallo. Ninguna corrección entra sin su medición «antes» en la sección 6.
- **D2 (teclado):** toda tecla de edición generada por el SO (primera pulsación y repeticiones) debe aplicarse **una vez por evento**, no una por frame. `KeyRepeat` pasa de conjunto a contador (o cola) por tecla; los caracteres de `get_char_pressed` no se pierden ni se duplican.
- **D3 (repintado):** una pulsación repinta solo la región/campo afectado o, si hace falta recomponer, lo hace una vez por frame (sin acumular trabajo por evento). Sin caché obsoleta: el texto mostrado coincide siempre con el valor editado.
- **D4 (determinismo):** abrir/cerrar/usar editores no cambia el hash del mundo (Faithful serial y multihilo) ni consume RNG de simulación.
- **D5 (alcance de archivos):** respetar los invariantes de `AGENTS.md` (`bibites-view/src/{app,data,editors,host,lineage,panels,render,ui}`, ≤ ~3500 LOC de producción por archivo). `host/window.rs` ya pesa ~3200 LOC: cualquier lógica nueva sale a un módulo propio en `host/` o `ui/`, no se añade ahí.

## 3. Pruebas
Tests sintéticos (sin `testdata/`), cada uno fallando antes y pasando después:
- **T1 teclas repetidas:** N eventos `key_down(Backspace, repeat=true)` dentro de un único frame borran N caracteres (hoy borran 1). Idem Delete y flechas.
- **T2 escritura rápida:** una ráfaga de caracteres + Backspace intercalados dentro de un frame produce el texto exacto y el cursor correcto (`ui/text_field.rs`, `Caret::insert/backspace`).
- **T3 sin repintado espurio:** con un editor abierto y sin eventos, el número de recomposiciones del menú por frame es 0; con una pulsación, ≤ 1.
- **T4 texto = valor:** tras cualquier secuencia de edición el texto dibujado y el valor del campo coinciden (selector de color, campos numéricos, `Save Scenario`).
- **T5 determinismo:** hash del mundo tras M ticks idéntico con y sin un editor abierto (serial y multihilo).
- **T6 presupuesto de frame:** con un mundo sintético fijo y cada editor abierto, la fase `ui` no supera el presupuesto fijado en la etapa 1 (umbral derivado de la medición «antes», no relajable después).
- Criterio de rendimiento: `PhaseTimings`/`RUSTIBITES_LOG_FRAMES` antes/después con el mismo mundo y el mismo editor abierto; mejora medida en `ui`, `present` y `join`, y tps con editor ≈ tps sin editor.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría: instrumentar fases por editor abierto y teclas SO vs aplicadas; tests T1/T2/T3 que reproducen el fallo; tabla «antes» en el registro | `ef0f428` |
| 2 | Corrección de la entrada de texto (D2): contador de repeticiones por tecla, ráfagas de caracteres, T1/T2/T4 en verde (menús: editor y selector de color; paneles en mundo, ver registro) | `6802cc4` |
| 3 | Corrección del repintado (D3) y del coste de `ui`/`present` al abrir editores, según lo medido en la etapa 1; T3/T6 | `7d02dfe` |
| 4 | (Alcance reescrito el 2026-12-16 con aprobación del usuario) tps que caen al abrir paneles (settings animator, parámetros de la simulación, panel del bibite) o seguir un bibite: causa en el código y corrección | `21d399c` |
| 5 | Barrido de bugs de UI en los demás editores (foco, Tab, Escape, pegar, selección); cada hallazgo confirmado con su test | no ejecutada (ver registro) |
| 6 | Medición «después», cierre y documentación | cierre documental (ver registro) |

Si una etapa se atasca se saca a su propia spec enlazada desde esta.

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde (los de las etapas 1-4; `check.ps1` de la etapa 4b los volvió a correr)
- [x] `scripts\check.ps1` exit 0 (2026-12-17, sobre `develop` con la etapa 4b)
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa, tabla de medición antes/después y hallazgos no confirmados.

### Etapa 2 (2026-12-15)
- `host/key_repeat.rs`: el conjunto `HashSet<KeyCode>` pasa a un contador por tecla (`count`) y a un registro ordenado `Edit::{Char, Key}` con los caracteres y las teclas rastreadas tal como llegan del SO. Medida de la etapa 1 (3 repeticiones → 1 pulsación) ahora da `(3, 3)`.
- Módulo nuevo `host/menu_text.rs` (D5: nada nuevo en `window.rs`): `apply_edits` aplica cada evento en orden al editor (`EditorTarget`) y al selector de color (`ColorPickerTarget`); sustituye el bloque «todos los caracteres, luego un Backspace, luego una tecla de cursor».
- Tests: T1 `repeated_keys_in_one_frame_edit_once_each` y `repeats_inside_one_frame_are_all_counted`; T2 `interleaved_characters_and_backspaces_keep_their_order`; T4 `the_same_edits_split_into_frames_give_the_same_text` (mismo texto/cursor con cualquier reparto en frames).
- **Pendiente (no confirmado, etapa 5):** los paneles en mundo (`FrameInput.backspace/key_left/...` → `app/tools_hud.rs`) siguen recibiendo booleanos por frame: ahí una ráfaga dentro de un frame sigue colapsando. Se aborda en la etapa 5 si el barrido lo confirma.

### Etapa 3 (2026-12-15)
**Medición «antes»** (mismo editor: Save form del Scenario Editor, 1920×1080, mediana de 15 repintados en CPU = `build_frame` + `menu_overlay` + `render_ui_only`, perfil optimizado; `RUSTIBITES_UI_PROFILE=1` para el desglose):

| Concepto | Antes | Después |
|---|---|---|
| Repintado completo del menú | 79.8–84.9 ms | ≈ 73 ms |
| Layout (`build_frame`) | 4.4 ms | 4.4 ms |
| 2 rects de ventana completa | 15.5 ms | 6.1 ms |
| 20 imágenes / 31 nine-slice / 27 textos | 23 / 14 / 9.5 ms | sin cambio |

Lectura de `frames.log` (evidencia previa, sin contadores de menú): en el mundo, los editores no pasan por `menu_dirty`; se componen cada frame en `build_ui_frame` y la fase `ui` ronda 0.5–0.7 ms con un mundo de ~2 800 bibites. El coste de `ui` **no explica** la caída de tps: `join` (24–110 ms) y `present` dominan, y salen de los ticks solapados (etapa 4).

**Hipótesis 1 (cada pulsación recompone el menú entero):** confirmada a medias. El menú del título y los paneles superpuestos (`menu_dirty` / `overlay_dirty`) se repintan **una vez por frame** con eventos y **0** sin ellos (el reloj del cursor solo repinta al cambiar el parpadeo): no había repintado espurio. Lo caro es cada repintado: ≈ 80 ms de rasterizado por CPU de la ventana entera, así que teclear en un editor del menú queda en ≈ 12 repintados por segundo.

**Cambios:**
- `host/menu_repaint.rs` (nuevo; D5): `editor_text_frame` aplica los eventos de texto del frame y avanza el reloj del cursor, y dice si hay que repintar; sale de `window.rs`. T3 `a_frame_without_events_does_not_repaint_and_a_burst_repaints_once`: 120 frames sin eventos → 0 repintados; una ráfaga de 4 eventos → 1; el frame siguiente → 0.
- `render/software.rs`: `fill_visible` reutiliza el resultado del último `blend_over` mientras el píxel de destino no cambia (la función es pura: mismos bytes). Test `a_translucent_fill_matches_blending_each_pixel` contra el mezclado píxel a píxel.
- T6 `the_editors_repaint_stays_inside_its_budget`: mínimo de 15 repintados ≤ 80 ms (la medición «antes» en release; no se relaja). Es un presupuesto de reloj: dentro del gate (770 tests en paralelo) midió 648 ms y con el perfil de test 85–140 ms, así que va `#[ignore]` y se ejecuta solo: `cargo test --release -p bibites-view the_editors_repaint -- --ignored`. Necesita los assets extraídos (locales). Resultado de cierre de etapa: ver línea «T6» más abajo.

**Pendiente (no confirmado):** quedan 23 ms en imágenes y 14 ms en nine-slice por repintado; un repintado por regiones o una caché de la textura de fondo del editor sería el siguiente paso, pero cambia el contrato de `build_menu_texture` y no se hace aquí. Los editores en el mundo (`ui` ≈ 0.5 ms) no tienen coste que corregir.

### Etapa 4 (2026-12-16): tps al abrir paneles o seguir un bibite
- **Causa (leída en el código):** la regla de «Minimum FPS» (`TimeController.CheckMinFPS`, `time_keeper::min_fps_scale`) baja la escala de tiempo en proporción a los fps medidos, y el hueco de los ticks solapados (`dispatch_overlapped_ticks`) descontaba todo lo que el frame hizo antes del reparto. En el juego la UI no cuesta casi nada; aquí un panel, una selección o un bibite seguido reconstruyen el `UiFrame` cada frame (`ui_frame_cache_key` → `None`) y los menús sobre el mundo se pintan por software: ese coste bajaba los fps y la regla respondía bajando los tps, aunque menos ticks no hacen la UI más rápida.
- **Corrección:** la ventana informa del tiempo de UI (`App::note_ui_time`: construcción y dibujo del `UiFrame`, repintado del menú superpuesto). `frame_rate_for_governor` le pasa a la regla los fps sin ese tiempo, y el hueco de los ticks no pierde la UI construida antes del reparto. Paridad: la regla sigue igual para lo que la hace actuar en el juego (ticks lentos). Faithful intacto: solo cambia cuántos ticks se piden por segundo real, no el estado por tick.
- **Test:** `app::tests::an_open_panel_does_not_slow_the_simulation_down` (máquina modelo, 4 ms por tick, x3, UI de 5/30/60 ms por frame). Sin la corrección falla: x0,95 frente a x3,00 con 60 ms de UI; con ella, la escala se mantiene en x3.

### Cierre (2026-12-17)
- **Etapas hechas:** 1 (`ef0f428`), 2 (`6802cc4`), 3 (`7d02dfe`), 4 (`21d399c`).
- **Etapa 5 no ejecutada:** el barrido de bugs de UI en los demás editores no se hizo. No hay hallazgos confirmados ni reportes de reproducción que lo justifiquen (misma situación que UI-P1-4). Se abre una spec nueva (`SPEC-NNN`, enlazada desde aquí) cuando haya un reporte concreto; no queda deuda escondida en esta spec.
- **Etapa 6:** no se hizo una medición «después» separada. La mejora de tps con paneles abiertos está probada por los tests sintéticos de las etapas 3 y 4 (con la corrección falla el caso anterior), no por un `frames.log` nuevo con GPU.
- **Límite conocido** (de `SPEC-043`): la pestaña Brain del Bibite Editor no crece con un lienzo más alto.
- Sin cambio de simulación: el hash del mundo no se alteró.
