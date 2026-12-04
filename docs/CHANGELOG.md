# Changelog

Una sección por hito, con sus specs y hashes. Método: `AGENTS.md`.

## Paridad

- **SPEC-001 SlowMotionSteps (CORE-P0-3):** velocidad por debajo de 1x como el juego (`fixedDeltaTime = base * speed`): `World::set_speed`, acumulador de pasos (`3, 3, 4` a 0.3x) con tolerancia 1e-3 de `1/n` (D25 en `DEVIATIONS.md`), `dt` de paso en cuerpos y física y checkpoint `0x010E`. Etapas: `06127d7` (auditoría), `abca3cb` y `d46f690` (velocidad y acumulador), `2cec9ce` (dt de paso).

## Performance

## Contenido nuevo
