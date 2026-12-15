# SPEC-040 — UiEditorAuditPerfAndTextInput

- **Estado:** en curso (aprobada por el usuario el 2026-12-15: «continúa con SPEC-040 etapa 2; concluiremos ese spec ahora»)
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
| 2 | Corrección de la entrada de texto (D2): contador de repeticiones por tecla, ráfagas de caracteres, T1/T2/T4 en verde (menús: editor y selector de color; paneles en mundo, ver registro) | etapa 2: ver registro |
| 3 | Corrección del repintado (D3) y del coste de `ui`/`present` al abrir editores, según lo medido en la etapa 1; T3/T6 | — |
| 4 | Contención con los ticks solapados (`join`): solo si la medición lo atribuye a la UI; T5 | — |
| 5 | Barrido de bugs de UI en los demás editores (foco, Tab, Escape, pegar, selección); cada hallazgo confirmado con su test | — |
| 6 | Medición «después», cierre y documentación | — |

Si una etapa se atasca se saca a su propia spec enlazada desde esta.

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa, tabla de medición antes/después y hallazgos no confirmados.

### Etapa 2 (2026-12-15)
- `host/key_repeat.rs`: el conjunto `HashSet<KeyCode>` pasa a un contador por tecla (`count`) y a un registro ordenado `Edit::{Char, Key}` con los caracteres y las teclas rastreadas tal como llegan del SO. Medida de la etapa 1 (3 repeticiones → 1 pulsación) ahora da `(3, 3)`.
- Módulo nuevo `host/menu_text.rs` (D5: nada nuevo en `window.rs`): `apply_edits` aplica cada evento en orden al editor (`EditorTarget`) y al selector de color (`ColorPickerTarget`); sustituye el bloque «todos los caracteres, luego un Backspace, luego una tecla de cursor».
- Tests: T1 `repeated_keys_in_one_frame_edit_once_each` y `repeats_inside_one_frame_are_all_counted`; T2 `interleaved_characters_and_backspaces_keep_their_order`; T4 `the_same_edits_split_into_frames_give_the_same_text` (mismo texto/cursor con cualquier reparto en frames).
- **Pendiente (no confirmado, etapa 5):** los paneles en mundo (`FrameInput.backspace/key_left/...` → `app/tools_hud.rs`) siguen recibiendo booleanos por frame: ahí una ráfaga dentro de un frame sigue colapsando. Se aborda en la etapa 5 si el barrido lo confirma.
