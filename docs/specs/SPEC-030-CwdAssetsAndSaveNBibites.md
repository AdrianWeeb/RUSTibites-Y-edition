# SPEC-030 — CwdAssetsAndSaveNBibites

- **Estado:** cerrada
- **Rama:** `fix/spec-030-cwd-assets-and-save-nbibites`
- **Ítem:** — (reporte del usuario: lanzamiento directo del binario y conteo `nBibites` en savefiles)

## 1. Objetivo y alcance
Corregir dos fallos independientes reportados al abrir `target/release/rustibites-view.exe` y revisar autosaves recientes:

1. **Conteo `nBibites` en `scene.bb8scene` al guardar (`bibites-io`):**
   - En *The Bibites* vanilla, al morir un bibite (`Here/BibitesAssembly/SimulationScripts/BibiteScripts/BibiteBody.cs`, `Die()`), se invoca `BibiteTracker.instance.BibiteDeath(this)`, que lo retira de `BibiteTracker.instance.bibites` (`Here/BibitesAssembly/ManagementScripts/BibiteTracker.cs:197`) aunque su cadáver (`body.dead == true`) permanezca en la escena. Al guardar (`Here/BibitesAssembly/ManagementScripts/SaveSystem.cs:253`), se escribe:
     `sceneSaveObject["nBibites"] = BibiteTracker.instance.bibites.Count + BibiteTracker.instance.eggs.Count;`
     es decir, solo bibites vivos + huevos.
   - En RUSTibites (`crates/bibites-io/src/world.rs:960-963`), `scene_to_json` escribía `(contents.bibites.len() + contents.eggs.len())`, inflando `nBibites` con todos los cadáveres presentes en el mundo (p. ej. 133 vivos + 297 cadáveres + 5 huevos = 435 en lugar de 138).
2. **Resolución de rutas de `assets/game/` independiente del directorio de trabajo (`bibites-view`):**
   - Al ejecutar `target/release/rustibites-view.exe` con CWD fuera de la raíz del repositorio (p. ej. doble clic en `target/release/`), `UiAssets::discover()` y `RuntimeUi::discover()` tenían fallback, pero `window.rs` (`NATIVE_ATLAS`, fondo nativo del menú), `headless.rs` (`load_native_sprite_manifest`), `render/assets.rs`, `render/internals.rs`, `ui/kerning.rs`, `ui/menu_video.rs`, `ui/text_sdf.rs` y `ui/ui_runtime/compose.rs` usaban rutas relativas directas `"assets/game/..."`.
   - Eso provocaba que al abrir el `.exe` directamente cayera al atlas legacy (`tools/ui/ui_runtime_atlas.json.gz`, sin reflow nativo para `UIScale != 1.0`) y omitiera `sprite_manifest.json` (dejando botones sin icono, como Delete/Close/Folder) y los sprites del mundo.

**Fuera de alcance:** reescribir savefiles ya existentes en disco; cambios en la simulación física o en el algoritmo de `ui_layout::relayout`.

## 2. Contratos
- **D1 (`bibites-io`):** `scene_to_json` cuenta `contents.bibites.iter().filter(|b| !b.body.dead).count() + contents.eggs.len()`. Todos los bibites (vivos y cadáveres) siguen serializándose en `bibites/bibite_*.bb8`, igual que `SaveSystem.cs:213-222` en vanilla.
- **D2 (`bibites-view`):** Un helper `resolve_game_path(relative: &str) -> PathBuf` (o `resolve_from_root`) busca la ruta relativa en orden: (1) tal cual respecto al CWD, (2) ancestros de `std::env::current_exe()` (hasta 4 niveles, cubriendo `target/release/<exe>`), (3) `Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")`. Cuando ya se dispone de `atlas.root` (`UiAssets`), las cargas relativas al atlas resuelven primero contra `atlas.root` y luego con el mismo orden de búsqueda.
- **D3:** No se modifica ningún comportamiento determinista en modo Faithful ni el layout cuando CWD ya es la raíz del repositorio.

## 3. Pruebas
- **Etapa 1 (sintético en `bibites-io`):** construir un `WorldContents` con 3 bibites vivos (`dead = false`), 4 cadáveres (`dead = true`) y 2 huevos; guardarlo con `save_world_contents` en un `.zip` temporal y verificar que:
  - `scene.bb8scene["nBibites"] == 5` (3 vivos + 2 huevos, excluyendo los 4 cadáveres),
  - el `.zip` contiene los 7 archivos `bibites/*.bb8` y los 2 `eggs/*.bb8`,
  - `read_save_card` reporta `n_bibites == Some(5)`.
- **Etapa 2 (sintético en `bibites-view`):**
  - Test de `resolve_game_path_in` / `load_native_sprite_manifest_from` usando un directorio temporal simulando un CWD ajeno a la raíz y un `root` con `sprite_manifest.json` y un PNG de prueba: verifica que resuelve los archivos sin depender del CWD del proceso.
  - Verificar que `NATIVE_ATLAS` y el fondo nativo se resuelven cuando `atlas.root` apunta a la raíz del repo aunque el CWD sea otro.

## 4. Etapas
| Etapa | Descripción | Commit |
|---|---|---|
| 1 | Excluir cadáveres (`body.dead`) del conteo `nBibites` en `scene_to_json` + test sintético | `f63807f` |
| 2 | Resolver rutas de `assets/game/` en `bibites-view` sin depender del CWD + tests sintéticos | `d0f151a` |

## 5. Criterio de cierre
- [x] Tests sintéticos de la sección 3 en verde
- [x] `scripts\check.ps1` exit 0
- [x] Invariantes de `AGENTS.md` auditadas
- [x] `docs/PARITY_REMAINING.md` (si aplica) y `docs/CHANGELOG.md` actualizados
- [x] Estado `cerrada` y foco rotado en `docs/specs/README.md`

## 6. Registro
- Etapa 1 (`f63807f`): `crates/bibites-io/src/world.rs` (`scene_to_json`) filtra `!bibite.dead` al calcular `nBibites` (paridad con `SaveSystem.cs:253` + `BibiteBody.cs:773` + `BibiteTracker.cs:197`). Test sintético `save_world_contents_excludes_corpses_from_scene_n_bibites` en `crates/bibites-io/tests/synthetic_ci.rs`.
- Etapa 2 (`d0f151a`): `ui::resolve_repo_path` y `UiAssets::resolve_in_roots` en `crates/bibites-view/src/ui/mod.rs`, búsqueda por ancestros de `current_exe()` en `UiAssets::candidates` y `GameAssets::default_candidates`, y resolución vía `atlas.resolve` / `ui.resolve` / `resolve_repo_path` en `host/window.rs`, `host/headless.rs`, `render/internals.rs` y `ui/menu_video.rs`. Tests sintéticos `resolve_in_roots_finds_assets_outside_cwd` y `load_native_sprite_manifest_resolves_against_ui_root`.
- Gate `scripts\check.ps1`: exit 0 (`fmt`, `clippy -D warnings`, todos los tests y doctests en verde).
- Auditoría de invariantes: sin archivos planos nuevos en `src/`, simulación Faithful intacta.
