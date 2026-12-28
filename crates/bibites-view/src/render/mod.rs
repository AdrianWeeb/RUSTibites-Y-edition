//! Rendering for the RUSTibites viewer.
//!
//! The module is deliberately tiny and dependency-light. It is split into three
//! parts:
//!
//! 1. [`Camera`] — the world→screen transform (world units are `f32`, the
//!    simulation's native unit; screen coordinates are logical pixels with `y`
//!    pointing down, matching every windowing/UI convention).
//! 2. A small **display list** ([`Scene`] / [`Primitive`]) extracted once per
//!    frame from the simulation state. Shapes are stored in *world* coordinates,
//!    so the two render backends below share exactly the same scene.
//! 3. Two backends:
//!    * [`draw_scene`] — draws the display list with `macroquad` for the
//!      interactive window;
//!    * [`render_scene`] — rasterises the same display list into an RGBA image
//!      in pure software (supersampled), which lets `cargo test -p
//!      bibites-view` and `--screenshot` verify rendering **without a display**.
//!
//! Text (HUD) is drawn by the app module through `macroquad`; the software
//! rasteriser intentionally only handles geometry (a font is the one thing that
//! would need an asset pipeline, and this alpha avoids one).
//!
//! Colour encoding is documented at each constant below. A bibite's skin colour
//! is `GenesToColor` of its `ColorR/G/B` pigment genes (not the genes themselves:
//! the basic bibite, 0.1 / 0.1 / 0.1, is light grey), converted to 8-bit sRGB. The
//! sprite art is one blue hue, so both backends recolour it with the same remap
//! (the tint's hue, the art's saturation times the tint's, the art's value): the
//! software rasteriser on the CPU, the window with [`GpuHueMaterial`].

pub mod assets;
pub mod blood_particles;
pub mod blood_sheet;
pub mod internals;
pub mod internals_shaders;
pub mod phero_particles;
pub mod preview;
pub mod skin;
pub mod sprite_export;
pub mod sprites;
pub mod tail_mesh;

use std::collections::{HashMap, VecDeque};

use bibites_core::body::{BibiteRecord, BodyMotion};
use bibites_core::ids::BibiteId;
use bibites_core::math::Vec2;
use bibites_core::pellet::MaterialKind;
use bibites_core::settings::{MaterialKind as ZoneMaterial, SpawnDistribution};
use bibites_core::tools::{RadTower, Tool, hue_to_rgb};
use bibites_core::world::World;

use crate::assets::{Atlas, GameAssets};
use crate::skin::{SkinParams, SkinTint};
use crate::tail_mesh::TailState;

// ---------------------------------------------------------------------------
// Colour palette
// ---------------------------------------------------------------------------

/// RGBA colour in 8-bit sRGB (the software rasteriser works in this space; it is
/// "good enough" for a viewer and needs no gamma conversion).
pub type Rgba = [u8; 4];

/// Outside the simulation square: near-black blue.
pub const BACKGROUND: Rgba = [8, 11, 16, 255];
/// Inside the simulation square: a slightly lighter "floor".
pub const WORLD_FILL: Rgba = [13, 18, 25, 255];
/// Simulation-square border.
pub const WORLD_BORDER: Rgba = [58, 76, 96, 255];
/// Background grid lines (subtle).
pub const GRID_LINE: Rgba = [23, 31, 41, 255];
/// Grid lines through the world origin (slightly brighter).
pub const GRID_AXIS: Rgba = [37, 49, 63, 255];
/// Grid spacing target in logical screen pixels.
pub const GRID_TARGET_PIXELS: f32 = 64.0;
/// Zone outline for plant zones.
pub const ZONE_PLANT_OUTLINE: Rgba = [62, 126, 84, 235];
/// Zone outline for meat zones (and zones with no material).
pub const ZONE_MEAT_OUTLINE: Rgba = [140, 72, 62, 235];
/// Empty zone fill (low alpha so pellets/bibites stay readable).
pub const ZONE_FILL_EMPTY: Rgba = [20, 36, 27, 40];
/// Full zone fill (alpha is the maximum; the actual alpha scales with biomass).
pub const ZONE_FILL_FULL: Rgba = [40, 112, 64, 80];

/// Plant pellets: fresh green.
pub const PLANT: Rgba = [74, 190, 96, 235];
/// Meat pellets: blood red.
pub const MEAT: Rgba = [204, 78, 62, 235];
/// Egg shell: warm bone.
pub const EGG: Rgba = [232, 216, 158, 245];
/// Aborting eggs: dull grey.
pub const EGG_ABORTING: Rgba = [135, 135, 130, 235];
/// Corpses: desaturated meat red.
pub const CORPSE: Rgba = [122, 74, 68, 235];
/// Selected bibite highlight.
pub const SELECTION: Rgba = [250, 250, 252, 245];

/// Bodies are drawn at 1.8× the collider's true size. The game's procedural
/// sprite is ~9 world units long for `d1Size = 1` while the capsule collider is
/// 5 × 7 units, so scaling up is *closer* to the artwork than drawing the raw
/// collider and keeps bibites legible at overview zoom.
pub const BODY_VISUAL_SCALE: f32 = 1.8;
/// Minimum on-screen radius (logical px) for a bibite body. Keeps the population
/// visible when the whole world is fitted on screen.
pub const MIN_BODY_PIXELS: f32 = 1.1;
/// Minimum on-screen radius (logical px) for a pellet.
pub const MIN_PELLET_PIXELS: f32 = 0.85;
/// A bibite whose body is under this many pixels long is drawn as one dot (see [`Dot`]): its parts are a pixel across or less.
pub const BIBITE_DOT_PIXELS: f32 = 2.5;
/// A bibite whose body is under this many pixels long is drawn as its body sprite alone: its mouth, eyes and arms are a pixel or two each.
pub const BIBITE_BODY_ONLY_PIXELS: f32 = 6.0;
/// A pellet whose sprite would be under this many pixels across is a dot (a sprite is drawn a pixel across at the least, so it looks the same).
pub const PELLET_DOT_PIXELS: f32 = 2.0;
/// A particle (a pheromone diamond's diagonal, a blood pixel's side) under this many pixels across is a dot.
pub const PARTICLE_DOT_PIXELS: f32 = 1.5;
/// Egg visual radius in world units per unit of the child's `SizeRatio` gene.
/// The egg sprite is not part of the simulation state, so this is a deliberate
/// visual approximation.
pub const EGG_RADIUS_PER_SIZE_GENE: f32 = 3.0;
/// Pheromone spot radius in world units. The simulation stores a sensed
/// strength, not a geometry radius, so this is a visual approximation.
#[allow(dead_code)]
pub const PHEROMONE_RADIUS: f32 = 6.0;

// ---------------------------------------------------------------------------
// Camera
// ---------------------------------------------------------------------------

/// Game `CameraManager.CameraZoom` wheel ratio: `delta / 10 * scrollSpeed`.
#[must_use]
pub fn wheel_zoom_ratio(wheel: f32, scroll_speed: f32) -> f32 {
    wheel / 10.0 * scroll_speed
}

/// Orthographic size (half visible height, world units) for a zoom.
#[must_use]
pub fn zoom_to_ortho(zoom: f32, screen_height: f32) -> f32 {
    screen_height / (2.0 * zoom.max(1e-6))
}

/// Zoom (pixels per world unit) for an orthographic size.
#[must_use]
pub fn ortho_to_zoom(ortho: f32, screen_height: f32) -> f32 {
    screen_height / (2.0 * ortho.max(1e-6))
}

/// Game clamp: `[5, max(250, 2*simulationSize)]`.
#[must_use]
pub fn clamp_ortho_size(ortho: f32, simulation_size: f32) -> f32 {
    ortho.clamp(5.0, 250.0_f32.max(2.0 * simulation_size))
}

/// Frame-rate independent exponential smoothing in log-zoom space.
#[must_use]
pub fn smooth_zoom(current: f32, target: f32, dt: f32, time_constant: f32) -> f32 {
    if current <= 0.0 || target <= 0.0 {
        return target.max(current);
    }
    let blend = 1.0 - (-dt.max(0.0) / time_constant.max(1e-3)).exp();
    current * (target / current).powf(blend)
}

/// Orthographic top-down camera.
///
/// * `center` — world position shown at the middle of the viewport.
/// * `zoom` — logical screen pixels per world unit.
/// * `screen` — viewport size in logical pixels.
///
/// World `y` points up (simulation convention), screen `y` points down, so the
/// transform negates `y`. The public methods are the *only* places that convert;
/// both render backends use them, which keeps window and screenshot identical.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// World position at the viewport centre.
    pub center: Vec2,
    /// Logical screen pixels per world unit.
    pub zoom: f32,
    /// Viewport size in logical pixels (`x` = width, `y` = height).
    pub screen: Vec2,
}

impl Camera {
    /// Smallest allowed zoom (zoomed all the way out).
    pub const MIN_ZOOM: f32 = 1e-5;
    /// Largest allowed zoom (a few world units across the viewport).
    pub const MAX_ZOOM: f32 = 512.0;

    /// Creates a camera looking at `center` with `zoom` pixels per world unit.
    #[must_use]
    pub fn new(center: Vec2, zoom: f32, screen: Vec2) -> Self {
        Self {
            center,
            zoom: zoom.clamp(Self::MIN_ZOOM, Self::MAX_ZOOM),
            screen,
        }
    }

    /// Fits the world bounds into the viewport, leaving `margin` screen pixels on
    /// each side.
    #[must_use]
    pub fn fit(min: Vec2, max: Vec2, screen: Vec2, margin: f32) -> Self {
        let usable = Vec2::new(
            (screen.x - 2.0 * margin).max(1.0),
            (screen.y - 2.0 * margin).max(1.0),
        );
        let extent = max - min;
        let zoom_x = usable.x / extent.x.max(1e-3);
        let zoom_y = usable.y / extent.y.max(1e-3);
        Self::new((min + max) * 0.5, zoom_x.min(zoom_y), screen)
    }

    /// Converts a world position to logical screen pixels.
    #[must_use]
    pub fn world_to_screen(&self, world: Vec2) -> Vec2 {
        Vec2::new(
            (world.x - self.center.x) * self.zoom + self.screen.x * 0.5,
            (self.center.y - world.y) * self.zoom + self.screen.y * 0.5,
        )
    }

    /// Converts logical screen pixels back to a world position.
    #[must_use]
    pub fn screen_to_world(&self, screen: Vec2) -> Vec2 {
        Vec2::new(
            self.center.x + (screen.x - self.screen.x * 0.5) / self.zoom,
            self.center.y - (screen.y - self.screen.y * 0.5) / self.zoom,
        )
    }

    /// World-space rectangle currently visible (plus `margin` world units).
    #[must_use]
    pub fn visible_world(&self, margin: f32) -> (Vec2, Vec2) {
        let a = self.screen_to_world(Vec2::ZERO);
        let b = self.screen_to_world(self.screen);
        (
            Vec2::new(a.x.min(b.x) - margin, a.y.min(b.y) - margin),
            Vec2::new(a.x.max(b.x) + margin, a.y.max(b.y) + margin),
        )
    }

    /// Zooms by `factor` while keeping the world point under `screen_point`
    /// stationary (wheel-zoom behaviour).
    pub fn zoom_at(&mut self, screen_point: Vec2, factor: f32) {
        let anchor = self.screen_to_world(screen_point);
        self.zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        let moved = self.screen_to_world(screen_point);
        self.center += anchor - moved;
    }

    /// Pans by a screen-pixel delta (right-drag moves the world with the cursor).
    pub fn pan_screen(&mut self, delta: Vec2) {
        self.center.x -= delta.x / self.zoom;
        self.center.y += delta.y / self.zoom;
    }

    /// Changes the viewport size, re-fitting if the camera was never shown yet.
    pub fn set_screen(&mut self, screen: Vec2) {
        self.screen = Vec2::new(screen.x.max(1.0), screen.y.max(1.0));
    }
}

// ---------------------------------------------------------------------------
// Display list
// ---------------------------------------------------------------------------

/// One sprite draw's procedural tail warp (Body layer only).
///
/// The game's `ProceduralSpriteController` bends the body sprite's lower rows
/// with `_MiddleSegmentAngle`/`_TailAngle`; the renderer reproduces that as a
/// per-row affine warp of the sprite UVs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TailWarp {
    /// `_MiddleSegmentAngle` in radians (top of the tail region).
    pub angle0: f32,
    /// `_TailAngle` in radians (tip of the tail region).
    pub angle1: f32,
    /// Row (0..1 in sprite UV) where the deformation starts.
    pub bend_row: f32,
    /// Tail segment count/scale (`max(round(d1*12.5)*2+1, 13)`).
    pub size_scale: u32,
}

/// A thing too small to be drawn in parts (a bibite a couple of pixels long, a pellet, a particle): one square of one colour, at least a pixel across.
///
/// The display list keeps them in [`Scene::dots`], 20 bytes each, and refers to a run of them with one [`Primitive::Dots`]: a sprite primitive is a hundred
/// and some bytes, and a world zoomed out far enough to show a hundred thousand pellets wrote (and sorted, and cloned for the simulation thread) that many of
/// them every frame, then asked the window for a quad each, to draw what is a pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    /// World centre.
    pub center: Vec2,
    /// Half of the side, in world units (the dot is never drawn under a pixel across).
    pub half: f32,
    /// Fill colour (alpha blended).
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BibiteDrawItem {
    layer: u8,
    class: u8,
    atlas: u16,
    primitive: Primitive,
    sprite: bool,
}

/// One filled/stroked shape in world coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Primitive {
    /// A run of [`Scene::dots`]: `count` of them from `first`, drawn in order. (A run may be empty: [`Scene::open_dots`] reserves its place in the draw
    /// order before the dots are known.)
    Dots {
        /// Index in [`Scene::dots`] of the first dot of the run.
        first: u32,
        /// How many dots the run holds.
        count: u32,
    },
    /// Axis-aligned filled rectangle.
    Rect {
        /// Lower-left corner.
        min: Vec2,
        /// Upper-right corner.
        max: Vec2,
        /// Fill colour (alpha blended).
        color: Rgba,
    },
    /// Axis-aligned rectangle outline.
    RectOutline {
        /// Lower-left corner.
        min: Vec2,
        /// Upper-right corner.
        max: Vec2,
        /// Stroke width in world units.
        thickness: f32,
        /// Stroke colour.
        color: Rgba,
    },
    /// Filled disc.
    Circle {
        /// World centre.
        center: Vec2,
        /// World radius.
        radius: f32,
        /// Fill colour.
        color: Rgba,
    },
    /// Disc outline.
    CircleOutline {
        /// World centre.
        center: Vec2,
        /// World radius.
        radius: f32,
        /// Stroke width in world units.
        thickness: f32,
        /// Stroke colour.
        color: Rgba,
    },
    /// Filled annulus (ring zone).
    Ring {
        /// World centre.
        center: Vec2,
        /// Outer radius.
        outer: f32,
        /// Inner radius.
        inner: f32,
        /// Fill colour.
        color: Rgba,
    },
    /// Filled circular sector (the selected bibite's view cone).
    Sector {
        /// World centre.
        center: Vec2,
        /// World radius.
        radius: f32,
        /// Unit vector the sector is centred on (world space).
        facing: Vec2,
        /// Half of the opening angle in radians (`>= PI` fills the whole disc).
        half_angle: f32,
        /// Fill colour (alpha blended).
        color: Rgba,
    },
    /// A flat square turned 45 degrees (a pheromone particle: a quad mesh without a texture), alpha blended.
    Diamond {
        /// World centre.
        center: Vec2,
        /// Half of the diagonal, in world units.
        half_diagonal: f32,
        /// Fill colour.
        color: Rgba,
    },
    /// The experimental background's moving cells (`Shader Graphs/background` with `_ShowTexture` on, its own grid off): the game's pixel program over the
    /// whole view (its sprite is 500000 units wide), from the background colour toward the texture colour.
    BackgroundCells {
        /// `_Color`.
        color: Rgba,
        /// `_CellColor`.
        cell: Rgba,
    },
    /// The background grid (the end of `Shader Graphs/background`'s pixel program): lines every `fine_step` and `coarse_step` world units, as wide as
    /// their widths (a solid core and a soft edge a tenth of the half width), over the whole view. The fine lines' mask is the larger of its two
    /// directions less the coarse one's (a fine line under a coarse one is not there), so lines do not add up where they cross.
    GridLines {
        /// Distance between the fine lines.
        fine_step: f32,
        /// Width of a fine line (world units).
        fine_width: f32,
        /// Colour of the fine lines (the alpha is the line's opacity).
        fine_color: Rgba,
        /// Distance between the coarse lines.
        coarse_step: f32,
        /// Width of a coarse line (world units).
        coarse_width: f32,
        /// Colour of the coarse lines.
        coarse_color: Rgba,
    },
    /// A zone's fill (`Shader Graphs/PelletSpawnPoint`, read from its compiled pixel program): the fertility colour `rgb` at the alpha
    /// `opacity * saturate(100 * (1 - d)) * (0.5 + coefficient * (0.5 - d^2))`, where `d` is the distance from the centre over the radius (for a
    /// ring `inside` is its inner radius over the outer, and `d` the distance from the ring's middle over its half width): a centric zone fades
    /// from `opacity` at its centre to nothing at its rim, an exterior one the other way, a flat one is `opacity / 2` all over.
    ZoneDisc {
        /// World centre.
        center: Vec2,
        /// World radius.
        radius: f32,
        /// The fertility colour (the shader's `_fertilityColor`).
        rgb: [u8; 3],
        /// `_Opacity`.
        opacity: f32,
        /// `_PelletSpawnCoefficient` (+1 centric and ring, -1 exterior, 0 flat).
        coefficient: f32,
        /// `_insideRadius` of a ring (the shader's `_Ring`), `None` for a disc.
        inside: Option<f32>,
    },
    /// A sprite that turns by itself (`Utility.UnscaledRotation`: the colour killer's crystal turns `rate` times a second on the real clock): the rotation is
    /// worked out when it is drawn ([`effect_time`]), so it moves every frame whatever the rate the scene is published at.
    Spinner {
        /// The art.
        sprite: crate::assets::SpriteRef,
        /// World position of the pivot.
        anchor: Vec2,
        /// World size.
        size: Vec2,
        /// Pivot within the sprite.
        pivot: Vec2,
        /// Tint.
        tint: Rgba,
        /// Turns per second (counter-clockwise when positive).
        turns: f32,
    },
    /// A radiation tower's area (`RadioArea`, `Shader Graphs/radioZone`): animated value noise on a grid of 5-unit cells over the square of side `2 * radius`
    /// round `center`, drawn by the game's own pixel program ([`radio_cells`]; its time is [`effect_time`]).
    RadioField {
        /// World centre.
        center: Vec2,
        /// World radius (`_size` is twice this).
        radius: f32,
    },
    /// The microscope shade outside the world (`Shader Graphs/microscopeShade`): black with an alpha of `saturate((|p| - start) / fade)` at the world point `p`.
    MicroscopeShade {
        /// `_ShadeStart` (1.5 x the simulation size).
        start: f32,
        /// `_ShadeFadeDistance` (1000).
        fade: f32,
    },
    /// The Red Death bloom (`RedDeathBloomManager`'s sprite with `Shader Graphs/algeaBloom`): purple and red cells that creep in from outside the shade, the game's
    /// pixel program over the view. See [`red_bloom_ring`] for where it is.
    RedBloom {
        /// `_Fill`: `tRadius`, `1 - sqrt(1 - redDeathFill)`.
        fill: f32,
        /// `_ShadeEnd` (1.5 x the simulation size plus the fade distance, 1000): the ring the bloom grows in is made from it.
        shade_end: f32,
    },
    /// Filled capsule (oriented bibite body / pellet blob).
    Capsule {
        /// First segment endpoint (world).
        a: Vec2,
        /// Second segment endpoint (world).
        b: Vec2,
        /// Cap radius in world units.
        radius: f32,
        /// Fill colour.
        color: Rgba,
    },
    /// Optional game sprite from an extracted atlas.
    Sprite {
        /// Atlas sprite reference.
        sprite: crate::assets::SpriteRef,
        /// World position where the sprite pivot lands.
        anchor: Vec2,
        /// World size of the sprite at its current scale.
        size: Vec2,
        /// Normalised pivot, (0,0) = top-left.
        pivot: Vec2,
        /// World rotation in radians.
        rotation: f32,
        /// RGBA tint multiplied over the sprite.
        tint: Rgba,
        /// Mirror horizontally.
        flip_x: bool,
        /// Mirror vertically.
        flip_y: bool,
        /// Recolour the sprite by replacing its hue (game skin/eye shader).
        hue_shift: bool,
        /// The skin shader's `[_HurtAmount, _IsKiller]`.
        effects: crate::skin::SkinEffects,
        /// Optional procedural tail warp for the Body sprite.
        warp: Option<TailWarp>,
    },
    /// Thick line segment (grid, mouth detail).
    Line {
        /// Start point (world).
        a: Vec2,
        /// End point (world).
        b: Vec2,
        /// Stroke width in world units.
        thickness: f32,
        /// Stroke colour.
        color: Rgba,
    },
}

/// Toggles for the optional scene layers (keyboard overlay switches).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneOptions {
    /// Draw zone fills and outlines.
    pub zones: bool,
    /// Draw plant/meat pellets.
    pub pellets: bool,
    /// Draw pheromone spots.
    pub pheromones: bool,
    /// The player's "Pheromones Strength" (`UserSettings.pheromonesStrength`): how many particles a spot emits.
    pub pheromone_strength: f32,
    /// Draw the world-space background grid.
    pub grid: bool,
    /// Draw the selected bibite's field of view (`UserSettings.ShowBibiteFOW`).
    pub fov: bool,
    /// Label what the selected bibite's field of view sees with its weight (`UserSettings.ShowBibiteTargets`; only while the field of view is shown):
    /// the scene holds the labels' pointers, the HUD the labels.
    pub targets: bool,
}

impl Default for SceneOptions {
    fn default() -> Self {
        Self {
            zones: true,
            pellets: true,
            // Pheromone spots are chunky and only meaningful when watched
            // closely, so they start hidden; `O` toggles them on.
            pheromones: false,
            pheromone_strength: 0.1,
            grid: true,
            fov: true,
            targets: false,
        }
    }
}

/// Which tower the placement ghost shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhostKind {
    /// A radiation tower being placed.
    Rad,
    /// A pheromone tower being placed.
    Phero,
    /// A colour killer being placed.
    Killer,
}

/// What the player is doing with the placed towers and colour killers, for the display list.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ToolView {
    /// A tower or colour killer being placed: it follows the cursor at half opacity
    /// (`EffectTower.PlacementMode`). The world position of the cursor.
    pub ghost: Option<(GhostKind, Vec2)>,
    /// Save id of the selected tool: a selected colour killer shows its radius
    /// (`ColorKillerPanel.zoneDisplay`).
    pub selected: Option<u64>,
}

/// A frame's worth of primitives, in painter's order (first = back).
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// Clear colour (outside the simulation square).
    pub background: Rgba,
    /// World-space primitives, back to front.
    pub primitives: Vec<Primitive>,
    /// The dots the [`Primitive::Dots`] runs of `primitives` refer to.
    pub dots: Vec<Dot>,
    /// The tool placement and selection state the next [`build_scene`] draws (it is not reset by
    /// [`Scene::clear`]: the caller sets it before each rebuild).
    pub tool_view: ToolView,
    /// Reused by [`group_sprites_by_atlas`].
    pub(crate) sort_scratch: Vec<Primitive>,
    /// Reused while composing all bibites, then drained into painter order.
    pub(crate) bibite_draw_items: Vec<BibiteDrawItem>,
    /// Counting-sort scratch for bibite batch keys.
    pub(crate) bibite_sort_scratch: Vec<BibiteDrawItem>,
    pub(crate) bibite_bucket_counts: Vec<usize>,
    /// The skin shader's globals: how the `hue_shift` sprites are recoloured (set by [`build_scene`] from the game's
    /// `parameters.csv`).
    pub skin: SkinParams,
}

impl Scene {
    /// A copy of the display list without the sorting scratch space: what the simulation thread publishes.
    #[must_use]
    pub(crate) fn published(&self) -> Self {
        Self {
            background: self.background,
            primitives: self.primitives.clone(),
            dots: self.dots.clone(),
            tool_view: self.tool_view,
            sort_scratch: Vec::new(),
            bibite_draw_items: Vec::new(),
            bibite_sort_scratch: Vec::new(),
            bibite_bucket_counts: Vec::new(),
            skin: self.skin,
        }
    }

    /// Creates an empty scene with the viewer background colour.
    #[must_use]
    pub fn new() -> Self {
        Self {
            background: BACKGROUND,
            primitives: Vec::new(),
            dots: Vec::new(),
            tool_view: ToolView::default(),
            sort_scratch: Vec::new(),
            bibite_draw_items: Vec::new(),
            bibite_sort_scratch: Vec::new(),
            bibite_bucket_counts: Vec::new(),
            skin: SkinParams::default(),
        }
    }

    /// Empties the display list but keeps its capacity (the viewer reuses one
    /// scene per frame to avoid per-frame allocation churn).
    pub fn clear(&mut self) {
        self.primitives.clear();
        self.dots.clear();
        self.bibite_draw_items.clear();
        self.background = BACKGROUND;
    }

    /// Appends a primitive.
    pub fn push(&mut self, primitive: Primitive) {
        self.primitives.push(primitive);
    }

    fn push_bibite_sprite(&mut self, layer: u8, sprite: crate::sprites::SpriteInstance) {
        let class = if sprite.effects.needs_program() {
            0
        } else if sprite.hue_shift {
            1
        } else {
            2
        };
        self.bibite_draw_items.push(BibiteDrawItem {
            layer,
            class,
            atlas: sprite.sprite.atlas,
            primitive: sprite_primitive(sprite),
            sprite: true,
        });
    }

    fn push_bibite_primitive(&mut self, layer: u8, primitive: Primitive) {
        self.bibite_draw_items.push(BibiteDrawItem {
            layer,
            class: 3,
            atlas: 0,
            primitive,
            sprite: false,
        });
    }

    fn finish_bibite_draw_items(&mut self) {
        if !self.bibite_draw_items.is_empty()
            && self.bibite_draw_items.iter().all(|item| item.sprite)
        {
            let max_layer = self
                .bibite_draw_items
                .iter()
                .map(|item| usize::from(item.layer))
                .max()
                .unwrap_or(0);
            let max_atlas = self
                .bibite_draw_items
                .iter()
                .map(|item| usize::from(item.atlas))
                .max()
                .unwrap_or(0);
            let atlas_slots = max_atlas + 1;
            let bucket_count = (max_layer + 1)
                .saturating_mul(4)
                .saturating_mul(atlas_slots);
            if bucket_count <= 4096 {
                self.bibite_bucket_counts.clear();
                self.bibite_bucket_counts.resize(bucket_count + 1, 0);
                let bucket = |item: &BibiteDrawItem| {
                    (usize::from(item.layer) * 4 + usize::from(item.class)) * atlas_slots
                        + usize::from(item.atlas)
                };
                for item in &self.bibite_draw_items {
                    self.bibite_bucket_counts[bucket(item) + 1] += 1;
                }
                for index in 1..=bucket_count {
                    self.bibite_bucket_counts[index] += self.bibite_bucket_counts[index - 1];
                }
                self.bibite_sort_scratch.clear();
                self.bibite_sort_scratch
                    .resize(self.bibite_draw_items.len(), self.bibite_draw_items[0]);
                for item in &self.bibite_draw_items {
                    let slot = &mut self.bibite_bucket_counts[bucket(item)];
                    self.bibite_sort_scratch[*slot] = *item;
                    *slot += 1;
                }
                self.bibite_draw_items
                    .copy_from_slice(&self.bibite_sort_scratch);
            } else {
                self.bibite_draw_items
                    .sort_unstable_by_key(|item| (item.layer, item.class, item.atlas));
            }
        }
        self.primitives
            .extend(self.bibite_draw_items.iter().map(|item| item.primitive));
        self.bibite_draw_items.clear();
    }

    /// Reserves a place in the draw order for a run of dots: the dots pushed to [`Scene::dots`] from now on (between other primitives too) are the run's
    /// once [`Scene::close_dots`] has been given the place this returns.
    pub fn open_dots(&mut self) -> usize {
        let first = u32::try_from(self.dots.len()).unwrap_or(u32::MAX);
        self.primitives.push(Primitive::Dots { first, count: 0 });
        self.primitives.len() - 1
    }

    /// Ends the run [`Scene::open_dots`] opened at `place`: it holds every dot pushed since.
    pub fn close_dots(&mut self, place: usize) {
        let total = u32::try_from(self.dots.len()).unwrap_or(u32::MAX);
        if let Some(Primitive::Dots { first, count }) = self.primitives.get_mut(place) {
            *count = total.saturating_sub(*first);
        }
    }

    /// The dots of a [`Primitive::Dots`] run (what there is of it when it reaches past the end of the list, none when it starts there).
    #[must_use]
    pub fn dots_of(&self, first: u32, count: u32) -> &[Dot] {
        let start = first as usize;
        let end = start.saturating_add(count as usize).min(self.dots.len());
        self.dots.get(start..end).unwrap_or(&[])
    }

    /// Number of primitives in the list.
    #[must_use]
    pub fn len(&self) -> usize {
        self.primitives.len()
    }

    /// Whether the scene has no primitives.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.primitives.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Scene extraction
// ---------------------------------------------------------------------------

/// Rebuilds `scene` from the current world state.
///
/// `selected` receives a highlight ring drawn last (on top), and `options`
/// switches the optional layers (grid/zones/pellets/pheromones). Everything is
/// culled against the camera's visible rectangle, so large worlds stay cheap.
pub fn build_scene(
    scene: &mut Scene,
    world: &World,
    camera: &Camera,
    selected: Option<BibiteId>,
    options: &SceneOptions,
    assets: Option<&GameAssets>,
    tails: Option<&HashMap<BibiteId, TailState>>,
) {
    scene.clear();
    scene.skin = assets.map_or_else(SkinParams::default, |assets| {
        SkinParams::from(&assets.parameters)
    });
    scene.skin.time = world.simulated_time() as f32;
    let (view_min, view_max) = camera.visible_world(0.0);
    let bounds_min = world.bounds.min();
    let bounds_max = world.bounds.max();

    // 1. Background. In game-asset mode this reproduces the game's background
    // shader: the camera clear colour plus the user's fine/coarse grid (the
    // grid is part of the background and therefore *behind* the translucent
    // zones). The procedural fallback keeps its own palette.
    if let Some(assets) = assets {
        scene.background = assets.background.color;
        scene.push(Primitive::Rect {
            min: bounds_min,
            max: bounds_max,
            color: assets.background.color,
        });
        if let Some(cell) = assets.background.texture {
            scene.push(Primitive::BackgroundCells {
                color: assets.background.color,
                cell,
            });
        }
        // The grid is a part of the background sprite (sorting layer `BackGround`, order 0): the zones (order 1), the Red Death bloom (order 10) and the
        // microscope shade (the `Default` layer, over everything in the world) are all drawn over it, so the shade and the bloom hide its lines (the grid
        // fades out with the dark ring round the world; it used to be drawn over both).
        if options.grid {
            push_game_grid(scene, camera, world, view_min, view_max, &assets.background);
        }
    } else {
        scene.push(Primitive::Rect {
            min: bounds_min,
            max: bounds_max,
            color: WORLD_FILL,
        });
        scene.push(Primitive::RectOutline {
            min: bounds_min,
            max: bounds_max,
            thickness: 2.0 / camera.zoom,
            color: WORLD_BORDER,
        });
        if options.grid {
            push_grid(scene, camera, world, view_min, view_max);
        }
    }

    // 3. Zones: filled by plant density, outlined by pellet material.
    if options.zones {
        for zone in &world.zones.zones {
            let density = if zone.max_biomass > 0.0 {
                (zone.pellet_biomass / zone.max_biomass).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (fill, outline, thickness) = if let Some(assets) = assets {
                // Game zone shader (`docs/design/ZONE_COLOUR.md`):
                // opacity = (f(fertility) + f(biomassDensity)) / 2 with
                // f(v) = 1 - 0.9*(invLog(v,.001,100) - 1)^2, palette factor
                // 0.5 for Flat/FlatRing/Rect distributions, fill = base*k*
                // opacity over black. It does NOT depend on current biomass.
                let opacity = (zone_density_factor(zone.config.fertility)
                    + zone_density_factor(zone.config.biomass_density))
                    * 0.5;
                // `Zone.UpdateMaterial`: `_PelletSpawnCoefficient` is 0 for Flat / FlatRing / Rect, -1 for ExteriorGradual, +1 otherwise.
                let coefficient = match zone.config.distribution {
                    SpawnDistribution::Flat
                    | SpawnDistribution::FlatRing
                    | SpawnDistribution::Rect => 0.0,
                    SpawnDistribution::ExteriorGradual => -1.0,
                    _ => 1.0,
                };
                let base = assets.background.zone_base;
                let opacity = opacity * (f32::from(base[3]) / 255.0);
                if zone.is_rect {
                    // A rect has no circle mask and no gradient: the alpha is `opacity * (0.5 + 0.5 * coefficient)` all over.
                    let alpha = opacity * (0.5 + coefficient * 0.5);
                    let min = zone.pos - zone.half_extents;
                    let max = zone.pos + zone.half_extents;
                    if rects_intersect(min, max, view_min, view_max) {
                        scene.push(Primitive::Rect {
                            min,
                            max,
                            color: [
                                base[0],
                                base[1],
                                base[2],
                                (alpha * 255.0).round().clamp(0.0, 255.0) as u8,
                            ],
                        });
                    }
                } else if circle_visible(zone.pos, zone.radius, view_min, view_max) {
                    let inside = (zone.is_ring && zone.inside_radius_abs > 0.0)
                        .then(|| (zone.inside_radius_abs / zone.radius).clamp(0.0, 1.0));
                    scene.push(Primitive::ZoneDisc {
                        center: zone.pos,
                        radius: zone.radius,
                        rgb: [base[0], base[1], base[2]],
                        opacity,
                        coefficient,
                        inside,
                    });
                }
                continue;
            } else {
                (
                    mix(ZONE_FILL_EMPTY, ZONE_FILL_FULL, density),
                    if zone.config.material == Some(ZoneMaterial::Meat) {
                        ZONE_MEAT_OUTLINE
                    } else {
                        ZONE_PLANT_OUTLINE
                    },
                    1.5 / camera.zoom,
                )
            };

            if zone.is_rect {
                let min = zone.pos - zone.half_extents;
                let max = zone.pos + zone.half_extents;
                if !rects_intersect(min, max, view_min, view_max) {
                    continue;
                }
                scene.push(Primitive::Rect {
                    min,
                    max,
                    color: fill,
                });
                scene.push(Primitive::RectOutline {
                    min,
                    max,
                    thickness,
                    color: outline,
                });
            } else if zone.is_ring && zone.inside_radius_abs > 0.0 {
                if !circle_visible(zone.pos, zone.radius, view_min, view_max) {
                    continue;
                }
                scene.push(Primitive::Ring {
                    center: zone.pos,
                    outer: zone.radius,
                    inner: zone.inside_radius_abs.min(zone.radius),
                    color: fill,
                });
                scene.push(Primitive::CircleOutline {
                    center: zone.pos,
                    radius: zone.radius,
                    thickness,
                    color: outline,
                });
                scene.push(Primitive::CircleOutline {
                    center: zone.pos,
                    radius: zone.inside_radius_abs,
                    thickness,
                    color: outline,
                });
            } else {
                if !circle_visible(zone.pos, zone.radius, view_min, view_max) {
                    continue;
                }
                scene.push(Primitive::Circle {
                    center: zone.pos,
                    radius: zone.radius,
                    color: fill,
                });
                scene.push(Primitive::CircleOutline {
                    center: zone.pos,
                    radius: zone.radius,
                    thickness,
                    color: outline,
                });
            }
        }
    }

    // 3a. The Red Death bloom (`RedDeathBloomManager`: its sprite is active while `enableRedDeath` is on, its `_Fill` is `tRadius`). Sorting layer `BackGround`,
    // order 10: over the background with its grid (0), the zones (1) and the radio areas (2), under everything on the layers above - the towers, eggs, pellets
    // and bibites - and under the shade, so at a fill of 0 it is behind the opaque part of the shade and creeps in through its fade.
    if assets.is_some() && world.red_death().enabled {
        let fill = world.red_death().fill.clamp(0.0, 1.0);
        scene.push(Primitive::RedBloom {
            fill: 1.0 - (1.0 - fill).sqrt(),
            shade_end: 1.5 * world.settings.independents.simulation_size + 1000.0,
        });
    }

    // 3b. The selected bibite's field of view (`FieldOfViewDisplay`, shown when `ShowBibiteFOW` is on - the default - and the
    // bibite is alive). Its renderer is on sorting layer -2, order 100 (the prefab dump): above the zones (-2, order 1) and below
    // everything on the layers above it - towers and eggs (-1), pellets and bibites (0) - so the cone never tints a sprite.
    // The game draws a shader cone; it is approximated by its translucent fill and its border (two rays and an arc).
    if options.fov {
        if let Some((record, motion)) = selected.and_then(|id| world.bibites.get_with_motion(id)) {
            if !record.body.dead && !record.is_corpse {
                push_view_cone(scene, camera, record, motion);
            }
        }
    }

    // 4. Pheromones: the particles the spots emit (`PheromoneSpot`, `ParticlesMaster`), under pellets and bodies.
    crate::phero_particles::advance(world, options.pheromones, options.pheromone_strength);
    if options.pheromones {
        let dots_at = scene.open_dots();
        for particle in crate::phero_particles::drawn(view_min, view_max) {
            // A diamond under a pixel and a half across is a pixel (its area is that of a square with 0.707 of the half diagonal).
            // Attenuate alpha smoothly as screen size drops below `PARTICLE_DOT_PIXELS` so zoomed-out sub-pixel particles fade out
            // instead of pulsing as full-opacity 1x1 dots.
            let px = particle.half_diagonal * 2.0 * camera.zoom;
            if px < PARTICLE_DOT_PIXELS {
                let mut color = particle.color;
                let fade = (px / PARTICLE_DOT_PIXELS).clamp(0.0, 1.0);
                color[3] = (f32::from(color[3]) * fade * fade).round() as u8;
                if color[3] > 0 {
                    scene.dots.push(Dot {
                        center: particle.pos,
                        half: particle.half_diagonal * std::f32::consts::FRAC_1_SQRT_2,
                        color,
                    });
                }
                continue;
            }
            scene.push(Primitive::Diamond {
                center: particle.pos,
                half_diagonal: particle.half_diagonal,
                color: particle.color,
            });
        }
        scene.close_dots(dots_at);
    }

    // 4b. Towers and colour killers: sorting layer `Recessed`, above the background and the zones
    // and below everything on `Default` (pellets, eggs, bibites).
    push_tools(scene, world, assets, view_min, view_max, camera);

    // 5. Pellets (plants green, meat red).
    if options.pellets {
        let first_pellet = scene.primitives.len();
        // Pellets too small to be anything but a pixel are dots (a run at the head of the layer: under the sprites, which are grouped by atlas below).
        let dots_at = scene.open_dots();
        let dot_colours = assets.map(|assets| {
            (
                crate::sprites::pellet_dot_colour(assets, MaterialKind::Plant),
                crate::sprites::pellet_dot_colour(assets, MaterialKind::Meat),
            )
        });
        world
            .pellets
            .for_each_visible_render(view_min, view_max, |pellet, rotation| {
                if let Some((plant, meat)) = dot_colours
                    && pellet.radius * 2.0 * camera.zoom < PELLET_DOT_PIXELS
                    && let Some(color) = match pellet.material {
                        MaterialKind::Plant => plant,
                        MaterialKind::Meat => meat,
                        _ => None,
                    }
                {
                    scene.dots.push(Dot {
                        center: pellet.pos,
                        half: pellet.radius,
                        color,
                    });
                    return;
                }
                if let Some(assets) = assets {
                    if let Some(sprite) = crate::sprites::pellet_sprite(assets, &pellet, rotation) {
                        scene.push(sprite_primitive(sprite));
                        return;
                    }
                }
                let color = match pellet.material {
                    MaterialKind::Plant => PLANT,
                    MaterialKind::Meat => MEAT,
                    MaterialKind::Fat | MaterialKind::Armor => return,
                };
                scene.push(Primitive::Circle {
                    center: pellet.pos,
                    radius: pellet.radius,
                    color,
                });
            });
        scene.close_dots(dots_at);
        group_sprites_by_atlas(&mut scene.primitives, first_pellet, &mut scene.sort_scratch);
    }

    // 6. Eggs (shell + hatch-progress core).
    for id in world.eggs.ids() {
        let Some(egg) = world.eggs.get(id) else {
            continue;
        };
        let radius = EGG_RADIUS_PER_SIZE_GENE * egg.size_gene.max(0.25);
        if !circle_visible(egg.pos, radius, view_min, view_max) {
            continue;
        }
        if let Some(assets) = assets {
            if let Some(sprite) = crate::sprites::egg_sprite(assets, egg) {
                scene.push(sprite_primitive(sprite));
                continue;
            }
        }
        let shell = if egg.hatch.aborting {
            EGG_ABORTING
        } else {
            EGG
        };
        scene.push(Primitive::Circle {
            center: egg.pos,
            radius,
            color: shell,
        });
        scene.push(Primitive::CircleOutline {
            center: egg.pos,
            radius,
            thickness: (radius * 0.18).max(1.0 / camera.zoom),
            color: [90, 84, 52, 220],
        });
        let hatch = if egg.hatch.hatch_time > 0.0 {
            (egg.hatch.hatch_progress / egg.hatch.hatch_time).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if hatch > 0.02 {
            scene.push(Primitive::Circle {
                center: egg.pos,
                radius: radius * 0.62 * hatch,
                color: [250, 240, 200, 230],
            });
        }
    }

    // 7. Bibites and corpses. Bodies trail behind the origin in the game's
    //    collider, but with no sprite art the body is centred on the position so
    //    rotation stays readable. Detail primitives are gated on zoom so a 2k
    //    population stays cheap when zoomed out.
    // (The bibites that are only a few pixels long are dots, one run at the head of the layer; the selected one is always drawn in full.)
    let dots_at = scene.open_dots();
    world
        .bibites
        .for_each_visible_render(view_min, view_max, 20.0, |id, record, motion| {
            push_bibite(
                scene,
                camera,
                id,
                (record, motion),
                view_min,
                view_max,
                assets,
                tails,
                selected == Some(id),
            );
        });
    scene.close_dots(dots_at);
    scene.finish_bibite_draw_items();

    // 7b. The blood of the bodies that burst into meat (`ParticlesMaster.BloodSplatterAtPosition`), sorting order 10: over the bodies.
    crate::blood_particles::advance(world);
    let dots_at = scene.open_dots();
    for pixel in crate::blood_particles::drawn(view_min, view_max) {
        if (pixel.max.x - pixel.min.x) * camera.zoom < PARTICLE_DOT_PIXELS {
            scene.dots.push(Dot {
                center: (pixel.min + pixel.max) * 0.5,
                half: (pixel.max.x - pixel.min.x) * 0.5,
                color: pixel.color,
            });
            continue;
        }
        scene.push(Primitive::Rect {
            min: pixel.min,
            max: pixel.max,
            color: pixel.color,
        });
    }
    scene.close_dots(dots_at);

    // 7c. The microscope shade (`BackgroundManager.microscopeShade`, sorting layer `Default`, order 100): over the pellets, the bibites and their blood (orders
    // 0 to 10 of that layer) and over everything under it (the towers and eggs, the zones, the bloom, the grid), not under them as it was drawn.
    if assets.is_some() && world.settings.scenario.shade_outside_of_bounds {
        // `BackgroundManager.shadeStart`: 1.5 x the simulation size; the fade is 1000.
        scene.push(Primitive::MicroscopeShade {
            start: 1.5 * world.settings.independents.simulation_size,
            fade: 1000.0,
        });
    }

    // 8. A selected corpse gets a ring on top (the game has no selection ring for a living bibite; its field of view is drawn
    // under the sprites, see 3b).
    if let Some(id) = selected {
        if let Some((record, motion)) = world.bibites.get_with_motion(id) {
            if record.body.dead {
                let radius = body_radius(record).max(6.0 / camera.zoom);
                scene.push(Primitive::CircleOutline {
                    center: motion.pos,
                    radius: radius * 1.8,
                    thickness: 1.5 / camera.zoom,
                    color: SELECTION,
                });
            }
        }
    }

    // 9. "Show Targets": the pointers of the labels of what the selected bibite sees (`WeightDisplay.pointer`), over everything in the world; the labels
    // themselves are drawn by the HUD (`target_weights`).
    if options.fov && options.targets {
        if let Some(targets) = selected.and_then(|id| world.fov_targets(id)) {
            for label in crate::target_weights::labels(&targets) {
                scene.push(label.pointer());
            }
        }
    }
}

/// Size of the round base of a radiation tower or colour killer (`laser_circle`, 35 px at 1 px
/// per unit) and its trigger collider's radius (the prefab's `CircleCollider2D`).
pub const TOWER_BASE_SIZE: f32 = 35.0;
/// Size of the pheromone tower sprite (`pheroTower`, 45 px).
pub const PHERO_TOWER_SIZE: f32 = 45.0;
/// Size of the colour killer's crystal (`laser_crystal`, 15 px).
pub const CRYSTAL_SIZE: f32 = 15.0;
/// `RadioArea.color`: (176, 255, 0, 128).
#[allow(dead_code)]
const RADIO_AREA: Rgba = [176, 255, 0, 128];
/// Colour of the `radioactive` icon on the radiation tower (the prefab's (0.50, 0.58, 0.00)).
const RAD_ICON_TINT: Rgba = [127, 148, 0, 255];

/// The radiation and pheromone towers' base opacity until they are placed in the game (0.7725 of the prefab).
const LOADED_TOWER_ALPHA: u8 = 197;

/// The tower kinds `push_tool_body` draws.
#[derive(Clone, Copy)]
enum ToolShape {
    /// The radius of its `RadioArea`.
    Rad {
        radius: f32,
    },
    Phero {
        heading: f32,
    },
    Killer {
        hue: f32,
    },
}

/// Draws the placed towers and colour killers, the placement ghost and the radius of the selected
/// colour killer (`RadioArea`, `ColorKillerPanel.zoneDisplay`, the three tower prefabs).
fn push_tools(
    scene: &mut Scene,
    world: &World,
    assets: Option<&GameAssets>,
    view_min: Vec2,
    view_max: Vec2,
    camera: &Camera,
) {
    let view = scene.tool_view;
    let sim_size = world.bounds.sim_size();
    // The selected colour killer shows the area it scans, in its colour at 30 % opacity.
    if let Some(selected) = view.selected {
        for tool in world.tools.tools() {
            let Tool::Killer(killer) = tool else {
                continue;
            };
            if killer.base.save_id != selected
                || !circle_visible(killer.base.pos, killer.radius, view_min, view_max)
            {
                continue;
            }
            let rgb = hue_to_rgb(killer.hue);
            scene.push(Primitive::Circle {
                center: killer.base.pos,
                radius: killer.radius,
                color: [
                    (rgb[0] * 255.0).round() as u8,
                    (rgb[1] * 255.0).round() as u8,
                    (rgb[2] * 255.0).round() as u8,
                    77,
                ],
            });
        }
    }
    for tool in world.tools.tools() {
        let (at, shape, loaded) = match tool {
            Tool::Rad(tower) => (
                tower.base.pos,
                ToolShape::Rad {
                    radius: tower.radius,
                },
                tower.base.loaded,
            ),
            Tool::Phero(tower) => (
                tower.base.pos,
                ToolShape::Phero {
                    heading: tower.heading,
                },
                tower.base.loaded,
            ),
            Tool::Killer(killer) => (
                killer.base.pos,
                ToolShape::Killer { hue: killer.hue },
                false,
            ),
        };
        // The towers' prefabs are 0.7725 opaque and `Place()` makes them 1: one that comes from a save keeps the prefab's.
        let alpha = if loaded { LOADED_TOWER_ALPHA } else { 255 };
        push_tool_body(scene, assets, camera, at, shape, alpha, view_min, view_max);
    }
    // `EffectTower.PlacementMode`: the tower being placed follows the cursor at half opacity (the
    // children keep their own colour).
    if let Some((kind, at)) = view.ghost {
        let shape = match kind {
            GhostKind::Rad => ToolShape::Rad {
                radius: RadTower::new(0, at, sim_size).radius,
            },
            GhostKind::Phero => ToolShape::Phero { heading: 0.0 },
            GhostKind::Killer => ToolShape::Killer { hue: 0.0 },
        };
        push_tool_body(scene, assets, camera, at, shape, 128, view_min, view_max);
    }
}

/// One tower or colour killer: its sprites (or flat shapes without the game's assets). `alpha` is
/// the opacity of the root sprite (the placement ghost is half transparent).
#[allow(clippy::too_many_arguments)]
fn push_tool_body(
    scene: &mut Scene,
    assets: Option<&GameAssets>,
    camera: &Camera,
    at: Vec2,
    shape: ToolShape,
    alpha: u8,
    view_min: Vec2,
    view_max: Vec2,
) {
    // A radiation tower's area (`RadioArea`, `Shader Graphs/radioZone`, under the tower's base disc) reaches far past the tower.
    let body_visible = circle_visible(at, PHERO_TOWER_SIZE, view_min, view_max);
    let area = match shape {
        ToolShape::Rad { radius } if circle_visible(at, radius, view_min, view_max) => Some(radius),
        _ => None,
    };
    if !body_visible && area.is_none() {
        return;
    }
    let sprites = assets.map(|assets| assets.tool_sprites);
    let instance = |sprite: crate::assets::SpriteRef, rotation: f32, tint: Rgba| {
        sprite_primitive(crate::sprites::SpriteInstance {
            sprite,
            anchor: at,
            size: sprite.world_size(),
            pivot: sprite.pivot,
            rotation,
            tint,
            flip_x: false,
            flip_y: false,
            hue_shift: false,
            effects: crate::skin::SkinEffects::NONE,
            warp: None,
        })
    };
    let white = [255, 255, 255, alpha];
    match shape {
        ToolShape::Rad { .. } => {
            // The area first: the base disc (of a tower loaded from a save 0.77 opaque in the game, not drawn so here) and the icon are over it.
            if let Some(radius) = area {
                scene.push(Primitive::RadioField { center: at, radius });
            }
            if let Some(base) = sprites.and_then(|sprites| sprites.base) {
                if body_visible {
                    scene.push(instance(base, 0.0, white));
                    if let Some(icon) = sprites.and_then(|sprites| sprites.rad_icon) {
                        scene.push(instance(icon, 0.0, RAD_ICON_TINT));
                    }
                }
            } else if body_visible {
                scene.push(Primitive::Circle {
                    center: at,
                    radius: TOWER_BASE_SIZE * 0.5,
                    color: [60, 70, 20, alpha],
                });
                scene.push(Primitive::CircleOutline {
                    center: at,
                    radius: TOWER_BASE_SIZE * 0.5,
                    thickness: 2.0 / camera.zoom,
                    color: RAD_ICON_TINT,
                });
            }
        }
        ToolShape::Phero { heading } => {
            if let Some(sprite) = sprites.and_then(|sprites| sprites.phero) {
                // `UpdatePheroSpot`: `transform.right` points along the heading.
                scene.push(instance(sprite, heading, white));
            } else {
                scene.push(Primitive::Circle {
                    center: at,
                    radius: PHERO_TOWER_SIZE * 0.45,
                    color: [90, 60, 120, alpha],
                });
            }
        }
        ToolShape::Killer { hue } => {
            let rgb = hue_to_rgb(hue);
            let crystal_tint = [
                (rgb[0] * 255.0).round() as u8,
                (rgb[1] * 255.0).round() as u8,
                (rgb[2] * 255.0).round() as u8,
                255,
            ];
            if let Some(base) = sprites.and_then(|sprites| sprites.base) {
                scene.push(instance(base, 0.0, white));
            } else {
                scene.push(Primitive::Circle {
                    center: at,
                    radius: TOWER_BASE_SIZE * 0.5,
                    color: [200, 200, 200, alpha],
                });
            }
            if let Some(cell) = sprites.and_then(|sprites| sprites.crystal_hue_cell(hue)) {
                // `ColorCrystal` under `Square` (`UnscaledRotation.rate` 0.5: half a turn a second on the real clock): the art recoloured to the hue.
                scene.push(Primitive::Spinner {
                    sprite: cell,
                    anchor: at,
                    size: cell.world_size(),
                    pivot: cell.pivot,
                    tint: white,
                    turns: 0.5,
                });
            } else if let Some(crystal) = sprites.and_then(|sprites| sprites.crystal) {
                scene.push(instance(crystal, 0.0, crystal_tint));
            } else {
                scene.push(Primitive::Circle {
                    center: at,
                    radius: CRYSTAL_SIZE * 0.5,
                    color: crystal_tint,
                });
            }
        }
    }
}

/// Border of the selected bibite's view cone: radius `ViewRadius * d1Size`,
/// full angle `ViewAngle` degrees (`FieldOfViewDisplay.cs:150-248`).
fn push_view_cone(scene: &mut Scene, camera: &Camera, record: &BibiteRecord, motion: &BodyMotion) {
    use bibites_core::genome::Gene;
    let radius = record.genome.gene(Gene::ViewRadius) * record.body.geometry.d1_size;
    let angle = record.genome.gene(Gene::ViewAngle).clamp(0.0, 360.0);
    if !radius.is_finite() || radius <= 0.0 || !angle.is_finite() || angle <= 0.0 {
        return;
    }
    let up = Vec2::Y.rotate(motion.rot);
    let half = (angle * 0.5).to_radians();
    // `FieldOfViewMat`: `_Color` = (0.1408, 1, 0, 0.1137) fill, white `_borderColor`.
    scene.push(Primitive::Sector {
        center: motion.pos,
        radius,
        facing: up,
        half_angle: half,
        color: [36, 255, 0, 29],
    });
    // The border is opaque white; its width on the screen was measured in a live game at four zooms (18, 3.6, 1.35 px per unit: 5, 2 and 2 px across):
    // about 1.3 x the square root of the zoom, at least 2 px.
    let line = (1.3 * camera.zoom.max(0.0).sqrt()).max(2.0) / camera.zoom;
    let color: Rgba = [255, 255, 255, 255];
    let steps = ((angle / 2.0).ceil() as usize).clamp(16, 180);
    let point = |a: f32| motion.pos + up.rotate(a) * radius;
    let mut previous = point(-half);
    if angle < 360.0 {
        scene.push(Primitive::Line {
            a: motion.pos,
            b: previous,
            thickness: line,
            color,
        });
    }
    for step in 1..=steps {
        let a = -half + (2.0 * half) * step as f32 / steps as f32;
        let next = point(a);
        scene.push(Primitive::Line {
            a: previous,
            b: next,
            thickness: line,
            color,
        });
        previous = next;
    }
    if angle < 360.0 {
        scene.push(Primitive::Line {
            a: motion.pos,
            b: previous,
            thickness: line,
            color,
        });
    }
}

/// Draws a zoom-adaptive world-space grid clipped to the simulation square.
///
/// The step is the smallest "nice" (1/2/5 × 10ⁿ) multiple of world units whose
/// on-screen spacing is at least [`GRID_TARGET_PIXELS`], so lines stay readable
/// at every zoom level. The X/Y axes through the origin are slightly brighter.
fn push_grid(scene: &mut Scene, camera: &Camera, world: &World, view_min: Vec2, view_max: Vec2) {
    let min = view_min.max(world.bounds.min());
    let max = view_max.min(world.bounds.max());
    if min.x >= max.x || min.y >= max.y {
        return;
    }
    let step = grid_step(camera.zoom);
    let thickness = 1.0 / camera.zoom;
    let start_x = (min.x / step).floor() * step;
    let start_y = (min.y / step).floor() * step;
    let columns = ((max.x - start_x) / step).ceil().clamp(0.0, 256.0) as u32;
    let rows = ((max.y - start_y) / step).ceil().clamp(0.0, 256.0) as u32;
    for column in 0..=columns {
        let x = start_x + step * column as f32;
        if x > max.x {
            break;
        }
        let color = if x.abs() < step * 0.25 {
            GRID_AXIS
        } else {
            GRID_LINE
        };
        scene.push(Primitive::Line {
            a: Vec2::new(x, min.y),
            b: Vec2::new(x, max.y),
            thickness,
            color,
        });
    }
    for row in 0..=rows {
        let y = start_y + step * row as f32;
        if y > max.y {
            break;
        }
        let color = if y.abs() < step * 0.25 {
            GRID_AXIS
        } else {
            GRID_LINE
        };
        scene.push(Primitive::Line {
            a: Vec2::new(min.x, y),
            b: Vec2::new(max.x, y),
            thickness,
            color,
        });
    }
}

/// Game-faithful background grid: fine/coarse lines at the user's configured
/// steps with the `backgroundMat` palette, drawn inside the simulation square.
fn push_game_grid(
    scene: &mut Scene,
    camera: &Camera,
    _world: &World,
    _view_min: Vec2,
    _view_max: Vec2,
    style: &crate::assets::BackgroundStyle,
) {
    if style.fine_step <= 0.0 {
        return;
    }
    // The lines fade out as the camera zooms out (`BackgroundManager.UpdateLinesAlpha`): the shader multiplies each line colour's alpha by `_LineAlpha` /
    // `_LineAlpha2`. The camera's size is its half height in world units.
    let camera_size = camera.screen.y / (2.0 * camera.zoom.max(1e-6));
    let screen_side = camera.screen.x.min(camera.screen.y);
    let faded = |color: Rgba, width: f32| {
        let alpha = grid_lines_alpha(camera_size, screen_side * width / 2.0);
        [
            color[0],
            color[1],
            color[2],
            (f32::from(color[3]) * alpha).round() as u8,
        ]
    };
    // The grid fills the whole view, outside the simulation square too (a live screenshot at the world's corner has its lines out to the screen's edges).
    scene.push(Primitive::GridLines {
        fine_step: style.fine_step,
        fine_width: style.fine_width,
        fine_color: faded(style.fine_color, style.fine_width),
        coarse_step: style.coarse_step,
        coarse_width: style.coarse_width,
        coarse_color: faded(style.coarse_color, style.coarse_width),
    });
}

/// `BackgroundManager.UpdateLinesAlpha` for one set of lines: fully drawn while the camera's size is under half of `threshold` (`min(screen width,
/// height) x line width / 2` in px), fading to nothing at the threshold, gone beyond it.
fn grid_lines_alpha(camera_size: f32, threshold: f32) -> f32 {
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(threshold > 0.0) {
        return 0.0;
    }
    let ratio = camera_size / threshold;
    if ratio < 0.5 {
        1.0
    } else if ratio < 1.0 {
        (1.0 - ratio) / 0.5
    } else {
        0.0
    }
}
/// `f(v) = 1 - 0.9 * (invLog(v, .001, 100) - 1)^2` from `ZONE_COLOUR.md`.
fn zone_density_factor(value: f32) -> f32 {
    let value = value.clamp(0.001, 100.0).log10();
    let min = 0.001_f32.log10();
    let max = 100.0_f32.log10();
    let inverse = ((value - min) / (max - min)).clamp(0.0, 1.0);
    1.0 - 0.9 * (inverse - 1.0).powi(2)
}
/// World-space grid spacing for a zoom (targets ~64 screen pixels per cell).
fn grid_step(zoom: f32) -> f32 {
    let raw = (GRID_TARGET_PIXELS / zoom.max(1e-6)).max(1e-3);
    let power = 10.0_f32.powf(raw.log10().floor());
    let normalized = raw / power;
    let multiplier = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    power * multiplier
}

/// Pushes one bibite body plus its organ details.
#[allow(clippy::too_many_arguments)]
fn push_bibite(
    scene: &mut Scene,
    camera: &Camera,
    id: BibiteId,
    (record, motion): (&BibiteRecord, &BodyMotion),
    view_min: Vec2,
    view_max: Vec2,
    assets: Option<&GameAssets>,
    tails: Option<&HashMap<BibiteId, TailState>>,
    full_detail: bool,
) {
    let Some((a, b, radius)) = body_capsule(record, motion) else {
        return;
    };
    if !capsule_visible(a, b, radius, view_min, view_max) {
        return;
    }
    let tail = tails.and_then(|tails| tails.get(&id));
    if let Some(assets) = assets {
        // How long the body is on the screen decides how much of it is drawn: its mouth, eyes and arms are a pixel each from far away and cost a draw each
        // (a dot for a body of a couple of pixels, the body sprite alone for one of a few).
        let length_px = ((b - a).length() + 2.0 * radius) * camera.zoom;
        if !full_detail
            && length_px < BIBITE_DOT_PIXELS
            && let Some(color) = crate::sprites::bibite_dot_colour(assets, record, tail)
        {
            scene.dots.push(Dot {
                center: (a + b) * 0.5,
                half: radius,
                color,
            });
            return;
        }
        let body_only = !full_detail && length_px < BIBITE_BODY_ONLY_PIXELS;
        let mut has_sprites = false;
        crate::sprites::for_each_bibite_sprite(
            assets,
            record,
            motion,
            tail,
            body_only,
            |layer, sprite| {
                has_sprites = true;
                scene.push_bibite_sprite(layer, sprite);
            },
        );
        if has_sprites {
            return;
        }
    }
    let body_color = skin_color(id, record);
    scene.push_bibite_primitive(
        0,
        Primitive::Capsule {
            a,
            b,
            radius,
            color: body_color,
        },
    );

    // Organ detail only matters when a body is a few pixels wide; when zoomed
    // out the capsule alone (and the backend's LOD dot) is enough.
    let screen_radius = radius * camera.zoom;
    if record.is_corpse || screen_radius < 2.5 {
        return;
    }
    let forward = Vec2::Y.rotate(motion.rot);
    let side = forward.perp();

    // Mouth: a short bright bar across the head end of the capsule.
    let head = b + forward * (radius * 0.72);
    let mouth_color = [236, 206, 172, 230];
    scene.push_bibite_primitive(
        1,
        Primitive::Line {
            a: head - side * (radius * 0.42),
            b: head + side * (radius * 0.42),
            thickness: (radius * 0.30).max(1.0 / camera.zoom),
            color: mouth_color,
        },
    );

    // Health: a thin ring around wounded bodies (green -> red as health drops).
    let health = record.body.health.fullness().clamp(0.0, 1.0);
    if health < 0.995 {
        scene.push_bibite_primitive(
            2,
            Primitive::CircleOutline {
                center: motion.pos,
                radius: radius * 1.45,
                thickness: 1.2 / camera.zoom,
                color: mix([80, 210, 120, 200], [235, 64, 52, 210], 1.0 - health),
            },
        );
    }

    // Fat: a warm ring when the fat organ has inflated the body.
    if record.fat.inflate_factor > 0.05 {
        scene.push_bibite_primitive(
            3,
            Primitive::CircleOutline {
                center: motion.pos,
                radius: radius * 1.2,
                thickness: 1.0 / camera.zoom,
                color: [222, 180, 64, 170],
            },
        );
    }
}

/// Bibite body capsule `(a, b, radius)` in world units, centred on `pos`.
///
/// The collider is a vertical capsule of `width × height` (`CapsuleGeometry`)
/// scaled by `d1Size`; `BODY_VISUAL_SCALE` makes it look like the game's sprite.
fn body_capsule(record: &BibiteRecord, motion: &BodyMotion) -> Option<(Vec2, Vec2, f32)> {
    let geometry = &record.body.geometry;
    if !geometry.d1_size.is_finite() || geometry.d1_size <= 0.0 {
        return None;
    }
    let capsule = geometry.capsule().scaled(geometry.d1_size);
    let width = capsule.size.x * BODY_VISUAL_SCALE;
    let height = capsule.size.y * BODY_VISUAL_SCALE;
    let radius = (width * 0.5).max(1e-3);
    let half_segment = ((height - width) * 0.5).max(0.0);
    let forward = Vec2::Y.rotate(motion.rot);
    let a = motion.pos - forward * half_segment;
    let b = motion.pos + forward * half_segment;
    Some((a, b, radius))
}

/// How long a bibite's body is, nose to tail, in world units (what decides how much of it is drawn from far away: [`BIBITE_DOT_PIXELS`]; `push_bibite` works
/// it out from the capsule it has at hand).
#[cfg(test)]
pub(crate) fn body_length(record: &BibiteRecord, motion: &BodyMotion) -> Option<f32> {
    let (a, b, radius) = body_capsule(record, motion)?;
    Some((b - a).length() + 2.0 * radius)
}

/// Body radius (world units) used for hit-testing and the selection ring.
fn body_radius(record: &BibiteRecord) -> f32 {
    let geometry = &record.body.geometry;
    let capsule = geometry.capsule().scaled(geometry.d1_size.max(0.0));
    (capsule.size.x * 0.5 * BODY_VISUAL_SCALE).max(1e-3)
}

/// Converts the genome skin pigments to a display colour (the capsule stand-in, used when no game art is loaded).
///
/// `ColorR/G/B` are 0..=1 genes, and the colour the game's materials get from them is `GenesToColor` of them, not
/// the genes themselves (the basic bibite, 0.1 / 0.1 / 0.1, is light grey). Corpses are desaturated, damaged bodies
/// tint towards red. `is_rain` easter-egg bibites get a deterministic rainbow hue.
fn skin_color(id: BibiteId, record: &BibiteRecord) -> Rgba {
    if record.is_corpse {
        let decay = record.body.corpse_decay.clamp(0.0, 1.0);
        return mix(CORPSE, [58, 40, 38, 235], decay);
    }
    if !record.is_ready {
        return [96, 100, 108, 235];
    }

    let rgb = if record.meta.is_rain {
        hue_color(id.handle().slot() as f32 * 0.618_034 % 1.0)
    } else {
        pigment_rgb(record.color)
    };

    // Wounded bibites trend red so population health is visible at a glance.
    let mut color = [rgb[0], rgb[1], rgb[2], 235];
    let health = record.body.health.fullness().clamp(0.0, 1.0);
    if health < 0.5 {
        let tint = (0.5 - health) * 1.2;
        color = mix(color, [225, 56, 44, 235], tint);
    }
    color
}

/// Converts the three skin-pigment genes (`0..=1`, `ColorR/G/B`) to the 8-bit body colour of the game
/// (`BibiteGenes.GenesToColor`: the basic bibite's 0.1 / 0.1 / 0.1 is 230 / 230 / 230).
#[must_use]
pub fn pigment_rgb(genes: [f32; 3]) -> [u8; 3] {
    let color = crate::assets::genes_to_color(genes[0], genes[1], genes[2]);
    [
        unit_to_u8(color[0]),
        unit_to_u8(color[1]),
        unit_to_u8(color[2]),
    ]
}

/// Deterministic rainbow colour from a `0..=1` hue.
fn hue_color(hue: f32) -> [u8; 3] {
    let h = (hue.fract() + 1.0).fract() * 6.0;
    let sector = h.floor() as i32;
    let f = h - h.floor();
    let (r, g, b) = match sector {
        0 => (1.0, f, 0.0),
        1 => (1.0 - f, 1.0, 0.0),
        2 => (0.0, 1.0, f),
        3 => (0.0, 1.0 - f, 1.0),
        4 => (f, 0.0, 1.0),
        _ => (1.0, 0.0, 1.0 - f),
    };
    [unit_to_u8(r), unit_to_u8(g), unit_to_u8(b)]
}

#[inline]
fn unit_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Linear blend between two RGBA colours (`t` in `0..=1`).
#[must_use]
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let blend = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        blend(a[0], b[0]),
        blend(a[1], b[1]),
        blend(a[2], b[2]),
        blend(a[3], b[3]),
    ]
}

fn rects_intersect(a_min: Vec2, a_max: Vec2, b_min: Vec2, b_max: Vec2) -> bool {
    a_min.x <= b_max.x && a_max.x >= b_min.x && a_min.y <= b_max.y && a_max.y >= b_min.y
}

fn circle_visible(center: Vec2, radius: f32, view_min: Vec2, view_max: Vec2) -> bool {
    center.x + radius >= view_min.x
        && center.x - radius <= view_max.x
        && center.y + radius >= view_min.y
        && center.y - radius <= view_max.y
}

fn capsule_visible(a: Vec2, b: Vec2, radius: f32, view_min: Vec2, view_max: Vec2) -> bool {
    let min = Vec2::new(a.x.min(b.x) - radius, a.y.min(b.y) - radius);
    let max = Vec2::new(a.x.max(b.x) + radius, a.y.max(b.y) + radius);
    rects_intersect(min, max, view_min, view_max)
}

mod cell_layers;
mod gpu;
mod software;

pub use gpu::*;
pub use software::*;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
#[cfg(test)]
mod zoom_tests;
