# SPEC-042 — TpsConsistencyAndRunProfile

- **Estado:** aprobada (aprobada por el usuario el 2026-12-15)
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
| 1 | Receta estándar + aviso de perfil en el visor; medir si `debug` vs `release` explica la inconsistencia | — |
| 2 | Registro de tps por ventana en partidas largas; localizar la varianza | — |
| 3 | Corrección de lo atribuido (o spec propia si es grande) | — |
| 4 | Cierre y documentación | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`
