# SPEC-019 — BrainDiagramSynapseCheck

- **Estado:** cerrada
- **Rama:** `fix/spec-019-brain-synapse`
- **Ítem:** — (reporte de tester, captura 3: diagrama de cerebro "is this a bug?")

## 1. Objetivo y alcance
Decidir si la sinapsis dibujada entre Sine y el nodo de la derecha (en el diagrama del panel de especies) es un error de dibujo o un dato real del cerebro, y corregir solo si es un error.

El dibujo (`panels/species_panel/brain.rs:723-741`) une `node_in` y `node_out` por la posición de cada nodo. Los tests de brain pasan (106). Hipótesis a comprobar:
- **H1:** la sinapsis existe y está desactivada (`enabled = false`). El código la dibuja con otro tono (`synapse_colour`), pero no con trazo discontinuo: confirmar cómo se ve en `Here/` y si la vanilla usa un trazo distinto.
- **H2:** la sinapsis apunta a un nodo oculto o retirado y el diagrama la une al nodo equivocado por índice (`diagram.position(index)`).
- **H3:** la línea es real y activa: no es un bug y se responde al reporte.

**Fuera de alcance:** el shader de sinapsis y el halo de diferencias (ya en SPEC-014).

## 2. Contratos
- `diagram.position(index)` devuelve la posición del nodo con ese índice de `BrainGraphView`. Invariante: el índice de sinapsis y el de nodo usan la misma numeración.
- **D1:** la decisión H1/H2/H3 se toma con el cerebro concreto del reporte, no con uno sintético.

## 3. Pruebas
- Paso 0: obtener el cerebro del reporte (especie "Lunaloutrae rodgerius") y listar sus sinapsis con `enabled`, `node_in`, `node_out` y el tipo de cada nodo. Requiere el save de la captura (ya descargado en el scratchpad, ver SPEC-020).
- Si H2: test sintético con un nodo oculto retirado y una sinapsis que lo referencia; comprobar que no se dibuja.
- Si H1: test de `synapse_colour` y del trazo para `enabled = false` (el diagrama debe mostrar la diferencia de forma visible).

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 0 | Listar sinapsis del cerebro del reporte y clasificar H1/H2/H3 | — |
| 1 | Corregir según el resultado (solo H2 requiere código de dibujo) | — |

## 5. Criterio de cierre
- [x] Clasificación H1/H2/H3 documentada con datos
- [x] Tests de la sección 3 en verde (si hay código)
- [x] `scripts\check.ps1` exit 0
- [x] `docs/CHANGELOG.md` actualizado
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
**Etapa 0 (cerrada).** Save del reporte: `4 ISLANDS.zip`, especie "Lunaloutrae rodgerius" (`speciesID` 3837, 249 individuos).
- 0 sinapsis con nodo colgante y 0 cerebros donde `Index` ≠ posición: H2 descartada con datos reales.
- 945 sinapsis desactivadas en la especie; 72 de ellas tocan un nodo Sine, de forma recurrente (p. ej. `Hidden7` Sine → `Hidden9` Linear, peso 1,13, en `bibite_531`, `_604`, `_683`…; `Hidden6` Sine → `Hidden1`/`Hidden12`). Es la línea de la captura: **H1**, sinapsis desactivada (gen real, no error de dibujo).
- Paridad del dibujo: `UISynaps.GetColorGradiant` (`Here/`) pinta la desactivada blanca con alfa `disabledAlpha = 0.25` y sin trazo discontinuo; `synapse_colour` da `[255,255,255,64]` (0,25 × 255 = 63,75). Coincide.
- Sin código de dibujo que corregir (etapa 1 no aplica). Sin tests nuevos. Sin identificar el individuo exacto de la captura: la conclusión vale para toda la especie.
