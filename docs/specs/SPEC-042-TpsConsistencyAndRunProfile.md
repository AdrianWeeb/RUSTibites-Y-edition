# SPEC-042 — TpsConsistencyAndRunProfile

- **Estado:** en curso (aprobada por el usuario el 2026-12-15)
- **Rama:** `perf/spec-042-tps-consistency` (desde `develop`)
- **Ítem:** — (reporte del usuario: tps inconsistentes en todas las partidas; forma de ejecutar el juego sin estandarizar)

## 1. Objetivo y alcance
Separar «algo se come los tps» de «lo estoy ejecutando mal». Dos partes:
- **A. Perfil de ejecución estándar:** definir y documentar una receta única (perfil de build, flags, modo de simulación, `Minimum FPS`, hilos) para medir y para jugar, y que el visor **avise en el registro/título** de en qué perfil corre.
  - Pista fuerte: el `rustibites-view.exe` que había abierto estaba en `target\debug\` (perfil `dev`, no `release`): puede explicar parte de la inconsistencia y también contaminar mediciones (p. ej. el `frames.log` de SPEC-040 si salió de ese binario).
  - Ya conocido: `Minimum FPS = 5` fija los 5 fps a x10/x100 (SPEC-023, etapa 7); `--sim-thread` tiene un modo lento intermitente sin causa (SPEC-023, etapa 8); SPEC-036/037 no reprodujeron los picos.
- **B. Inconsistencia en sí:** con el perfil estándar, registrar tps por ventana en partidas largas y localizar la fuente de la varianza (modo lento intermitente, `join`, GC/asignaciones, cadáveres de SPEC-041).

**Fuera de alcance:** cambiar la simulación; el coste de cadáveres (SPEC-041).

## 2. Contratos
- **D1:** la receta estándar vive en `docs/PROFILING.md` (un dato, un sitio) y el README la enlaza.
- **D2:** toda medición de las specs 040–042 declara perfil, hilos y flags.
- **D3:** Faithful bit-exacto; el aviso de perfil no altera el estado del mundo.

## 3. Pruebas
- Test sintético: el visor reporta el perfil de build y el modo de ticks en la línea de arranque (hay precedente: «the startup line and the switch line», `host/tests.rs`).
- Medición: serie de tps por ventana de 10 s en una partida de ≥ 30 min con el perfil estándar, coeficiente de variación antes/después.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Receta estándar + aviso de perfil en el visor; medir si `debug` vs `release` explica la inconsistencia | `fc66fed` |
| 2 | Registro de tps por ventana en partidas largas; localizar la varianza | — |
| 3 | Corrección de lo atribuido (o spec propia si es grande) | — |
| 4 | Cierre y documentación | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Mediciones y registro

### Etapa 1: `debug` frente a `perf` (2026-12-15)
Máquina: 16 hilos lógicos; `--threads 0` (automático, 16 trabajadores); sin otros procesos propios. `rustibites bench` (mundo sintético, semilla fija, `state_fingerprint` idéntico en ambos perfiles: mismo mundo), `--ticks 150 --repeat 3`, dos pasadas alternando binarios. Binarios reconstruidos en esta rama: `dev` = `cargo build -p bibites-cli` (opt-level 1, deps 2), `perf` = `cargo build --profile perf -p bibites-cli` (sin LTO; `release` no se midió: `perf` está a ~10 % de él, regla de `PROFILING.md`).

| Mundo | Perfil | tps por repetición (pasada 1 / pasada 2) | media de tick |
|---|---|---|---|
| 2000 bibites | perf | 313 / 321 (rep 1) | 3.19 / 3.12 ms |
| 2000 bibites | debug | 297 / 277 (rep 1) | 3.36 / 3.62 ms |
| 4000 bibites | perf | 183, 196, 206 / 180, 204, 188 | 4.8–5.3 ms |
| 4000 bibites | debug | 173, 187, 186 / 166, 179, 191 | 5.2–5.6 ms |
| 4000 bibites `--preset rich` | perf | 14, 20, 26 / 35, 52, 31 | 19–49 ms |
| 4000 bibites `--preset rich` | debug | 6, 9, 52 / 17, 51, 68 | 15–113 ms |

Lectura:
- En el **simulador** `debug` pierde ~5–10 % de tps (opt-level 1 en el workspace, 2 en dependencias), no el factor «varias veces» que se suponía. **No explica** la inconsistencia: con mundos sin pellets la dispersión entre repeticiones del mismo binario (±6 %) es parecida a la diferencia entre perfiles.
- Con `--preset rich` la dispersión entre repeticiones del **mismo** binario es enorme (14→26 tps en `perf`, 6→68 en `debug`, p99 de tick 25–300 ms): la inconsistencia aparece sin ventana, sin UI y sin `debug`. Eso apunta a la fuente en el mundo con pellets (SPEC-041/etapa 2), no al perfil.
- No medido: coste de dibujo/UI del **visor** en `debug` (necesita ventana con GPU, no disponible en una sesión automática). El `frames.log` de SPEC-040 trae `join` 27–29 ms por ~1.9 ticks (≈ 14 ms/tick con 4100 bibites y 1480 pellets) y `ui 0.5 ms`, `present 1.8 ms`: nada en esas líneas delata el perfil (el arranque no registraba perfil; la línea `build:` es nueva). Como el simulador pierde ≤ 10 % en `debug`, aunque ese log saliera de `debug`, el `join` (que domina) no se infla de forma relevante; **no se anota advertencia en SPEC-040**.

Etapa 1 cerrada con el commit `fc66fed` (`check.ps1` exit 0).

### Conclusión de la etapa 1
`debug` frente a `release/perf` **no explica** la inconsistencia de tps (≤ ~10 % en el simulador). Se entrega igualmente la receta estándar (`docs/PROFILING.md`, «Standard run») y la línea de arranque `build: ...; ticks: ...` con aviso de `debug`. La varianza (repeticiones de `rich` con 2x–10x entre sí) pasa a la etapa 2.
