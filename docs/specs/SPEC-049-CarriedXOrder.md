# SPEC-049 — CarriedXOrder

- **Estado:** en curso
- **Rama:** `perf/spec-049-carried-x-order`
- **Ítem:** — (petición del usuario: punto 4 tras `SPEC-048`, búsqueda de pares de la física)

## 1. Objetivo y alcance

Bajar el coste de `x-order` (el orden de los cuerpos por el inicio de su caja en x) y del barrido que lo usa (`broadphase`), sin cambiar los
pares candidatos ni un bit del resultado.

Auditoría (2026-12-17, `crates/bibites-core/src/physics/broadphase.rs`, `sweep_broadphase`):

- **En serie** (`order_workers <= 1`) el orden del tick anterior ya se reutiliza y se repara con inserción (casi O(n)), pero solo si el
  conjunto de cuerpos es el mismo (`same_bodies`: misma longitud y mismos `valid`). Si entra o sale un cuerpo (un pellet que despierta o se
  duerme, un nacimiento, una muerte, un huevo) o la reparación agota su presupuesto (`8·n + 1024` intercambios), ordena desde cero.
- **En el pool** (`order_workers > 1`) siempre ordena desde cero (claves enteras `total_order_key` + `par_sort_unstable`). El comentario del
  código dice por qué: con la capa de pellets dormidos el número de cuerpos cambia cada tick y la reparación se rendía de todos modos.
- No hay contador de cuántos ticks reparan, cuántos se rinden ni por qué: hoy no se sabe cuánto rinde la reparación.

Mediciones del mismo día, máquina sin carga, binario `release` de `fix/spec-047-follow-tps-saver-refresh`, 300 ticks:

| Mundo | Hilos | ms/tick | `x-order` | `broadphase` | `x-order` + `broadphase` sobre el tick |
|---|---|---|---|---|---|
| Drifting Murfus (1890 bibites) | 1 | 4,26 | 0,137 | 0,149 | 6,7 % |
| Drifting Murfus | 16 | 4,55 | 0,194 | 0,196 | 8,6 % |
| sintético `rich` 2000 + 10000 pellets | 1 | 7,33 | 0,324 | 0,624 | 12,9 % |
| sintético `rich` 2000 + 10000 pellets | 16 | 5,85 | **0,613** | 0,094 | 12,1 % |

En el sintético, ordenar desde cero en el pool (0,61 ms) cuesta casi el doble que la vía en serie con reparación (0,32 ms), aunque la vía
en serie también se rinde parte de los ticks. Techo de la ganancia: el 7–13 % del tick que suman las dos etapas; objetivo realista, la
mitad de `x-order`.

**Fuera de alcance:** el grid (`grid_broadphase`, `GRID_MIN_BODIES`, `grid_bodies`), los topes de pares de mundos densos
(`DENSE_PAIR_CAP_*`), `pair-sort` y la narrowphase.

## 2. Contratos

- **D1 (paridad):** el orden es total (inicio de la caja por `total_cmp`, empates por índice de cuerpo), así que se obtiene el mismo
  resultado se llegue como se llegue. Los pares candidatos y el `state_fingerprint` son idénticos antes/después, en serie y en el pool.
- **D2 (umbral, regla de `SPEC-023`):** un cambio se queda con al menos un 10 % de ganancia medida en `x-order` (o `x-order` +
  `broadphase`) y no más de un 3 % de pérdida en el total de cualquier mundo de referencia.
- **D3 (contadores):** `bench` cuenta por tick si el orden se reparó, se ordenó desde cero porque cambió el conjunto de cuerpos, porque se
  agotó el presupuesto o porque iba por el pool, además de los intercambios de la reparación. Solo se leen tras cada tick (el
  `state_fingerprint` es el mismo con y sin ellos, como `--window`).
- **D4 (candidato principal):** un orden arrastrado que sobreviva a cambios del conjunto de cuerpos. Se guarda el orden por identidad
  estable del cuerpo (el `tag`, no el índice, que cambia cuando entran y salen cuerpos), se quitan los que salen y se intercalan ordenados
  los que entran antes de reparar. Esto vale para la vía en serie y la del pool (la reparación es en serie, pero O(n) frente a un
  ordenamiento desde cero en paralelo). La vía en paralelo desde cero queda como respaldo cuando la reparación se rinde.
- **D5 (candidato secundario):** si D3 muestra que el presupuesto se agota en ticks normales, ajustar el presupuesto o pasar a un
  ordenamiento casi lineal para entradas casi ordenadas; solo con D2.

## 3. Pruebas

- **Paridad (sintético):** test que compara, tick a tick en un mundo sintético con pellets que despiertan y se duermen, nacimientos y
  muertes, el orden y los pares del orden arrastrado con los de un ordenamiento desde cero; en serie y en el pool.
- **Casos límite (sintético):** cajas con el mismo inicio (empate por índice), cajas no finitas o inválidas, vaciado total, entrada masiva
  (más cuerpos nuevos que viejos), y el respaldo cuando se agota el presupuesto.
- **Contadores (sintético):** los contadores de D3 suman los ticks medidos.
- **Rendimiento (protocolo de `PROFILING.md`):** binario `perf` antes y después, 5 ejecuciones alternas, a 1 hilo y automático, mediana y
  rango de `x-order`, `broadphase` y ticks/s:

  ```powershell
  target\perf\rustibites.exe bench --bibites 2000 --pellets 10000 --preset rich --ticks 300 --repeat 1 --json
  ```

  ```powershell
  target\perf\rustibites.exe bench --bibites 5000 --pellets 10000 --ticks 200 --repeat 1 --json
  ```

  Verificación local opcional, sin commitear: Drifting Murfus con `--scenario`.

## 4. Etapas

| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Contadores de D3 en `bench` y su test; tabla de cuánto repara y se rinde hoy en los mundos de referencia | etapa 1 |
| 2 | Orden arrastrado por `tag` que sobrevive a altas y bajas (D4), en serie y en el pool, con sus tests de paridad; D5 si la etapa 1 lo pide | etapa 2 |
| 3 | Cierre: tabla antes/después, `PROFILING.md`, índice y changelog | — |

### Resultado de la etapa 1 (2026-12-19, contadores de D3, `--ticks` de §3, máquina sin carga)

| Mundo | Hilos | Reparado | Desde cero: cambió el conjunto | Desde cero: presupuesto | Desde cero: pool |
|---|---|---|---|---|---|
| `rich` 2000 + 10000 pellets | 1 | 0 % | 97 % | 3 % | 0 % |
| `rich` 2000 + 10000 pellets | auto (16) | 0 % | 81 % | 0 % | 19 % |
| 5000 + 10000 pellets | 1 | 0 % | 99 % | 1 % | 0 % |
| 5000 + 10000 pellets | auto (16) | 0 % | 100 % | 0 % | 0 % |

La reparación actual no rinde casi nunca: el conjunto de cuerpos cambia en casi todos los ticks (capa de pellets dormidos), así que el
orden se ordena desde cero. D5 (presupuesto) no hace falta: el presupuesto casi no se agota; el candidato es D4.

## 5. Criterio de cierre

- [ ] Tests sintéticos de la sección 3 en verde
- [ ] Pares y `state_fingerprint` idénticos antes/después en serie y en el pool (D1)
- [ ] Ganancia que cumple D2 (o cierre sin cambio, anotado)
- [ ] `scripts\check.ps1` exit 0
- [ ] Invariantes de `AGENTS.md` auditadas
- [ ] `docs/PROFILING.md` y `docs/CHANGELOG.md` actualizados
- [ ] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro

- 2026-12-17: borrador a partir de la auditoría y las mediciones de §1. Depende de `SPEC-048` solo por orden de trabajo (otra etapa de la
  física: no se implementan a la vez).
