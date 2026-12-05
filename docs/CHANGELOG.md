# Changelog

Una sección por hito, con sus specs y hashes. Método: `AGENTS.md`.

## Paridad

- **SPEC-001 SlowMotionSteps (CORE-P0-3):** velocidad por debajo de 1x como el juego (`fixedDeltaTime = base * speed`): `World::set_speed`, acumulador de pasos (`3, 3, 4` a 0.3x) con tolerancia 1e-3 de `1/n` (D25 en `DEVIATIONS.md`), `dt` de paso en cuerpos y física y checkpoint `0x010E`. Etapas: `06127d7` (auditoría), `abca3cb` y `d46f690` (velocidad y acumulador), `2cec9ce` (dt de paso).
- **SPEC-002 SaveFloorAndDataBin (CORE-P0-5):** parámetros de reto (`challenge`) en `WorldContents`/`World`/`ScenarioData` y conservados al exportar save y escenario (`b76bc46`); `data.bin` exportado siempre con los cuatro bloques desde el estado vivo (`84f0d84`); suelo de carga `0.4.0.0` como el juego, con las migraciones `pelletSpawner` → zonas (`< 0.5a4`) y `plantGrowth` → `pelletGrowth` (`< 0.5.0.6`) (`cef19c1`).

- **SPEC-007 ShowTargetsOverlay (UI-P0-2):** auditoría de `WeightDisplay`/`FieldOfViewDisplay` sin huecos en el dibujo (ya estaba portado); hueco corregido: los interruptores *Show Targets*, *Show Selected Bibite Field Of View* y *Show Status Bars* del panel View ahora guardan su ajuste (`VisibilityPanel`). Tests de visibilidad (ON/OFF, FOV oculto, sin selección, bibite muerto) y de persistencia. Etapas: `739e6cc` (auditoría), `a0c48b3` (persistencia y tests).
- **SPEC-011 PelletRotationAndSpawnSpecies (CORE-P1-2):** auditoría contra `SettingsUpdater.UpdatePelletRotation`, `MatterPellet` y `GlobalLineageManager.FindSpeciesFromTemplate`: la especie de plantilla ya estaba portada (`game_species_name()` en el spawner) y se cubrió con test; la rotación sí tenía un hueco: el puerto congelaba todos los pellets con `pelletRotation` OFF, pero el juego solo congela los que existen al cambiar el ajuste (`UpdatePelletRotation`, sin llamada inicial) y cada pellet nuevo o cargado pasa por `StartPellet` → `ToggleCollision(pelletCollision)` (con colisión ON gira). Ahora cada pellet lleva su `freezeRotation` (checkpoint de pellets con un byte más por pellet), `apply_settings` aplica `UpdatePelletRotation`/`UpdatePelletCollision` a los existentes y `build_pellet_physics_body` lee el flag. Tests de rotación en caliente, de pellets nuevos y cargados, de checkpoint y de determinismo serial = multihilo. Fingerprint dorado sin cambios. Pendiente documentado en `DEVIATIONS.md` (C.6): orden de carga de ajustes de un save. Etapas: etapa 1 sin commit (auditoría), `09505ba` (tests de especie y rotación en caliente), `512c3e5` (cierre inicial, luego reabierto), `71803f3` (etapa 4, D4).

## Performance

## Contenido nuevo
