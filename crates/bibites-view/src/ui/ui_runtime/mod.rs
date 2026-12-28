//! Runtime-UI loader: the game's exact UI hierarchy from the committed runtime
//! dump (`tools/ui/ui_runtime_atlas.json.gz`, schema
//! `rustibites.assets.ui_runtime_atlas.v1`).
//!
//! The game ships no script typetrees, so the asset-file UI dump alone cannot
//! place images/texts. `tools/ui/ui_runtime_atlas.json.gz` is a joined dump
//! captured from a hidden-window Default world: geometry + resolved
//! Image/TMP/CanvasScaler/layout fields. This module composes those
//! RectTransforms into a screen-space [`UiFrame`] draw list using the same
//! `UiDraw`/`UiAssets` chrome as the curated HUD, so both the headless
//! screenshots and the macroquad window render identical pixels.
//!
//! Design notes:
//! * the raw gzip is decompressed once into a plain-JSON cache under
//!   `target/ui_runtime_cache/`, keyed by the source file's (size, mtime);
//! * only `sessions.default_world` is parsed (the main-menu session is ignored);
//! * the rect composer body is swappable via [`RectSemantics`] because
//!   parity-dev is confirming local-vs-canvas semantics; the default `Local`
//!   path is the validated RectTransform math;
//! * no game assets are required to load/parse the data; unresolvable sprites
//!   are skipped, and the curated [`crate::hud`] remains the fallback when the
//!   data is absent or `--simple-hud` is used.

use std::collections::{BTreeMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use bibites_core::math::Vec2;
use serde::Deserialize;

use crate::app::App;
use crate::ui::{
    ControlCommand, ControlValue, FontRole, InspectorTab, OverlayKind, PanelKind, Rgba, ToolKind,
    UiAction, UiAssets, UiDraw, UiFrame, UiId,
};

/// Deserializes a boolean that may be `null` in the capture (treated as false).
fn null_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(false))
}

/// Deserializes a list that may be `null` in the capture (treated as empty).
fn null_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// Deserializes a number that may be `null` in the capture (treated as 0.0).
fn null_f32<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<f32>::deserialize(deserializer)?.unwrap_or(0.0))
}

/// Deserializes a RectTransform that may be `null` in the capture.
fn null_rect<'de, D>(deserializer: D) -> Result<RectTransform, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<RectTransform>::deserialize(deserializer)?.unwrap_or_default())
}

/// Deserializes a string that may be `null` in the capture (treated as empty).
fn null_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// Candidate locations of the joined runtime-UI dump (cwd first, then crate).
const DATA_FILE: &str = "ui_runtime_atlas.json.gz";
/// Reference resolution used by the capture (1920x1080, UIScaler scale 1.0).
const REFERENCE_WIDTH: f32 = 1920.0;
/// Reference height used by the capture.
const REFERENCE_HEIGHT: f32 = 1080.0;

/// How RectTransform anchors are composed into screen space.
///
/// `Local` is the validated math (anchored positions relative to the parent
/// rect, composed down the hierarchy). `Canvas` is the alternate candidate that
/// parity-dev was verifying (canvas-space offsets via `local_position`); it is
/// kept so the composer body can be swapped without touching the draw code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)] // Canvas semantics kept as a parity experiment body
pub enum RectSemantics {
    /// Anchored RectTransform math (default, validated against the runtime dump).
    #[default]
    Local,
    /// Canvas-local offsets (`local_position`), kept as a parity experiment.
    Canvas,
}

/// A composed screen-space rectangle in the 1920x1080 UI reference space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ComposedRect {
    /// Top-left position.
    pub pos: Vec2,
    /// Size.
    pub size: Vec2,
    /// Accumulated lossy scale (for nested scaling).
    pub scale: Vec2,
}

/// Stable id for one captured runtime control (`hash(session, path)`).
pub type ControlId = u64;

/// Control kinds we consider interactable in the runtime UI dump.
#[allow(dead_code)] // P0 registry consumed by the framework follow-up
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    /// Button or generic Selectable.
    Button,
    /// Toggle / checkbox.
    Toggle,
    /// Slider.
    Slider,
    /// Scrollbar.
    Scrollbar,
    /// Scroll view / scroll rect.
    ScrollRect,
    /// Dropdown selector (captured container; the atlas omits the Dropdown component).
    Dropdown,
}

/// Captured value metadata for a toggle/slider/dropdown control.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlValueMeta {
    /// Toggle state.
    pub is_on: Option<bool>,
    /// Current slider value.
    pub value: Option<f32>,
    /// Minimum slider value.
    pub min_value: Option<f32>,
    /// Maximum slider value.
    pub max_value: Option<f32>,
    /// Slider whole-number mode (implies step 1).
    pub whole_numbers: Option<bool>,
    /// Dropdown option labels.
    pub options: Vec<String>,
    /// Current dropdown selected index.
    pub selected_index: Option<u32>,
    /// Synthesized option row rects `[x,y,w,h]` below the dropdown control.
    /// The atlas does not expose the live popup rects, so these are derived from
    /// the captured dropdown rect at one row-height per option.
    pub option_rects: Vec<[f32; 4]>,
}

/// Captured hotkey text block (the Hotkeys page currently exposes one scroll
/// view containing all key lines, not per-row controls).
#[allow(dead_code)] // captured hotkey text is rendered by the settings panel follow-up
#[derive(Clone, Debug, PartialEq)]
pub struct HotkeyBlock {
    /// Captured node path (normally `UI/SettingsPanel/PagesPanels/Hotkeys/Scroll View`).
    pub path: String,
    /// Text lines from the block, in capture order.
    pub lines: Vec<String>,
}

/// One captured runtime control with its composed screen rect and current
/// mapping. Unmapped controls are exposed here so a future generic
/// `UiAction::ActivateControl(ControlId)` / panel state can bind them without
/// changing the dump.
#[allow(dead_code)] // P0 registry consumed by the framework follow-up
#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeControl {
    /// Stable hash of session + path.
    pub id: ControlId,
    /// Runtime session name (e.g. `default_world`).
    pub session: String,
    /// Full captured node path.
    pub path: String,
    /// Node/GameObject name.
    pub name: String,
    /// Visible label (active descendant TMP text), or the node name.
    pub label: String,
    /// Control kind.
    pub kind: ControlKind,
    /// Composed screen rect at the requested size: `[x, y, w, h]` logical px.
    pub rect: [f32; 4],
    /// Value metadata for toggles/sliders/dropdowns.
    pub value: Option<ControlValueMeta>,
    /// Existing `UiAction` mapping, when the behaviour is already clear.
    pub action: Option<UiAction>,
    /// Known menu binding (title menu rows are dispatched by `menu.rs`, not
    /// `UiAction`); exposed for view-dev's panel/action registry migration.
    pub binding: Option<&'static str>,
}

impl RuntimeControl {
    /// Dropdown option labels captured for this control (empty otherwise).
    #[must_use]
    pub fn option_labels(&self) -> &[String] {
        self.value
            .as_ref()
            .map_or(&[], |meta| meta.options.as_slice())
    }

    /// Propose selecting a dropdown option by index.
    #[allow(dead_code)] // Test/view-dev metadata helper; the live UI dispatches PickDropdownChoice.
    #[must_use]
    pub fn proposed_choice(&self, index: usize) -> Option<UiAction> {
        let options = &self.value.as_ref()?.options;
        if index >= options.len() {
            return None;
        }
        Some(UiAction::SetValue(ControlValue::Choice(index as u32)))
    }

    /// Propose the typed value change for a pointer press at `pointer`
    /// (logical pixels): toggles flip, sliders interpolate/clamp to their
    /// rect, dropdowns choose by vertical position. Returns `None` for
    /// non-value controls (buttons) or when captured metadata is missing.
    #[must_use]
    pub fn proposed_value(&self, pointer: Vec2) -> Option<UiAction> {
        let meta = self.value.as_ref()?;
        match self.kind {
            ControlKind::Toggle => meta
                .is_on
                .map(|on| UiAction::SetValue(ControlValue::Flag(!on))),
            ControlKind::Slider => {
                let (min, max) = (meta.min_value?, meta.max_value?);
                if max.partial_cmp(&min) != Some(std::cmp::Ordering::Greater) || self.rect[2] <= 0.0
                {
                    return None;
                }
                let ratio = ((pointer.x - self.rect[0]) / self.rect[2]).clamp(0.0, 1.0);
                let mut value = min + ratio * (max - min);
                if meta.whole_numbers == Some(true) {
                    value = value.round();
                }
                Some(UiAction::SetValue(ControlValue::Float(value)))
            }
            ControlKind::Dropdown => None,
            ControlKind::Scrollbar | ControlKind::ScrollRect | ControlKind::Button => None,
        }
    }
}

/// Parsed runtime UI data with the session and layout helpers needed by frames.
pub struct RuntimeUi {
    /// Composition semantics used when building frames.
    pub semantics: RectSemantics,
    /// Source path of the joined dump.
    pub source: PathBuf,
    /// Parsed `default_world` session (save-state HUD for the current dump).
    pub session: RuntimeSession,
    /// Optional selected-bibite session with the expanded Stats panel.
    pub inspector_session: Option<RuntimeSession>,
    /// Optional selected-bibite Genes tab session.
    pub genes_session: Option<RuntimeSession>,
    /// Optional selected-bibite Biology tab session.
    pub biology_session: Option<RuntimeSession>,
    /// Optional selected-bibite Brain tab session.
    pub brain_session: Option<RuntimeSession>,
    /// Optional title/main-menu session (exact game menu layout).
    pub menu_title: Option<RuntimeSession>,
    /// Optional settings-menu session.
    pub menu_settings: Option<RuntimeSession>,
    /// Functional-UI sessions not covered by the fixed fields above.
    pub extra_sessions: BTreeMap<String, RuntimeSession>,
    /// Sessions parsed on first use from `assets/game/ui_runtime_native/<name>.json.gz`.
    pub lazy_sessions: BTreeMap<String, (PathBuf, std::sync::OnceLock<Option<RuntimeSession>>)>,
    /// Title-menu sessions with the menu-only pruning applied (built once per session).
    filtered_menu: std::sync::Mutex<BTreeMap<String, std::sync::Arc<RuntimeSession>>>,
    /// Last dynamic-panel frame, reused while nothing it shows has changed.
    dyn_cache: std::sync::Mutex<Option<(u64, UiFrame)>>,
    /// Measured HUD ruler value (`ui_save_capture.json` -> `ruler.value`), if any.
    pub ruler_value: Option<f32>,
    /// True when loaded from a native 1920 recapture (all sessions are named).
    pub native: bool,
}

/// One runtime session (`default_world`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct RuntimeSession {
    #[serde(default)]
    /// Captured screen size (reference resolution).
    pub screen: ScreenSize,
    /// Canvas hierarchies (one per captured UI canvas).
    #[serde(default, deserialize_with = "null_vec")]
    pub canvases: Vec<Node>,
    /// Paths of the core HUD/panel nodes the game considers always relevant.
    #[serde(default, deserialize_with = "null_vec")]
    pub core_panel_paths: Vec<String>,
    #[serde(default)]
    /// Number of nodes covered by `core_panel_paths` (from the capture).
    pub core_panel_count: usize,
    #[serde(default)]
    /// Total node count in the session (from the capture).
    pub node_count: usize,
}

/// Captured screen dimensions for a session.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct ScreenSize {
    #[serde(default = "default_reference_width", deserialize_with = "null_f32")]
    /// Width in pixels.
    pub width: f32,
    #[serde(default = "default_reference_height", deserialize_with = "null_f32")]
    /// Height in pixels.
    pub height: f32,
}

impl Default for ScreenSize {
    fn default() -> Self {
        Self {
            width: default_reference_width(),
            height: default_reference_height(),
        }
    }
}

fn default_reference_width() -> f32 {
    REFERENCE_WIDTH
}

fn default_reference_height() -> f32 {
    REFERENCE_HEIGHT
}

/// One UI node: geometry + resolved components + children.
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)] // full captured schema; not every field is consumed by the frame builder
pub struct Node {
    #[serde(default)]
    /// GameObject name.
    pub name: String,
    #[serde(default)]
    /// Full hierarchy path.
    pub path: String,
    #[serde(default, deserialize_with = "null_bool")]
    /// Self active flag.
    pub active: bool,
    #[serde(default, deserialize_with = "null_bool")]
    /// Active in the hierarchy (self + all parents).
    pub active_in_hierarchy: bool,
    #[serde(default)]
    /// Sibling order within the parent.
    pub sibling_index: i32,
    #[serde(default, deserialize_with = "null_rect")]
    /// RectTransform geometry.
    pub rect: RectTransform,
    #[serde(default)]
    /// Native v2 final composed screen bbox `[x0, y0, x1, y1]` (1920 reference).
    pub native_rect: Option<[f32; 4]>,
    /// Image/RawImage components.
    #[serde(default, deserialize_with = "null_vec")]
    pub images: Vec<ImageComponent>,
    /// TMP/Text components.
    #[serde(default, deserialize_with = "null_vec")]
    pub texts: Vec<TextComponent>,
    /// CanvasScaler blocks (canvas roots).
    #[serde(default, deserialize_with = "null_vec")]
    pub canvas_scalers: Vec<CanvasScaler>,
    /// Layout groups / layout elements.
    #[serde(default, deserialize_with = "null_vec")]
    pub layouts: Vec<LayoutComponent>,
    /// Layout groups, element, fitters as captured (`ui_layout`: the screens in a window that is not the capture's).
    #[serde(skip)]
    pub layout: crate::ui_layout::LayoutInfo,
    /// Button/Canvas/Selectable components.
    #[serde(default, deserialize_with = "null_vec")]
    pub controls: Vec<ControlComponent>,
    /// Child nodes (sibling order).
    #[serde(default, deserialize_with = "null_vec")]
    pub children: Vec<Node>,
}

/// RectTransform serialized values (local to the parent).
#[derive(Clone, Copy, Debug, Deserialize)]
#[allow(dead_code)]
pub struct RectTransform {
    #[serde(default)]
    /// Anchor min.
    pub anchor_min: Fraction,
    #[serde(default)]
    /// Anchor max.
    pub anchor_max: Fraction,
    #[serde(default)]
    /// Anchored position relative to the anchor reference point.
    pub anchored_position: Point,
    #[serde(default)]
    /// Size delta.
    pub size_delta: Point,
    #[serde(default = "default_pivot")]
    /// Pivot in 0..1 rect space.
    pub pivot: Fraction,
    #[serde(default)]
    /// Local position (used by the alternate `Canvas` semantics).
    pub local_position: Point3,
    #[serde(default)]
    /// Local rotation (quaternion).
    pub local_rotation: Quaternion,
    #[serde(default = "default_scale")]
    /// Local scale.
    pub local_scale: Point,
}

impl Default for RectTransform {
    fn default() -> Self {
        Self {
            anchor_min: Fraction::default(),
            anchor_max: Fraction::default(),
            anchored_position: Point::default(),
            size_delta: Point::default(),
            pivot: default_pivot(),
            local_position: Point3::default(),
            local_rotation: Quaternion::default(),
            local_scale: default_scale(),
        }
    }
}

fn default_pivot() -> Fraction {
    Fraction { x: 0.5, y: 0.5 }
}

fn default_scale() -> Point {
    Point { x: 1.0, y: 1.0 }
}

/// A 2D fraction (anchors/pivot).
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Fraction {
    /// X.
    #[serde(default, deserialize_with = "null_f32")]
    pub x: f32,
    /// Y.
    #[serde(default, deserialize_with = "null_f32")]
    pub y: f32,
}

/// A 2D point/size.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Point {
    /// X.
    #[serde(default, deserialize_with = "null_f32")]
    pub x: f32,
    /// Y.
    #[serde(default, deserialize_with = "null_f32")]
    pub y: f32,
}

/// A 3D local position.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct Point3 {
    /// X.
    #[serde(default, deserialize_with = "null_f32")]
    pub x: f32,
    /// Y.
    #[serde(default, deserialize_with = "null_f32")]
    pub y: f32,
    /// Z.
    #[serde(default, deserialize_with = "null_f32")]
    pub z: f32,
}

/// A quaternion (rotation is best-effort for UI chrome; most nodes are identity).
#[derive(Clone, Copy, Debug, Deserialize)]
#[allow(dead_code)]
pub struct Quaternion {
    /// X.
    #[serde(default, deserialize_with = "null_f32")]
    pub x: f32,
    /// Y.
    #[serde(default, deserialize_with = "null_f32")]
    pub y: f32,
    /// Z.
    #[serde(default, deserialize_with = "null_f32")]
    pub z: f32,
    /// W.
    #[serde(default, deserialize_with = "null_f32")]
    pub w: f32,
}

impl Default for Quaternion {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            w: 1.0,
        }
    }
}

/// A resolved Image/RawImage component.
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct ImageComponent {
    #[serde(default, deserialize_with = "null_string")]
    /// Component type (`UnityEngine.UI.Image`, `RawImage`, …).
    pub r#type: String,
    #[serde(default)]
    /// Resolved sprite reference.
    pub sprite: Option<SpriteRef>,
    #[serde(default)]
    /// Runtime color.
    pub color: Option<Color>,
    #[serde(default, deserialize_with = "null_string")]
    /// `Simple` / `Sliced` / `Tiled` / `Filled`.
    pub image_type: String,
    #[serde(default, deserialize_with = "null_string")]
    /// Fill method for `Filled` images.
    pub fill_method: String,
    /// Fill amount (volatile; ignored for layout).
    #[serde(default, deserialize_with = "null_f32")]
    pub fill_amount: f32,
    #[serde(default, deserialize_with = "null_bool")]
    /// Preserve-aspect flag.
    pub preserve_aspect: bool,
    #[serde(default)]
    /// Runtime sprite border (left, bottom, right, top).
    pub runtime_sprite_border: Option<Border>,
    #[serde(default)]
    /// Sprite border as captured in the manifest array order.
    pub border: Option<Vec<f32>>,
    #[serde(default)]
    /// `Sprite.pixelsPerUnit` (the canvas reference is 100).
    pub sprite_ppu: Option<f32>,
    /// The component was disabled in the capture (`Behaviour.enabled == false`): it draws nothing.
    #[serde(default)]
    pub disabled: bool,
}

/// A resolved sprite reference (joined from the manifest/atlas).
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct SpriteRef {
    #[serde(default, deserialize_with = "null_string")]
    /// Sprite asset name.
    pub name: String,
    #[serde(default)]
    /// Logical UI atlas id (`ui/button/button`).
    pub logical: Option<String>,
    #[serde(default)]
    /// Source asset file.
    pub file: Option<String>,
    #[serde(default, deserialize_with = "null_string")]
    /// `sprite` / `texture` / `material` / `missing`.
    pub kind: String,
    #[serde(default)]
    /// 9-slice border from the atlas (`[left, bottom, right, top]`).
    pub border: Option<Vec<f32>>,
    #[serde(default)]
    /// Default tint from the atlas.
    pub default_tint: Option<[u8; 4]>,
    #[serde(default)]
    /// Joined manifest entry (actual PNG path; beats the aliased logical id).
    pub manifest: Option<SpriteManifest>,
}

/// The manifest entry joined into a runtime sprite (authoritative PNG path).
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct SpriteManifest {
    #[serde(default, deserialize_with = "null_string")]
    /// Manifest-relative PNG path.
    pub file: String,
}

/// A border serialized as `{x,y,z,w}` (Unity left/bottom/right/top order).
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Border {
    /// Left.
    #[serde(default, deserialize_with = "null_f32")]
    pub x: f32,
    /// Bottom.
    #[serde(default, deserialize_with = "null_f32")]
    pub y: f32,
    /// Right.
    #[serde(default, deserialize_with = "null_f32")]
    pub z: f32,
    /// Top.
    #[serde(default, deserialize_with = "null_f32")]
    pub w: f32,
}

/// A resolved TMP/Text component.
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct TextComponent {
    #[serde(default, deserialize_with = "null_string")]
    /// Component type.
    pub r#type: String,
    #[serde(default)]
    /// Captured text (volatile; live values replace known nodes).
    pub text: String,
    #[serde(default)]
    /// Resolved font reference.
    pub font: Option<FontRef>,
    /// Font size in reference pixels.
    #[serde(default, deserialize_with = "null_f32")]
    pub font_size: f32,
    #[serde(default, deserialize_with = "null_string")]
    /// Alignment (`Left`/`Center`/`Right`/…).
    pub alignment: String,
    #[serde(default)]
    /// Text color.
    pub color: Option<Color>,
    #[serde(default, deserialize_with = "null_bool")]
    /// Word wrap flag.
    pub word_wrap: bool,
    #[serde(default, deserialize_with = "null_string")]
    /// Font style (`Bold`/`Italic`/…).
    pub font_style: String,
    #[serde(default, deserialize_with = "null_string")]
    /// TMP text style (`Normal`/`SmallCaps`/`Bold`/…).
    pub text_style: String,
    #[serde(default, deserialize_with = "null_bool")]
    /// Rich text flag.
    pub rich_text: bool,
    #[serde(default, deserialize_with = "null_f32")]
    /// TMP character spacing (font units; 0 in captured sessions).
    pub character_spacing: f32,
    #[serde(default, deserialize_with = "null_f32")]
    /// TMP line spacing (font units; 0 in captured sessions).
    pub line_spacing: f32,
    #[serde(default)]
    /// TMP margins `x` = left, `y` = top, `z` = right, `w` = bottom (reference px).
    pub margin: Option<Border>,
}

/// A resolved font reference.
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct FontRef {
    #[serde(default, deserialize_with = "null_string")]
    /// TMP font asset name.
    pub name: String,
    #[serde(default)]
    /// Atlas font role (body/bold/mono) when joined.
    pub role: Option<String>,
    #[serde(default)]
    /// Logical font id.
    pub logical: Option<String>,
    #[serde(default, deserialize_with = "null_bool")]
    /// Missing flag (font asset not in the atlas).
    pub missing: bool,
}

/// An RGBA color with float channels.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Color {
    /// Red 0..1.
    #[serde(default, deserialize_with = "null_f32")]
    pub r: f32,
    /// Green 0..1.
    #[serde(default, deserialize_with = "null_f32")]
    pub g: f32,
    /// Blue 0..1.
    #[serde(default, deserialize_with = "null_f32")]
    pub b: f32,
    #[serde(default = "default_alpha", deserialize_with = "null_f32")]
    pub a: f32,
}

fn default_alpha() -> f32 {
    1.0
}

/// A CanvasScaler block.
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct CanvasScaler {
    #[serde(default, deserialize_with = "null_string")]
    /// `ConstantPixelSize` / `ScaleWithScreenSize` / `ConstantPhysicalSize`.
    pub ui_scale_mode: String,
    #[serde(default)]
    /// Reference resolution.
    pub reference_resolution: Point,
    #[serde(default, deserialize_with = "null_string")]
    /// Screen match mode.
    pub screen_match_mode: String,
    /// Match width/height (0 = width).
    #[serde(default, deserialize_with = "null_f32")]
    pub match_width_or_height: f32,
    /// Runtime scale factor (volatile).
    #[serde(default, deserialize_with = "null_f32")]
    pub scale_factor: f32,
}

/// A layout group / layout element component (kept for the panel model).
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct LayoutComponent {
    #[serde(default, deserialize_with = "null_string")]
    /// Component class name.
    pub r#type: String,
    #[serde(default, deserialize_with = "null_bool")]
    /// Enabled flag.
    pub enabled: bool,
}

/// A control component (Button/Canvas/Selectable/…).
#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct ControlComponent {
    #[serde(default, deserialize_with = "null_string")]
    /// Component class name.
    pub r#type: String,
    #[serde(default, deserialize_with = "null_bool")]
    /// Enabled flag.
    pub enabled: bool,
    #[serde(default, deserialize_with = "null_bool")]
    /// Interactable flag (buttons).
    pub interactable: bool,
    #[serde(default)]
    /// Render mode (Canvas).
    pub render_mode: Option<String>,
    /// Toggle state (`UnityEngine.UI.Toggle.is_on`).
    pub is_on: Option<bool>,
    /// Slider current value.
    pub value: Option<f32>,
    /// Slider minimum value.
    pub min_value: Option<f32>,
    /// Slider maximum value.
    pub max_value: Option<f32>,
    /// Slider whole-number mode.
    pub whole_numbers: Option<bool>,
}

/// One core panel identified from `core_panel_paths`.
#[derive(Clone, Debug, PartialEq)]
pub struct CorePanel {
    /// Human name (e.g. `HUD/Controls/TopCenter`, `Right Panels/QuickStatsHolder`).
    pub name: String,
    /// Common path prefix.
    pub path: String,
    /// Number of core paths in this panel.
    pub paths: usize,
    /// Whether any node in the panel is active in the captured hierarchy.
    pub active: bool,
}

/// Loader/coverage statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub struct RuntimeStats {
    /// Total nodes in the session.
    pub nodes: usize,
    /// Nodes active in the captured hierarchy.
    pub active_nodes: usize,
    /// Image components on active nodes.
    pub active_images: usize,
    /// Text components on active nodes.
    pub active_texts: usize,
    /// Draws emitted by the last frame build.
    pub emitted: usize,
}

/// Session wrapper used during deserialization.
#[derive(Deserialize)]
struct AtlasFile {
    #[serde(default)]
    sessions: Sessions,
}

#[derive(Default, Deserialize)]
struct Sessions {
    #[serde(default)]
    default_world: Option<RuntimeSession>,
    #[serde(default)]
    default_world_inspector: Option<RuntimeSession>,
    #[serde(default)]
    default_world_genes: Option<RuntimeSession>,
    #[serde(default)]
    default_world_biology: Option<RuntimeSession>,
    #[serde(default)]
    default_world_brain: Option<RuntimeSession>,
    #[serde(default)]
    main_menu_title: Option<RuntimeSession>,
    #[serde(default)]
    main_menu_settings: Option<RuntimeSession>,
    /// All other captured sessions (functional UI/menu/in-world panels).
    #[serde(flatten)]
    extra: BTreeMap<String, RuntimeSession>,
}

impl RuntimeUi {
    /// Candidate paths for the joined runtime dump.
    #[must_use]
    pub fn candidates() -> Vec<PathBuf> {
        vec![
            PathBuf::from("tools/ui").join(DATA_FILE),
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("tools/ui")
                .join(DATA_FILE),
        ]
    }

    /// Finds and loads the runtime dump, returning `Ok(None)` when it is absent.
    pub fn discover() -> Result<Option<Self>, String> {
        for candidate in Self::candidates() {
            if candidate.is_file() {
                return Self::load(&candidate).map(Some);
            }
        }
        Ok(None)
    }

    /// Loads a joined runtime dump (decompressing gzip, with a `target/` cache).
    pub fn load(path: &Path) -> Result<Self, String> {
        let json = read_cached_json(path)?;
        let mut parsed: AtlasFile = serde_json::from_str(&json)
            .map_err(|error| format!("invalid runtime UI JSON: {error}"))?;
        let mut session = parsed
            .sessions
            .default_world
            .take()
            .ok_or_else(|| "runtime UI dump has no `default_world` session".to_owned())?;
        let inspector_session = parsed.sessions.default_world_inspector.take();
        let genes_session = parsed.sessions.default_world_genes.take();
        let biology_session = parsed.sessions.default_world_biology.take();
        let brain_session = parsed.sessions.default_world_brain.take();
        let menu_title = parsed.sessions.main_menu_title.take();
        let menu_settings = parsed.sessions.main_menu_settings.take();
        let extra_sessions = std::mem::take(&mut parsed.sessions.extra);
        let ruler_value = read_ruler_value(path);
        // The capture screen is the reference resolution; fall back to 1920x1080.
        if !session.screen.width.is_finite() || session.screen.width <= 0.0 {
            session.screen.width = REFERENCE_WIDTH;
        }
        if !session.screen.height.is_finite() || session.screen.height <= 0.0 {
            session.screen.height = REFERENCE_HEIGHT;
        }
        Ok(Self {
            semantics: RectSemantics::Local,
            source: path.to_path_buf(),
            session,
            inspector_session,
            genes_session,
            biology_session,
            brain_session,
            menu_title,
            menu_settings,
            extra_sessions,
            lazy_sessions: BTreeMap::new(),
            filtered_menu: std::sync::Mutex::default(),
            dyn_cache: std::sync::Mutex::default(),
            ruler_value,
            native: false,
        })
    }

    /// Copies native named sessions into the fixed fields used by the live
    /// viewer/menu composition, keeping the remaining native sessions available.
    pub fn adopt_native_fixed_sessions(&mut self) {
        let names = [
            ("main_menu_title", 0_u8),
            ("main_menu_settings", 1),
            ("default_world", 2),
            ("default_world_inspector", 3),
            ("default_world_genes", 4),
            ("default_world_biology", 5),
            ("default_world_brain", 6),
        ];
        for (name, slot) in names {
            let Some(session) = self.extra_sessions.remove(name) else {
                continue;
            };
            match slot {
                0 => self.menu_title = Some(session),
                1 => self.menu_settings = Some(session),
                2 => self.session = session,
                3 => self.inspector_session = Some(session),
                4 => self.genes_session = Some(session),
                5 => self.biology_session = Some(session),
                _ => self.brain_session = Some(session),
            }
        }
        self.native = false;
    }

    /// Loads a native 1920 runtime recapture (free-form session names).
    ///
    /// Native dumps have no fixed `default_world` slot; every session is kept in
    /// `extra_sessions` and one becomes the composition default.
    pub fn load_native(path: &Path) -> Result<Self, String> {
        if let Some(split) = Self::load_native_split(path)? {
            return Ok(split);
        }
        let json = read_cached_json(path)?;
        // Per-session raw slices: no whole-document `Value` tree and no clones.
        #[derive(serde::Deserialize)]
        struct Top<'a> {
            #[serde(borrow)]
            sessions: BTreeMap<String, &'a serde_json::value::RawValue>,
        }
        #[derive(serde::Deserialize)]
        struct Canvases {
            #[serde(default)]
            canvases: Vec<serde_json::Value>,
        }
        let top: Top<'_> = serde_json::from_str(&json)
            .map_err(|error| format!("invalid native runtime UI JSON: {error}"))?;
        let mut extra_sessions = BTreeMap::new();
        for (name, raw) in &top.sessions {
            let mut session: RuntimeSession = serde_json::from_str(raw.get())
                .map_err(|error| format!("invalid native session {name}: {error}"))?;
            let canvases: Canvases = serde_json::from_str(raw.get())
                .map_err(|error| format!("invalid native session {name}: {error}"))?;
            session.canvases = canvases
                .canvases
                .iter()
                .map(|canvas| convert_native_node(canvas, true))
                .collect();
            // The Settings pages get the Calibration button, and the Game page's copy becomes the Calibration page.
            if name.starts_with("main_menu_settings") {
                crate::settings_pages::add_page_buttons(&mut session);
            }
            if name == "main_menu_settings_gameplay" {
                for page in crate::settings_pages::PAGES {
                    let mut made = session.clone();
                    if crate::settings_pages::make_page(&mut made, page) {
                        extra_sessions.insert(page.session.to_owned(), made);
                    }
                }
            }
            extra_sessions.insert(name.clone(), session);
        }
        let mut session = extra_sessions
            .get("native_world_ui")
            .cloned()
            .or_else(|| extra_sessions.values().next().cloned())
            .ok_or_else(|| "native runtime UI dump has no sessions".to_owned())?;
        if session.screen.width <= 0.0 || session.screen.height <= 0.0 {
            session.screen.width = REFERENCE_WIDTH;
            session.screen.height = REFERENCE_HEIGHT;
        }
        Ok(Self {
            semantics: RectSemantics::Local,
            source: path.to_path_buf(),
            session,
            inspector_session: None,
            genes_session: None,
            biology_session: None,
            brain_session: None,
            menu_title: None,
            menu_settings: None,
            extra_sessions,
            lazy_sessions: BTreeMap::new(),
            filtered_menu: std::sync::Mutex::default(),
            dyn_cache: std::sync::Mutex::default(),
            ruler_value: None,
            native: true,
        })
    }

    /// Per-session files next to the monolith (`ui_runtime_native/<name>.json.gz`,
    /// made by `tools/split_native_runtime.py`): the HUD sessions are parsed now,
    /// every other session on first use (the monolith is ~390 MB of JSON).
    fn load_native_split(path: &Path) -> Result<Option<Self>, String> {
        let Some(parent) = path.parent() else {
            return Ok(None);
        };
        let dir = parent.join("ui_runtime_native");
        let Ok(read) = std::fs::read_dir(&dir) else {
            return Ok(None);
        };
        const EAGER: [&str; 8] = [
            "native_world_ui",
            "main_menu_title",
            "main_menu_settings",
            "default_world",
            "default_world_inspector",
            "default_world_genes",
            "default_world_biology",
            "default_world_brain",
        ];
        let mut extra_sessions = BTreeMap::new();
        let mut lazy_sessions = BTreeMap::new();
        for entry in read.flatten() {
            let file = entry.path();
            let Some(name) = file
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".json.gz"))
                .map(str::to_owned)
            else {
                continue;
            };
            if EAGER.contains(&name.as_str()) {
                let session = load_session_file(&file)?;
                extra_sessions.insert(name, session);
            } else {
                lazy_sessions.insert(name, (file, std::sync::OnceLock::new()));
            }
        }
        // The Calibration page of the Settings screens is made from the Game page's capture, on first use.
        if let Some((file, _)) = lazy_sessions.get("main_menu_settings_gameplay") {
            let file = file.clone();
            for page in crate::settings_pages::PAGES {
                lazy_sessions.insert(
                    page.session.to_owned(),
                    (file.clone(), std::sync::OnceLock::new()),
                );
            }
        }
        if extra_sessions.is_empty() && lazy_sessions.is_empty() {
            return Ok(None);
        }
        let mut session = extra_sessions
            .get("native_world_ui")
            .cloned()
            .or_else(|| extra_sessions.values().next().cloned())
            .ok_or_else(|| "native runtime UI dump has no sessions".to_owned())?;
        if session.screen.width <= 0.0 || session.screen.height <= 0.0 {
            session.screen.width = REFERENCE_WIDTH;
            session.screen.height = REFERENCE_HEIGHT;
        }
        Ok(Some(Self {
            semantics: RectSemantics::Local,
            source: path.to_path_buf(),
            session,
            inspector_session: None,
            genes_session: None,
            biology_session: None,
            brain_session: None,
            menu_title: None,
            menu_settings: None,
            extra_sessions,
            lazy_sessions,
            filtered_menu: std::sync::Mutex::default(),
            dyn_cache: std::sync::Mutex::default(),
            ruler_value: None,
            native: true,
        }))
    }

    /// Parses an in-memory JSON document (tests/experiments).
    #[allow(dead_code)]
    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut parsed: AtlasFile = serde_json::from_str(json)
            .map_err(|error| format!("invalid runtime UI JSON: {error}"))?;
        let session = parsed
            .sessions
            .default_world
            .take()
            .ok_or_else(|| "runtime UI dump has no `default_world` session".to_owned())?;
        Ok(Self {
            semantics: RectSemantics::Local,
            source: PathBuf::from("<memory>"),
            session,
            inspector_session: None,
            genes_session: None,
            biology_session: None,
            brain_session: None,
            menu_title: None,
            menu_settings: None,
            extra_sessions: BTreeMap::new(),
            lazy_sessions: BTreeMap::new(),
            filtered_menu: std::sync::Mutex::default(),
            dyn_cache: std::sync::Mutex::default(),
            ruler_value: None,
            native: false,
        })
    }

    /// Loader/coverage statistics (total + active node/component counts).
    #[must_use]
    pub fn stats(&self) -> RuntimeStats {
        let mut stats = RuntimeStats {
            nodes: 0,
            active_nodes: 0,
            active_images: 0,
            active_texts: 0,
            emitted: 0,
        };
        for node in &self.session.canvases {
            count_nodes(node, &mut stats);
        }
        stats
    }

    /// Decodes the active nodes' runtime sprites that are not in the UI atlas
    /// (the joined dump references a few PNGs the atlas generator skipped).
    ///
    /// Returns the number of newly decoded textures.
    pub fn load_sprite_textures(&self, ui: &mut UiAssets) -> Result<usize, String> {
        let mut files = Vec::new();
        for session in self.sessions() {
            for root in active_canvas_roots(session) {
                collect_sprite_files(root, &mut files);
            }
        }
        files.sort();
        files.dedup();
        let mut loaded = 0;
        for file in files {
            if ui.texture_of_file(&file).is_none() {
                ui.add_texture_file(&file)?;
                loaded += 1;
            }
        }
        Ok(loaded)
    }

    /// The pointer zones of the three bottom-left toolbar buttons in screen pixels: the button,
    /// plus its panel while that is open (`OnHoverShow`: the panel is a child of the button, so
    /// resting on either keeps it open).
    #[must_use]
    pub fn toolbar_zones(&self, app: &App, width: f32, height: f32) -> [Option<(Vec2, Vec2)>; 3] {
        let scale = UiFrame::scaler(width, height);
        let mut zones = [None; 3];
        for (index, (session_name, _, button, panel)) in TOOLBAR.iter().enumerate() {
            let Some(button) = compose_path(&self.session, button) else {
                continue;
            };
            let (mut min, mut max) = (button.pos, button.pos + button.size);
            if app.toolbar[index].open
                && let Some(session) = self.session_by_name(session_name)
                && let Some(panel) = compose_path(session, panel)
            {
                min = min.min(panel.pos);
                max = max.max(panel.pos + panel.size);
            }
            zones[index] = Some((min * scale, (max - min) * scale));
        }
        zones
    }

    /// Builds the core panel model from `core_panel_paths` (HUD, playback,
    /// right-side panel stack, bibite buttons). Used for coverage reporting and
    /// tests; frame drawing walks the hierarchy directly.
    #[must_use]
    pub fn core_panels(&self) -> Vec<CorePanel> {
        use std::collections::BTreeMap;
        let mut panels: BTreeMap<String, (usize, bool)> = BTreeMap::new();
        let active_by_prefix = self.active_path_set();
        for path in &self.session.core_panel_paths {
            let (name, prefix) = panel_key(path);
            let entry = panels.entry(name).or_insert((0, false));
            entry.0 += 1;
            if active_by_prefix.iter().any(|active| {
                *active == prefix
                    || active.starts_with(&format!("{prefix}/"))
                    || prefix.starts_with(active)
            }) {
                entry.1 = true;
            }
        }
        panels
            .into_iter()
            .map(|(name, (paths, active))| CorePanel {
                path: name.clone(),
                name,
                paths,
                active,
            })
            .collect()
    }

    fn active_path_set(&self) -> Vec<String> {
        let mut paths = Vec::new();
        for canvas in &self.session.canvases {
            collect_active_paths(canvas, &mut paths);
        }
        paths
    }

    /// Builds a screen-space UI frame from the active runtime nodes.
    ///
    /// Draw positions/sizes are in the captured 1920x1080 reference space and
    /// scaled by [`UiFrame::scaler`] (same as the curated HUD). Runtime button
    /// rects are registered as hit rectangles with mapped [`UiAction`]s so the
    /// existing `--click`/interaction path works on the runtime HUD.
    #[cfg(test)]
    #[must_use]
    pub fn build_frame(&self, app: &App, ui: &UiAssets, width: f32, height: f32) -> UiFrame {
        self.build_frame_with_fonts(app, ui, None, width, height)
    }

    /// [`Self::build_frame`] with the fonts the Stats panel's layout measures its texts with (without them it estimates).
    pub fn build_frame_with_fonts(
        &self,
        app: &App,
        ui: &UiAssets,
        fonts: Option<&crate::text_sdf::SdfFonts>,
        width: f32,
        height: f32,
    ) -> UiFrame {
        // `GUIManager.curMenu`: a selected bibite shows the tab buttons and the status bars; a
        // panel opens only once one is chosen. Without a panel the base HUD gets just those two
        // groups of the inspector capture (below).
        let session_name = if app.inspector_visible() {
            match app.inspector_tab {
                InspectorTab::Stats => "default_world_inspector",
                InspectorTab::Genes => "default_world_genes",
                InspectorTab::Biology => "default_world_biology",
                InspectorTab::Brain => "default_world_brain",
            }
        } else {
            "default_world"
        };
        let session = self.frame_session(app);
        // Native hit ids start high so they never collide with the curated
        // widgets (100..8999) or the overlay frames (20000..) drawn on top.
        let mut frame = self.build_session_frame_filtered(
            session_name,
            session,
            Some(app),
            fonts,
            ui,
            width,
            height,
            None,
            30_000,
            None,
        );
        if app.selection.is_some()
            && !app.inspector_visible()
            && let (Some(only), Some(inspector)) = (
                self.overlay_paths_under(
                    "default_world_inspector",
                    &["/statusbars", "/Panels/BibiteButtons"],
                ),
                self.session_by_name("default_world_inspector"),
            )
        {
            // Ids sit between the toolbar overlays (20000..) and the base frame (30000..).
            let extra = self.build_session_frame_filtered(
                "default_world_inspector",
                inspector,
                Some(app),
                fonts,
                ui,
                width,
                height,
                Some(&only),
                26_000,
                None,
            );
            frame.append(extra);
        }
        // Panels opened from the toolbar / top-right buttons replay the nodes the
        // game activates for them (captured as separate sessions).
        // (session, panel root): the captures are cumulative click-through
        // states, so only the nodes under the panel's own root are replayed.
        let mut overlays: Vec<(&str, &str)> = Vec::new();
        for (index, (session, root, _, _)) in TOOLBAR.iter().enumerate() {
            if app.toolbar[index].open {
                overlays.push((session, root));
            }
        }
        if app.lineage_gate_popup {
            overlays.push(("main_world_lineage", "/TopLayer/Popuholder"));
        }
        for (index, (name, root)) in overlays.into_iter().enumerate() {
            let (Some(only), Some(panel_session)) =
                (self.overlay_paths(name, root), self.session_by_name(name))
            else {
                continue;
            };
            let extra = self.build_session_frame_filtered(
                name,
                panel_session,
                Some(app),
                fonts,
                ui,
                width,
                height,
                Some(&only),
                20_000 + 1_000 * index as UiId,
                None,
            );
            frame.append(extra);
        }
        if app.panels.is_open(PanelKind::WorldDynamics)
            && let Some(extra) = self.build_dyn_panel_frame(app, ui, fonts, width, height)
        {
            frame.append(extra);
        }
        frame
    }

    /// The dynamic settings panel: the captured chrome and row prefabs with live rows
    /// (`dyn_panel`), replayed through the normal node pipeline.
    fn build_dyn_panel_frame(
        &self,
        app: &App,
        ui: &UiAssets,
        fonts: Option<&crate::text_sdf::SdfFonts>,
        width: f32,
        height: f32,
    ) -> Option<UiFrame> {
        fn is_panel(node: &Node) -> bool {
            node.path.ends_with("/Right Panels/DynamicSettingsPanel")
        }
        fn find_panel(node: &Node) -> Option<&Node> {
            if is_panel(node) {
                return Some(node);
            }
            node.children.iter().find_map(find_panel)
        }
        /// The chain of ancestors down to the panel, with the panel replaced.
        fn chain_with(node: &Node, replacement: &Node) -> Option<Node> {
            if is_panel(node) {
                return Some(replacement.clone());
            }
            for child in &node.children {
                if let Some(rebuilt) = chain_with(child, replacement) {
                    // Only the ancestor itself is cloned, not its other children.
                    let mut copy = crate::dyn_panel::shallow(node);
                    copy.children = vec![rebuilt];
                    return Some(copy);
                }
            }
            None
        }
        fn collect(node: &Node, out: &mut HashSet<String>) {
            out.insert(node.path.clone());
            for child in &node.children {
                collect(child, out);
            }
        }
        let session = self.session_by_name("main_world_dynamic_parameters")?;
        let template = session.canvases.iter().find_map(find_panel)?;
        // The default bibites list: the live spawn rows, with the zones they can be limited to.
        let names = app.default_bibite_names();
        let zones: Vec<bibites_core::settings::ZoneSettings> = app
            .world
            .zones
            .zones
            .iter()
            .map(|zone| zone.config.0.clone())
            .collect();
        // The Zones list holds the explicit zones (`ScenarioSettings.zones`); the groups' zones belong to their groups.
        let explicit = app.world.zones.explicit_count();
        // The settings an animator could take over (the Animation tab's base items name them).
        let catalog = if app.dyn_panel.tab == 4 {
            app.animator_catalog()
        } else {
            Vec::new()
        };
        // What the canvas does to the panel: the game's layout makes it as tall as the canvas under the header (`background` grows with it) and the list's
        // view with it; the width stays 1000 (the panel is flush right, moved by `dyn_panel_offset`).
        let scale = UiFrame::scaler(width, height);
        let reference = Vec2::new(width / scale, height / scale);
        let panel_dh = self
            .reflow_paths("main_world_dynamic_parameters", reference)
            .delta("/DynamicSettingsPanel/background")
            .map_or(0.0, |delta| delta[3]);
        let input = crate::dyn_panel::DynInput {
            reflow: crate::dyn_panel::ListReflow {
                dw: 0.0,
                dh: panel_dh,
            },
            settings: &app.world.settings,
            state: &app.dyn_panel,
            tps_defaults: app.tps_defaults,
            edit: app.value_edit.as_ref(),
            lists: Some(crate::dyn_panel::ListsInput {
                zones: &zones[..explicit],
                all_zones: &zones,
                changers: &app.world.settings_changers,
                catalog: &catalog,
                graph_views: &app.animator.views,
                sim_time: Some(app.world.simulated_time as f32),
                selected_point: app.animator.point,
                creator: Some(&app.animator.creator),
                groups: &app.world.zone_groups,
                open: &app.dyn_panel.open_items,
                order: &app.dyn_panel.order,
                bibites: &app.world.bibite_spawns,
                bibite_names: &names,
                in_sim: true,
                delete_item: |list, index| {
                    UiAction::Invoke(match list {
                        0 => ControlCommand::DeleteZone(index),
                        1 => ControlCommand::DeleteZoneGroup(index),
                        _ => ControlCommand::DeleteDefaultBibite(index),
                    })
                },
                sim_size: app.world.settings.independents.simulation_size,
                name_edit: app
                    .zone_name_edit
                    .as_ref()
                    .map(|(index, text)| (*index as u16, text.as_str())),
                tag_edit: app.spawn_tag_edit,
            }),
        };
        // The list header and heading prefabs come from the scenario editor's capture (the
        // world panel was captured on its Simulation tab).
        let editor = self
            .session_by_name("main_menu_scenario_editor")
            .and_then(|editor| {
                fn find_editor(node: &Node) -> Option<&Node> {
                    if node.path == "UI/ScenarioEditor" {
                        return Some(node);
                    }
                    node.children.iter().find_map(find_editor)
                }
                editor.canvases.iter().find_map(find_editor)
            });
        // The frame is in window px: the interface scale is part of what it shows, not only the window.
        let key = crate::dyn_panel::state_key(&input)
            ^ u64::from(width.to_bits()).rotate_left(17)
            ^ u64::from(height.to_bits())
            ^ u64::from(scale.to_bits()).rotate_left(41);
        if let Ok(cache) = self.dyn_cache.lock()
            && let Some((cached_key, cached)) = cache.as_ref()
            && *cached_key == key
        {
            return Some(cached.clone());
        }
        let build = crate::dyn_panel::build_with_extras(template, editor, &input)?;
        let mut only = HashSet::new();
        collect(&build.root, &mut only);
        let chain = session
            .canvases
            .iter()
            .find_map(|canvas| chain_with(canvas, &build.root))?;
        let synthetic = RuntimeSession {
            screen: session.screen,
            canvases: vec![chain],
            core_panel_paths: Vec::new(),
            core_panel_count: 0,
            node_count: 0,
        };
        let mut frame = self.build_session_frame_filtered(
            "dyn_panel",
            &synthetic,
            Some(app),
            fonts,
            ui,
            width,
            height,
            Some(&only),
            22_000,
            None,
        );
        // The click areas are laid out for the capture's 1920 x 1080 canvas; the panel (its nodes, drawn above) is flush with the right edge of
        // the canvas there is: they move with it, `dx` reference px right (the sliders' tracks they carry too).
        let dx = dyn_panel_offset(Vec2::new(width / scale, height / scale));
        let [px0, py0, px1, py1] = crate::dyn_panel::PANEL;
        // The panel swallows clicks meant for the world underneath.
        frame.hit(
            21_900,
            Vec2::new((px0 + dx) * scale, py0 * scale),
            Vec2::new((px1 - px0) * scale, (py1 - py0 + panel_dh) * scale),
            UiAction::Consume,
        );
        for (index, hit) in build.hits.iter().enumerate() {
            frame.hit(
                22_500 + index as UiId,
                Vec2::new((hit.rect[0] + dx) * scale, hit.rect[1] * scale),
                Vec2::new(hit.rect[2] * scale, hit.rect[3] * scale),
                crate::dyn_panel::offset_action(hit.action, dx),
            );
        }
        // The rows' name labels show the settings' help texts.
        for tip in &build.tips {
            frame.tips.push(crate::tooltip::TipRect {
                pos: Vec2::new((tip.rect[0] + dx) * scale, tip.rect[1] * scale),
                size: Vec2::new(tip.rect[2] * scale, tip.rect[3] * scale),
                tip: tip.tip,
            });
        }
        if let Ok(mut cache) = self.dyn_cache.lock() {
            *cache = Some((key, frame.clone()));
        }
        Some(frame)
    }

    /// The scenario editor: the captured chrome and row prefabs with the draft's live rows
    /// (`scenario_editor`), replayed through the normal node pipeline, plus its dialogs.
    fn build_scenario_editor_frame(
        &self,
        menu: &crate::menu::MenuState,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
    ) -> Option<UiFrame> {
        fn is_editor(node: &Node) -> bool {
            node.path == "UI/ScenarioEditor"
        }
        fn find_editor(node: &Node) -> Option<&Node> {
            if is_editor(node) {
                return Some(node);
            }
            node.children.iter().find_map(find_editor)
        }
        fn chain_with(node: &Node, replacement: &Node) -> Option<Node> {
            if is_editor(node) {
                return Some(replacement.clone());
            }
            for child in &node.children {
                if let Some(rebuilt) = chain_with(child, replacement) {
                    let mut copy = crate::dyn_panel::shallow(node);
                    copy.children = vec![rebuilt];
                    return Some(copy);
                }
            }
            None
        }
        fn collect(node: &Node, out: &mut HashSet<String>) {
            out.insert(node.path.clone());
            for child in &node.children {
                collect(child, out);
            }
        }
        let editor = menu.editor()?;
        let session = self.session_by_name("main_menu_scenario_editor")?;
        let captured = session.canvases.iter().find_map(find_editor)?;
        let tps = menu.tps_defaults();
        let scale = UiFrame::scaler(width, height);
        let reflow = self.editor_reflow(Vec2::new(width / scale, height / scale));
        // The frame is in window px: the interface scale is part of what it shows, not only the window.
        let key = crate::scenario_editor::state_key(editor, tps)
            ^ u64::from(width.to_bits()).rotate_left(17)
            ^ u64::from(height.to_bits())
            ^ u64::from(scale.to_bits()).rotate_left(41);
        let cached = self.dyn_cache.lock().ok().and_then(|cache| {
            cache
                .as_ref()
                .filter(|(k, _)| *k == key)
                .map(|(_, f)| f.clone())
        });
        let mut frame = if let Some(frame) = cached {
            frame
        } else {
            let measure = |text: &str, px: f32| -> f32 {
                metrics.map_or(text.chars().count() as f32 * px * 0.5, |metrics| {
                    metrics.measure_named(
                        Some("Roboto-Bold SDF NoOutline"),
                        FontRole::Bold,
                        text,
                        px,
                    )
                })
            };
            let library: Vec<(String, String)> = menu
                .templates()
                .iter()
                .filter_map(|entry| {
                    let file = entry.path.file_name()?.to_str()?.to_owned();
                    Some((file, entry.name.clone()))
                })
                .collect();
            let input = crate::scenario_editor::EditorInput {
                state: editor,
                tps_defaults: tps,
                measure: &measure,
                library: &library,
                reflow,
            };
            let build = crate::scenario_editor::build(captured, &input)?;
            let mut only = HashSet::new();
            collect(&build.root, &mut only);
            let chain = session
                .canvases
                .iter()
                .find_map(|canvas| chain_with(canvas, &build.root))?;
            let synthetic = RuntimeSession {
                screen: session.screen,
                canvases: vec![chain],
                core_panel_paths: Vec::new(),
                core_panel_count: 0,
                node_count: 0,
            };
            let mut frame = self.build_session_frame_filtered(
                "scenario_editor",
                &synthetic,
                None,
                metrics,
                ui,
                width,
                height,
                Some(&only),
                22_000,
                None,
            );
            for (index, hit) in build.hits.iter().enumerate() {
                frame.hit(
                    22_500 + index as UiId,
                    Vec2::new(hit.rect[0] * scale, hit.rect[1] * scale),
                    Vec2::new(hit.rect[2] * scale, hit.rect[3] * scale),
                    hit.action,
                );
            }
            // The animator creator's rows show the settings' help texts.
            for tip in &build.tips {
                frame.tips.push(crate::tooltip::TipRect {
                    pos: Vec2::new(tip.rect[0] * scale, tip.rect[1] * scale),
                    size: Vec2::new(tip.rect[2] * scale, tip.rect[3] * scale),
                    tip: tip.tip,
                });
            }
            if let Ok(mut cache) = self.dyn_cache.lock() {
                *cache = Some((key, frame.clone()));
            }
            frame
        };
        if !menu.status().is_empty() {
            frame.text(
                menu.status(),
                Vec2::new(24.0 * scale, (height / scale - 34.0) * scale),
                20.0 * scale,
                [255, 225, 140, 255],
            );
        }
        emit_editor_zone_preview(
            &mut frame,
            &crate::scenario_editor::preview_shapes(&editor.settings, &editor.scenario),
            menu.user_settings().color("Fertility Color"),
            reflow.zones_square(),
            scale,
        );
        if let Some(popup) = editor.popup.as_ref() {
            self.emit_editor_popup(&mut frame, menu, popup, ui, width, height, metrics);
        }
        Some(frame)
    }

    /// Replays `replacement` in place of the node matching `is_target` of a captured session
    /// (its ancestors are kept as empty shells so the layout and canvas scale stay right).
    #[allow(clippy::too_many_arguments)]
    fn replay_replacement(
        &self,
        session_name: &str,
        is_target: &dyn Fn(&Node) -> bool,
        replacement: &Node,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
        first_hit: UiId,
    ) -> Option<UiFrame> {
        fn chain_with(
            node: &Node,
            is_target: &dyn Fn(&Node) -> bool,
            replacement: &Node,
        ) -> Option<Node> {
            if is_target(node) {
                return Some(replacement.clone());
            }
            for child in &node.children {
                if let Some(rebuilt) = chain_with(child, is_target, replacement) {
                    let mut copy = crate::dyn_panel::shallow(node);
                    copy.children = vec![rebuilt];
                    return Some(copy);
                }
            }
            None
        }
        fn collect(node: &Node, out: &mut HashSet<String>) {
            out.insert(node.path.clone());
            for child in &node.children {
                collect(child, out);
            }
        }
        let session = self.session_by_name(session_name)?;
        let chain = session
            .canvases
            .iter()
            .find_map(|canvas| chain_with(canvas, is_target, replacement))?;
        let mut only = HashSet::new();
        collect(replacement, &mut only);
        let synthetic = RuntimeSession {
            screen: session.screen,
            canvases: vec![chain],
            core_panel_paths: Vec::new(),
            core_panel_count: 0,
            node_count: 0,
        };
        Some(self.build_session_frame_filtered(
            "scenario_editor",
            &synthetic,
            None,
            metrics,
            ui,
            width,
            height,
            Some(&only),
            first_hit,
            None,
        ))
    }

    /// The in-world confirmation dialog (`PopupManager.DisplayChoiceDialog`) in the game's popup
    /// look, with the game's own title, text and button labels, drawn over everything else.
    pub fn emit_confirm_dialog(
        &self,
        frame: &mut UiFrame,
        app: &App,
        ui: &UiAssets,
        metrics: Option<&crate::text_sdf::SdfFonts>,
        width: f32,
        height: f32,
    ) {
        let Some(kind) = app.confirm_dialog.as_ref() else {
            return;
        };
        // `DisplayActionWarning`: the warning popup, with its "do not show again" checkbox, over
        // the screen blocker. The world's `Popuholder` scales it by 1.35.
        if let Some(warning) = kind.warning() {
            crate::warning_popup::emit(
                frame,
                ui,
                metrics,
                width,
                height,
                &crate::warning_popup::Spec {
                    title: warning.shown_title(),
                    text: warning.text(),
                    proceed: warning.proceed_label(),
                    checked: app.confirm_do_not_show,
                    scale: 1.35,
                },
                crate::warning_popup::Actions {
                    cancel: UiAction::Invoke(ControlCommand::Cancel),
                    proceed: UiAction::Invoke(ControlCommand::Confirm),
                    toggle: UiAction::Invoke(ControlCommand::ToggleDoNotShowAgain),
                },
                44_300,
            );
            return;
        }
        // The zone or animator being deleted is named in the question (`settings.zoneName.val`, `changerName.val`).
        let zone_name = match kind {
            crate::app::ConfirmKind::DeleteZone(index) => app
                .world
                .zones
                .zones
                .get(*index)
                .map_or_else(String::new, |zone| zone.config.0.name.clone()),
            crate::app::ConfirmKind::DeleteAnimator(index) => app
                .world
                .settings_changers
                .get(*index)
                .map_or_else(String::new, |changer| changer.name.clone()),
            _ => String::new(),
        };
        let (title, text, buttons) = confirm_texts(kind, &zone_name);
        let Some((dialog, rects)) = self.dialog_frame(
            ui, width, height, metrics, title, &text, &buttons, 1.35, 44_100,
        ) else {
            return;
        };
        let scale = UiFrame::scaler(width, height);
        frame.draws.extend(dialog.draws);
        // The dismiss button is first, the accept button second.
        for (index, rect) in rects.iter().enumerate() {
            let command = if index == 0 {
                ControlCommand::Cancel
            } else {
                ControlCommand::Confirm
            };
            frame.hit(
                44_200 + index as UiId,
                Vec2::new(rect[0] * scale, rect[1] * scale),
                Vec2::new(rect[2] * scale, rect[3] * scale),
                UiAction::Invoke(command),
            );
        }
    }

    /// A modal `DialogPopup` in the game's look: title, wrapped text and buttons, centred on
    /// the screen. `popup_scale` is the scene's `Popuholder` scale: 1.35 in the world (the 400-unit
    /// panel is 540 px wide, as measured on the captured popup), 1.0 in the title menu. Returns the
    /// frame and the button rectangles (`x, y, w, h`, reference px).
    #[allow(clippy::too_many_arguments)]
    fn dialog_frame(
        &self,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
        title: &str,
        text: &str,
        buttons: &[&str],
        popup_scale: f32,
        first_hit: UiId,
    ) -> Option<(UiFrame, Vec<[f32; 4]>)> {
        use crate::dyn_panel::{find, find_mut, set_rect, set_text};
        /// The `Popuholder` scale the template was captured under.
        const CAPTURED_SCALE: f32 = 1.35;
        // The prefab's layout in canvas units, times the holder scale: a 400-wide panel (padding 10 /
        // 10 / 5 / 10, spacing 10) with a 28-high title, the wrapped text (18 pt Liberation Sans, a
        // 20.41-unit line as measured) and a 30-high row of 80-wide buttons.
        let k = popup_scale;
        let left = 960.0 - 200.0 * k;
        let inner = (960.0 - 190.0 * k, 960.0 + 190.0 * k);
        let line_height = 27.55 / CAPTURED_SCALE * k;
        let button = (80.0 * k, 30.0 * k);
        let session = self.session_by_name("lineage_species_panel")?;
        let is_dialog =
            |n: &Node| n.path.ends_with("/Popuholder/DialogPopup(Clone)") && n.active_in_hierarchy;
        let template = session
            .canvases
            .iter()
            .find_map(|canvas| find(canvas, &is_dialog))?;
        let mut dialog = template.clone();
        // The replay multiplies the font sizes by the captured holder's scale.
        fn scale_fonts(node: &mut Node, factor: f32) {
            for text in &mut node.texts {
                text.font_size *= factor;
            }
            for child in &mut node.children {
                scale_fonts(child, factor);
            }
        }
        scale_fonts(&mut dialog, k / CAPTURED_SCALE);
        let font_px = 18.0 * k;
        let measure = |line: &str| -> f32 {
            metrics.map_or(line.chars().count() as f32 * font_px * 0.5, |metrics| {
                metrics.measure_named(Some("LiberationSans SDF"), FontRole::Body, line, font_px)
            })
        };
        let wrapped = wrap_words(text, inner.1 - inner.0, &measure);
        let line_count = wrapped.split('\n').count().max(1);
        let text_height = line_count as f32 * line_height;
        let panel_height = 93.0 * k + text_height;
        let top = 540.0 - panel_height * 0.5;
        set_rect(&mut dialog, left, top, left + 400.0 * k, top + panel_height);
        let title_top = top + 5.0 * k;
        let text_top = title_top + 28.0 * k + 10.0 * k;
        let holder_top = text_top + text_height + 10.0 * k;
        if let Some(node) = find_mut(&mut dialog, &|n: &Node| n.name == "DialogTitle") {
            set_rect(node, inner.0, title_top, inner.1, title_top + 28.0 * k);
            set_text(node, title);
        }
        if let Some(node) = find_mut(&mut dialog, &|n: &Node| n.name == "DialogText") {
            set_rect(node, inner.0, text_top, inner.1, text_top + text_height);
            set_text(node, &wrapped);
        }
        let mut rects = Vec::new();
        if let Some(holder) = find_mut(&mut dialog, &|n: &Node| n.name == "buttonHolder") {
            set_rect(holder, inner.0, holder_top, inner.1, holder_top + button.1);
            let template_button = holder.children.first().cloned()?;
            holder.children.clear();
            for (index, label) in buttons.iter().enumerate() {
                let mut node = template_button.clone();
                // First button left, the others right (the holder's spacer pushes them apart).
                let x0 = if buttons.len() > 1 && index == 0 {
                    inner.0
                } else {
                    inner.1 - button.0
                };
                set_rect(
                    &mut node,
                    x0,
                    holder_top,
                    x0 + button.0,
                    holder_top + button.1,
                );
                node.sibling_index = index as i32;
                if let Some(label_node) = find_mut(&mut node, &|n: &Node| !n.texts.is_empty()) {
                    set_rect(
                        label_node,
                        x0,
                        holder_top,
                        x0 + button.0,
                        holder_top + button.1,
                    );
                    set_text(label_node, label);
                }
                rects.push([x0, holder_top, button.0, button.1]);
                holder.children.push(node);
            }
        }
        let frame = self.replay_replacement(
            "lineage_species_panel",
            &is_dialog,
            &dialog,
            ui,
            width,
            height,
            metrics,
            first_hit,
        )?;
        // The popup is anchored at the middle of its holder, which fills the canvas of the window: the replay moves what it draws by half of what the canvas has
        // beyond 1920 x 1080 reference px (less when it has less), and the buttons' click areas (laid out in 1920 x 1080) move with it. They stayed where a 16:9
        // window has them: in any other window "Cancel" and "YES" were drawn where they did not answer (a tester could not click "Removing half of all pellets"
        // away).
        let scale = UiFrame::scaler(width, height);
        let (dx, dy) = (
            (width / scale - REFERENCE_WIDTH) * 0.5,
            (height / scale - REFERENCE_HEIGHT) * 0.5,
        );
        for rect in &mut rects {
            rect[0] += dx;
            rect[1] += dy;
        }
        Some((frame, rects))
    }

    /// The editor's dialogs (exit / start / overwrite warnings and the save form).
    #[allow(clippy::too_many_arguments)]
    fn emit_editor_popup(
        &self,
        frame: &mut UiFrame,
        menu: &crate::menu::MenuState,
        popup: &crate::scenario_editor::EditorPopup,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
    ) {
        use crate::scenario_editor::EditorPopup;
        let scale = UiFrame::scaler(width, height);
        // `ScenariosEditor.StartSimulation`: an action warning with its "do not show again" box.
        if matches!(popup, EditorPopup::StartWarning) {
            let warning = crate::warnings::ActionWarning::StartScenarioAfterEdit;
            crate::warning_popup::emit(
                frame,
                ui,
                metrics,
                width,
                height,
                &crate::warning_popup::Spec {
                    title: warning.shown_title(),
                    text: warning.text(),
                    proceed: warning.proceed_label(),
                    checked: menu.confirm_checked(),
                    scale: 1.0,
                },
                crate::warning_popup::Actions {
                    cancel: UiAction::Menu(crate::ui::MenuCommand::EditorAnswer(false)),
                    proceed: UiAction::Menu(crate::ui::MenuCommand::EditorAnswer(true)),
                    toggle: UiAction::Menu(crate::ui::MenuCommand::ToggleDoNotShowAgain),
                },
                43_300,
            );
            return;
        }
        // The dialogs dim and block everything behind them.
        frame.rect(Vec2::ZERO, Vec2::new(width, height), [0, 0, 0, 150]);
        frame.hit(
            43_000,
            Vec2::ZERO,
            Vec2::new(width, height),
            UiAction::Consume,
        );
        let mut dialog_text: Option<(String, String)> = None;
        let (title, text, buttons): (&str, &str, [&str; 2]) = match popup {
            EditorPopup::ExitWarning => (
                "Warning",
                "You're about to exit the Scenario Editor without saving it in a new scenario or starting your simulation.\nYou will lose any modifications, and values will be reset to their default.\nAre you sure?",
                ["Cancel", "YES"],
            ),
            EditorPopup::StartWarning => (
                "Launching Simulation",
                "You're about to launch the Simulation from a modified Scenario. Make sure to save the scenario first if you intend to use it again later.\nIt's also possible to save the scenario once in-game.\n\nAre you sure you are Ready",
                ["Cancel", "YES"],
            ),
            EditorPopup::Overwrite => (
                "Warning",
                "A scenario with this name already exists.\nContinuing will overwrite the previous scenario with this one.\nAre you sure?",
                ["Cancel", "YES"],
            ),
            EditorPopup::DeleteItem(list, index) => {
                let name = menu
                    .editor()
                    .map(|editor| editor.item_name(*list, usize::from(*index)))
                    .unwrap_or_default();
                dialog_text = Some((
                    match *list {
                        0 => "Delete Zone",
                        3 => "Delete Settings Animator",
                        _ => "Delete Zone Group",
                    }
                    .to_owned(),
                    format!("Are you sure you want to delete {name}?\nYou will lose all data"),
                ));
                ("", "", ["Cancel", "YES"])
            }
            EditorPopup::ClearList(list) => match list {
                0 => (
                    "Delete All Zones",
                    "Are you sure you want to delete all zones? You will lose all data",
                    ["Cancel", "YES"],
                ),
                1 => (
                    "Delete All Zone Groups",
                    "Are you sure you want to delete all zone groups? You will lose all data",
                    ["Cancel", "YES"],
                ),
                2 => (
                    "Delete All Default Bibites",
                    "Are you sure you want to delete all default bibites? You will lose all data.",
                    ["Cancel", "YES"],
                ),
                _ => (
                    "Delete All Settings Animators",
                    "Are you sure you want to delete all settings animators? You will lose all data",
                    ["Cancel", "YES"],
                ),
            },
            EditorPopup::Save { .. } => {
                self.emit_save_form(frame, menu, ui, width, height, metrics);
                return;
            }
        };
        let (title, text) = dialog_text.as_ref().map_or((title, text), |(title, text)| {
            (title.as_str(), text.as_str())
        });
        let Some((dialog, rects)) = self.dialog_frame(
            ui, width, height, metrics, title, text, &buttons, 1.0, 43_100,
        ) else {
            return;
        };
        frame.draws.extend(dialog.draws);
        for (index, rect) in rects.iter().enumerate() {
            frame.hit(
                43_200 + index as UiId,
                Vec2::new(rect[0] * scale, rect[1] * scale),
                Vec2::new(rect[2] * scale, rect[3] * scale),
                UiAction::Menu(crate::ui::MenuCommand::EditorAnswer(index == 1)),
            );
        }
    }

    /// The save form (`ScenarioSaver`): the captured `Saver` panel (its layout was captured
    /// while hidden, so every rectangle is placed here from the measured anatomy) with the typed
    /// name and description, the preview placeholder and the save / back buttons.
    fn emit_save_form(
        &self,
        frame: &mut UiFrame,
        menu: &crate::menu::MenuState,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
    ) {
        use crate::scenario_editor::EditorPopup;
        let Some(editor) = menu.editor() else {
            return;
        };
        let focus = match editor.popup {
            Some(EditorPopup::Save { focus }) => focus,
            _ => 0,
        };
        let official = menu.editor_name_problem() == Some("official");
        let form = SaverForm {
            name: &editor.save_name,
            description: &editor.save_description,
            focus,
            caret: editor.save_carets[usize::from(focus.min(1))],
            problem: menu.editor_name_problem(),
            exists: !official && menu.editor_name_exists(),
            picture: editor.save_preview.clone(),
            actions: [
                UiAction::Menu(crate::ui::MenuCommand::EditorFocus(0)),
                UiAction::Menu(crate::ui::MenuCommand::EditorFocus(1)),
                UiAction::Menu(crate::ui::MenuCommand::EditorAnswer(true)),
                UiAction::Menu(crate::ui::MenuCommand::EditorAnswer(false)),
            ],
            first_hit: 43_300,
            refresh: Some(UiAction::Menu(crate::ui::MenuCommand::EditorRefreshPreview)),
        };
        self.emit_saver_form(frame, &form, ui, width, height, metrics);
    }

    /// The world's scenario saver (`ScenarioSaver`, `crate::scenario_saver`): the same form over a plain dark screen (the prefab's own background, a
    /// `(0, 0, 0.11)` image over the whole canvas), with the picture of the world in its preview frame.
    pub fn emit_scenario_saver(
        &self,
        frame: &mut UiFrame,
        app: &App,
        ui: &UiAssets,
        metrics: Option<&crate::text_sdf::SdfFonts>,
        width: f32,
        height: f32,
    ) {
        use crate::scenario_saver::{
            ACTION_CLOSE, ACTION_DESCRIPTION, ACTION_NAME, ACTION_REFRESH, ACTION_SAVE, Field,
        };
        let Some(saver) = app.scenario_saver.as_ref() else {
            return;
        };
        frame.rect(Vec2::ZERO, Vec2::new(width, height), [0, 0, 28, 255]);
        frame.hit(
            45_000,
            Vec2::ZERO,
            Vec2::new(width, height),
            UiAction::Consume,
        );
        let form = SaverForm {
            name: &saver.name,
            description: &saver.description,
            focus: u8::from(saver.focus == Field::Description),
            caret: saver.caret,
            problem: saver.name_problem(),
            exists: saver.name_problem() != Some("official") && app.scenario_saver_name_exists(),
            picture: saver.picture.clone(),
            actions: [
                UiAction::ScenarioSaver(ACTION_NAME),
                UiAction::ScenarioSaver(ACTION_DESCRIPTION),
                UiAction::ScenarioSaver(ACTION_SAVE),
                UiAction::ScenarioSaver(ACTION_CLOSE),
            ],
            first_hit: 45_010,
            refresh: Some(UiAction::ScenarioSaver(ACTION_REFRESH)),
        };
        self.emit_saver_form(frame, &form, ui, width, height, metrics);
    }

    /// The scenario saver's form (shared by the title menu's scenario editor and the world): the captured `Saver` panel, placed from the measured anatomy,
    /// over what the caller drew.
    fn emit_saver_form(
        &self,
        frame: &mut UiFrame,
        form: &SaverForm<'_>,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
    ) {
        use crate::dyn_panel::{find, find_mut, set_active, set_rect, set_text};
        let scale = UiFrame::scaler(width, height);
        let focus = form.focus;
        // The panel is centred in the canvas of the window, which has more than 1920 x 1080 reference px in a window of another shape: what the replay draws
        // moves by half of the difference (`centred`) and the click areas move with it.
        let (dx, dy) = (
            (width / scale - REFERENCE_WIDTH) * 0.5,
            (height / scale - REFERENCE_HEIGHT) * 0.5,
        );
        let centred = |mut layer: UiFrame| {
            layer.translate_from(0, 0, dx * scale, dy * scale);
            layer
        };
        let Some(session) = self.session_by_name("main_menu_scenario_editor") else {
            return;
        };
        let is_saver = |n: &Node| n.path == "UI/ScenarioEditor/Saver";
        let Some(template) = session.canvases.iter().find_map(|c| find(c, &is_saver)) else {
            return;
        };
        let mut root = template.clone();
        set_active(&mut root, true);
        root.images.clear();
        // Panel anatomy (reference px, y down), from the capture's layout groups: the 1100 wide container is centred 21.5 above the middle of
        // the canvas. Its button row is 80 high (the 90 px buttons go 10 under the panel); the framed panel below it holds the two columns
        // inside a padding of 25. The warning under the name pushes the description down, and the panel grows when the details no longer fit
        // beside the picture.
        let official = form.problem == Some("official");
        let warning_h = if official {
            26.1
        } else if form.exists {
            47.2
        } else {
            0.0
        };
        let description_y = 63.5 + warning_h + 20.0;
        let content_h = (description_y + 28.1 + 311.2_f32).max(428.1);
        let panel_h = content_h + 50.0;
        let (px, py) = (410.0_f32, 518.5 - (80.0 + panel_h) * 0.5);
        let (panel_top, panel_bottom) = (py + 80.0, py + 80.0 + panel_h);
        // `Buttons` has `reverse_arrangement`: Cancel is on the left, Save on the right.
        let back_rect = [px + 20.0, py, 90.0, 90.0];
        let save_rect = [px + 990.0, py, 90.0, 90.0];
        let (details_x, details_w) = (px + 25.0, 600.0);
        let (preview_x, content_top) = (px + 675.0, panel_top + 25.0);
        let place = |root: &mut Node, suffix: &str, rect: [f32; 4]| {
            if let Some(node) = find_mut(root, &|n: &Node| n.path.ends_with(suffix)) {
                set_rect(node, rect[0], rect[1], rect[2], rect[3]);
            }
        };
        let valid = form.problem.is_none();
        place(
            &mut root,
            "/button holder/ Buttons/SaveSettings",
            [
                save_rect[0],
                save_rect[1],
                save_rect[0] + save_rect[2],
                save_rect[1] + save_rect[3],
            ],
        );
        place(
            &mut root,
            "/button holder/ Buttons/BackButton",
            [
                back_rect[0],
                back_rect[1],
                back_rect[0] + back_rect[2],
                back_rect[1] + back_rect[3],
            ],
        );
        place(
            &mut root,
            "/GameObject/SelectedPanel",
            [px, panel_top, px + 1100.0, panel_bottom],
        );
        place(
            &mut root,
            "/Name Line/Name",
            [
                details_x,
                content_top,
                details_x + details_w,
                content_top + 28.1,
            ],
        );
        place(
            &mut root,
            "/Name Line/Name Field",
            [
                details_x,
                content_top + 28.1,
                details_x + details_w,
                content_top + 63.5,
            ],
        );
        place(
            &mut root,
            "/Name Line/ExistingBasicScenario",
            [
                details_x,
                content_top + 63.5,
                details_x + details_w,
                content_top + 89.6,
            ],
        );
        place(
            &mut root,
            "/Name Line/ExistingScenario",
            [
                details_x,
                content_top + 63.5,
                details_x + details_w,
                content_top + 110.7,
            ],
        );
        place(
            &mut root,
            "/Description Section/Name (1)",
            [
                details_x,
                content_top + description_y,
                details_x + details_w,
                content_top + description_y + 28.1,
            ],
        );
        place(
            &mut root,
            "/DescriptionItem/Description",
            [
                details_x,
                content_top + description_y + 28.1,
                details_x + details_w,
                panel_bottom - 25.0,
            ],
        );
        place(
            &mut root,
            "/Preview Section/Name",
            [
                preview_x,
                content_top,
                preview_x + 400.0,
                content_top + 28.1,
            ],
        );
        place(
            &mut root,
            "/Preview Section/preview",
            [
                preview_x,
                content_top + 28.1,
                preview_x + 400.0,
                content_top + 428.1,
            ],
        );
        // The typed texts (the focused field shows a caret) and the placeholders.
        let name_text = if focus == 0 {
            crate::text_field::with_caret_at(form.name, form.caret.pos)
        } else {
            form.name.to_owned()
        };
        let desc_text = if focus == 1 {
            crate::text_field::with_caret_at(form.description, form.caret.pos)
        } else {
            form.description.to_owned()
        };
        for (field, text) in [("Name Field", name_text), ("Description", desc_text)] {
            if let Some(node) = find_mut(&mut root, &|n: &Node| n.name == field) {
                let empty = text.is_empty();
                if let Some(placeholder) = find_mut(node, &|n: &Node| n.name == "Placeholder") {
                    set_active(placeholder, empty);
                }
                if let Some(content) = find_mut(node, &|n: &Node| n.name == "Text") {
                    set_text(content, &text);
                }
            }
        }
        // The preview image is a texture drawn over the frame; without a screenshot only the
        // frame and the "no preview" text show.
        if let Some(node) = find_mut(&mut root, &|n: &Node| n.path.ends_with("/preview/Image")) {
            set_active(node, false);
        }
        // The upload control has no flow yet (SPEC-016 D2): it stays hidden. The refresh control is the one that works.
        if let Some(node) = find_mut(&mut root, &|n: &Node| n.name == "Upload new image") {
            set_active(node, false);
        }
        // Top-left corner of the picture's frame, where the capture has it: the picture is drawn after the form, so the button is drawn again
        // over it below (SPEC-047 D1).
        let refresh_rect = [preview_x + 7.0, content_top + 28.1 + 7.0, 35.0, 35.0];
        if let Some(node) = find_mut(&mut root, &|n: &Node| n.name == "ResetToPreview") {
            if form.refresh.is_some() {
                set_rect(
                    node,
                    refresh_rect[0],
                    refresh_rect[1],
                    refresh_rect[0] + refresh_rect[2],
                    refresh_rect[1] + refresh_rect[3],
                );
                set_active(node, true);
            } else {
                set_active(node, false);
            }
        }
        // With a picture the "no preview" line goes.
        if form.picture.is_some()
            && let Some(node) = find_mut(&mut root, &|n: &Node| n.name == "noPreview")
        {
            set_active(node, false);
        }
        // Warnings under the name.
        let exists = form.exists;
        if let Some(node) = find_mut(&mut root, &|n: &Node| n.name == "ExistingBasicScenario") {
            set_active(node, official);
        }
        if let Some(node) = find_mut(&mut root, &|n: &Node| n.name == "ExistingScenario") {
            set_active(node, exists);
        }
        // The Save button greys out while the name is unusable (`ColorBlock.disabledColor`, Unity's default: 200, 200, 200, 128).
        if !valid && let Some(node) = find_mut(&mut root, &|n: &Node| n.name == "SaveSettings") {
            for image in &mut node.images {
                if let Some(color) = image.color.as_mut() {
                    let grey = 200.0 / 255.0;
                    color.r *= grey;
                    color.g *= grey;
                    color.b *= grey;
                    color.a *= 128.0 / 255.0;
                }
            }
        }
        // The button's own layer (SPEC-047 D1): the form is drawn without it, the picture goes over the form and the button over the picture.
        let button_layer = if form.refresh.is_some() {
            let mut only_button = root.clone();
            keep_only_named(&mut only_button, "ResetToPreview");
            if let Some(node) = find_mut(&mut root, &|n: &Node| n.name == "ResetToPreview") {
                set_active(node, false);
            }
            self.replay_replacement(
                "main_menu_scenario_editor",
                &is_saver,
                &only_button,
                ui,
                width,
                height,
                metrics,
                43_150,
            )
            .map(centred)
        } else {
            None
        };
        let layer = self.replay_replacement(
            "main_menu_scenario_editor",
            &is_saver,
            &root,
            ui,
            width,
            height,
            metrics,
            43_100,
        );
        let Some(layer) = layer.map(centred) else {
            return;
        };
        // The picture of the world inside the preview frame (the `Image` is inset by 10).
        // Derive the box from the actual preview frame emitted by `replay_replacement` so
        // it stays centred inside the border at any aspect ratio or UI scale.
        let preview_frame = layer.draws.iter().rev().find_map(|draw| match draw {
            UiDraw::NineSlice { pos, size, .. }
                if (size.x - size.y).abs() <= 2.0 * scale && size.x >= 200.0 * scale =>
            {
                Some((*pos, *size))
            }
            _ => None,
        });
        frame.draws.extend(layer.draws);
        if let Some(texture) = form.picture.as_ref() {
            let inset = 10.0 * scale;
            let (pos, size) = preview_frame.map_or_else(
                || {
                    (
                        Vec2::new(
                            (preview_x + 10.0 + dx) * scale,
                            (content_top + 38.1 + dy) * scale,
                        ),
                        Vec2::new(380.0 * scale, 380.0 * scale),
                    )
                },
                |(frame_pos, frame_size)| {
                    (
                        Vec2::new(frame_pos.x + inset, frame_pos.y + inset),
                        Vec2::new(
                            (frame_size.x - 2.0 * inset).max(1.0),
                            (frame_size.y - 2.0 * inset).max(1.0),
                        ),
                    )
                },
            );
            frame.draws.push(UiDraw::Pixels {
                texture: std::sync::Arc::clone(texture),
                pos,
                size,
            });
        }
        // The click area is the rectangle the button is drawn in (it is not `refresh_rect` when the UI scale is not 1).
        let mut refresh_drawn: Option<(Vec2, Vec2)> = None;
        if let Some(button) = button_layer {
            refresh_drawn = button.draws.iter().find_map(|draw| match draw {
                UiDraw::NineSlice { pos, size, .. } | UiDraw::Image { pos, size, .. }
                    if (size.x - refresh_rect[2] * scale).abs() <= 2.0 * scale
                        && (size.y - refresh_rect[3] * scale).abs() <= 2.0 * scale =>
                {
                    Some((*pos, *size))
                }
                _ => None,
            });
            frame.draws.extend(button.draws);
        }
        let hit = |frame: &mut UiFrame, id: UiId, rect: [f32; 4], action: UiAction| {
            frame.hit(
                id,
                Vec2::new((rect[0] + dx) * scale, (rect[1] + dy) * scale),
                Vec2::new(rect[2] * scale, rect[3] * scale),
                action,
            );
        };
        let first = form.first_hit;
        hit(
            frame,
            first,
            [details_x, content_top + 28.1, details_w, 35.4],
            form.actions[0],
        );
        hit(
            frame,
            first + 1,
            [
                details_x,
                content_top + description_y + 28.1,
                details_w,
                panel_bottom - 25.0 - content_top - description_y - 28.1,
            ],
            form.actions[1],
        );
        if valid {
            hit(frame, first + 2, save_rect, form.actions[2]);
        }
        hit(frame, first + 3, back_rect, form.actions[3]);
        if let Some(refresh) = form.refresh {
            match refresh_drawn {
                Some((pos, size)) => frame.hit(first + 4, pos, size, refresh),
                None => hit(frame, first + 4, refresh_rect, refresh),
            }
        }
    }

    /// Builds the exact game title menu (or settings menu) without an in-world
    /// `App`. Used by the interactive title screen and `--menu --screenshot`.
    #[must_use]
    pub fn build_menu_frame(
        &self,
        settings: bool,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
    ) -> Option<UiFrame> {
        let session = if settings {
            self.menu_settings.as_ref()
        } else {
            self.menu_title.as_ref()
        }?;
        let session = filter_menu_session(session);
        let session_name = if settings {
            "main_menu_settings"
        } else {
            "main_menu_title"
        };
        Some(self.build_session_frame(session_name, &session, None, metrics, ui, width, height))
    }

    /// World/pixel rectangles of the five menu buttons we wire to actions.
    /// Order matches the game's main menu: Continue, New, Load, Bibite
    /// Library (`Editor` node), Settings, Achievements, Additional Tools
    /// (`Section/More`), Credits, Quit.
    #[must_use]
    pub fn menu_button_rects(&self, width: f32, height: f32) -> Vec<(Vec2, Vec2)> {
        let Some(session) = self.menu_title.as_ref() else {
            return Vec::new();
        };
        let scale = UiFrame::scaler(width, height);
        let paths = [
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/Continue",
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/NewSim",
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/LoadSim",
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/Editor",
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/Settings",
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/Section/Achievements",
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/Section/More",
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/Section/Credits",
            "UI/WelcomeScreen/Main Holder/ButtonsPanel/Quit",
        ];
        paths
            .iter()
            .filter_map(|path| compose_path(session, path))
            .map(|rect| {
                (
                    Vec2::new(rect.pos.x * scale, rect.pos.y * scale),
                    Vec2::new(rect.size.x * scale, rect.size.y * scale),
                )
            })
            .collect()
    }

    /// `true` when the frame will use the selected-bibite session (expanded
    /// Stats panel); the caller must then skip the curated inspector overlay.
    #[must_use]
    pub fn uses_inspector_session(&self, app: &App) -> bool {
        app.selection.is_some() && self.tab_session(app.inspector_tab).is_some()
    }

    /// Runtime session for one inspector tab, when captured.
    #[must_use]
    pub fn tab_session(&self, tab: InspectorTab) -> Option<&RuntimeSession> {
        match tab {
            InspectorTab::Stats => self.inspector_session.as_ref(),
            InspectorTab::Genes => self.genes_session.as_ref(),
            InspectorTab::Biology => self.biology_session.as_ref(),
            InspectorTab::Brain => self.brain_session.as_ref(),
        }
    }

    /// Every captured active control across all runtime sessions, with its
    /// composed screen rect at `width`x`height`.
    #[allow(dead_code)] // P0 registry consumed by the framework follow-up
    #[must_use]
    pub fn controls(&self, width: f32, height: f32) -> Vec<RuntimeControl> {
        self.controls_in(width, height, false)
    }

    /// [`Self::controls`] over every session of the dump: the ones parsed on first use (`lazy_sessions`) are parsed now.
    #[must_use]
    #[allow(dead_code)] // the registry audit in the tests
    pub fn controls_all(&self, width: f32, height: f32) -> Vec<RuntimeControl> {
        self.controls_in(width, height, true)
    }

    fn controls_in(&self, width: f32, height: f32, with_lazy: bool) -> Vec<RuntimeControl> {
        let mut out = Vec::new();
        for (name, session) in self.named_sessions() {
            collect_session_controls(&name, session, width, height, &mut out);
        }
        if with_lazy {
            for name in self.lazy_sessions.keys() {
                if let Some(session) = self.session_by_name(name) {
                    collect_session_controls(name, session, width, height, &mut out);
                }
            }
        }
        // Some canvas captures expose the same node through more than one root
        // object; keep one registry entry per stable id, preferring the copy
        // that carries captured value/action metadata.
        let mut by_id: std::collections::BTreeMap<u64, RuntimeControl> =
            std::collections::BTreeMap::new();
        for mut control in out.drain(..) {
            match by_id.entry(control.id) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(control);
                }
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    let existing = entry.get_mut();
                    if existing.value.is_none() {
                        existing.value = control.value.take();
                    }
                    if existing.action.is_none() {
                        existing.action = control.action.take();
                    }
                    if existing.binding.is_none() {
                        existing.binding = control.binding;
                    }
                }
            }
        }
        out.extend(by_id.into_values());
        for control in &out {
            if control.action.is_none() && control.binding.is_none() {
                log_unmapped_control(control);
            }
        }
        out
    }

    /// Controls for one named session (empty when the session is absent).
    #[must_use]
    #[allow(dead_code)] // P0 registry consumed by the framework follow-up
    pub fn session_controls(&self, session: &str, width: f32, height: f32) -> Vec<RuntimeControl> {
        self.controls(width, height)
            .into_iter()
            .filter(|control| control.session == session)
            .collect()
    }

    #[allow(dead_code)]
    fn named_sessions(&self) -> Vec<(String, &RuntimeSession)> {
        let mut sessions = Vec::new();
        if !self.native {
            sessions.push(("default_world".to_owned(), &self.session));
        }
        if let Some(session) = &self.inspector_session {
            sessions.push(("default_world_inspector".to_owned(), session));
        }
        if let Some(session) = &self.genes_session {
            sessions.push(("default_world_genes".to_owned(), session));
        }
        if let Some(session) = &self.biology_session {
            sessions.push(("default_world_biology".to_owned(), session));
        }
        if let Some(session) = &self.brain_session {
            sessions.push(("default_world_brain".to_owned(), session));
        }
        if let Some(session) = &self.menu_title {
            sessions.push(("main_menu_title".to_owned(), session));
        }
        if let Some(session) = &self.menu_settings {
            sessions.push(("main_menu_settings".to_owned(), session));
        }
        for (name, session) in &self.extra_sessions {
            sessions.push((name.clone(), session));
        }
        sessions
    }

    /// Named session lookup (fixed + functional/extra captures).
    #[must_use]
    pub fn session_by_name(&self, name: &str) -> Option<&RuntimeSession> {
        if let Some((_, session)) = self
            .named_sessions()
            .into_iter()
            .find(|(candidate, _)| candidate == name)
        {
            return Some(session);
        }
        let (file, cell) = self.lazy_sessions.get(name)?;
        cell.get_or_init(|| match load_session_file(file) {
            // The Calibration page of the Settings screens is the Game page's capture made over.
            Ok(mut session) => {
                if let Some(page) = crate::settings_pages::page_named(name)
                    && !crate::settings_pages::make_page(&mut session, page)
                {
                    eprintln!("ui: session {name}: the Game page's capture has not the parts of the Calibration page");
                    None
                } else {
                    Some(session)
                }
            }
            Err(error) => {
                eprintln!("ui: session {name}: {error}");
                None
            }
        })
        .as_ref()
    }

    /// All session names present in the dump.
    #[must_use]
    pub fn session_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .named_sessions()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        names.extend(self.lazy_sessions.keys().cloned());
        names
    }

    /// Hotkey reference blocks captured on the Settings/Hotkeys page. The
    /// current atlas stores the full hotkey list as text on one scroll view,
    /// so this exposes its path and lines without inventing per-key controls.
    #[allow(dead_code)] // settings panel follow-up
    #[must_use]
    pub fn hotkey_blocks(&self, session: &str) -> Vec<HotkeyBlock> {
        let Some(session) = self.session_by_name(session) else {
            return Vec::new();
        };
        let mut blocks = Vec::new();
        for root in active_canvas_roots(session) {
            collect_hotkey_blocks(root, &mut blocks);
        }
        blocks
    }

    /// Builds a frame for any named session (functional menu/tool panels).
    #[must_use]
    pub fn build_named_session_frame(
        &self,
        name: &str,
        ui: &UiAssets,
        width: f32,
        height: f32,
    ) -> Option<UiFrame> {
        let session = self.session_by_name(name)?;
        Some(self.build_session_frame(name, session, None, None, ui, width, height))
    }

    /// Builds a menu-like session without gameplay/loading canvases.
    #[must_use]
    pub fn build_menu_like_session_frame(
        &self,
        name: &str,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
    ) -> Option<UiFrame> {
        let session = self.session_by_name(name)?;
        let filtered = filter_menu_session(session);
        Some(self.build_session_frame(name, &filtered, None, metrics, ui, width, height))
    }

    /// Builds a named session using game SDF advances for text layout.
    #[must_use]
    pub fn build_named_session_frame_with_metrics(
        &self,
        name: &str,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: &crate::text_sdf::SdfFonts,
    ) -> Option<UiFrame> {
        let session = self.session_by_name(name)?;
        Some(self.build_session_frame(name, session, None, Some(metrics), ui, width, height))
    }

    fn sessions(&self) -> impl Iterator<Item = &RuntimeSession> {
        [
            Some(&self.session),
            self.inspector_session.as_ref(),
            self.genes_session.as_ref(),
            self.biology_session.as_ref(),
            self.brain_session.as_ref(),
            self.menu_title.as_ref(),
            self.menu_settings.as_ref(),
        ]
        .into_iter()
        .flatten()
    }

    fn frame_session(&self, app: &App) -> &RuntimeSession {
        if app.inspector_visible()
            && let Some(session) = self.tab_session(app.inspector_tab)
        {
            session
        } else {
            &self.session
        }
    }

    #[allow(clippy::too_many_arguments)] // layout inputs stay explicit
    fn build_session_frame(
        &self,
        session_name: &str,
        session: &RuntimeSession,
        app: Option<&App>,
        metrics: Option<&crate::text_sdf::SdfFonts>,
        ui: &UiAssets,
        width: f32,
        height: f32,
    ) -> UiFrame {
        self.build_session_frame_filtered(
            session_name,
            session,
            app,
            metrics,
            ui,
            width,
            height,
            None,
            100,
            None,
        )
    }

    /// Paths that are active in `name` but not in the base world session (and
    /// not part of the inspector panels): the panel a toolbar button opens.
    fn overlay_paths(&self, name: &str, root: &str) -> Option<HashSet<String>> {
        self.overlay_paths_under(name, &[root])
    }

    /// [`Self::overlay_paths`] for several roots at once.
    fn overlay_paths_under(&self, name: &str, roots: &[&str]) -> Option<HashSet<String>> {
        let session = self.session_by_name(name)?;
        let mut base = Vec::new();
        for canvas in &self.session.canvases {
            collect_active_paths(canvas, &mut base);
        }
        let base: HashSet<String> = base.into_iter().collect();
        let mut extra = Vec::new();
        for canvas in &session.canvases {
            collect_active_paths(canvas, &mut extra);
        }
        Some(
            extra
                .into_iter()
                .filter(|path| !base.contains(path) && roots.iter().any(|root| path.contains(root)))
                .collect(),
        )
    }

    /// What the canvas `reference` does to the scenario editor's places (see `scenario_editor::EditorReflow`): the layout's solution for the nodes they follow.
    pub(crate) fn editor_reflow(&self, reference: Vec2) -> crate::scenario_editor::EditorReflow {
        let paths = self.reflow_paths("main_menu_scenario_editor", reference);
        let delta = |suffix: &str| paths.delta(suffix).unwrap_or([0.0; 4]);
        let line = delta("/ZonePreview/Estimation/Line");
        crate::scenario_editor::EditorReflow {
            list: delta("/Holder/Panels/SimTab/Scroll View"),
            right_dx: delta("/Right Side Buttons/StartButton")[0],
            challenge_dx: delta("/LeftSide Buttons/ChallengeOptions")[0],
            preview: delta("/Preview Holder/ZonePreview"),
            estimation_dx: [line[0], line[0] + line[2]],
            estimation_dy: line[1],
        }
    }

    /// What the canvas `reference` gives the screen the viewer fills with nodes of its own (`source`: the captured session it is made from), by path.
    pub(crate) fn reflow_paths(
        &self,
        source: &str,
        reference: Vec2,
    ) -> crate::ui_layout::PathRects {
        self.session_by_name(source)
            .map(|session| {
                crate::ui_layout::solve_by_path(
                    &active_canvas_roots(session),
                    [reference.x, reference.y],
                )
            })
            .unwrap_or_default()
    }

    /// The rectangles of the chrome of a generated screen (`session`, the copy the viewer replays) in the canvas `reference`: the ones its captured
    /// original has there. The rows, the scroll bars' handles and the texts the viewer places itself are left out.
    fn reflowed_chrome(
        &self,
        source: &str,
        session: &RuntimeSession,
        reference: Vec2,
    ) -> crate::ui_layout::Relaid {
        let paths = self.reflow_paths(source, reference);
        paths.relaid_for(&active_canvas_roots(session), &|node| {
            node.path.contains("/Content/")
                || node.path.ends_with("/Content")
                || node.path.ends_with("/Sliding Area/Handle")
                || node.path.contains("/Estimation/")
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn build_session_frame_filtered(
        &self,
        session_name: &str,
        session: &RuntimeSession,
        app: Option<&App>,
        metrics: Option<&crate::text_sdf::SdfFonts>,
        ui: &UiAssets,
        width: f32,
        height: f32,
        only: Option<&HashSet<String>>,
        first_hit: UiId,
        menu: Option<&crate::menu::MenuState>,
    ) -> UiFrame {
        let scale = UiFrame::scaler(width, height);
        // The canvas is `CanvasScaler.scaleFactor` = totalScale pixels per unit, so it is the window over that (1920 x 1080 only at the capture's
        // window): the corner-anchored panels follow its edges.
        let reference = Vec2::new(width / scale, height / scale);
        let mut frame = UiFrame::new(scale);
        // The Stats panel follows the state of the target (parents, traits, egg, dead): see `stats_states`.
        let stats = match (session_name, app) {
            ("default_world_inspector", Some(app)) => crate::stats_states::StatsState::of(app)
                .and_then(|(state, texts)| {
                    fn find(node: &Node) -> Option<&Node> {
                        if node.path.ends_with("/BibitePanels/StatsPanel") {
                            return Some(node);
                        }
                        node.children.iter().find_map(find)
                    }
                    let panel = session.canvases.iter().find_map(find)?;
                    let fonts = metrics.or_else(|| crate::stats_states::fallback_fonts(&ui.root));
                    Some(crate::stats_states::StatsLayout::new(
                        panel, &state, &texts, fonts,
                    ))
                }),
            _ => None,
        };
        // A canvas that is not the capture's (a window of another shape, another UI scale): every captured rectangle is laid out again for it.
        // (The two screens the viewer fills with nodes of its own - the in-world settings panel's rows and the scenario editor's - are laid out from the
        // capture they are made from: their chrome takes the rectangles it has there and the rows are placed by the lists' geometry, see `reflowed_chrome`.)
        let relaid = if let Some(source) = generated_screen_source(session_name) {
            self.reflowed_chrome(source, session, reference)
        } else {
            crate::ui_layout::relayout(&active_canvas_roots(session), [reference.x, reference.y])
        };
        // The menu's lists, their scroll bars and what they scroll follow the scroll view of the screen to where this canvas puts it.
        if let Some(menu) = menu {
            // (A screen built from several sessions: only the one that holds the scroll view says where it is.)
            if relaid.is_empty() {
                menu.set_list_delta([0.0; 4]);
                menu.set_tps_delta([0.0; 4]);
            } else {
                if let Some(suffix) = menu_scroll_view_suffix(menu)
                    && let Some(delta) = node_delta(session, suffix, &relaid, reference)
                {
                    menu.set_list_delta(delta);
                }
                if menu.view() == crate::menu::MenuView::NewGame
                    && let Some(delta) =
                        node_delta(session, "/RightGroup/ParametersPanel", &relaid, reference)
                {
                    menu.set_tps_delta(delta);
                }
            }
        }
        let mut context = FrameContext {
            relaid: (!relaid.is_empty()).then_some(&relaid),
            live_boxes: std::collections::HashMap::new(),
            ui,
            app,
            metrics,
            session: session_name.to_owned(),
            frame: &mut frame,
            scale,
            reference,
            emitted: 0,
            next_hit: first_hit,
            last_gene: None,
            only,
            toggle_on: None,
            toggle_meta: None,
            menu,
            setting_row: None,
            slider_track: None,
            local_scale: 1.0,
            details_shift: 0.0,
            scroll_clip: None,
            shift: [None; 2],
            depth: 0,
            stats,
            brain: match (session_name, app) {
                ("default_world_brain", Some(app)) => {
                    fn find(node: &Node) -> Option<&Node> {
                        if node.path.ends_with("/BibitePanels/BrainPanel") {
                            return Some(node);
                        }
                        node.children.iter().find_map(find)
                    }
                    app.inspector_brain
                        .as_ref()
                        .filter(|state| {
                            Some(state.target) == app.selection.as_ref().map(|panel| panel.target)
                        })
                        .zip(session.canvases.iter().find_map(find))
                        .map(|(state, capture)| {
                            let fonts =
                                metrics.or_else(|| crate::stats_states::fallback_fonts(&ui.root));
                            crate::inspector_brain::panel_layout(
                                capture,
                                state,
                                &|_, node| {
                                    node.texts
                                        .first()
                                        .map(|text| live_text(app, node, text, &mut None))
                                },
                                fonts,
                            )
                        })
                }
                _ => None,
            },
        };
        for root in active_canvas_roots(session) {
            if session_name.contains("menu")
                && (root.path.eq_ignore_ascii_case("BackGround")
                    || (menu.is_none() && root.path.contains("LoadingPanel")))
            {
                continue;
            }
            if !is_canvas(root) {
                // Plain RectTransform wrappers (world-space helpers) are not
                // screen UI; skip them.
                continue;
            }
            let composed = compose_root(root, context.reference, self.semantics);
            if composed.size.x > context.reference.x * 4.0
                || composed.size.y > context.reference.y * 4.0
            {
                // World-space/full-world wrappers (e.g. WeightDisplayHolder).
                continue;
            }
            emit_node(&mut context, root, composed, self.semantics);
        }
        if app.is_some() && only.is_none() {
            emit_ruler(&mut context, self, session);
        }
        context.frame.draws.shrink_to_fit();
        context.frame.hits.shrink_to_fit();
        context.frame.actions.shrink_to_fit();
        frame
    }
}

/// What the scenario saver's form shows (`UiRuntime::emit_saver_form`).
struct SaverForm<'a> {
    /// The typed name.
    name: &'a str,
    /// The typed description.
    description: &'a str,
    /// The field with the focus (0 the name, 1 the description).
    focus: u8,
    /// The caret of the field with the focus.
    caret: crate::text_field::Caret,
    /// Why the name cannot be used: `"invalid"` or `"official"`.
    problem: Option<&'static str>,
    /// A user scenario of this name exists.
    exists: bool,
    /// The picture of the world, when the form shows one.
    picture: Option<std::sync::Arc<crate::ui::UiTexture>>,
    /// What the name field, the description field, Save and the exit button do.
    actions: [UiAction; 4],
    /// The first click-area id of the form's four controls.
    first_hit: UiId,
    /// The refresh control of the preview (`ResetToPreview`: the world's saver and the title editor's, SPEC-043 D5).
    refresh: Option<UiAction>,
}

/// Title, text and button labels (dismiss first, accept second) of a confirmation, exactly as
/// the game's `DisplayChoiceDialog` / `DisplayActionWarning` calls give them.
fn confirm_texts(
    kind: &crate::app::ConfirmKind,
    zone_name: &str,
) -> (&'static str, String, [&'static str; 2]) {
    use crate::app::ConfirmKind;
    match kind {
        // `ZoneSettingsHandle.DeleteZone` and `ZonesEditorPanel.DeleteAllZones`.
        ConfirmKind::DeleteZone(_) => (
            "Delete Zone",
            format!("Are you sure you want to delete {zone_name}?\nYou will lose all data"),
            ["Cancel", "YES"],
        ),
        ConfirmKind::ClearZones => (
            "Delete All Zones",
            "Are you sure you want to delete all zones? You will lose all data".to_owned(),
            ["Cancel", "YES"],
        ),
        // `SettingsChangerHandle.DeleteChanger` and `SettingsChangersEditor.DeleteAllChangers`.
        ConfirmKind::DeleteAnimator(_) => (
            "Delete Settings Animator",
            format!("Are you sure you want to delete {zone_name}?\nYou will lose all data"),
            ["Cancel", "YES"],
        ),
        ConfirmKind::ClearAnimators => (
            "Delete All Settings Animators",
            "Are you sure you want to delete all settings animators? You will lose all data".to_owned(),
            ["Cancel", "YES"],
        ),
        ConfirmKind::KillHalf => (
            "Killing half the population",
            "You're about to kill half of all bibites (each bibites will have a 50% chance of being killed, results may vary).\nAre you sure???".to_owned(),
            ["Cancel", "YES"],
        ),
        ConfirmKind::ClearDefaultBibites => (
            "Delete All Default Bibites",
            "Are you sure you want to delete all default bibites? You will lose all data.".to_owned(),
            ["Cancel", "YES"],
        ),
        ConfirmKind::RemoveHalfPellets => (
            "Removing half of all pellets",
            "You're about to remove half of all pellets (each pellet will have a 50% chance of being removed, results may vary). Depending on your numbers of pellets the screen might freeze a little while doing so.\nAre you sure???".to_owned(),
            ["Cancel", "YES"],
        ),
        ConfirmKind::OverwriteScenario(_) => (
            "Warning",
            "A scenario with this name already exists.\nContinuing will overwrite the previous scenario with this one.\nAre you sure?".to_owned(),
            ["Cancel", "YES"],
        ),
        ConfirmKind::OverwriteSave(_) => (
            "Are you SURE???",
            "You are about to delete a previous save file, are you sure you want to do this?".to_owned(),
            ["Cancel", "OK"],
        ),
        ConfirmKind::DeleteSave(_) => (
            "Deleting Save File",
            "Are you sure you want to delete this save file?".to_owned(),
            ["Cancel", "Yes"],
        ),
        // `SpeciesInfoPanel.PruneSpecies`.
        ConfirmKind::PruneSpecies(_) => (
            crate::warnings::ActionWarning::PruneSpecies.shown_title(),
            crate::warnings::ActionWarning::PruneSpecies.text().to_owned(),
            ["Cancel", crate::warnings::ActionWarning::PruneSpecies.proceed_label()],
        ),
        ConfirmKind::RestartChallenge => (
            "Retry Challenge",
            "You will lose all progress on this challenge.\n\nAre you sure?".to_owned(),
            ["Cancel", "YES"],
        ),
        // No dialog in the game: the kill buttons act at once (kept for the fallback HUD).
        ConfirmKind::KillSelected => (
            "Kill",
            "Kill this bibite? Are you sure???".to_owned(),
            ["Cancel", "YES"],
        ),
    }
}

/// The bottom-left toolbar: (capture session of the open panel, panel root for the replay,
/// button path, panel path). The panels are `OnHoverShow` targets of their buttons.
const TOOLBAR: [(&str, &str, &str, &str); 3] = [
    (
        "main_world_tool_placer",
        "/BottomLeft/PlacerButton",
        "UICanvas/MainUI/Layer0/UI Buttons/BottomLeft/PlacerButton",
        "UICanvas/MainUI/Layer0/UI Buttons/BottomLeft/PlacerButton/Placers",
    ),
    (
        "main_world_tool_user_actions",
        "/BottomLeft/UserActions",
        "UICanvas/MainUI/Layer0/UI Buttons/BottomLeft/UserActions",
        "UICanvas/MainUI/Layer0/UI Buttons/BottomLeft/UserActions/container",
    ),
    (
        "main_world_tool_view",
        "/BottomLeft/ViewButton",
        "UICanvas/MainUI/Layer0/UI Buttons/BottomLeft/ViewButton",
        "UICanvas/MainUI/Layer0/UI Buttons/BottomLeft/ViewButton/VisibilityPanel",
    ),
];

/// Top-level active canvases (excluding canvases nested under another one).
/// Converts a native recapture node (`components` array) into the atlas node
/// shape used by the frame composer.
fn convert_native_node(value: &serde_json::Value, parent_active: bool) -> Node {
    let active_self = value
        .get("active_self")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let active = parent_active && active_self;
    let mut node = Node {
        name: value
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        path: value
            .get("path")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        // `activeSelf`: a node below an inactive one keeps its own flag (the Stats panel's egg section is captured inactive
        // and the layout solver needs to know which of its nodes the prefab itself has active).
        active: active_self,
        active_in_hierarchy: active,
        sibling_index: value
            .get("sibling_index")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0) as i32,
        rect: value
            .get("rect")
            .cloned()
            .and_then(|rect| serde_json::from_value(rect).ok())
            .unwrap_or_default(),
        native_rect: value.get("screen_bbox").and_then(|bbox| {
            let get = |key: &str| {
                bbox.get(key)
                    .and_then(serde_json::Value::as_f64)
                    .map(|v| v as f32)
            };
            Some([get("x0")?, get("y0")?, get("x1")?, get("y1")?])
        }),
        images: Vec::new(),
        texts: Vec::new(),
        canvas_scalers: Vec::new(),
        layouts: Vec::new(),
        layout: crate::ui_layout::LayoutInfo::default(),
        controls: Vec::new(),
        children: Vec::new(),
    };
    if let Some(components) = value
        .get("components")
        .and_then(serde_json::Value::as_array)
    {
        for component in components {
            convert_native_component(component, &mut node);
        }
    }
    if let Some(children) = value.get("children").and_then(serde_json::Value::as_array) {
        node.children = children
            .iter()
            .map(|child| convert_native_node(child, active))
            .collect();
    }
    node
}

/// Converts one captured component into the node's typed component lists.
fn convert_native_component(component: &serde_json::Value, node: &mut Node) {
    use serde_json::json;
    let kind = component
        .get("type")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    node.layout.absorb(kind, component);
    if kind == "UnityEngine.Canvas" {
        if let Ok(control) = serde_json::from_value::<ControlComponent>(component.clone()) {
            node.controls.push(control);
        }
    } else if kind == "UnityEngine.UI.CanvasScaler" {
        if let Ok(scaler) = serde_json::from_value::<CanvasScaler>(component.clone()) {
            node.canvas_scalers.push(scaler);
        }
    } else if kind.contains("Button")
        || kind.contains("Selectable")
        || kind.contains("Toggle")
        || kind.contains("Slider")
        || kind.contains("Scrollbar")
        || kind.contains("ScrollRect")
        || kind.contains("Dropdown")
        || kind.contains("InputField")
    {
        if let Ok(control) = serde_json::from_value::<ControlComponent>(component.clone()) {
            node.controls.push(control);
        }
    } else if kind.contains("Image") {
        let sprite = component
            .get("sprite")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let image = json!({
            "type": kind,
            "sprite": if sprite.is_empty() { serde_json::Value::Null } else { json!({ "name": sprite }) },
            "color": component.get("color").cloned().unwrap_or(serde_json::Value::Null),
            "image_type": component.get("image_type").cloned().unwrap_or(serde_json::Value::Null),
            "fill_method": component.get("fill_method").cloned().unwrap_or(serde_json::Value::Null),
            "fill_amount": component.get("fill_amount").cloned().unwrap_or(serde_json::Value::Null),
            "runtime_sprite_border": component.get("sprite_border").cloned().unwrap_or(serde_json::Value::Null),
            "sprite_ppu": component.get("sprite_pixels_per_unit").cloned().unwrap_or(serde_json::Value::Null),
            "disabled": component.get("enabled").and_then(serde_json::Value::as_bool) == Some(false),
        });
        if let Ok(image) = serde_json::from_value::<ImageComponent>(image) {
            node.images.push(image);
        }
    } else if kind.contains("TextMeshPro") {
        let font = component
            .get("font")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let text = json!({
            "type": kind,
            "text": component.get("text").cloned().unwrap_or(serde_json::Value::Null),
            "font": if font.is_empty() { serde_json::Value::Null } else { json!({ "name": font }) },
            "font_size": component.get("font_size").cloned().unwrap_or(serde_json::Value::Null),
            "alignment": component.get("alignment").cloned().unwrap_or(serde_json::Value::Null),
            "color": component.get("color").cloned().unwrap_or(serde_json::Value::Null),
            "word_wrap": component.get("word_wrap").cloned().unwrap_or(serde_json::Value::Null),
            "font_style": component.get("font_style").cloned().unwrap_or(serde_json::Value::Null),
            "text_style": component.get("text_style").cloned().unwrap_or(serde_json::Value::Null),
            "rich_text": component.get("rich_text").cloned().unwrap_or(serde_json::Value::Null),
            "character_spacing": component.get("character_spacing").cloned().unwrap_or(serde_json::Value::Null),
            "line_spacing": component.get("line_spacing").cloned().unwrap_or(serde_json::Value::Null),
            "margin": component.get("margin").cloned().unwrap_or(serde_json::Value::Null),
        });
        if let Ok(text) = serde_json::from_value::<TextComponent>(text) {
            node.texts.push(text);
        }
    }
}

/// A captured node deserialised straight into typed lists: each component is converted as
/// it is read, so no `serde_json::Value` tree of the whole (tens of MB) session is built.
#[derive(Default, Deserialize)]
struct StreamedNode {
    #[serde(default, deserialize_with = "null_string")]
    name: String,
    #[serde(default, deserialize_with = "null_string")]
    path: String,
    #[serde(default = "default_true")]
    active_self: bool,
    #[serde(default)]
    sibling_index: Option<i64>,
    #[serde(default, deserialize_with = "null_rect")]
    rect: RectTransform,
    #[serde(default)]
    screen_bbox: Option<StreamedBox>,
    #[serde(default, deserialize_with = "streamed_components")]
    components: StreamedComponents,
    #[serde(default, deserialize_with = "null_vec")]
    children: Vec<StreamedNode>,
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
struct StreamedBox {
    x0: Option<f64>,
    y0: Option<f64>,
    x1: Option<f64>,
    y1: Option<f64>,
}

/// The typed component lists of one node.
#[derive(Default)]
struct StreamedComponents {
    holder: Option<Box<Node>>,
}

fn streamed_components<'de, D>(deserializer: D) -> Result<StreamedComponents, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = StreamedComponents;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a component list")
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(StreamedComponents::default())
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(StreamedComponents::default())
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut holder = Node::default();
            while let Some(component) = seq.next_element::<serde_json::Value>()? {
                convert_native_component(&component, &mut holder);
            }
            Ok(StreamedComponents {
                holder: Some(Box::new(holder)),
            })
        }
    }
    deserializer.deserialize_any(Visitor)
}

impl StreamedNode {
    /// `active_in_hierarchy = parent_active && active_self`, as `convert_native_node` does; `active` is the node's own flag.
    fn finish(self, parent_active: bool) -> Node {
        let active = parent_active && self.active_self;
        let mut node = self
            .components
            .holder
            .map_or_else(Node::default, |holder| *holder);
        node.name = self.name;
        node.path = self.path;
        node.active = self.active_self;
        node.active_in_hierarchy = active;
        node.sibling_index = self.sibling_index.unwrap_or(0) as i32;
        node.rect = self.rect;
        node.native_rect = self.screen_bbox.and_then(|bbox| {
            Some([
                bbox.x0? as f32,
                bbox.y0? as f32,
                bbox.x1? as f32,
                bbox.y1? as f32,
            ])
        });
        node.children = self
            .children
            .into_iter()
            .map(|child| child.finish(active))
            .collect();
        node
    }
}

mod compose;
mod live_boxes;
mod menu_panels;
mod sub_settings;

pub use compose::*;
pub(crate) use menu_panels::*;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;

/// The captured session a generated screen is made from (`None`: the session is replayed as captured).
pub(crate) fn generated_screen_source(session_name: &str) -> Option<&'static str> {
    match session_name {
        "dyn_panel" => Some("main_world_dynamic_parameters"),
        "scenario_editor" => Some("main_menu_scenario_editor"),
        _ => None,
    }
}

#[cfg(test)]
mod reflow_tests;

#[cfg(test)]
mod inspector_live_tests;

#[cfg(test)]
mod title_hit_probe;

#[cfg(test)]
mod follow_cost_probe;

/// Leaves active only the node called `name`, its descendants and the chain of its ancestors (everything else of the tree is switched off), so that
/// a replay of the tree draws that one control (the ancestors keep their geometry and lose their pictures and texts).
fn keep_only_named(node: &mut Node, name: &str) -> bool {
    if node.name == name {
        crate::dyn_panel::set_active(node, true);
        return true;
    }
    let mut found = false;
    for child in &mut node.children {
        found |= keep_only_named(child, name);
    }
    node.active = found;
    node.active_in_hierarchy = found;
    // An ancestor stays only as the chain the button hangs from: it draws nothing of its own.
    node.images.clear();
    node.texts.clear();
    found
}
