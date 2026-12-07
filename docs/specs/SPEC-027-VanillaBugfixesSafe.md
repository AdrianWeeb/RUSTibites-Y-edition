# SPEC-027 — VanillaBugfixesSafe

- **Estado:** cerrada
- **Rama:** `fix/spec-027-vanilla-bugfixes-safe` (desde `develop`)
- **Ítem:** — (cacería de bugs vanilla sin ruptura de ecología ni física)

## 1. Objetivo y alcance
Corregir cuatro fallos heredados de *The Bibites* 0.6.3.1 (o bordes equivalentes) que no alteran la ecología ni la física de la simulación, y blindar con tests sintéticos dos bugs vanilla ya resueltos por diseño en RUSTibites:

1. **Reaper respeta el ajuste de easter eggs (`Here/BibitesAssembly/SimulationScripts/BibiteScripts/BibiteMouth.cs:622-624`, `crates/bibites-core/src/body/tick.rs:1758-1759`):** `resolve_bite` activa `by.meta.is_killer = true` al superar 50 asesinatos y `50 * own_area` sin comprobar `settings.user.allow_easter_eggs` (a diferencia del nacimiento mutado en `genome.rs:1170`).
2. **Coste de feromonas congelado en UI (`Here/BibitesAssembly/SimulationScripts/BibiteScripts/BibitePheromoneOrgan.cs:45-63`, `crates/bibites-core/src/organs.rs:1279-1330`):** cuando cumple el periodo de 1 s pero `r + g + b <= 0.05`, no se emite feromona y `pheromone.cost` conserva el último valor no nulo indefinidamente en el panel Biology Flow.
3. **Botones «Open Folder» en Linux/macOS (`crates/bibites-view/src/app/core.rs:1968-1975`, `crates/bibites-view/src/ui/menu/actions.rs:1639-1652`, `1736-1750`):** los tres comandos lanzan `Command::new("explorer")` directamente, fallando fuera de Windows (mientras que abrir URLs ya usa `cmd`/`open`/`xdg-open`).
4. **Borde 10/10 de boca y regresión de Choking / Facehugger (`crates/bibites-core/src/body/physics_bridge.rs:2039-2055`):** RUSTibites no sufre el bug vanilla de atragantamiento (`BibiteMouth.cs:294-306`) ni el Facehugger por `nInMouth == 0` (`BibiteMouth.cs:303, 390`), pero `push_mouth_target` retorna en `if count >= 10` *antes* de refrescar `mouth_target_ages[index] = 0` para tags ya presentes, lo que con 10 objetos en boca impide refrescar la edad de un objetivo agarrado.

**Fuera de alcance:**
- Bugs vanilla que cambian la ecología, mutaciones o fingerprints dorados (`Phero3Heading`, color del bibite más cercano, cadáveres en 4 pellets, cadencia de `Pherosense`), cubiertos en `SPEC-028`.
- `reload_after_autosaves` (actualmente la recarga automática tras autosave no está cableada en `bibites-view`).
- Colisión dentro de grupos de agarre (cubierto en `SPEC-026`).

## 2. Contratos
- **D1:** `by.meta.is_killer = true` por acumulación de muertes solo se activa cuando `settings.user.allow_easter_eggs` es `true`. Los contadores `total_murders` y `murdered_area` siguen acumulándose normalmente.
- **D2:** En `PheromoneOrgan::tick`, cuando vence el periodo de 1 s y la emisión queda por debajo del umbral (`total <= PHEROMONE_EMIT_THRESHOLD`), `pheromone.cost` se pone a `0.0`. No afecta al gasto de energía ni al RNG.
- **D3:** Se centraliza la apertura de carpetas en un helper de `bibites-view` (`explorer` en Windows, `open` en macOS, `xdg-open` en Linux), usado por `ControlCommand::OpenFolder`, `MenuCommand::OpenFolder` y `MenuCommand::LibraryOpenFolder`.
- **D4:** En `BibiteRecord::push_mouth_target`, si `tag` ya está en `self.mouth_targets[..count]` se refresca `mouth_target_ages[index] = 0` incluso cuando `count == 10`; solo se descartan tags *nuevos* si la boca está llena.
- Determinismo bit a bit (1 vs 4 hilos) y fingerprint dorado sin cambios (salvo escenarios sintéticos con 50+ muertes y `allow_easter_eggs = false`).

## 3. Pruebas
- **A (Reaper):** test sintético con un bibite que alcanza 50 muertes y `>= 50 * own_area`: con `allow_easter_eggs = false` permanece `is_killer == false`; con `allow_easter_eggs = true` pasa a `is_killer == true`.
- **B (Phero cost):** test sintético de `PheromoneOrgan`: emite en el primer segundo (`cost > 0`), deja de emitir en el segundo (`total <= 0.05`) y `cost` vuelve a `0.0`.
- **C (Open Folder):** test unitario del selector de comando/argumentos por plataforma para `open_folder`.
- **D (Choking 20×1E y Facehugger):**
  - Test sintético de 10 objetos en boca donde uno ya presente (agarrado) vuelve a tocar el trigger: su `age` se refresca a `0` y no se suelta indebidamente; un bibite ante 20 pellets 1E + 1 pellet 60E sigue tragando sin bloquearse.
  - Test sintético Facehugger: un bibite agarrando a otro lo suelta cuando el agarrado sale del trigger de la boca o cuando `desire_grab <= -0.15`, incluso con `n_mouth_targets == 0`.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Gate de `allow_easter_eggs` en Reaper y reset de `PheromoneOrgan.cost` | `51bbcca` |
| 2 | Blindaje `push_mouth_target` 10/10 + tests Choking y Facehugger | `90a0e37` |
| 3 | Helper multiplataforma `open_folder` en `bibites-view` | `40cb084` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0 (en verificación final de lote)
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/DEVIATIONS.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Etapa 1 (`51bbcca`): gate `settings.allow_easter_eggs` en `resolve_bite` (`reaper_unlock_respects_allow_easter_eggs`) y reset `cost = 0.0` en `PheromoneOrgan::tick` y `organs_post` (`pheromone_cost_resets_to_zero_when_emission_stops`).
Etapa 2 (`90a0e37`): `push_mouth_target` refresca `mouth_target_ages` antes del corte 10/10 (`full_mouth_refreshes_existing_target_age_and_does_not_choke_on_20_small_pellets`, `facehugger_held_bibite_releases_on_exit_and_on_negative_grab`).
Etapa 3 (`40cb084`): `open_folder_program` / `open_folder_in_os` (`explorer`/`open`/`xdg-open`) en los 3 comandos de carpeta (`open_folder_program_selects_platform_launcher`).
