# SPEC-021 — BloomShaderCompile

- **Estado:** cerrada
- **Rama:** `fix/spec-021-bloom-shader-compile`
- **Ítem:** — (fallo nuevo, detectado al abrir el juego tras SPEC-014)

## 1. Objetivo y alcance
Al abrir el visor, el material GPU del halo de The Red Death no compila. En el registro aparece:

`warning: GPU bloom material failed: ... 0(15) : error C0000: syntax error, unexpected '(' ... 0(71..75) : error C1503: undefined variable "s3".."s8"`

Causa identificada: `BLOOM_FRAGMENT_SHADER` (`crates/bibites-view/src/render/gpu.rs`, ~1307–1384) contiene sintaxis de Rust copiada por error en el código GLSL. Las líneas 1321–1327 declaran las constantes como `pub(super) const vec4 s3 = …`. En GLSL ES 1.00 `pub(super)` no existe (línea 15 del shader, la que da el error de sintaxis). Como esas declaraciones fallan, `s3`…`s8` quedan sin definir y el resto del programa también falla. Efecto: el halo se dibuja con el rasterizador por software, a cuarto de tamaño (`draw_red_bloom`), sin el material de GPU.

Alcance: corregir las declaraciones del shader y verificar que el material compila y se usa en el visor.

**Fuera de alcance:** cambiar el algoritmo del halo, el programa de `algea_pixel` (ya portado de DXBC, SPEC-014) o el rasterizador por software.

## 2. Contratos
- **D1:** las constantes `s3`…`s8` se declaran como `const vec4` de GLSL, con los mismos valores y el mismo orden de componentes que hoy. No se cambian valores.
- **D2:** el material de GPU es la vía normal; el de software solo queda de respaldo si la compilación falla de verdad.
- **D3:** solo render; fingerprint intacto (`AGENTS.md`).

## 3. Pruebas
1. Test sintético (sin `testdata/` ni GPU): el texto de `BLOOM_FRAGMENT_SHADER` no contiene tokens de Rust (`pub(super)`, `pub `) y declara todas las constantes `sN` que usa.
2. Verificación local: al abrir `rustibites-view.exe` no aparece `GPU bloom material failed` en el registro. Se anota en esta spec con la salida.
3. Opcional, si el test 1 no basta: compilar el shader con un validador GLSL, solo tras aprobar una dependencia nueva.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Corregir las declaraciones `const vec4` de `BLOOM_FRAGMENT_SHADER`, añadir test 1 y registrar test 2 | `b09a3a5`; fusión en `develop` `1f4d3e8` |

## 5. Criterio de cierre
- [x] Test 1 en verde
- [x] Test 2 registrado en esta spec (sin el aviso en el registro)
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/CHANGELOG.md` actualizado
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- **Detectado:** arranque de `rustibites-view.exe` (depurado, 6 de diciembre), tras cerrar SPEC-017. Aviso no bloqueante: el halo sigue visible por software.
- **Causa:** `pub(super) const vec4 sN` en el texto GLSL de `gpu.rs` (líneas 1321–1327).
- **Etapa 1 (`b09a3a5`):** quitado `pub(super)` de las siete declaraciones `const vec4 sN`; test `the_bloom_shader_text_has_no_rust_tokens_and_declares_every_constant_it_uses` en verde; `check.ps1` exit 0. Test 2 hecho: `target/perf/rustibites-view.exe` lanzado 20 s desde `crates/bibites-view`; el registro (stderr) llega a `renderer: GPU hue-match shader enabled` y no contiene `GPU bloom material failed` ni ningún `warning:` (el material del halo se carga dentro de `GpuHueMaterial::load`, antes de esa línea).
