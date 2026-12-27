# RUSTibites

Reimplementación en Rust de *The Bibites* 0.6.3.1 (`.bb8`/`.bb8template`/`.zip`), determinista bit a bit en modo Faithful.
Idioma: respuestas al usuario en español. Todo lo que se escribe en el repo o se publica va en inglés: código, identificadores, tests, doc-comments, nombres de archivo, specs, changelog, documentación, commits y PR (al fork `origin` y al `upstream` de Storm). Lo ya escrito en español se traduce solo si se pide.
`Here/` = C# decompilado de referencia (solo lectura, ignorado por git).

## Regla central: nada sin spec aprobada
- Sin spec en `docs/specs/`: redacta el borrador desde `docs/specs/template/SPEC-000-Template.md`, preséntalo y espera aprobación. No escribas código antes.
- Estados: `borrador` → `aprobada` → `en curso` → `cerrada` (en la cabecera de la spec y en `docs/specs/README.md`).
- Cambiar el alcance = editar la spec antes que el código. Numeración: `SPEC-NNN-NombreCorto.md`.
- Spec de paridad: verifica fórmula y flujo exactos en `Here/` antes de implementar.
- Sin capturas del juego: la referencia es el C# de `Here/` y el cierre se apoya en tests sintéticos; una comparación con capturas es verificación local opcional, nunca requisito de cierre.
- Una spec que junta piezas independientes se mantiene entera; si una etapa se atasca, se saca a su propia spec (nuevo `SPEC-NNN`, enlazada desde la original) y la original sigue sin ella.

## Sesión (ahorro de contexto)
- Lee solo `CLAUDE.md`, `docs/specs/README.md` y la `SPEC-NNN` activa.
- Busca en `Here/` y `crates/` por símbolo/archivo; no leas archivos masivos completos.
- Una etapa (o una spec corta) por sesión; al cerrarla, avisa para abrir chat limpio.

## Ramas y commits
- Rama corta desde `develop`: `fix|perf|feat/spec-NNN-…`. No toques `main`. Sin `git push` salvo petición.
- Un commit por etapa: `feat|fix|perf(spec-NNN): etapa N - …`. Nunca mezcles refactor estructural, paridad y optimización.
- Nunca commitees `Here/`, `testdata/`, PNG extraídos en `assets/game/` ni rutas personales.

## Invariantes (audita antes de cerrar cada etapa)
- `bibites-view/src/` solo en `app/ data/ editors/ host/ lineage/ panels/ render/ ui/`; `bibites-core/src/` usa `body/ world/ physics/`. Sin archivos planos nuevos en la raíz de `src/`. Máx ~3500 LOC de producción por archivo.
- Faithful bit-exacto (serial y multihilo). Aproximaciones con deriva solo tras flag opt-in (`--fast-math`). Optimización = ganancia medida en `PhaseTimings` antes/después.

## Pruebas y cierre
- Todo lo declarado en la spec lleva test sintético (sin `testdata/`). Si un test falla: causa raíz y parche; nunca relajes umbrales.
- Al cerrar etapa/spec: `scripts\check.ps1` exit 0; hashes en la spec y en `docs/CHANGELOG.md`; `docs/PARITY_REMAINING.md` al día si aplica; estado `cerrada` y foco rotado en `docs/specs/README.md`.

## Comandos (Windows, toolchain `stable-x86_64-pc-windows-gnu`, `C:\msys64\ucrt64\bin` en `PATH`)
- Rápido: `cargo test --locked -p <crate> <filtro>`
- Gate: `powershell -ExecutionPolicy Bypass -File scripts\check.ps1` (fmt, clippy `-D warnings`, tests); con capturas: `-WithParity`
- Bench: `cargo run --profile perf -p bibites-cli -- bench --bibites 2000 --ticks 300 --repeat 3 --json` (`--preset rich`: mundo con pellets; salida en `docs/PROFILING.md`)

## Docs (un dato, un sitio)
`docs/specs/README.md` índice y foco · `docs/ARCHITECTURE.md` contratos entre crates · `docs/PARITY_REMAINING.md` tablero de paridad · `docs/CHANGELOG.md` hitos y hashes.
