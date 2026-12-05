# SPEC-010 — WorldToolsEdgeSystems

- **Estado:** borrador
- **Rama:** `fix/spec-010-world-tools-edge-systems`
- **Ítem:** CORE-P1-1 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Cerrar los sistemas de borde sin comparar con el juego: torres, colour killers y Red Death; comprobación colisionador frente a centro en `ColorKiller`/`Pherosense`; orden de `CorpseUpdate` de víctimas muertas por mordisco; trozos arrancados no reciclados por zonas; rama de nacimiento *underfed*; `Mutate(n)` al generar huevos.
Referencia: `SimulationScripts/{ColorKiller,EffectTower,PheroTower,RadTower,Zone}.cs`, `SimulationScripts/Events/{RedDeathBloomManager,OnRedDeathEnterExitTrigger}.cs`, `BibiteScripts/{Pherosense,EggHatching,BibiteEggLayingOrgan}.cs`, `BibiteBody` (a localizar). Rust: `crates/bibites-core/src/{tools,zone}.rs`, `crates/bibites-core/src/body/`, `crates/bibites-core/src/world/{step,spawner}.rs`.
**Fuera de alcance:** shaders y partículas de Red Death (SPEC-014).

## 2. Contratos
- **D1:** cada subsistema se cierra por separado (una etapa cada uno) con test sintético derivado del C#; la comparación con capturas es adicional y local.
- **D2:** Faithful bit a bit: si un subsistema cambia el fingerprint dorado, se regenera en esa etapa y se anota.

### Decisiones abiertas
1. **¿Dividir la spec?** Son seis subsistemas independientes. ¿Una spec con seis etapas (propuesta actual) o specs separadas (core de muerte/nacimiento frente a herramientas del mundo)?
2. **Capturas lado a lado:** ¿son requisito de cierre para torres, colour killers y Red Death, o basta test sintético + auditoría del C#?
3. **Orden de prioridad** dentro de la spec (propuesta: `CorpseUpdate`, *underfed birth*, `Mutate(n)`, reciclado de trozos, colisionador vs centro, herramientas).

## 3. Pruebas
Sintéticos en `crates/bibites-core/src/body/tests.rs` y `crates/bibites-core/src/world/tests.rs`:
1. Víctima de mordisco: `CorpseUpdate` en el mismo orden de tick que el C#.
2. Recién nacido con energía insuficiente: rama *underfed* (salud/energía/estado iniciales).
3. Huevo generado por spawner: `Mutate(n)` con el n y la secuencia RNG del C#.
4. Trozos arrancados: reciclados (o no) por la zona como en `Zone.cs`.
5. `ColorKiller`/`Pherosense`: detección por colisionador (borde) frente a centro en el caso límite.
6. Torres, colour killer y Red Death: efecto por tick sobre un mundo mínimo.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Auditoría de los seis subsistemas frente a `Here/`; lista de diferencias reales | — |
| 2 | `CorpseUpdate` de víctimas de mordisco (test 1) | — |
| 3 | *Underfed birth* y `Mutate(n)` (tests 2-3) | — |
| 4 | Reciclado de trozos por zonas (test 4) | — |
| 5 | Colisionador frente a centro (test 5) | — |
| 6 | Torres, colour killers, Red Death (test 6) | — |

## 5. Criterio de cierre
- [ ] Tests sintéticos de la sección 3 en verde
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
Hashes de etapa y notas de auditoría.
