# SPEC-010 — WorldToolsEdgeSystems

- **Estado:** cerrada
- **Rama:** `fix/spec-010-world-tools-edge-systems`
- **Ítem:** CORE-P1-1 de `docs/PARITY_REMAINING.md`

## 1. Objetivo y alcance
Cerrar los sistemas de borde sin comparar con el juego: torres, colour killers y Red Death; comprobación colisionador frente a centro en `ColorKiller`/`Pherosense`; orden de `CorpseUpdate` de víctimas muertas por mordisco; trozos arrancados no reciclados por zonas; rama de nacimiento *underfed*; `Mutate(n)` al generar huevos.
Referencia: `SimulationScripts/{ColorKiller,EffectTower,PheroTower,RadTower,Zone}.cs`, `SimulationScripts/Events/{RedDeathBloomManager,OnRedDeathEnterExitTrigger}.cs`, `BibiteScripts/{Pherosense,EggHatching,BibiteEggLayingOrgan}.cs`, `BibiteBody` (a localizar). Rust: `crates/bibites-core/src/{tools,zone}.rs`, `crates/bibites-core/src/body/`, `crates/bibites-core/src/world/{step,spawner}.rs`.
**Fuera de alcance:** shaders y partículas de Red Death (SPEC-014).

## 2. Contratos
- **D1:** cada subsistema se cierra por separado (una etapa cada uno) con test sintético derivado del C#; la comparación con capturas es adicional y local.
- **D2:** Faithful bit a bit: si un subsistema cambia el fingerprint dorado, se regenera en esa etapa y se anota.

### Decisiones (resueltas)
1. **Una sola spec** con seis etapas; si una se atasca, se saca a su propia spec (regla de `AGENTS.md`).
2. **Sin capturas:** el cierre se apoya en test sintético + auditoría del C# (`AGENTS.md`).
3. **Orden:** `CorpseUpdate`, *underfed birth*, `Mutate(n)`, reciclado de trozos, colisionador vs centro, herramientas.
4. **Subsistemas ya idénticos al C#** (según la auditoría de la etapa 1) no cambian código: se fija su comportamiento con el test sintético y se anota en el Registro.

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
| 1 | Auditoría de los seis subsistemas frente a `Here/`; lista de diferencias reales | `0019135` |
| 2 | `CorpseUpdate` de víctimas de mordisco (test 1) | `e9b60e5` |
| 3 | *Underfed birth* y `Mutate(n)` (tests 2-3) | `c380cd3` |
| 4 | Reciclado de trozos por zonas (test 4) | `8254f89` |
| 5 | Colisionador frente a centro (test 5) | `b607ff0` |
| 6 | Torres, colour killers, Red Death (test 6) | `00d008a` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
### Etapa 1 - Auditoría frente a `Here/` (diferencias reales)
1. **CorpseUpdate de víctimas de mordisco.** C# `Die` es síncrona dentro de `Hurting` (`BibiteBody.cs:736-764`: dead, huevos de muerte, Energy=0, Health=Max). Rust difiere la muerte (`resolve_bite` → `kill()` encola, `die()` en `resolve_death`): un 2º mordisco del mismo tick golpea a la víctima aún viva, repite `bibite_kills` y los huevos de muerte salen un tick tarde.
2. **Underfed.** Fórmulas idénticas (`BibiteBody.StartBody` frente a `store.rs`/`BodyState::birth`); la rama es inalcanzable en ambos (guarda de energía en `Hatch`). Solo se fija con test de fórmula.
3. **`Mutate(n)` del spawner de huevos.** C# (`WorldObjectsSpawner.cs:147-174`) hace antes la tirada de easter egg; Rust (`world/spawner.rs`) la omite. Colateral: `spawn_bibite_from_template` en NormalMutations usa `genome.child` (tira herencia de flags y sube generación); C# hace `Mutate(null)`.
4. **Trozos arrancados.** C# `RipChunkOff` no registra el trozo en `zonePellets` (no cuenta en biomasa) pero `RecyclePellets` sí lo recorre (hijo del holder). Rust nunca lo recicla.
5. **Colisionador frente a centro.** Pherosense ya idéntico (test existente). ColorKiller: `collect_color_kills` re-filtra por distancia al centro y anula el filtro por colisionador de `step_color_killers`.
6. **Torres/Red Death.** (a) C# saca del diccionario a la bibite muerta tras el `Hurting` (un cadáver recibe un golpe como máximo); Rust sigue acumulando daño. (b) `safe_radius` no iguala los bits f32 de `RedDeathBloomManager.cs:123-125`. (c) El taper de RadTower usa `Mathf.Pow` (f64) en C#.

### Hashes de etapa
| Etapa | Hash |
|---|---|
| 1 | `0019135` |
| 2 | `e9b60e5` |
| 3 | `c380cd3` |
| 4 | `8254f89` |
| 5 | `b607ff0` |
| 6 | `00d008a` |

### Cambios y divergencias aceptadas
- **Etapa 2:** `resolve_bite` llama a `die_now` si hay cadáveres (con cadáveres off se mantiene la muerte en cola por `death_hurts`). El orden exacto de `FixedUpdate` de Unity entre atacante y víctima no es reproducible y los huevos de muerte de la víctima salen en su siguiente turno: divergencia aceptada (CORE-P1-3). Un presa mordida y tragada en el mismo paso se destruye igual.
- **Etapa 3:** `Genome::mutate_with_roll` (easter egg + `n` fijo o Poisson). La rama *underfed* es idéntica a `StartBody` (el coste de la talla sin `D2SizeAtBirth` puede dejar salud negativa) e inalcanzable por la guarda de energía de `Hatch`: solo test de fórmula.
- **Etapa 4:** `PelletStore::take_ripped_chunks` (cola que `fixed_update` vacía tras `step_body`) y `ZoneData::adopt_chunk`; el checkpoint codifica el trozo con el bit alto de la generación (los checkpoints previos siguen leyéndose).
- **Etapa 5:** sin filtro por centro en `collect_color_kills`. Sin cambio y anotado: cadáveres excluidos de ColorKiller/RadTower y un candidato por bibite (no verificado `GetBodyColor` de un cadáver).
- **Etapa 6:** acumulador `NaN` como entrada retirada de Red Death; comentario y cita corregidos en `PARITY_AUDIT_SOURCE.md`. Pellets `held` siguen saltándose (no verificado).
- Ningún fingerprint dorado cambió. `scripts\check.ps1` exit 0.
