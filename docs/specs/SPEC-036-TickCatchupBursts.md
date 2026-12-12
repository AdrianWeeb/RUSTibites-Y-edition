# SPEC-036 — TickCatchupBursts

- **Estado:** cerrada
- **Rama:** `fix/spec-036-tick-catchup-bursts` (desde `develop`)
- **Ítem:** — (reporte de usuario: picos de tps sin bajada de fps, en momentos al azar y al cambiar de aplicación)

## 1. Objetivo y alcance
Encontrar la causa de los picos de tps y, si está en el ritmo de ticks del visor, corregirla sin tocar la simulación.

### Auditoría (verificado leyendo el código)
**Juego, `Here/`:**
- `TimeKeeper` mide fps y tps en ventanas de `updateInterval` (0,5 s) contra `Time.realtimeSinceStartupAsDouble` (`TimeKeeper.cs` l. 93-103 y 143-150).
- `TimeController.CheckMinFPS` (l. 60-77) se salta la regla si la ventana no tiene el foco y está activo `ignoreMinOnUnfocus` (por defecto `false`, `UserSettings.cs` l. 558-563). `minimumFPS` vale 15 por defecto (l. 547-555).
- `SimulationManager.Start` pone `Application.runInBackground = true` (l. 39): el juego sigue simulando sin el foco.
- `Time.maximumDeltaTime = Time.fixedDeltaTime` (`TimeController.cs` l. 92). *Semántica de Unity (no está en `Here/`):* un cuadro no avanza el tiempo más de `maximumDeltaTime`, así que corre como mucho un `FixedUpdate`. El tiempo de un cuadro largo se pierde en vez de recuperarse.

**Visor:**
- `App::advance` (`app/sim_editors.rs` l. 2747 y 2799): suma al acumulador `frame_dt.clamp(0.0, 0.25) * engine_speed()`. Un cuadro de hasta 0,25 s deja toda su deuda.
- Pago de la deuda: hasta `catchup_cap()` ticks por cuadro (l. 2861-2872). Son entre 32 y 2.000, según lo que cuesta un tick. El margen de tiempo (`room`) solo corta la ráfaga si los ticks son caros. Pasa lo mismo en el tick solapado (`tick_overlap.rs` l. 63-64) y en `--sim-thread`, que tiene su propio tope de 0,25 s y ráfagas de 40 ms (`sim_thread.rs` l. 38 y 351-372).
- `TimeKeeper` del visor (`app/time_keeper.rs`): las mismas ventanas de 0,5 s, contra `wall_time`, que es la suma de `get_frame_time()`. En macroquad 0.4.16 ese valor es el tiempo real entre cuadros (`lib.rs` l. 802). En el tick solapado, los ticks se cuentan al recoger el lote, en el cuadro siguiente (`join_overlapped_ticks`).
- `note_overlap` aprende de cualquier cuadro hasta 0,5 s (`beside.min(0.5)`): un cuadro trabado sube `overlap_hidden` y con ello el margen de las ráfagas siguientes.
- miniquad 0.4.11 en Windows: perder el foco (`WM_ACTIVATE` inactivo) solo suelta las teclas y botones pulsados; el bucle no se detiene (`native/windows.rs` l. 763-769 y 1261-1289). Mover, redimensionar o abrir un menú de la ventana entra en un bucle modal que dibuja con un temporizador de 10 ms (l. 710-740).
- El ajuste «Ignore FPS minimum When Unfocused» aparece en las preferencias del visor (`user_settings.rs` l. 303), pero no tiene efecto: el visor no conoce el foco (`time_keeper.rs` l. 132).
- Autoguardado (`app/tools_hud.rs` l. 1564-1572): `World::to_contents()` y `save_picture()` corren en el hilo de la ventana. Solo la compresión y la escritura van a otro hilo. Puede trabar un cuadro (sin medir).

**Lo que NO está verificado:**
- Que cambiar de aplicación produzca un cuadro largo en esta máquina: depende del controlador gráfico y del gestor de ventanas de Windows (DWM), que no están en el código.
- Que los picos «al azar» coincidan con autoguardados u otras trabas.
- **Mecanismo candidato** (la aritmética sale del código, pero no se ha reproducido): un cuadro trabado de duración `T` deja `T * engine / fixed_dt` ticks que se pagan en el cuadro siguiente. El tiempo de `T` cuenta en una ventana de 0,5 s y sus ticks en la siguiente, que se lee por encima del objetivo. Ejemplo: a x2 con 20 ticks/s, una traba de 0,2 s deja 8 ticks, y la ventana siguiente lee ≈56 tps en vez de 40. El fps de esa ventana apenas cambia.

El determinismo no está en juego: `World::tick()` no recibe tiempo real, así que N ticks dan el mismo estado los repartas como los repartas.

**Fuera de alcance:** el modo lento intermitente de SPEC-023, el coste del dibujo y la regla de `Minimum FPS`.

## 2. Contratos
- **D1:** ningún cambio toca `bibites-core`: el `state_fingerprint` tras N ticks no cambia.
- **D2:** la etapa 1 solo mide. Sin una causa reproducida no se cambia código: si no se reproduce, la spec se cierra con el registro.
- **D3:** (solo si la etapa 1 confirma el mecanismo candidato) la deuda que deja un cuadro se acota de forma que una traba no produzca ráfaga, sin bajar el ritmo normal. El umbral se fija con lo que mida la etapa 1. Se aplica igual en las tres vías, y `note_overlap` ignora esos cuadros.
- **D4:** el `TimeKeeper` sigue midiendo como el juego; no se suaviza la cifra para ocultar el síntoma.

## 3. Pruebas
- Etapa 1, local: `RUSTIBITES_LOG_FRAMES` con, cada segundo, la duración máxima de cuadro, los ticks del cuadro mayor y la duración de `to_contents` y `save_picture` cuando hay autoguardado. Casos: ritmo estable, cambio de aplicación, mover la ventana y autoguardado.
- Etapa 2, si la hay: test sintético con reloj modelo (sin ventana). Antes: un cuadro de 0,2 s hace que la ventana siguiente lea por encima del objetivo. Después: no la supera en más de un tick. Igual en las tres vías. Mismo estado del mundo tras N ticks.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Instrumentar y reproducir (D2). Registro con los resultados | `fd9ab5a` (instrumentación), `05edd4f` (registro) |
| 2 | Corrección según la causa medida (D3), con sus tests | no se hace: sin causa reproducida (D2) |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde (los de la etapa 2 no aplican: no hay corrección)
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas (sin archivos nuevos; `bibites-core` intacto)
- [x] `docs/PARITY_REMAINING.md` (no aplica) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.

### Etapa 1 (medición, D2)
- **Instrumentación:** `RUSTIBITES_LOG_FRAMES=1` añade a su línea de cada segundo: `route` (`loop`, `overlap` o `sim-thread`), el cuadro más largo (ms y ticks contados en él), el cuadro con más ticks (ticks y ms) y, si hubo autoguardado, `to_contents` y `save_picture` en ms (hilo de la ventana). El ritmo de ticks no cambia.
- **Modelo (sin ventana, `bibites-core` intacto):** un cuadro de 0,2 s deja `0,2 * engine / fixed_dt` ticks (11-12 a x2) que se pagan en un solo cuadro. Según dónde caiga el cierre de la ventana de 0,5 s del panel, esa ventana lee hasta +20 tps sobre el objetivo (80 en vez de 60), en el bucle y en el tick solapado. Un ritmo estable no pasa de +1. El mecanismo candidato **se reproduce en el modelo**; falta confirmar en la máquina real que existen cuadros así.
- **Medidas del usuario:** los tps se ven estables en su máquina; no se observaron los picos del reporte. Sin una causa reproducida en la máquina real, D2 impide cambiar el ritmo de ticks.

### Cierre
Cerrada sin corrección (D3 no se aplica). Queda la instrumentación de `RUSTIBITES_LOG_FRAMES` (ritmo de cuadros, ticks por cuadro y coste del autoguardado) y el test del modelo, que documenta que un cuadro trabado de 0,2 s deja una ráfaga que una ventana del panel puede leer hasta +20 tps por encima del objetivo. Si el reporte reaparece, se reabre con esas líneas de log como punto de partida.
- **Hash:** `fd9ab5a`.
