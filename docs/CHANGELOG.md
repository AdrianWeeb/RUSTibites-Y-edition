# Changelog

Una sección por hito, con sus specs y hashes. Método: `AGENTS.md`.

## Paridad

- **SPEC-001 SlowMotionSteps (CORE-P0-3):** velocidad por debajo de 1x como el juego (`fixedDeltaTime = base * speed`): `World::set_speed`, acumulador de pasos (`3, 3, 4` a 0.3x) con tolerancia 1e-3 de `1/n` (D25 en `DEVIATIONS.md`), `dt` de paso en cuerpos y física y checkpoint `0x010E`. Etapas: `06127d7` (auditoría), `abca3cb` y `d46f690` (velocidad y acumulador), `2cec9ce` (dt de paso).

- **SPEC-007 ShowTargetsOverlay (UI-P0-2):** auditoría de `WeightDisplay`/`FieldOfViewDisplay` sin huecos en el dibujo (ya estaba portado); hueco corregido: los interruptores *Show Targets*, *Show Selected Bibite Field Of View* y *Show Status Bars* del panel View ahora guardan su ajuste (`VisibilityPanel`). Tests de visibilidad (ON/OFF, FOV oculto, sin selección, bibite muerto) y de persistencia. Etapas: `739e6cc` (auditoría), `a0c48b3` (persistencia y tests).

## Performance

## Contenido nuevo
