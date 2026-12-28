//! Pure 2-D collision geometry and a deterministic sequential-impulse solver.
//!
//! This module replaces Unity's Box2D for the headless engine (see
//! `docs/ARCHITECTURE.md` §7). It is deliberately store-free: callers build a
//! slice of [`crate::physics::PhysicsBody`] values (B2 adapts `BibiteStore`/`PelletStore`/
//! `EggStore` into this representation each tick), call [`crate::physics::step`], and write the
//! poses/velocities back through the public fields.
//!
//! ## Captured configuration
//!
//! All constants come from the parity capture
//! `testdata/parity/prefab_dump.json` (game `0.6.3.1`, Unity `6000.0.44f1`)
//! and Lead's P1 task:
//! * `physics2d.properties`: gravity `(0,0)`, velocityIterations `5`,
//!   positionIterations `3`, `defaultContactOffset` `0.01`, `bounceThreshold`
//!   `1`, `maxLinearCorrection` `0.2`, `maxAngularCorrection` `8`,
//!   `maxTranslationSpeed` `100`, `maxRotationSpeed` `360`,
//!   `baumgarteScale` `0.2`.
//! * collider prefabs: bibite Body capsule `(5,9)` offset `(-1.5,0)`, Tail
//!   capsule `(5,7)` offset `(0,-4.7)` (the tail is also
//!   `BibiteBody.bodyCollider`, which the game's inflate code overwrites),
//!   Mouth box `(2.72,7)` offset `(2.38,0)` trigger; egg circle radius `5`
//!   offset `(0,-0.5)`; pellet circle radius `2.5`. All prefab units are
//!   scaled by the entity transform by the caller (body `d1Size`, pellet
//!   `sqrt(amount/20)`, egg `D1SizeAtBirth`).
//! * `physics_materials`: `corps` friction `0.15` / bounciness `0.1` (bibite
//!   capsules and egg), `BouncyBox` `0.4` / `0.4` (plant pellet),
//!   `Slippery` `0.02` / `0.0` (meat pellet). Friction combine `Mean`,
//!   bounce combine `Maximum`.
//! * layer matrix: layers 0..11 = `Default, TransparentFX, IgnoreRaycast,
//!   UIRenders, Water, UI, UIPhysics, SceneTriggers, bibite, pellets,
//!   pheromones, UIRenders2`; enabled pairs are exactly `(6,6)`, `(7,8)`,
//!   `(7,9)`, `(8,8)`, `(8,9)`, `(9,9)`.
//!
//! ## Intentional P1 limitations
//!
//! * The broadphase is a deterministic sweep-and-prune over collider AABBs
//!   (kept inside this module because world-dev's `SpatialHash` is keyed by
//!   arena handles; the P1 solver is handle-free so it can be tested in
//!   isolation). It becomes a uniform hash later if profiling needs it.
//! * Each primitive pair produces one contact point (enough for the required
//!   circle/capsule/box behaviour and tests; 2-point box manifolds are a later
//!   refinement).
//! * Sleeping, sub-stepping, composite colliders and arbitrary polygon shapes
//!   are not modelled (the captured configuration has none of the latter
//!   enabled).
//! * `capsule-box` uses a deterministic 32-step ternary search for the closest
//!   point on the capsule segment to the oriented box (convex 1-D problem,
//!   error < 1e-6); a closed form is possible but unnecessary here.
//!
//! All state is `f32`; the tick path reuses [`crate::physics::PhysicsScratch`] buffers and does
//! not allocate once warm.

use crate::math::{Vec2, clamp};
use crate::sim::{LoadStats, PhysicsWork, Stage, StageClock};
use rayon::prelude::*;
use std::time::Instant;

// ---------------------------------------------------------------------------
// Prefab constants (captured; see module docs)
// ---------------------------------------------------------------------------

/// Captured Unity prefab values that B2 needs to build physics shapes.
pub mod prefab {
    use crate::math::Vec2;

    /// Bibite `Body` capsule size `(width, height)` in local units.
    pub const BODY_CAPSULE_SIZE: Vec2 = Vec2::new(5.0, 9.0);
    /// Bibite `Body` capsule offset in local units.
    pub const BODY_CAPSULE_OFFSET: Vec2 = Vec2::new(-1.5, 0.0);
    /// Bibite `Tail` capsule size (also `BibiteBody.bodyCollider`).
    pub const TAIL_CAPSULE_SIZE: Vec2 = Vec2::new(5.0, 7.0);
    /// Bibite `Tail` capsule offset.
    pub const TAIL_CAPSULE_OFFSET: Vec2 = Vec2::new(0.0, -4.7);
    /// `Body`/`Mouth` child local rotation (Unity quaternion z=0.707107 →
    /// 90°, from assets/game/prefabs.json; `Tail` has identity rotation).
    pub const PART_ROTATION: f32 = std::f32::consts::FRAC_PI_2;
    /// Mouth trigger box size for the herbivore base form.
    pub const MOUTH_BOX_SIZE: Vec2 = Vec2::new(2.72, 7.0);
    /// Mouth trigger box offset in the Mouth child's local frame.
    pub const MOUTH_BOX_OFFSET: Vec2 = Vec2::new(2.38, 0.0);

    /// Game mouth-box length for a diet (`BibiteMouth.cs:295-298`):
    /// `diet < 0.5 ? 7 - 8*diet : 3`, width 2.72.
    #[must_use]
    pub fn mouth_box_size(diet: f32) -> Vec2 {
        Vec2::new(2.72, if diet < 0.5 { 7.0 - 8.0 * diet } else { 3.0 })
    }

    /// Mouth child offset in the bibite body frame (90° child rotation).
    #[must_use]
    pub fn mouth_offset(d1: f32) -> Vec2 {
        MOUTH_BOX_OFFSET.rotate(PART_ROTATION) * d1
    }

    /// Tail capsule size including the fat inflate lerp
    /// (`BibiteBody.cs:733-734`: 5→8.5 wide, 7→10.5 tall).
    #[must_use]
    pub fn tail_capsule_size(inflate_factor: f32) -> Vec2 {
        let t = inflate_factor.clamp(0.0, 1.0);
        Vec2::new(5.0 + 3.5 * t, 7.0 + 3.5 * t)
    }

    /// Tail capsule offset including inflate (`-4.7 → -5.5`).
    #[must_use]
    pub fn tail_capsule_offset(inflate_factor: f32) -> Vec2 {
        Vec2::new(0.0, -4.7 - 0.8 * inflate_factor.clamp(0.0, 1.0))
    }

    /// `Body` capsule offset in the bibite body frame (90° child rotation).
    #[must_use]
    pub fn body_capsule_offset(d1: f32) -> Vec2 {
        BODY_CAPSULE_OFFSET.rotate(PART_ROTATION) * d1
    }
    /// Egg circle radius (before transform scale).
    pub const EGG_CIRCLE_RADIUS: f32 = 5.0;
    /// Egg circle offset.
    pub const EGG_CIRCLE_OFFSET: Vec2 = Vec2::new(0.0, -0.5);
    /// Pellet circle radius at transform scale 1 (amount `20 u²`).
    pub const PELLET_CIRCLE_RADIUS: f32 = 2.5;
    /// Bibite/egg physics material friction (`corps`).
    pub const CORPS_FRICTION: f32 = 0.15;
    /// Bibite/egg physics material bounciness (`corps`).
    pub const CORPS_RESTITUTION: f32 = 0.1;
    /// Plant pellet physics material friction (`BouncyBox`). The asset says 0.4; against the game a plant pellet hit by the side of a bibite is carried
    /// forward further than 0.4 gives (a pass-by at a gap of -0.01 .. 0.8: 7.4 u against 6.3, while a meat pellet, friction 0.02, matches within 3 %) and
    /// piles of plant pellets pushed by a bibite end 1 u behind the game's at 76 ticks. Fitted: 0.7 (glancing hits 6.6 -> 2.6 u of total error, jittered
    /// piles 16.7 -> 12.2). Why the asset's value is not what runs is not known.
    pub const PLANT_FRICTION: f32 = 0.7;
    /// Plant pellet physics material bounciness (`BouncyBox`).
    pub const PLANT_RESTITUTION: f32 = 0.4;
    /// Meat pellet physics material friction (`Slippery`).
    pub const MEAT_FRICTION: f32 = 0.02;
    /// Meat pellet physics material bounciness (`Slippery`).
    pub const MEAT_RESTITUTION: f32 = 0.0;
    /// Prefab linear damping for bibites, pellets and eggs.
    pub const LINEAR_DAMPING: f32 = 1.0;
    /// Prefab angular damping for bibites.
    pub const BIBITE_ANGULAR_DAMPING: f32 = 0.5;
    /// Prefab angular damping for pellets.
    pub const PELLET_ANGULAR_DAMPING: f32 = 2.0;
    /// Prefab angular damping for eggs.
    pub const EGG_ANGULAR_DAMPING: f32 = 1.0;
}

// ---------------------------------------------------------------------------
// Layers and collision filtering
// ---------------------------------------------------------------------------

/// Name of each captured layer, indexed by layer id (`0..=11`).
pub const LAYER_NAMES: [&str; 12] = [
    "Default",
    "TransparentFX",
    "IgnoreRaycast",
    "UIRenders",
    "Water",
    "UI",
    "UIPhysics",
    "SceneTriggers",
    "bibite",
    "pellets",
    "pheromones",
    "UIRenders2",
];
/// `UIPhysics` layer (6) — only collides with itself in the capture.
pub const LAYER_UI_PHYSICS: u8 = 6;
/// `SceneTriggers` layer (7).
pub const LAYER_SCENE_TRIGGERS: u8 = 7;
/// `bibite` layer (8).
pub const LAYER_BIBITE: u8 = 8;
/// `pellets` layer (9).
pub const LAYER_PELLETS: u8 = 9;
/// `pheromones` layer (10). Nothing collides with it physically; pheromone
/// spots are query-only.
pub const LAYER_PHEROMONES: u8 = 10;
/// Number of captured layers with names.
pub const LAYER_COUNT: usize = 12;

/// Enabled collision pairs from the captured matrix (symmetric).
const ENABLED_PAIRS: [(u8, u8); 6] = [(6, 6), (7, 8), (7, 9), (8, 8), (8, 9), (9, 9)];

/// Returns whether two layers collide, exactly per the captured matrix
/// (`testdata/parity/prefab_dump.json`, `ignore_layer_collision_matrix`).
pub fn collision_allowed(layer_a: u8, layer_b: u8) -> bool {
    let (low, high) = if layer_a <= layer_b {
        (layer_a, layer_b)
    } else {
        (layer_b, layer_a)
    };
    ENABLED_PAIRS.contains(&(low, high))
}

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// Rule used to combine two colliders' friction or restitution values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CombineRule {
    /// Geometric mean (`sqrt(a * b)`) — Box2D's `b2MixFriction`, captured as
    /// Unity's `Mean`.
    #[default]
    Mean,
    /// Smaller of the two values.
    Min,
    /// Product of the two values.
    Multiply,
    /// Larger of the two values (Box2D's `b2MixRestitution`, captured as
    /// Unity's `Maximum`).
    Maximum,
}

impl CombineRule {
    /// Combines two material coefficients.
    pub fn combine(self, a: f32, b: f32) -> f32 {
        match self {
            Self::Mean => (a * b).max(0.0).sqrt(),
            Self::Min => a.min(b),
            Self::Multiply => a * b,
            Self::Maximum => a.max(b),
        }
    }
}

/// Captured `Physics2D`/prefab configuration for the solver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsConfig {
    /// Sequential velocity iterations (`physics2d.properties.velocityIterations`).
    pub velocity_iterations: u32,
    /// Position-correction iterations (`positionIterations`).
    pub position_iterations: u32,
    /// Contact skin/generation offset (`defaultContactOffset`).
    pub contact_offset: f32,
    /// How far apart two solid shapes may be and still hold a contact (the soft step's speculative contacts: the bodies may close the gap, no
    /// further). Measured against the original's collisions.
    pub speculative_distance: f32,
    /// Minimum approach speed for restitution (`bounceThreshold`).
    pub bounce_threshold: f32,
    /// Maximum linear speed in u/s (`maxTranslationSpeed`).
    pub max_translation_speed: f32,
    /// Maximum angular speed in degrees/s (`maxRotationSpeed`).
    pub max_rotation_speed: f32,
    /// Box2D linear slop (position-solver target overlap).
    ///
    /// ASSUMPTION(BOX2D) — `b2_linearSlop = 0.005`; Unity does not expose it.
    pub linear_slop: f32,
    /// Baumgarte position-correction factor (`baumgarteScale`).
    pub baumgarte: f32,
    /// Maximum positional correction per iteration (`maxLinearCorrection`).
    pub max_linear_correction: f32,
    /// SPEC-003 (D3): the bounce of a contact is a `velocityBias` fixed when the step's contacts are initialised and solved inside the velocity
    /// iterations (`b2ContactSolver`'s constructor: `velocityBias = -restitution * vRel` when `vRel < -b2_velocityThreshold`, the threshold being
    /// `bounce_threshold`), as Box2D 2.4 does. `false` applies the bounce as an extra impulse after the iterations (`b2ApplyRestitution` of Box2D 3).
    /// Only the one-step Box2D 2.4 solver reads it.
    pub restitution_velocity_bias: bool,
    /// Maximum angular correction per position iteration
    /// (`maxAngularCorrection`, degrees).
    pub max_angular_correction: f32,
    /// Contacts found before the shapes touch when the step's motion will bring them together (the game's contacts catch a body flying at another one;
    /// measured at ten steps per tick). At one step per tick the game finds a contact only once the shapes touch (within the contact offset), a tick later.
    pub catch_fast_approach: bool,
    /// Box2D 2.4's solver for the step (velocity iterations, positions integrated with the solved velocities, then Baumgarte position iterations): the game at one
    /// physics step per tick. Off with the soft step (the game slowed down to ten steps per tick).
    pub box2d_solver: bool,
    /// Substeps of one step (the game's solver is Box2D's soft step: measured against the original, a body's damping and motion are split in ten).
    pub substeps: u32,
    /// Physics steps of one tick (the game runs ten, `FixedUpdate` adding the muscles' force before each): the bodies that touch, or are about to,
    /// are stepped that many times with the contacts found again every time; with 1 a tick is one step of `substeps` substeps.
    pub fine_steps: u32,
    /// Contact softness (`b2WorldDef::contactHertz`, capped at a quarter of the substep rate), its damping ratio, and the fastest a contact pushes
    /// overlapping bodies apart (`contactPushMaxVelocity`). Measured against the original with bodies spawned deep inside each other (a 400-unit pellet
    /// 1.2 units into a bibite is out by the end of the first tick, 6 units of separation in ten steps): the cap of the hertz (75 at ten steps of 30 ticks
    /// per second), a damping ratio of 1 and no limit on the push; the defaults of Box2D (30 Hz, 10, 3) take twelve ticks.
    pub contact_hertz: f32,
    /// See above.
    pub contact_damping_ratio: f32,
    /// See above.
    pub contact_push_speed: f32,
    /// A pellet that gets held has no drag (`disableDragOnHeldPellet`): the grabs made inside the steps need it.
    pub held_drag_off: bool,
    /// Friction combination rule (captured `Mean`).
    pub friction_combine: CombineRule,
    /// Restitution combination rule (captured `Maximum`).
    pub restitution_combine: CombineRule,
}

/// Tests of the ten-step machinery (the game slowed to 0.1x) ask for it: the guard makes [`PhysicsConfig::default`] on this thread ten steps of ten substeps.
#[cfg(test)]
pub(crate) struct TenStepsGuard;

#[cfg(test)]
thread_local! {
    static TEN_STEPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
impl Drop for TenStepsGuard {
    fn drop(&mut self) {
        TEN_STEPS.with(|flag| flag.set(false));
    }
}

/// See [`TenStepsGuard`].
#[cfg(test)]
pub(crate) fn ten_steps_for_this_test() -> TenStepsGuard {
    TEN_STEPS.with(|flag| flag.set(true));
    TenStepsGuard
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        #[cfg(not(test))]
        {
            static CACHED: std::sync::OnceLock<PhysicsConfig> = std::sync::OnceLock::new();
            *CACHED.get_or_init(Self::from_env)
        }
        #[cfg(test)]
        {
            Self::from_env()
        }
    }
}

impl PhysicsConfig {
    fn from_env() -> Self {
        // The game at 1x speed (and faster) runs ONE physics step of `1 / simTPS` per tick (measured against the original on a 1200-bibite save: a
        // body's displacement is `dt * v_next`). `RUSTIBITES_PHYS="<fine_steps>,<substeps>"` overrides it (10,10 is the game slowed to 0.1x: ten
        // FixedUpdates of a tenth of the time each).
        let (fine, subs) = std::env::var("RUSTIBITES_PHYS")
            .ok()
            .and_then(|v| {
                let mut it = v.split(',').filter_map(|x| x.trim().parse::<u32>().ok());
                Some((it.next()?, it.next()?))
            })
            .unwrap_or((1, 1));
        #[cfg(test)]
        let (fine, subs) = if TEN_STEPS.with(std::cell::Cell::get) {
            (DAMPING_SLICES as u32, DAMPING_SLICES as u32)
        } else {
            (fine, subs)
        };
        Self {
            velocity_iterations: 5,
            position_iterations: 3,
            contact_offset: 0.01,
            // (Box2D 2.4 finds a contact within the shapes' skin, 0.01; the soft step looks 0.05 ahead.)
            speculative_distance: match std::env::var("RUSTIBITES_SPEC")
                .ok()
                .and_then(|v| v.trim().parse::<f32>().ok())
            {
                Some(value) => value,
                None => {
                    if fine == 1 && subs == 1 {
                        0.01
                    } else {
                        0.05
                    }
                }
            },
            bounce_threshold: 1.0,
            max_translation_speed: 400.0,
            max_rotation_speed: 360.0,
            linear_slop: 0.005,
            baumgarte: 0.2,
            max_linear_correction: 0.2,
            restitution_velocity_bias: true,
            max_angular_correction: 8.0,
            box2d_solver: match std::env::var("RUSTIBITES_BOX2D").ok().as_deref() {
                Some("1") => true,
                Some("0") => false,
                _ => fine == 1 && subs == 1,
            },
            catch_fast_approach: match std::env::var("RUSTIBITES_CATCH").ok().as_deref() {
                Some("1") => true,
                Some("0") => false,
                _ => fine > 1,
            },
            substeps: subs,
            fine_steps: fine,
            contact_hertz: 1000.0,
            contact_damping_ratio: 1.0,
            contact_push_speed: 1000.0,
            held_drag_off: false,
            friction_combine: CombineRule::Mean,
            restitution_combine: CombineRule::Maximum,
        }
    }
}

// ---------------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------------

/// Axis-aligned world bounds rectangle (`[min, max]` inclusive).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldBounds {
    /// Minimum corner.
    pub min: Vec2,
    /// Maximum corner.
    pub max: Vec2,
}

impl WorldBounds {
    /// Builds bounds from a half extent centred on the origin.
    pub fn from_half_extent(half_extent: Vec2) -> Self {
        Self {
            min: -half_extent,
            max: half_extent,
        }
    }

    /// Builds bounds from two corners.
    pub fn from_min_max(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    /// Returns whether a point is inside the bounds.
    pub fn contains(&self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    /// Clamps a point into the bounds.
    pub fn clamp_point(&self, point: Vec2) -> Vec2 {
        Vec2::new(
            clamp(point.x, self.min.x, self.max.x),
            clamp(point.y, self.min.y, self.max.y),
        )
    }

    /// Returns whether an AABB overlaps the bounds.
    pub fn overlaps(&self, aabb: &Aabb) -> bool {
        aabb.max.x >= self.min.x
            && aabb.min.x <= self.max.x
            && aabb.max.y >= self.min.y
            && aabb.min.y <= self.max.y
    }

    /// Width and height of the rectangle.
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }
}

/// Axis-aligned bounding box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aabb {
    /// Minimum corner.
    pub min: Vec2,
    /// Maximum corner.
    pub max: Vec2,
}

impl Aabb {
    /// Bounding box around a point with a radius.
    pub fn around(point: Vec2, radius: f32) -> Self {
        let r = Vec2::splat(radius);
        Self {
            min: point - r,
            max: point + r,
        }
    }

    /// Merges two boxes.
    pub fn merge(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Returns whether two boxes overlap (touching counts).
    pub fn overlaps(&self, other: &Self) -> bool {
        self.max.x >= other.min.x
            && other.max.x >= self.min.x
            && self.max.y >= other.min.y
            && other.max.y >= self.min.y
    }

    /// Centre of the box.
    pub fn centre(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// Half extents of the box.
    pub fn half_extents(&self) -> Vec2 {
        (self.max - self.min) * 0.5
    }
}

// ---------------------------------------------------------------------------
// Shapes, poses and colliders
// ---------------------------------------------------------------------------

/// A 2-D pose: translation plus rotation in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// World position.
    pub pos: Vec2,
    /// World rotation in radians (positive = counter-clockwise).
    pub rot: f32,
}

impl Pose {
    /// Creates a pose.
    pub fn new(pos: Vec2, rot: f32) -> Self {
        Self { pos, rot }
    }

    /// Transforms a local point into world space.
    pub fn point(&self, local: Vec2) -> Vec2 {
        self.pos + local.rotate(self.rot)
    }

    /// Local +Y axis in world space.
    pub fn up(&self) -> Vec2 {
        Vec2::Y.rotate(self.rot)
    }

    /// Local +X axis in world space.
    pub fn right(&self) -> Vec2 {
        Vec2::X.rotate(self.rot)
    }
}

/// Collision shape in local units (callers pre-scale sizes by the transform
/// scale: body `d1Size`, pellet `sqrt(amount/20)`, egg `D1SizeAtBirth`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Circle (pellets, eggs).
    Circle {
        /// Radius.
        radius: f32,
    },
    /// Capsule (bibite body/tail), axis along local +Y.
    Capsule {
        /// Half length of the centre segment (excluding caps).
        half_height: f32,
        /// Cap radius.
        radius: f32,
    },
    /// Oriented box (mouth trigger; static zone/bounds boxes).
    Box {
        /// Half extents on local x/y.
        half_extents: Vec2,
    },
}

impl Shape {
    /// Builds a circle.
    pub fn circle(radius: f32) -> Self {
        Self::Circle { radius }
    }

    /// Builds a vertical capsule from a Unity `CapsuleCollider2D` size:
    /// `radius = size.x/2`, `half_height = max(size.y/2 - radius, 0)`.
    pub fn capsule_from_size(size: Vec2) -> Self {
        let radius = size.x * 0.5;
        Self::Capsule {
            half_height: (size.y * 0.5 - radius).max(0.0),
            radius,
        }
    }

    /// Builds an oriented box from a Unity `BoxCollider2D` size.
    pub fn box_from_size(size: Vec2) -> Self {
        Self::Box {
            half_extents: size * 0.5,
        }
    }

    /// Radius of a circle that encloses the shape.
    pub fn bounding_radius(&self) -> f32 {
        match *self {
            Self::Circle { radius } => radius,
            Self::Capsule {
                half_height,
                radius,
            } => half_height + radius,
            Self::Box { half_extents } => half_extents.length(),
        }
    }

    /// World-space AABB for a pose.
    pub fn aabb(&self, pose: Pose) -> Aabb {
        match *self {
            Self::Circle { radius } => Aabb::around(pose.pos, radius),
            Self::Capsule {
                half_height,
                radius,
            } => {
                let axis = pose.up() * half_height;
                let a = pose.pos + axis;
                let b = pose.pos - axis;
                let r = Vec2::splat(radius);
                Aabb {
                    min: a.min(b) - r,
                    max: a.max(b) + r,
                }
            }
            Self::Box { half_extents } => {
                let (sin, cos) = pose.rot.sin_cos();
                let hx = half_extents.x;
                let hy = half_extents.y;
                let pt = |x: f32, y: f32| {
                    Vec2::new(
                        pose.pos.x + x * cos - y * sin,
                        pose.pos.y + x * sin + y * cos,
                    )
                };
                let corners = [pt(-hx, -hy), pt(hx, -hy), pt(hx, hy), pt(-hx, hy)];
                let mut min = corners[0];
                let mut max = corners[0];
                for corner in &corners[1..] {
                    min = min.min(*corner);
                    max = max.max(*corner);
                }
                Aabb { min, max }
            }
        }
    }
}

/// One collider attached to a body (local offset and rotation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collider {
    /// Local shape.
    pub shape: Shape,
    /// Offset in the body's local frame.
    pub offset: Vec2,
    /// Rotation relative to the body, radians.
    pub rotation: f32,
    /// True for triggers/sensors: overlaps are reported but never resolved.
    pub is_sensor: bool,
    /// Friction coefficient (captured physics material).
    pub friction: f32,
    /// Restitution/bounciness (captured physics material).
    pub restitution: f32,
}

impl Collider {
    /// Solid collider with the captured `corps` defaults.
    pub fn solid(shape: Shape) -> Self {
        Self {
            shape,
            offset: Vec2::ZERO,
            rotation: 0.0,
            is_sensor: false,
            friction: prefab::CORPS_FRICTION,
            restitution: prefab::CORPS_RESTITUTION,
        }
    }

    /// Sensor/trigger collider.
    pub fn sensor(shape: Shape) -> Self {
        Self {
            shape,
            offset: Vec2::ZERO,
            rotation: 0.0,
            is_sensor: true,
            friction: prefab::CORPS_FRICTION,
            restitution: prefab::CORPS_RESTITUTION,
        }
    }

    /// Sets the friction/restitution pair (builder style).
    pub fn with_material(mut self, friction: f32, restitution: f32) -> Self {
        self.friction = friction;
        self.restitution = restitution;
        self
    }

    /// Sets the local offset (builder style).
    pub fn with_offset(mut self, offset: Vec2) -> Self {
        self.offset = offset;
        self
    }

    /// Sets the local rotation (builder style).
    pub fn with_rotation(mut self, rotation: f32) -> Self {
        self.rotation = rotation;
        self
    }

    /// World pose of this collider for a body pose.
    #[inline]
    pub fn world_pose(&self, body_pose: Pose) -> Pose {
        Pose {
            pos: body_pose.point(self.offset),
            rot: body_pose.rot + self.rotation,
        }
    }

    /// World pose of this collider for a body pose with precomputed `(sin, cos)` of `body_pose.rot`.
    #[inline]
    pub fn world_pose_sc(&self, body_pose: Pose, sin: f32, cos: f32) -> Pose {
        Pose {
            pos: Vec2::new(
                body_pose.pos.x + self.offset.x * cos - self.offset.y * sin,
                body_pose.pos.y + self.offset.x * sin + self.offset.y * cos,
            ),
            rot: body_pose.rot + self.rotation,
        }
    }

    /// World-space AABB from an already-computed world pose.
    #[inline]
    pub fn aabb_from_world_pose(&self, world_pose: Pose) -> Aabb {
        let tight = self.shape.aabb(world_pose);
        Aabb {
            min: tight.min - Vec2::splat(AABB_MARGIN),
            max: tight.max + Vec2::splat(AABB_MARGIN),
        }
    }

    /// World-space AABB.
    #[inline]
    pub fn aabb(&self, body_pose: Pose) -> Aabb {
        self.aabb_from_world_pose(self.world_pose(body_pose))
    }
}

// ---------------------------------------------------------------------------
// Bodies
// ---------------------------------------------------------------------------

/// Maximum number of colliders on one physics body (a bibite needs 3: Body,
/// Tail, Mouth trigger; pellets/eggs need 1).
pub const MAX_COLLIDERS: usize = 3;

/// A rigid body in the pure solver. B2 fills this from the stores each tick
/// (or keeps a mirror array) and writes poses/velocities back afterwards.
///
/// The fields are laid out in the order they are declared and the body starts on a cache line: the pose, the velocities, the mass
/// and the damping of the first 60 bytes are what a bibite's body is given again every tick, the colliders behind them only when it
/// grows (see `BibiteStore::step_physics`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C, align(64))]
pub struct PhysicsBody {
    /// Caller-defined identity (e.g. packed entity kind + arena index).
    pub tag: u64,
    /// World position.
    pub pos: Vec2,
    /// World rotation, radians.
    pub rot: f32,
    /// Linear velocity (u/s).
    pub vel: Vec2,
    /// Angular velocity (rad/s).
    pub ang_vel: f32,
    /// Mass (g). Zero for static bodies.
    pub mass: f32,
    /// Rotational inertia (mass·u²).
    pub inertia: f32,
    /// `1/mass` (0 when static).
    pub inv_mass: f32,
    /// `1/inertia` (0 when static or infinite inertia).
    pub inv_inertia: f32,
    /// Linear damping (1/s, captured prefab per-entity value).
    pub linear_damping: f32,
    /// Angular damping (1/s).
    pub angular_damping: f32,
    /// Captured Unity layer id (see [`LAYER_NAMES`]).
    pub layer: u8,
    /// Whether the body is simulated at all (inactive bodies are skipped).
    pub active: bool,
    /// Whether the body is static (no integration, infinite mass).
    pub is_static: bool,
    /// The force and torque the body's own muscles push with this step (`Rigidbody2D.AddForce`, `AddTorque`): the step integrates them with
    /// the damping, a slice at a time.
    pub force: Vec2,
    /// See `force`.
    pub torque: f32,
    /// Tag of the body this one is held by (0: none). The game joins what a bibite holds with a `FixedJoint2D`, whose bodies do
    /// not collide: the solid contacts of the pair are skipped (the sensors still see each other).
    pub attached_to: u64,
    /// How many more bodies this one's mouth would grab this tick (0: it does not want to grab, or its ten links are taken).
    pub grab_slots: u8,
    /// How far the body's box in the broadphase reaches beyond its colliders (a mouth that wants to grab must meet what it moves into during the tick).
    pub box_margin: f32,
    /// Whether a mouth may grab this body (`GrabbableObject`: pellets and bibites).
    pub grabbable: bool,
    colliders: [Collider; MAX_COLLIDERS],
    collider_count: usize,
}

impl PhysicsBody {
    /// Creates a static body (infinite mass) with no colliders.
    pub fn new_static(tag: u64, layer: u8) -> Self {
        Self {
            tag,
            pos: Vec2::ZERO,
            rot: 0.0,
            vel: Vec2::ZERO,
            ang_vel: 0.0,
            mass: 0.0,
            inertia: 0.0,
            inv_mass: 0.0,
            inv_inertia: 0.0,
            linear_damping: prefab::LINEAR_DAMPING,
            angular_damping: prefab::BIBITE_ANGULAR_DAMPING,
            layer,
            active: true,
            is_static: true,
            force: Vec2::ZERO,
            torque: 0.0,
            attached_to: 0,
            grab_slots: 0,
            box_margin: 0.0,
            grabbable: false,
            colliders: [Collider::solid(Shape::circle(0.0)); MAX_COLLIDERS],
            collider_count: 0,
        }
    }

    /// Creates a dynamic body. `mass`/`inertia` must be finite and positive;
    /// non-positive values produce zero inverse mass (Box2D's massless-body
    /// behaviour).
    pub fn new_dynamic(tag: u64, layer: u8, mass: f32, inertia: f32) -> Self {
        let mut body = Self::new_static(tag, layer);
        body.is_static = false;
        body.set_mass(mass, inertia);
        body
    }

    /// Makes of whatever this was the active, dynamic body `tag` of one collider that nothing pushes or holds, in the state of `solved` (its
    /// centre of mass is its origin). The caller gives the mass and the inertia. Only what a body of one collider has is written.
    #[inline]
    pub(crate) fn become_free_body(
        &mut self,
        tag: u64,
        layer: u8,
        collider: Collider,
        solved: &SolverBody,
    ) {
        self.tag = tag;
        self.pos = solved.pos;
        self.rot = solved.rot;
        self.vel = solved.vel;
        self.ang_vel = solved.ang_vel;
        self.inv_mass = solved.inv_mass;
        self.inv_inertia = solved.inv_inertia;
        self.linear_damping = solved.linear_damping;
        self.angular_damping = solved.angular_damping;
        self.layer = layer;
        self.active = true;
        self.is_static = false;
        self.force = Vec2::ZERO;
        self.torque = 0.0;
        self.attached_to = 0;
        self.grab_slots = 0;
        self.box_margin = 0.0;
        self.colliders[0] = collider;
        self.collider_count = 1;
    }

    /// Tests: the body with no collider at all, whatever is left in the places of those it does not have.
    #[cfg(test)]
    pub(crate) fn without_colliders(&self) -> Self {
        Self {
            colliders: [Collider::solid(Shape::circle(0.0)); MAX_COLLIDERS],
            collider_count: 0,
            ..*self
        }
    }

    /// Updates mass/inertia and their inverses.
    pub fn set_mass(&mut self, mass: f32, inertia: f32) {
        self.mass = mass;
        self.inertia = inertia;
        self.inv_mass = inverse(mass);
        self.inv_inertia = inverse(inertia);
    }

    /// The body's box for the broadphase: the colliders' box and the margin the body asks for.
    pub fn swept_aabb(&self) -> Option<Aabb> {
        let aabb = self.aabb()?;
        if self.box_margin > 0.0 {
            let margin = Vec2::splat(self.box_margin);
            Some(Aabb {
                min: aabb.min - margin,
                max: aabb.max + margin,
            })
        } else {
            Some(aabb)
        }
    }

    /// Pose of the body.
    #[inline]
    pub fn pose(&self) -> Pose {
        Pose::new(self.pos, self.rot)
    }

    /// Adds a collider if capacity remains.
    pub fn add_collider(&mut self, collider: Collider) -> bool {
        if self.collider_count >= MAX_COLLIDERS {
            return false;
        }
        self.colliders[self.collider_count] = collider;
        self.collider_count += 1;
        true
    }

    /// Builder-style collider insertion (ignores overflow).
    pub fn with_collider(mut self, collider: Collider) -> Self {
        let _ = self.add_collider(collider);
        self
    }

    /// Number of attached colliders.
    pub fn collider_count(&self) -> usize {
        self.collider_count
    }

    /// Attached colliders.
    #[inline]
    pub fn colliders(&self) -> &[Collider] {
        &self.colliders[..self.collider_count]
    }

    /// Mutable attached colliders.
    pub fn colliders_mut(&mut self) -> &mut [Collider] {
        &mut self.colliders[..self.collider_count]
    }

    /// World AABB of all colliders, or `None` for a collider-less body.
    ///
    /// Computes the body rotation's `sin/cos` once and rotates each collider's
    /// local half extents analytically (hot path in the broadphase).
    pub fn aabb(&self) -> Option<Aabb> {
        let colliders = self.colliders();
        if colliders.is_empty() {
            return None;
        }
        // A pellet or an egg: one circle on the body's origin. Its box does not depend on the rotation, so the `sin/cos` pair is not
        // worked out (it is most of what a box of this kind costs, and the resting-pellet layer and the step ask for the boxes of
        // tens of thousands of them). What the general path below gives for this body is `pos + (cos * 0 - sin * 0)`, which is
        // the position again (the zero it adds only changes the sign of a zero position, and the radius that is taken off or
        // added next, a positive one, leaves nothing of that), so the two boxes are the same bits. The conditions keep the cases
        // where they would not be (a position or rotation that is not a number, a radius that is not a positive number) on the
        // general path.
        if let [only] = colliders
            && let Shape::Circle { radius } = only.shape
            && only.offset.x == 0.0
            && only.offset.y == 0.0
            && let Some(aabb) = circle_aabb(radius, self.pos, self.rot, self.vel)
        {
            return Some(aabb);
        }
        self.aabb_general()
    }

    /// [`Self::aabb`] for any body, with no shortcut (the reference the shortcut is compared with).
    fn aabb_general(&self) -> Option<Aabb> {
        let colliders = self.colliders();
        if colliders.is_empty() {
            return None;
        }
        let (sin, cos) = self.rot.sin_cos();
        Some(self.aabb_general_sc(colliders, sin, cos))
    }

    /// World AABB using a precomputed `(sin, cos) = self.rot.sin_cos()`, avoiding a second
    /// trig call when the caller also builds a [`SolverBody`] with the same rotation.
    #[inline]
    pub(crate) fn swept_aabb_with_sc(&self, sin: f32, cos: f32) -> Option<Aabb> {
        let colliders = self.colliders();
        if colliders.is_empty() {
            return None;
        }
        let aabb = self.aabb_general_sc(colliders, sin, cos);
        if self.box_margin > 0.0 {
            let margin = Vec2::splat(self.box_margin);
            Some(Aabb {
                min: aabb.min - margin,
                max: aabb.max + margin,
            })
        } else {
            Some(aabb)
        }
    }

    #[inline]
    fn aabb_general_sc(&self, colliders: &[Collider], sin: f32, cos: f32) -> Aabb {
        let mut tight = Aabb::NOTHING;
        for collider in colliders {
            let turn = if collider.rotation == 0.0 {
                (0.0, 1.0)
            } else if collider.rotation.to_bits() == prefab::PART_ROTATION.to_bits() {
                part_turn()
            } else {
                collider.rotation.sin_cos()
            };
            tight.cover(self.pos, (sin, cos), collider.offset, turn, collider.shape);
        }
        swept_by(
            self.vel,
            tight.min - Vec2::splat(AABB_MARGIN),
            tight.max + Vec2::splat(AABB_MARGIN),
        )
    }
}

/// [`PhysicsBody::aabb`] of a body whose one collider is a circle on its origin, or `None` where that box needs the general path (see there).
#[inline]
pub(crate) fn circle_aabb(radius: f32, pos: Vec2, rot: f32, vel: Vec2) -> Option<Aabb> {
    if !(radius > 0.0
        && radius.is_finite()
        && pos.x.is_finite()
        && pos.y.is_finite()
        && rot.is_finite())
    {
        return None;
    }
    let extent = Vec2::splat(radius);
    let min = (pos - extent) - Vec2::splat(AABB_MARGIN);
    let max = (pos + extent) + Vec2::splat(AABB_MARGIN);
    Some(swept_by(vel, min, max))
}

/// `1 / value` for a mass or an inertia, 0 where the solver may not divide (none, or infinite).
#[inline]
pub(crate) fn inverse(value: f32) -> f32 {
    if value > 0.0 && value.is_finite() {
        1.0 / value
    } else {
        0.0
    }
}

/// The sine and cosine of [`prefab::PART_ROTATION`].
#[inline]
fn part_turn() -> (f32, f32) {
    static PART_SC: std::sync::OnceLock<(f32, f32)> = std::sync::OnceLock::new();
    *PART_SC.get_or_init(|| prefab::PART_ROTATION.sin_cos())
}

/// The box `min`..`max` of a body, grown along its velocity `vel` when it is fast.
#[inline]
fn swept_by(vel: Vec2, mut min: Vec2, mut max: Vec2) -> Aabb {
    // A fast body also covers where the step takes it: the contact it is about to make is found before the shapes touch.
    if vel.length_sq() > FAST_SPEED * FAST_SPEED {
        let sweep = vel * SWEEP_TIME;
        min = min.min(min + sweep);
        max = max.max(max + sweep);
    }
    Aabb { min, max }
}

impl Aabb {
    /// The box of no shape at all.
    const NOTHING: Self = Self {
        min: Vec2::splat(f32::INFINITY),
        max: Vec2::splat(f32::NEG_INFINITY),
    };

    /// Grows the box over the collider `shape`, at `offset` and turned by `turn` (sine, cosine) in the frame of a body that is at `pos`
    /// and turned by `body`.
    #[inline]
    fn cover(
        &mut self,
        pos: Vec2,
        (sin, cos): (f32, f32),
        offset: Vec2,
        (sin_c, cos_c): (f32, f32),
        shape: Shape,
    ) {
        let total_cos = cos * cos_c - sin * sin_c;
        let total_sin = sin * cos_c + cos * sin_c;
        // (The collider's offset is in the body's frame: only the body's rotation turns it.)
        let centre = Vec2::new(
            pos.x + cos * offset.x - sin * offset.y,
            pos.y + sin * offset.x + cos * offset.y,
        );
        let (ex, ey) = match shape {
            Shape::Circle { radius } => (radius, radius),
            Shape::Capsule {
                half_height,
                radius,
            } => (
                radius + half_height * total_sin.abs(),
                radius + half_height * total_cos.abs(),
            ),
            Shape::Box { half_extents } => (
                half_extents.x * total_cos.abs() + half_extents.y * total_sin.abs(),
                half_extents.x * total_sin.abs() + half_extents.y * total_cos.abs(),
            ),
        };
        let extent = Vec2::new(ex, ey);
        self.min = self.min.min(centre - extent);
        self.max = self.max.max(centre + extent);
    }
}

/// The speed above which a body's box is swept along its velocity, and the time it is swept for (a step's worth at the slowest tick rate).
const FAST_SPEED: f32 = 50.0;
const SWEEP_TIME: f32 = 0.07;

/// How far the boxes of the broadphase are grown: a contact within the speculative distance must be found before the shapes touch.
pub const AABB_MARGIN: f32 = 0.06;

// ---------------------------------------------------------------------------
// Contact / trigger events
// ---------------------------------------------------------------------------

/// A resolved contact between two bodies, exposed after [`crate::physics::step`] for body/world
/// logic (collision damage, bite knockback, logging).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactEvent {
    /// Index of body A in the slice passed to [`crate::physics::step`].
    pub body_a: usize,
    /// Index of body B.
    pub body_b: usize,
    /// Tag of body A.
    pub tag_a: u64,
    /// Tag of body B.
    pub tag_b: u64,
    /// Collider index on body A.
    pub collider_a: u8,
    /// Collider index on body B.
    pub collider_b: u8,
    /// Unit normal from A to B.
    pub normal: Vec2,
    /// World contact point.
    pub point: Vec2,
    /// Initial signed separation (negative = overlap).
    pub separation: f32,
    /// Relative velocity at the contact point **before** solving (this is what
    /// the game's `Collision2D.relativeVelocity` exposes to damage code).
    pub relative_velocity: Vec2,
    /// Accumulated normal impulse.
    pub normal_impulse: f32,
    /// Accumulated tangent (friction) impulse.
    pub tangent_impulse: f32,
    /// Friction coefficient used.
    pub friction: f32,
    /// Restitution coefficient used.
    pub restitution: f32,
}

/// A sensor/trigger overlap between two bodies, exposed after [`crate::physics::step`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TriggerEvent {
    /// Index of body A in the slice passed to [`crate::physics::step`].
    pub body_a: usize,
    /// Index of body B.
    pub body_b: usize,
    /// Tag of body A.
    pub tag_a: u64,
    /// Tag of body B.
    pub tag_b: u64,
    /// Collider A is the sensor/trigger.
    pub sensor_a: bool,
    /// Collider B is the sensor/trigger.
    pub sensor_b: bool,
    /// Unit normal from A to B.
    pub normal: Vec2,
    /// World contact point.
    pub point: Vec2,
    /// Signed separation (negative = overlap).
    pub separation: f32,
}

// ---------------------------------------------------------------------------
// Scratch buffers
// ---------------------------------------------------------------------------

/// Per-body broadphase entry (merged AABB over all colliders).
#[derive(Clone, Copy, Debug, PartialEq)]
struct BodyEntry {
    body: u32,
    tag: u64,
    layer: u8,
    aabb: Aabb,
}

/// Candidate body pair (colliders are tested in narrowphase). The bodies' tags travel with it: the pairs are put in order
/// by tag, and asking 100,000 scattered bodies for them one by one is a cache miss each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct BodyPair {
    body_a: u32,
    body_b: u32,
    tag_a: u64,
    tag_b: u64,
}

/// The boxes of the broadphase entries by field: the sweep looks at the four numbers of every candidate in a body's x range
/// (about 180 of them at 100,000 bibites) and almost none is a hit, so it reads them from here, eight at a time, and only a hit
/// looks at the entry.
#[derive(Clone, Debug, Default)]
struct SweepColumns {
    min_x: Vec<f32>,
    max_x: Vec<f32>,
    min_y: Vec<f32>,
    max_y: Vec<f32>,
}

impl SweepColumns {
    /// Copies the boxes of `entries` (on the pool when there are two stretches of `min_parallel` entries: a worker for each, at
    /// most `threads`). Returns whether the pool did it.
    fn fill(&mut self, entries: &[BodyEntry], threads: usize, min_parallel: usize) -> bool {
        let count = entries.len();
        for column in [
            &mut self.min_x,
            &mut self.max_x,
            &mut self.min_y,
            &mut self.max_y,
        ] {
            column.clear();
            column.resize(count, 0.0);
        }
        let workers = crate::sim::ParallelGates::workers_for(count, min_parallel, threads);
        if workers > 1 {
            let chunk_len = crate::sim::ParallelGates::chunk_len(count, min_parallel, workers, 1);
            rayon::scope(|scope| {
                for ((((chunk, min_x), max_x), min_y), max_y) in entries
                    .chunks(chunk_len)
                    .zip(self.min_x.chunks_mut(chunk_len))
                    .zip(self.max_x.chunks_mut(chunk_len))
                    .zip(self.min_y.chunks_mut(chunk_len))
                    .zip(self.max_y.chunks_mut(chunk_len))
                {
                    scope.spawn(move |_| {
                        for (at, entry) in chunk.iter().enumerate() {
                            min_x[at] = entry.aabb.min.x;
                            max_x[at] = entry.aabb.max.x;
                            min_y[at] = entry.aabb.min.y;
                            max_y[at] = entry.aabb.max.y;
                        }
                    });
                }
            });
        } else {
            for (at, entry) in entries.iter().enumerate() {
                self.min_x[at] = entry.aabb.min.x;
                self.max_x[at] = entry.aabb.max.x;
                self.min_y[at] = entry.aabb.min.y;
                self.max_y[at] = entry.aabb.max.y;
            }
        }
        workers > 1
    }
}

/// What the broadphase needs of one body, gathered while its box is computed (the body is in the cache then).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BodyBox {
    pub(crate) aabb: Aabb,
    tag: u64,
    layer: u8,
    /// Whether the body takes part at all (active, with a collider).
    pub(crate) valid: bool,
}

impl BodyBox {
    /// The box of a body that takes no part.
    pub(crate) const INVALID: Self = Self {
        aabb: Aabb {
            min: Vec2::splat(f32::INFINITY),
            max: Vec2::splat(f32::NEG_INFINITY),
        },
        tag: 0,
        layer: 0,
        valid: false,
    };

    /// The box `aabb` of the active body `tag` in `layer`.
    #[inline]
    pub(crate) fn new(aabb: Aabb, tag: u64, layer: u8) -> Self {
        Self {
            aabb,
            tag,
            layer,
            valid: true,
        }
    }

    /// The box of a body, as the step computes it.
    pub(crate) fn of(body: &PhysicsBody) -> Self {
        if !body.active || body.collider_count() == 0 {
            return Self::INVALID;
        }
        match body.swept_aabb() {
            Some(aabb) => Self {
                aabb,
                tag: body.tag,
                layer: body.layer,
                valid: true,
            },
            None => Self::INVALID,
        }
    }

    /// [`BodyBox::of`] using a precomputed `(sin, cos) = body.rot.sin_cos()` (bit-identical for multi-collider bodies).
    #[inline]
    pub(crate) fn of_with_sc(body: &PhysicsBody, sin: f32, cos: f32) -> Self {
        if !body.active || body.collider_count() == 0 {
            return Self::INVALID;
        }
        match body.swept_aabb_with_sc(sin, cos) {
            Some(aabb) => Self {
                aabb,
                tag: body.tag,
                layer: body.layer,
                valid: true,
            },
            None => Self::INVALID,
        }
    }

    /// [`BodyBox::of_with_sc`] of an active body of which only the parts are at hand.
    #[inline]
    pub(crate) fn of_parts(
        parts: &BodyParts,
        (tag, layer): (u64, u8),
        (pos, vel): (Vec2, Vec2),
        turn: (f32, f32),
        margin: f32,
    ) -> Self {
        Self::new(parts.swept_aabb(pos, vel, turn, margin), tag, layer)
    }
}

/// Solver-side copy of a body's dynamic state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SolverBody {
    pub(crate) pos: Vec2,
    pub(crate) rot: f32,
    pub(crate) vel: Vec2,
    pub(crate) ang_vel: f32,
    inv_mass: f32,
    inv_inertia: f32,
    linear_damping: f32,
    angular_damping: f32,
    force: Vec2,
    torque: f32,
    /// The body's centre of mass in its own frame (`Rigidbody2D.centerOfMass`, which Unity computes from the colliders): the solver works on the
    /// world position of the centre of mass during the step, and hands the body's own position back when it is done.
    com: Vec2,
    /// Where the step found the body (the substeps measure the contacts' motion from it) and whether a contact holds it this step.
    pos0: Vec2,
    rot0: f32,
    /// The rotation the tick began with (the muscles' force is given along it and turns with the body from there).
    rot_tick: f32,
    touched: bool,
    is_static: bool,
}

impl SolverBody {
    /// [`SolverBody::from_body_with_com_sc`] of an active, dynamic body without the body.
    #[inline(always)]
    pub(crate) fn from_drive(drive: &Drive, com: Vec2, (sin, cos): (f32, f32)) -> Self {
        let pos = if com == Vec2::ZERO {
            drive.pos
        } else {
            drive.pos + Vec2::new(com.x * cos - com.y * sin, com.x * sin + com.y * cos)
        };
        Self {
            pos,
            rot: drive.rot,
            vel: drive.vel,
            ang_vel: drive.ang_vel,
            inv_mass: drive.inv_mass,
            inv_inertia: drive.inv_inertia,
            linear_damping: drive.linear_damping,
            angular_damping: drive.angular_damping,
            force: drive.force,
            torque: drive.torque,
            com,
            pos0: pos,
            rot0: drive.rot,
            rot_tick: drive.rot,
            touched: false,
            is_static: false,
        }
    }

    /// Builds a [`SolverBody`] using a cached `com` (centre of mass) and precomputed `(sin, cos) = body.rot.sin_cos()`.
    #[inline(always)]
    pub(crate) fn from_body_with_com_sc(body: &PhysicsBody, com: Vec2, sin: f32, cos: f32) -> Self {
        let dynamic = body.active && !body.is_static;
        let com = if dynamic { com } else { Vec2::ZERO };
        let pos = if com == Vec2::ZERO {
            body.pos
        } else {
            body.pos + Vec2::new(com.x * cos - com.y * sin, com.x * sin + com.y * cos)
        };
        Self {
            pos,
            rot: body.rot,
            vel: body.vel,
            ang_vel: body.ang_vel,
            inv_mass: if dynamic { body.inv_mass } else { 0.0 },
            inv_inertia: if dynamic { body.inv_inertia } else { 0.0 },
            linear_damping: body.linear_damping,
            angular_damping: body.angular_damping,
            force: if dynamic { body.force } else { Vec2::ZERO },
            torque: if dynamic { body.torque } else { 0.0 },
            com,
            pos0: pos,
            rot0: body.rot,
            rot_tick: body.rot,
            touched: false,
            is_static: !dynamic,
        }
    }

    /// Restores the body's own origin from its solved centre-of-mass position (`pos - com.rotate(rot)`).
    /// Used by callers that skipped write-back (`skip_write_back_of`) so `write-back` doesn't need a separate pass.
    #[inline(always)]
    pub(crate) fn own_position(&self) -> Vec2 {
        if self.com != Vec2::ZERO {
            self.pos - self.com.rotate(self.rot)
        } else {
            self.pos
        }
    }
}

/// The game's physics splits a step's force, damping and motion into this many slices: measured against the original (a body flying free with damping
/// `c` keeps `(1 + h c / N)^-N` of its speed per step, N = 10, a body pushed from rest travels only the mean of its slices' speeds in the first
/// step), where a single `1 / (1 + h c)` step would lose a few percent more speed per step.
#[cfg(test)]
const DAMPING_SLICES: i32 = 10;

/// A body's centre of mass in its own frame: the average of its solid colliders' centres weighted by their area, as Unity computes it for a
/// `Rigidbody2D` whose mass is set by hand (the bibite's body and tail capsules lie behind the pivot, so it turns about a point behind it).
#[inline]
pub(crate) fn centre_of_mass(body: &PhysicsBody) -> Vec2 {
    let mut weight = 0.0f32;
    let mut sum = Vec2::ZERO;
    for collider in body.colliders() {
        if collider.is_sensor && !COM_COUNTS_SENSORS {
            continue;
        }
        let area = match collider.shape {
            Shape::Circle { radius } => std::f32::consts::PI * radius * radius,
            Shape::Capsule {
                half_height,
                radius,
            } => 4.0 * half_height * radius + std::f32::consts::PI * radius * radius,
            Shape::Box { half_extents } => 4.0 * half_extents.x * half_extents.y,
        };
        weight += area;
        sum += collider.offset * area;
    }
    if weight > 0.0 {
        sum * (1.0 / weight)
    } else {
        Vec2::ZERO
    }
}

/// Whether trigger colliders (the bibite's mouth) take part in the centre of mass.
const COM_COUNTS_SENSORS: bool = false;

/// What the slices' recurrence `v = (v + h a) q`, `x += h v` (`q = 1 / (1 + h c)`, `h = dt / N`) comes to over a step for a damping `c`, in closed form:
/// `v' = keep v0 + gain s1`, `x' = h (v0 s1 + gain far)` with `gain = h a`. The same for every axis of a body.
#[derive(Clone, Copy)]
struct SliceTerms {
    h: f64,
    keep: f64,
    s1: f64,
    far: f64,
}

#[inline]
fn slice_terms(damping: f32, dt: f32, slices: i32) -> SliceTerms {
    let n = f64::from(slices);
    let h = f64::from(dt) / n;
    if damping <= 0.0 {
        return SliceTerms {
            h,
            keep: 1.0,
            s1: n,
            far: n * (n + 1.0) / 2.0,
        };
    }
    let q = 1.0 / (1.0 + h * f64::from(damping));
    let qn = q.powi(slices);
    let s1 = q * (1.0 - qn) / (1.0 - q);
    SliceTerms {
        h,
        keep: qn,
        s1,
        far: q * (n - s1) / (1.0 - q),
    }
}

/// One axis through a step: the final velocity and the displacement (see `SliceTerms`).
#[inline]
fn sliced_axis(terms: SliceTerms, v0: f32, accel: f32) -> (f32, f32) {
    let (v0, gain) = (f64::from(v0), f64::from(accel) * terms.h);
    let v = terms.keep * v0 + gain * terms.s1;
    let x = terms.h * (v0 * terms.s1 + gain * terms.far);
    (v as f32, x as f32)
}

/// One scalar contact constraint (one per manifold point), as `b2ContactConstraint` of the soft-step solver.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ContactConstraint {
    body_a: u32,
    body_b: u32,
    normal: Vec2,
    tangent: Vec2,
    /// The contact point relative to each body's centre, fixed for the step (`anchorA`, `anchorB`).
    anchor_a: Vec2,
    anchor_b: Vec2,
    /// The separation the step began with, less what the anchors' offset adds to it (`adjustedSeparation`); the substeps add the bodies' motion.
    adjusted_separation: f32,
    normal_mass: f32,
    tangent_mass: f32,
    /// The approach speed along the normal the step began with (the restitution reads it).
    relative_velocity: f32,
    restitution: f32,
    /// `velocityBias` of Box2D 2.4: the speed the bounce asks of the contact, fixed before the warm start (zero unless `restitution_velocity_bias`).
    velocity_bias: f32,
    normal_impulse: f32,
    tangent_impulse: f32,
    /// What the substeps' normal impulses add up to (the step's impulse), and the greatest of them.
    total_normal_impulse: f32,
    max_normal_impulse: f32,
    friction: f32,
    event: u32,
    /// Whether the shapes are within the speculative distance or the tick's motion brings them to touching (a contact that is not near cannot touch
    /// during the tick: the bodies it ties do not need the fine steps).
    near: bool,
    /// Identity of the contact across steps (its colliders' bodies' tags and collider indices, smaller tag first) and whether
    /// this step saw the pair the other way round (the tangent impulse then changes sign).
    key: ContactKey,
    flipped: bool,
    /// The two bodies are welded to each other (a holder and what it holds): the weld keeps them where they are, so the contact pushes nothing out (a rigid
    /// joint against an unlimited push-out threw the pair about).
    welded: bool,
}

/// What names a contact from one step to the next (`b2ContactEdge` + the manifold point's id): the two bodies' tags, smaller first,
/// and the colliders' indices in that order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct ContactKey {
    tag_a: u64,
    tag_b: u64,
    collider_a: u8,
    collider_b: u8,
    point: u8,
}

/// The impulses a contact ended a step with (`b2ManifoldPoint::normalImpulse` / `tangentImpulse`), kept for warm starting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct CarriedImpulse {
    key: ContactKey,
    normal: f32,
    tangent: f32,
}

/// One sensor collider used by the supplemental sensor broadphase.
#[derive(Clone, Copy, Debug)]
struct SensorEntry {
    body: u32,
    aabb: Aabb,
}

/// A weld between two bodies of the slice given to [`step`] (the game's `FixedJoint2D`, which a mouth puts between itself and what it grabs): the held
/// body keeps the pose it had relative to the holder when the joint was made. The joint gives way when its reaction force exceeds `break_force`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeldDef {
    /// Index of the held body.
    pub held: u32,
    /// Index of the holder.
    pub holder: u32,
    /// The held body's origin in the holder's own frame at the moment of the grab.
    pub anchor: Vec2,
    /// The held body's rotation relative to the holder's at the moment of the grab.
    pub angle: f32,
    /// `breakForce` and `breakTorque` (not positive: the joint never breaks).
    pub break_force: f32,
}

/// A weld during the fine steps: its bodies by place in the island, and the impulses it has applied (they warm start the next step).
#[derive(Clone, Copy, Debug)]
struct WeldState {
    holder: u32,
    held: u32,
    angle: f32,
    /// Precomputed `(-anchor).rotate(-angle)`: holder's origin in the held body's frame (constant for the tick).
    holder_origin_in_held: Vec2,
    break_force: f32,
    linear: Vec2,
    angular: f32,
    broken: bool,
    /// The held body's index in the step's slice and tag (the carried impulses are found by tag).
    held_global: u32,
    tag: u64,
    /// The holder's tag (a body may be held by several holders: a weld is named by both).
    holder_tag: u64,
}

/// Precomputed per-weld velocity-iteration cache (arms & 3×3 inverse mass matrix, invariant during velocity iterations).
#[derive(Clone, Copy)]
struct WeldVelCache {
    ra: Vec2,
    rb: Vec2,
    inv_k: [f32; 6],
    valid: bool,
}

/// A mouth and a body it may grab, by index in the slice given to [`step`] (`sensor`: the index of the mouth's trigger collider). `welded`: the
/// mouth holds it already (only its overlap is followed, for the mouth's list).
#[derive(Clone, Copy, Debug)]
struct GrabPair {
    holder: u32,
    target: u32,
    sensor: u8,
    welded: bool,
    /// When `fine_steps <= 1`, pre-checked `sensor_overlaps` at the tick's initial pose so non-overlapping grab candidates do not merge islands.
    overlaps: bool,
}

/// A [`GrabPair`] inside an island (bodies by place); `inside`: the mouth's trigger overlapped the body at the start of the last step.
#[derive(Clone, Copy, Debug)]
struct LocalGrab {
    holder: u32,
    target: u32,
    sensor: u8,
    welded: bool,
    inside: bool,
}

/// A grab made inside the steps of a tick (the game's `TryGrabTarget` in the `FixedUpdate` after the trigger was entered): the bodies by index in
/// the slice given to [`step`], the relative pose frozen at that moment.
#[derive(Clone, Copy, Debug)]
pub struct NewWeld {
    /// Index of the holder.
    pub holder: u32,
    /// Index of the held body.
    pub held: u32,
    /// The held body's origin in the holder's frame.
    pub anchor: Vec2,
    /// The held body's rotation relative to the holder's.
    pub angle: f32,
}

/// Reusable scratch buffers for [`crate::physics::step`]. Reuse one instance exclusively for
/// one simulation; it owns the solver-body mirror and contact/trigger lists.
#[derive(Clone, Debug, Default)]
pub struct PhysicsScratch {
    entries: Vec<BodyEntry>,
    pairs: Vec<BodyPair>,
    /// Uniform-grid cell heads (`u32::MAX` = empty); rebuilt every step.
    cell_heads: Vec<u32>,
    /// Grid linked-list node `next` pointers.
    cell_next: Vec<u32>,
    /// Grid linked-list node entry indices (parallel to `cell_next`).
    cell_node_entry: Vec<u32>,
    /// Supplemental sensor broadphase scratch (only used when the solid dense
    /// cap actually dropped pairs).
    sensor_entries: Vec<SensorEntry>,
    sensor_candidates: Vec<u32>,
    sensor_pair_keys: Vec<(u32, u32)>,
    /// The step's pairs as sorted `(min, max)` body keys, reused every time instead of a fresh `HashSet` (SPEC-041 etapa 3).
    sensor_existing_keys: Vec<(u32, u32)>,
    /// Set by the dense broadphase when the per-body pair cap dropped pairs.
    dense_cap_hit: bool,
    /// Sorted/deduped `(entry_a << 32 | entry_b)` candidate keys.
    pair_keys: Vec<u64>,
    /// Every body's box, tag and layer, by body index.
    body_boxes: Vec<BodyBox>,
    /// The grid broadphase's lists of bodies by chunk of bodies and stripe of the world, and its stripes (see [`grid_broadphase`]).
    grid_lists: Vec<Vec<u32>>,
    grid_stripes: Vec<GridStripe>,
    /// Never ask the grid for the candidate pairs: the sweep (and its x order) does it, whatever the size of the world.
    pub sweep_only: bool,
    collider_aabbs: Vec<Aabb>,
    collider_poses: Vec<Pose>,
    /// Which bodies a candidate pair names (only theirs need collider poses).
    pair_bodies: Vec<bool>,
    body_order: Vec<u32>,
    /// Which boxes were valid when `body_order` was made: the order holds those only, so a box that became valid since (a body
    /// back in the step, SPEC-041 etapa 5) means sorting from scratch.
    order_valid: Vec<bool>,
    /// The tag of every body that took part when `body_order` was made, by body index (0 for those that did not): the carried order
    /// finds its bodies again by tag when bodies enter or leave the step (SPEC-049).
    order_tags: Vec<u64>,
    /// The boxes' minimum x by body index (the x order's sort keys).
    order_keys: Vec<f32>,
    /// The carried order's scratch: the bodies of the step by tag (open addressing), the ones already found, the survivors in
    /// carried order and the entrants.
    order_table: Vec<u32>,
    order_placed: Vec<bool>,
    order_next: Vec<u32>,
    order_new: Vec<u32>,
    /// `(minimum x in total order << 32) | body index` for the bodies that take part: the pooled x order sorts these.
    sort_keys: Vec<u64>,
    /// The boxes of `entries` by field, for the sweep.
    sweep_columns: SweepColumns,
    /// How many of the first entries of `body_boxes` the caller already computed for the next step's first bodies.
    known_boxes: usize,
    /// How many of the first entries of `solver` the caller already computed for the next step's first bodies.
    known_solver: usize,
    /// Whether any of the first `known_solver` bodies has `grab_slots > 0` (avoids scanning all `bodies` in `step`).
    known_any_grab: bool,
    /// How many of the next step's first bodies the step does not write back (the caller reads them from `solver` via `own_position`).
    skip_write_back: usize,
    /// The pairs kept from step to step (see [`neighbours`]).
    pub(crate) neighbours: neighbours::Neighbours,
    /// By body index: the bodies the caller of the next step did not make (see [`Unmade`]); after the step, those it did not need.
    unmade: Vec<Unmade>,
    /// How many of the first entries of `unmade` the caller filled for the next step.
    known_unmade: usize,
    /// Tests: every body is made before the step, as if each touched something (the path the unmade ones are compared with).
    #[cfg(test)]
    pub(crate) make_all: bool,
    solver: Vec<SolverBody>,
    regions: regions::Regions,
    /// In a region: where what names its bodies comes in the step, its islands, and how many of its triggers come from pairs.
    origins: regions::Origins,
    marks: Vec<regions::IslandMark>,
    paired_triggers: usize,
    /// Reusable global->local body index map for `fine_steps` (`u32::MAX` for bodies not held by any contact/weld/grab).
    island_place: Vec<u32>,
    /// The arrays of the soft step, kept between ticks (see [`solver::SoftStepBuffers`]).
    soft_step: solver::SoftStepBuffers,
    /// The narrowphase chunks' outputs, kept between ticks.
    narrow_chunks: Vec<NarrowOutput>,
    constraints: Vec<ContactConstraint>,
    /// The impulses of the last step's contacts, by contact (warm starting), and the buffer the next list is built in.
    carried: Vec<CarriedImpulse>,
    carried_next: Vec<CarriedImpulse>,
    contacts: Vec<ContactEvent>,
    triggers: Vec<TriggerEvent>,
    /// The welds of the next step (see [`WeldDef`]; the step takes them).
    welds_in: Vec<WeldDef>,
    /// The impulses the welds ended the last step with, by the held body's tag (warm starting).
    joint_carried: Vec<(u64, u64, Vec2, f32)>,
    /// The welds that gave way in the last step: the held body (by index) and its holder's tag (a body can be held by several holders).
    broken_welds: Vec<(u32, u64)>,
    /// The grabs the last step made inside its steps.
    new_welds: Vec<NewWeld>,
    /// Workers of the pool the stages may use (0 or 1: everything serial); the caller sets it before each step.
    pub threads: usize,
    /// Bodies from which the cheap per-body stages use the pool (a worker for every quarter of it; see `ParallelGates`).
    pub min_bodies: usize,
    /// Bodies in the broadphase from which its sweep uses the pool.
    pub min_broadphase: usize,
    /// Bodies from which the candidate pairs are found by the grid (on a pool of enough workers) instead of the sweep; 0: never (see
    /// [`grid_broadphase_from`]).
    pub min_grid: usize,
    /// Candidate pairs from which the narrowphase uses the pool.
    pub min_narrow_pairs: usize,
    /// Bodies and boxes (candidate pairs: twice as many) from which the sorts and the column copies use the pool.
    pub min_sort: usize,
    /// Bodies held by near contacts from which the islands of the fine steps use the pool (with sixteen islands or more).
    pub min_island_bodies: usize,
    /// Contact constraints from which the islands of the soft step use the pool (with sixteen islands or more).
    pub min_island_constraints: usize,
    /// Candidate pairs each region gets at least, on a pool (see [`regions`]).
    pub min_region_pairs: usize,
    /// How many regions there are, whatever the threads and the pairs (0: the two decide).
    pub forced_regions: usize,
    /// Wall time of the step's stages (observational only; the world drains it into its phase timings).
    pub clock: StageClock,
    /// Island sizes of the step's solver (observational only; drained with the clock).
    pub load: LoadStats,
    /// Copies of bodies and hand-offs to the pool, the physics bridge's included (observational only).
    pub work: PhysicsWork,
}

impl PhysicsScratch {
    /// Creates empty scratch buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Workers the per-body stages put to work for `bodies` bodies (1 = inline): none below `min_bodies` of them, then a worker for
    /// every quarter of that, at most `threads`. Every stage cuts by index and merges in order, so the results do not depend on it.
    fn effective_threads(&self, bodies: usize) -> usize {
        crate::sim::ParallelGates::workers_for(bodies, self.min_bodies, self.threads)
    }

    /// Creates scratch buffers with preallocated capacity.
    pub fn with_capacity(bodies: usize, colliders: usize, pairs: usize) -> Self {
        Self {
            entries: Vec::with_capacity(colliders),
            pairs: Vec::with_capacity(pairs),
            cell_heads: Vec::new(),
            cell_next: Vec::new(),
            cell_node_entry: Vec::new(),
            sensor_entries: Vec::new(),
            sensor_candidates: Vec::new(),
            sensor_pair_keys: Vec::new(),
            sensor_existing_keys: Vec::new(),
            dense_cap_hit: false,
            pair_keys: Vec::new(),
            body_boxes: Vec::new(),
            grid_lists: Vec::new(),
            grid_stripes: Vec::new(),
            sweep_only: false,
            collider_aabbs: Vec::new(),
            collider_poses: Vec::new(),
            pair_bodies: Vec::new(),
            body_order: Vec::new(),
            order_valid: Vec::new(),
            order_keys: Vec::new(),
            order_tags: Vec::new(),
            order_table: Vec::new(),
            order_placed: Vec::new(),
            order_next: Vec::new(),
            order_new: Vec::new(),
            sort_keys: Vec::new(),
            sweep_columns: SweepColumns::default(),
            known_boxes: 0,
            known_solver: 0,
            known_any_grab: false,
            skip_write_back: 0,
            unmade: Vec::new(),
            known_unmade: 0,
            neighbours: neighbours::Neighbours::default(),
            #[cfg(test)]
            make_all: false,
            solver: Vec::with_capacity(bodies),
            regions: regions::Regions::default(),
            origins: regions::Origins::default(),
            marks: Vec::new(),
            paired_triggers: 0,
            island_place: Vec::new(),
            soft_step: solver::SoftStepBuffers::default(),
            narrow_chunks: Vec::new(),
            constraints: Vec::with_capacity(pairs),
            carried: Vec::new(),
            carried_next: Vec::new(),
            contacts: Vec::with_capacity(pairs),
            triggers: Vec::with_capacity(pairs),
            threads: 0,
            min_bodies: 0,
            min_broadphase: 0,
            min_grid: 0,
            min_narrow_pairs: 0,
            min_sort: 0,
            min_island_bodies: 0,
            min_island_constraints: 0,
            min_region_pairs: 0,
            forced_regions: 0,
            clock: StageClock::default(),
            load: LoadStats::default(),
            work: PhysicsWork::default(),
            welds_in: Vec::new(),
            joint_carried: Vec::new(),
            broken_welds: Vec::new(),
            new_welds: Vec::new(),
        }
    }

    /// Disjoint mutable access to `body_boxes`, `solver` and `unmade` so the caller can pre-fill them in a single pass with one
    /// `(sin, cos)` and the kept parts of each bibite.
    pub(crate) fn boxes_and_solver_for_next_step(
        &mut self,
    ) -> (&mut Vec<BodyBox>, &mut Vec<SolverBody>, &mut Vec<Unmade>) {
        (&mut self.body_boxes, &mut self.solver, &mut self.unmade)
    }

    /// Says that the first `count` entries of `unmade` are of the next step, which must be [`step_making`].
    pub(crate) fn unmade_ready(&mut self, count: usize) {
        self.known_unmade = count;
    }

    /// The bodies the last step never made, by body index (see [`Unmade`]).
    pub(crate) fn unmade(&self) -> &[Unmade] {
        &self.unmade
    }

    /// Says that the first `count` boxes of the vector from [`PhysicsScratch::boxes_and_solver_for_next_step`] are those of the next
    /// step's first `count` bodies, made by [`BodyBox::of`] from the bodies as they are when the step starts: the step
    /// computes the others only. It is used by one step, which resets it.
    pub(crate) fn boxes_ready(&mut self, count: usize) {
        self.known_boxes = count;
    }

    /// Says that the first `count` entries of `solver` are already populated for the next step's first `count` bodies
    /// (and whether any of them has `grab_slots > 0`). Consumed and reset by the next `step`.
    pub(crate) fn solver_ready(&mut self, count: usize, any_grab: bool) {
        self.known_solver = count;
        self.known_any_grab = any_grab;
    }

    /// Says that the next step need not write back the final state of its first `count` bodies into the bodies: the caller reads
    /// it from [`PhysicsScratch::solved`] (the copies of the bibites' poses into bodies that are rebuilt the next tick were
    /// 22 MB of writes at 100,000 bibites, read again at once). It is used by one step, which resets it.
    pub(crate) fn skip_write_back_of(&mut self, count: usize) {
        self.skip_write_back = count;
    }

    /// The solver's copy of every body of the last step, by body index: where the step ended, for the bodies it did not
    /// write back.
    pub(crate) fn solved(&self) -> &[SolverBody] {
        &self.solver
    }

    /// The boxes announced by [`PhysicsScratch::boxes_ready`].
    pub(crate) fn ready_boxes(&self) -> &[BodyBox] {
        &self.body_boxes[..self.known_boxes.min(self.body_boxes.len())]
    }

    /// Contact events produced by the last [`crate::physics::step`].
    pub fn contacts(&self) -> &[ContactEvent] {
        &self.contacts
    }

    /// Trigger events produced by the last [`crate::physics::step`].
    pub fn triggers(&self) -> &[TriggerEvent] {
        &self.triggers
    }

    /// Asks the next step to hold `weld` (a body held by another, see [`WeldDef`]).
    pub fn add_weld(&mut self, weld: WeldDef) {
        self.welds_in.push(weld);
    }

    /// The welds that gave way in the last step: the held body (by index in the step's slice) and the tag of the holder whose weld it was (a body can be
    /// held by several holders, and only the one whose weld gave way lets go).
    pub fn broken_welds(&self) -> &[(u32, u64)] {
        &self.broken_welds
    }

    /// The grabs the last step made inside its steps (see [`NewWeld`]): the caller records them as held.
    pub fn new_welds(&self) -> &[NewWeld] {
        &self.new_welds
    }

    /// Number of broadphase candidate collider pairs in the last [`crate::physics::step`].
    pub fn candidate_pair_count(&self) -> usize {
        self.pairs.len()
    }

    /// Forgets the impulses the contacts carry from step to step (warm starting): what a loaded save or a restored checkpoint starts without, as the
    /// game's own loading does.
    pub fn forget_contact_impulses(&mut self) {
        self.carried.clear();
        self.carried_next.clear();
    }

    /// Clears all per-tick output while retaining capacity.
    pub fn clear(&mut self) {
        self.dense_cap_hit = false;
        self.sensor_entries.clear();
        self.sensor_candidates.clear();
        self.sensor_pair_keys.clear();
        self.entries.clear();
        self.pairs.clear();
        self.pair_keys.clear();
        if self.known_solver == 0 {
            self.solver.clear();
        }
        self.constraints.clear();
        self.contacts.clear();
        self.triggers.clear();
    }
}

/// FNV-1a hash over a sequence of u64 values (debug trace only).
fn trace_hash(values: impl IntoIterator<Item = u64>) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for value in values {
        hash ^= value;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn trace_hash_f32(hash: u64, value: f32) -> u64 {
    let mut hash = hash ^ u64::from(value.to_bits());
    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    hash
}

fn physics_trace_enabled() -> bool {
    std::env::var_os("RUSTIBITES_PHYS_TRACE").is_some()
}

fn trace_scratch(label: &str, scratch: &PhysicsScratch) {
    let pair_hash = trace_hash(
        scratch
            .pairs
            .iter()
            .flat_map(|pair| [u64::from(pair.body_a), u64::from(pair.body_b)]),
    );
    let contact_hash = trace_hash(scratch.contacts.iter().flat_map(|contact| {
        [
            contact.body_a as u64,
            contact.body_b as u64,
            contact.tag_a,
            contact.tag_b,
        ]
    }));
    let trigger_hash = trace_hash(scratch.triggers.iter().flat_map(|trigger| {
        [
            trigger.body_a as u64,
            trigger.body_b as u64,
            trigger.tag_a,
            trigger.tag_b,
        ]
    }));
    let mut constraint_hash = 0xcbf2_9ce4_8422_2325_u64;
    for constraint in &scratch.constraints {
        constraint_hash = trace_hash_f32(constraint_hash, constraint.normal_impulse);
        constraint_hash = trace_hash_f32(constraint_hash, constraint.tangent_impulse);
    }
    let mut solver_hash = 0xcbf2_9ce4_8422_2325_u64;
    for body in &scratch.solver {
        solver_hash = trace_hash_f32(solver_hash, body.pos.x);
        solver_hash = trace_hash_f32(solver_hash, body.pos.y);
        solver_hash = trace_hash_f32(solver_hash, body.vel.x);
        solver_hash = trace_hash_f32(solver_hash, body.vel.y);
        solver_hash = trace_hash_f32(solver_hash, body.ang_vel);
    }
    eprintln!(
        "PHYS_TRACE {label} pairs={} pair_hash={pair_hash:016x} contacts={} contact_hash={contact_hash:016x} constraints={} constraint_hash={constraint_hash:016x} triggers={} trigger_hash={trigger_hash:016x} solver_hash={solver_hash:016x}",
        scratch.pairs.len(),
        scratch.contacts.len(),
        scratch.constraints.len(),
        scratch.triggers.len()
    );
}

/// Runs one fixed physics step over `bodies` with timestep `dt`, leaving
/// contacts/triggers in `scratch`.
///
/// Bodies are integrated semi-implicitly (gravity `0`), contacts are resolved
/// with `velocity_iterations` sequential impulses plus `position_iterations`
/// position corrections. Sensor colliders only produce [`TriggerEvent`]s.
pub fn step(
    bodies: &mut [PhysicsBody],
    config: &PhysicsConfig,
    dt: f32,
    scratch: &mut PhysicsScratch,
) {
    scratch.known_unmade = 0;
    step_making(bodies, config, dt, scratch, &|_, _, _, _| {});
}

/// [`step`] for a caller that left bodies unmade (see [`Unmade`]): `make` brings the body of an index and its solver copy up to date,
/// given its rotation's sine and cosine.
pub(crate) fn step_making(
    bodies: &mut [PhysicsBody],
    config: &PhysicsConfig,
    dt: f32,
    scratch: &mut PhysicsScratch,
    make: &(impl Fn(usize, (f32, f32), &mut PhysicsBody, &mut SolverBody) + Sync),
) {
    scratch.clear();
    let known_unmade = std::mem::take(&mut scratch.known_unmade).min(bodies.len());
    scratch.unmade.truncate(known_unmade);
    scratch.unmade.resize(bodies.len(), Unmade::default());
    // The boxes and solver entries the caller announced are for this step only, and so is what it does not want written back.
    let welds = std::mem::take(&mut scratch.welds_in);
    scratch.broken_welds.clear();
    scratch.new_welds.clear();
    let known = std::mem::take(&mut scratch.known_boxes);
    let known_solver = std::mem::take(&mut scratch.known_solver);
    let known_any_grab = std::mem::take(&mut scratch.known_any_grab);
    let skip_write_back = std::mem::take(&mut scratch.skip_write_back);
    if dt <= 0.0 || bodies.is_empty() {
        scratch.solver.clear();
        return;
    }
    let mut lap = Instant::now();

    // 1. Copy dynamic state into the solver mirror (skipping `0..known_solver` already populated by `build-bibites`
    // in a single pass with cached `centre_of_mass` and shared `(sin, cos)`).
    let threads = scratch.effective_threads(bodies.len());
    let pool = scratch.threads;
    let min_sort = scratch.min_sort.max(1);
    let grid_from = if scratch.sweep_only {
        usize::MAX
    } else {
        grid_broadphase_from(scratch.min_grid, scratch.threads)
    };
    let sort_workers =
        |items: usize, from: usize| crate::sim::ParallelGates::workers_for(items, from, pool);
    let mirror = mirror_body;
    let known_solver = known_solver.min(bodies.len()).min(scratch.solver.len());
    let trace = physics_trace_enabled();
    #[cfg(test)]
    let make_all = trace || scratch.make_all;
    #[cfg(not(test))]
    let make_all = trace;
    if make_all {
        // (The trace reads every body.)
        for (index, body) in bodies.iter_mut().enumerate() {
            let unmade = &mut scratch.unmade[index];
            if std::mem::take(&mut unmade.pending) {
                make(index, unmade.turn, body, &mut scratch.solver[index]);
            }
        }
    }
    // Tests: every body as it would be if the caller had made them all.
    #[cfg(test)]
    let made_bodies: Vec<PhysicsBody> = bodies
        .iter()
        .zip(&scratch.unmade)
        .enumerate()
        .map(|(index, (body, unmade))| {
            let mut body = *body;
            if unmade.pending {
                make(index, unmade.turn, &mut body, &mut SolverBody::default());
            }
            body
        })
        .collect();
    #[cfg(test)]
    for (index, body) in bodies[..known_solver].iter().enumerate() {
        if scratch.unmade[index].pending {
            continue;
        }
        let mut fresh = SolverBody::default();
        mirror(body, &mut fresh);
        let given = scratch.solver[index];
        assert_eq!(
            format!("{given:?}"),
            format!("{fresh:?}"),
            "body {index}: the pre-filled SolverBody differs from mirror(body)"
        );
    }
    if scratch.solver.len() < bodies.len() {
        scratch.solver.resize(bodies.len(), SolverBody::default());
    } else {
        scratch.solver.truncate(bodies.len());
    }
    let rest_bodies = &bodies[known_solver..];
    if !rest_bodies.is_empty() {
        let mirror_threads = scratch.effective_threads(rest_bodies.len());
        let rest_solver = &mut scratch.solver[known_solver..];
        scratch.work.copies += rest_bodies.len() as u64;
        if mirror_threads > 1 {
            scratch.work.hand_offs += 1;
            let chunk_len = rest_bodies.len().div_ceil(mirror_threads).max(1);
            rayon::scope(|scope| {
                for (body_chunk, solver_chunk) in rest_bodies
                    .chunks(chunk_len)
                    .zip(rest_solver.chunks_mut(chunk_len))
                {
                    scope.spawn(move |_| {
                        for (body, solved) in body_chunk.iter().zip(solver_chunk.iter_mut()) {
                            mirror(body, solved);
                        }
                    });
                }
            });
        } else {
            for (body, solved) in rest_bodies.iter().zip(rest_solver.iter_mut()) {
                mirror(body, solved);
            }
        }
    }

    scratch.clock.lap(Stage::PhysMirror, &mut lap);
    // 2. The velocities were integrated with the copy (see above).
    scratch.clock.lap(Stage::PhysIntegrate, &mut lap);

    // 3. Broadphase: one box per body, gathered with the body's tag and layer while the body is in the cache. The caller may
    // have done the first ones already (the bibites, where it built the bodies).
    let known = known.min(bodies.len()).min(scratch.body_boxes.len());
    #[cfg(test)]
    for (index, body) in made_bodies[..known].iter().enumerate() {
        let (fresh, given) = (BodyBox::of(body), scratch.body_boxes[index]);
        let same_box = |a: &Aabb, b: &Aabb| {
            [a.min.x, a.min.y, a.max.x, a.max.y]
                .iter()
                .zip([b.min.x, b.min.y, b.max.x, b.max.y])
                .all(|(a, b)| a.to_bits() == b.to_bits())
        };
        assert!(
            fresh.valid == given.valid
                && fresh.tag == given.tag
                && fresh.layer == given.layer
                && same_box(&fresh.aabb, &given.aabb),
            "body {index}: the box the caller announced is not the body's box"
        );
    }
    if known > 0 {
        scratch.body_boxes.truncate(known);
        let rest = &bodies[known..];
        let workers = sort_workers(rest.len(), min_sort);
        if workers > 1 {
            scratch.work.hand_offs += 1;
            let min_len = crate::sim::ParallelGates::chunk_len(rest.len(), min_sort, workers, 4);
            scratch
                .body_boxes
                .par_extend(rest.par_iter().with_min_len(min_len).map(BodyBox::of));
        } else {
            scratch.body_boxes.extend(rest.iter().map(BodyBox::of));
        }
    } else if threads > 1 {
        scratch.work.hand_offs += 1;
        let min_len = bodies.len().div_ceil(threads).max(1);
        bodies
            .par_iter()
            .with_min_len(min_len)
            .map(BodyBox::of)
            .collect_into_vec(&mut scratch.body_boxes);
    } else {
        scratch.body_boxes.clear();
        scratch.body_boxes.extend(bodies.iter().map(BodyBox::of));
    }
    scratch.clock.lap(Stage::PhysAabb, &mut lap);
    // The grid finds the pairs of a big, spread-out world without the x order; anything else (and any world it will not answer for) takes the sweep.
    // First of all, the pairs kept from the last step are asked (SPEC-077, D8). Slow motion takes the path without them (D12).
    let kept = !scratch.sweep_only
        && config.fine_steps <= 1
        && keeps_neighbours(scratch.body_boxes.len(), scratch.threads)
        && scratch
            .neighbours
            .find(&scratch.body_boxes, &mut scratch.pairs, &mut scratch.work);
    if !kept {
        scratch.neighbours.clear();
    }
    if kept {
        scratch.pair_keys.clear();
        scratch.body_order.clear();
        scratch.dense_cap_hit = false;
        scratch.clock.lap(Stage::PhysBroadphase, &mut lap);
    } else if grid_broadphase(scratch, grid_from) {
        scratch.clock.lap(Stage::PhysOrder, &mut lap);
        scratch.clock.lap(Stage::PhysBroadphase, &mut lap);
    } else {
        sweep_broadphase(scratch, pool, min_sort, &mut lap);
    }
    if trace {
        trace_scratch("broadphase", scratch);
    }
    // Deterministic pair order independent of insertion history (the tags travel in the pair: no lookup per comparison).
    if sort_workers(scratch.pairs.len(), min_sort.saturating_mul(2)) > 1 {
        scratch.work.hand_offs += 1;
        scratch
            .pairs
            .par_sort_unstable_by_key(|pair| (pair.tag_a, pair.tag_b, pair.body_a, pair.body_b));
    } else {
        scratch
            .pairs
            .sort_unstable_by_key(|pair| (pair.tag_a, pair.tag_b, pair.body_a, pair.body_b));
    }

    #[cfg(test)]
    if kept {
        let key = |pair: &BodyPair| (pair.tag_a, pair.tag_b, pair.body_a, pair.body_b);
        assert!(
            scratch
                .pairs
                .iter()
                .map(key)
                .eq(neighbours::all_pairs(&scratch.body_boxes).iter().map(key)),
            "the kept neighbours differ from a full search"
        );
    }
    scratch.clock.lap(Stage::PhysPairSort, &mut lap);
    // The mouths that want to grab, and what their triggers may meet during the ten steps: those pairs are stepped (the game's mouth sees a trigger enter at
    // some physics step and grabs in the next `FixedUpdate`). The mouths that hold something are followed too (what leaves the trigger is let go).
    // With one step per tick the plain solver below knows no joints: a tick with a weld, or a mouth that wants to grab, goes through the island solver (one step).
    let any_grab = known_any_grab
        || bodies[known_solver..]
            .iter()
            .any(|body| body.grab_slots > 0);
    #[cfg(test)]
    debug_assert_eq!(
        any_grab,
        made_bodies.iter().any(|body| body.grab_slots > 0),
        "known_any_grab hint disagrees with bodies"
    );
    let island_mode = config.fine_steps > 1 || !welds.is_empty() || any_grab;
    // What the whole world decides stays with the whole world (D12): a dense world whose pairs were capped, slow motion.
    let by_regions = config.fine_steps <= 1
        && !(island_mode && config.catch_fast_approach)
        && !trace
        && !scratch.dense_cap_hit;
    let wanted = if by_regions {
        regions::share_out(scratch, bodies.len(), &welds)
    } else {
        0
    };
    // Cache each collider's world pose/AABB once; the pair loop otherwise recomputes them per candidate pair (a dense-cluster
    // hotspot). Only the bodies a candidate pair names are looked at later (a seventh of them at 100,000 bibites), so only
    // theirs are computed, and the arrays keep whatever they held for the rest (nothing reads it).
    let collider_slots = bodies.len() * MAX_COLLIDERS;
    if scratch.collider_aabbs.len() < collider_slots {
        scratch
            .collider_aabbs
            .resize(collider_slots, Aabb::default());
    }
    if scratch.collider_poses.len() < collider_slots {
        scratch
            .collider_poses
            .resize(collider_slots, Pose::new(Vec2::ZERO, 0.0));
    }
    // The (dead) supplemental sensor pass reads the boxes of every sensor collider.
    let everything = scratch.dense_cap_hit && SENSOR_CANDIDATE_CAP != 0;
    scratch.pair_bodies.clear();
    scratch.pair_bodies.resize(bodies.len(), everything);
    let mut made = 0;
    for pair in &scratch.pairs {
        for body in [pair.body_a as usize, pair.body_b as usize] {
            if !scratch.pair_bodies[body] {
                scratch.pair_bodies[body] = true;
                made += u64::from(scratch.unmade[body].pending);
            }
        }
    }
    let named = &scratch.pair_bodies;
    if threads > 1 {
        scratch.work.hand_offs += 1;
        let chunk_len = bodies.len().div_ceil(threads).max(1);
        rayon::scope(|scope| {
            for (
                chunk,
                (
                    (((body_chunk, solver_chunk), unmade_chunk), named_chunk),
                    (pose_chunk, aabb_chunk),
                ),
            ) in bodies
                .chunks_mut(chunk_len)
                .zip(scratch.solver.chunks_mut(chunk_len))
                .zip(scratch.unmade.chunks_mut(chunk_len))
                .zip(named.chunks(chunk_len))
                .zip(
                    scratch.collider_poses[..collider_slots]
                        .chunks_mut(chunk_len * MAX_COLLIDERS)
                        .zip(
                            scratch.collider_aabbs[..collider_slots]
                                .chunks_mut(chunk_len * MAX_COLLIDERS),
                        ),
                )
                .enumerate()
            {
                scope.spawn(move |_| {
                    for (offset, body) in body_chunk.iter_mut().enumerate() {
                        if !named_chunk[offset] {
                            continue;
                        }
                        let unmade = &mut unmade_chunk[offset];
                        if std::mem::take(&mut unmade.pending) {
                            make(
                                chunk * chunk_len + offset,
                                unmade.turn,
                                body,
                                &mut solver_chunk[offset],
                            );
                        }
                        if wanted > 0 {
                            continue;
                        }
                        let slots = offset * MAX_COLLIDERS..(offset + 1) * MAX_COLLIDERS;
                        place_colliders(
                            body,
                            &mut pose_chunk[slots.clone()],
                            &mut aabb_chunk[slots],
                        );
                    }
                });
            }
        });
    } else {
        for (index, body) in bodies.iter_mut().enumerate() {
            if !named[index] {
                continue;
            }
            let unmade = &mut scratch.unmade[index];
            if std::mem::take(&mut unmade.pending) {
                make(index, unmade.turn, body, &mut scratch.solver[index]);
            }
            if wanted > 0 {
                continue;
            }
            let slots = index * MAX_COLLIDERS..(index + 1) * MAX_COLLIDERS;
            place_colliders(
                body,
                &mut scratch.collider_poses[slots.clone()],
                &mut scratch.collider_aabbs[slots],
            );
        }
    }
    // A weld names its bodies too, whether or not their boxes meet.
    for weld in &welds {
        for index in [weld.holder as usize, weld.held as usize] {
            let unmade = &mut scratch.unmade[index];
            if std::mem::take(&mut unmade.pending) {
                make(
                    index,
                    unmade.turn,
                    &mut bodies[index],
                    &mut scratch.solver[index],
                );
                made += 1;
            }
        }
    }
    // (The body and the solver's copy.)
    scratch.work.copies += 2 * made;

    scratch.clock.lap(Stage::PhysPoses, &mut lap);
    #[cfg(test)]
    let other = by_regions.then(|| scratch.clone());
    if wanted > 0 {
        regions::solve_by_regions(bodies, scratch, config, dt, island_mode);
    } else {
        contacts_and_solver(
            bodies,
            scratch,
            config,
            dt,
            threads,
            trace,
            &welds,
            island_mode,
            None,
            &mut lap,
        );
    }
    if !island_mode && wanted == 0 {
        // (The fine steps carry their own, and so do the regions.)
        carry_impulses(scratch);
    }
    if trace {
        trace_scratch("position-solve", scratch);
    }
    scratch.clock.lap(Stage::PhysSolve, &mut lap);
    // 8. Publish impulse stats, restore body origins from centre of mass, and write solver state back in one pass.
    if !island_mode && wanted == 0 {
        publish_impulses(scratch);
    }
    #[cfg(test)]
    if let Some(other) = other {
        regions::assert_same_either_way(
            bodies,
            scratch,
            other,
            config,
            dt,
            &welds,
            island_mode,
            wanted,
        );
    }
    let to_own_position = |body: &mut SolverBody| {
        if body.com != Vec2::ZERO {
            body.pos -= body.com.rotate(body.rot);
        }
    };
    let skip = skip_write_back.min(bodies.len());
    // (The bodies nobody made have nothing to write.)
    // Bodies `0..skip` (bibites) are read by `bridge-after` directly via `SolverBody::own_position()`,
    // avoiding an entire pass over `solver[..skip]` + a Rayon barrier here.
    let written = &mut bodies[skip..];
    if !written.is_empty() {
        let wb_threads = if trace {
            1
        } else {
            scratch.effective_threads(written.len())
        };
        let written_solved = &mut scratch.solver[skip..];
        let written_unmade = &scratch.unmade[skip..];
        scratch.work.copies += written_unmade
            .iter()
            .filter(|unmade| !unmade.pending)
            .count() as u64;
        let write_back = |body: &mut PhysicsBody, solved: &mut SolverBody, unmade: &Unmade| {
            if unmade.pending {
                return;
            }
            to_own_position(solved);
            if !body.active || body.is_static {
                return;
            }
            body.pos = solved.pos;
            body.rot = solved.rot;
            body.vel = solved.vel;
            body.ang_vel = solved.ang_vel;
        };
        if wb_threads > 1 {
            scratch.work.hand_offs += 1;
            let chunk_len = written.len().div_ceil(wb_threads).max(1);
            rayon::scope(|scope| {
                for ((body_chunk, solved_chunk), unmade_chunk) in written
                    .chunks_mut(chunk_len)
                    .zip(written_solved.chunks_mut(chunk_len))
                    .zip(written_unmade.chunks(chunk_len))
                {
                    let write_back = &write_back;
                    scope.spawn(move |_| {
                        for ((body, solved), unmade) in
                            body_chunk.iter_mut().zip(solved_chunk).zip(unmade_chunk)
                        {
                            write_back(body, solved, unmade);
                        }
                    });
                }
            });
        } else {
            for ((body, solved), unmade) in
                written.iter_mut().zip(written_solved).zip(written_unmade)
            {
                write_back(body, solved, unmade);
            }
        }
    }
    scratch.clock.lap(Stage::PhysWriteBack, &mut lap);
}

/// What the contacts ended with is what the next step warm starts from (a contact that is gone loses its impulses).
fn carry_impulses(scratch: &mut PhysicsScratch) {
    scratch.carried_next.clear();
    for constraint in &scratch.constraints {
        if constraint.normal_mass == 0.0 {
            continue;
        }
        scratch.carried_next.push(CarriedImpulse {
            key: constraint.key,
            normal: constraint.normal_impulse,
            tangent: if constraint.flipped {
                -constraint.tangent_impulse
            } else {
                constraint.tangent_impulse
            },
        });
    }
    scratch.carried_next.sort_unstable_by_key(|a| a.key);
    scratch.carried_next.dedup_by(|a, b| a.key == b.key);
    std::mem::swap(&mut scratch.carried, &mut scratch.carried_next);
}

/// Adds the impulses of the solved constraints to their contacts' events.
fn publish_impulses(scratch: &mut PhysicsScratch) {
    for constraint in &scratch.constraints {
        if let Some(event) = scratch.contacts.get_mut(constraint.event as usize) {
            event.normal_impulse += constraint.total_normal_impulse;
            event.tangent_impulse += constraint.tangent_impulse;
        }
    }
}

/// The exact contacts of the candidate pairs, the motion of the bodies nothing touches and the solver for the others, on the `bodies` whose
/// boxes, poses and solver copies are in `scratch`: the whole world of a step, or one region of it (`warm`, see [`regions`]).
#[allow(clippy::too_many_arguments)]
fn contacts_and_solver(
    bodies: &[PhysicsBody],
    scratch: &mut PhysicsScratch,
    config: &PhysicsConfig,
    dt: f32,
    threads: usize,
    trace: bool,
    welds: &[WeldDef],
    island_mode: bool,
    warm: Option<regions::Warm<'_>>,
    lap: &mut Instant,
) {
    let max_angular = config.max_rotation_speed.to_radians();
    // 4. Narrowphase: contacts and trigger overlaps. Dense contact piles run
    // independent pair chunks in parallel; chunks are merged back in pair order
    // so contacts/constraints/triggers are bit-identical to the serial loop.
    {
        let pairs = &scratch.pairs;
        let solver = &scratch.solver;
        let collider_aabbs = &scratch.collider_aabbs;
        let collider_poses = &scratch.collider_poses;
        let chunk_count = crate::sim::ParallelGates::workers_for(
            pairs.len(),
            scratch.min_narrow_pairs,
            scratch.threads,
        );
        if chunk_count > 1 {
            scratch.work.hand_offs += 1;
            let bodies_shared: &[PhysicsBody] = bodies;
            let chunk_size = pairs.len().div_ceil(chunk_count);
            let runs = pairs.len().div_ceil(chunk_size);
            // Each chunk's output is kept between ticks (SPEC-037, stage 3; `narrow_phase_into` clears it first), and the chunks are merged in pair
            // order straight into the step's lists, whichever worker finished first.
            let outputs = &mut scratch.narrow_chunks;
            if outputs.len() < runs {
                outputs.resize_with(runs, NarrowOutput::default);
            }
            pairs
                .par_chunks(chunk_size)
                .zip(outputs[..runs].par_iter_mut())
                .for_each(|(chunk, output)| {
                    narrow_phase_into(
                        chunk,
                        bodies_shared,
                        solver,
                        collider_aabbs,
                        collider_poses,
                        config,
                        dt,
                        false,
                        output,
                    )
                });
            scratch.contacts.clear();
            scratch.constraints.clear();
            scratch.triggers.clear();
            for chunk in &scratch.narrow_chunks[..runs] {
                let base = scratch.contacts.len() as u32;
                scratch.contacts.extend_from_slice(&chunk.contacts);
                scratch
                    .constraints
                    .extend(chunk.constraints.iter().map(|&constraint| {
                        let mut constraint = constraint;
                        if constraint.event != u32::MAX {
                            constraint.event += base;
                        }
                        constraint
                    }));
                scratch.triggers.extend_from_slice(&chunk.triggers);
            }
        } else {
            // One chunk: the step's own lists are its output (`narrow_phase_into` clears them first).
            let mut output = NarrowOutput {
                contacts: std::mem::take(&mut scratch.contacts),
                constraints: std::mem::take(&mut scratch.constraints),
                triggers: std::mem::take(&mut scratch.triggers),
            };
            narrow_phase_into(
                pairs,
                bodies,
                solver,
                collider_aabbs,
                collider_poses,
                config,
                dt,
                false,
                &mut output,
            );
            scratch.contacts = output.contacts;
            scratch.constraints = output.constraints;
            scratch.triggers = output.triggers;
        }
    }
    if scratch.dense_cap_hit {
        append_sensor_triggers(bodies, scratch, config);
    }

    if trace {
        trace_scratch("narrowphase", scratch);
    }
    scratch.clock.lap(Stage::PhysNarrow, lap);
    let mut grabs: Vec<GrabPair> = Vec::new();
    if island_mode {
        let sensor_of = |body: &PhysicsBody| {
            body.colliders()
                .iter()
                .position(|collider| collider.is_sensor)
        };
        let mut welded: Vec<(u32, u32)> =
            welds.iter().map(|weld| (weld.holder, weld.held)).collect();
        welded.sort_unstable();
        for weld in welds {
            if let Some(sensor) = sensor_of(&bodies[weld.holder as usize]) {
                grabs.push(GrabPair {
                    holder: weld.holder,
                    target: weld.held,
                    sensor: sensor as u8,
                    welded: true,
                    overlaps: true,
                });
            }
        }
        #[cfg(test)]
        let scan_start = grabs.len();
        let one_step_grabs = config.fine_steps <= 1;
        let (solver, collider_aabbs, collider_poses) = (
            &scratch.solver,
            &scratch.collider_aabbs,
            &scratch.collider_poses,
        );
        let grabs_of = |pair: &BodyPair, out: &mut Vec<GrabPair>| {
            for (holder, target) in [(pair.body_a, pair.body_b), (pair.body_b, pair.body_a)] {
                let (holder_body, target_body) =
                    (&bodies[holder as usize], &bodies[target as usize]);
                if holder_body.grab_slots == 0
                    || !target_body.grabbable
                    || holder_body.tag == target_body.tag
                    || !collision_allowed(holder_body.layer, target_body.layer)
                {
                    continue;
                }
                if welded.binary_search(&(holder, target)).is_ok() {
                    continue;
                }
                let Some(sensor) = sensor_of(holder_body) else {
                    continue;
                };
                let speed = (solver[target as usize].vel - solver[holder as usize].vel).length();
                let margin =
                    (speed * dt).min(12.0) + config.contact_offset + config.speculative_distance;
                let mouth = collider_aabbs[holder as usize * MAX_COLLIDERS + sensor];
                let reach = Aabb {
                    min: mouth.min - Vec2::splat(margin),
                    max: mouth.max + Vec2::splat(margin),
                };
                if (0..target_body.colliders().len()).any(|collider| {
                    reach.overlaps(&collider_aabbs[target as usize * MAX_COLLIDERS + collider])
                }) {
                    let overlaps = !one_step_grabs
                        || sensor_overlaps(
                            bodies,
                            collider_aabbs,
                            collider_poses,
                            holder as usize,
                            target as usize,
                            sensor,
                            config.contact_offset,
                        );
                    out.push(GrabPair {
                        holder,
                        target,
                        sensor: sensor as u8,
                        welded: false,
                        overlaps,
                    });
                }
            }
        };
        // Every candidate pair is looked at (two bodies each, read from all over the array): with many pairs the pool takes runs of them,
        // and the grabs come back in the pairs' order.
        if threads > 1
            && !trace
            && scratch.pairs.len()
                >= scratch
                    .min_broadphase
                    .saturating_mul(GRAB_SCAN_PER_BROADPHASE)
                    .max(1)
        {
            scratch.work.hand_offs += 1;
            let run = scratch.pairs.len().div_ceil(threads * 4);
            let parts: Vec<Vec<GrabPair>> = scratch
                .pairs
                .par_chunks(run)
                .map(|chunk| {
                    let mut out = Vec::new();
                    for pair in chunk {
                        grabs_of(pair, &mut out);
                    }
                    out
                })
                .collect();
            for part in parts {
                grabs.extend(part);
            }
        } else {
            for pair in &scratch.pairs {
                grabs_of(pair, &mut grabs);
            }
        }
        #[cfg(test)]
        {
            let mut plain = Vec::new();
            for pair in &scratch.pairs {
                grabs_of(pair, &mut plain);
            }
            let key = |grab: &GrabPair| (grab.holder, grab.target, grab.sensor, grab.welded);
            assert_eq!(
                grabs[scan_start..].iter().map(key).collect::<Vec<_>>(),
                plain.iter().map(key).collect::<Vec<_>>(),
                "the grab pairs found on the pool differ from the ones the plain loop finds"
            );
        }
    }
    // 5. The bodies no contact holds move in closed form (the ten slices of damping and motion of a free body, see `sliced_damping`); the ones a contact
    // holds go through the soft-step substeps below.
    for constraint in &scratch.constraints {
        if constraint.normal_mass == 0.0 || (island_mode && !constraint.near) {
            continue;
        }
        scratch.solver[constraint.body_a as usize].touched = true;
        scratch.solver[constraint.body_b as usize].touched = true;
    }
    if island_mode {
        for weld in welds {
            scratch.solver[weld.held as usize].touched = true;
            scratch.solver[weld.holder as usize].touched = true;
        }
        for grab in &grabs {
            scratch.solver[grab.holder as usize].touched = true;
            scratch.solver[grab.target as usize].touched = true;
        }
    }
    let free_motion = |body: &mut SolverBody| {
        if body.touched {
            return;
        }
        integrate_free(body, config, dt, max_angular);
    };
    // (The bodies nobody made are the caller's to move.)
    let move_free = |bodies: &mut [SolverBody], unmade: &[Unmade]| {
        for (body, unmade) in bodies.iter_mut().zip(unmade) {
            if !unmade.pending {
                free_motion(body);
            }
        }
    };
    if threads > 1 && !trace {
        scratch.work.hand_offs += 1;
        let chunk_len = scratch.solver.len().div_ceil(threads * 4).max(64);
        scratch
            .solver
            .par_chunks_mut(chunk_len)
            .zip(scratch.unmade.par_chunks(chunk_len))
            .for_each(|(bodies, unmade)| move_free(bodies, unmade));
    } else {
        move_free(&mut scratch.solver, &scratch.unmade);
    }
    if !island_mode {
        if !scratch.constraints.is_empty() {
            solve_soft_step(
                scratch,
                config,
                dt,
                max_angular,
                if trace { 1 } else { threads },
                warm,
            );
        }
    } else if !scratch.constraints.is_empty() || !welds.is_empty() || !grabs.is_empty() {
        fine_steps(
            bodies,
            scratch,
            config,
            dt,
            max_angular,
            if trace { 1 } else { threads },
            welds,
            &grabs,
            warm,
        );
    } else {
        scratch.carried.clear();
    }
}

/// The world poses and boxes of a body's colliders, into its places of the step's arrays.
#[inline]
fn place_colliders(body: &PhysicsBody, poses: &mut [Pose], aabbs: &mut [Aabb]) {
    let pose = body.pose();
    let (sin, cos) = pose.rot.sin_cos();
    for ((collider, placed), aabb) in body.colliders().iter().zip(poses).zip(aabbs) {
        *placed = collider.world_pose_sc(pose, sin, cos);
        *aabb = collider.aabb_from_world_pose(*placed);
    }
}

/// The solver's copy of a body at the start of a step (the centre of mass found from the colliders).
#[inline]
pub(crate) fn mirror_body(body: &PhysicsBody, solved: &mut SolverBody) {
    let dynamic = body.active && !body.is_static;
    let com = if dynamic {
        centre_of_mass(body)
    } else {
        Vec2::ZERO
    };
    let pos = if com == Vec2::ZERO {
        body.pos
    } else {
        body.pos + com.rotate(body.rot)
    };
    *solved = SolverBody {
        pos,
        rot: body.rot,
        vel: body.vel,
        ang_vel: body.ang_vel,
        inv_mass: if dynamic { body.inv_mass } else { 0.0 },
        inv_inertia: if dynamic { body.inv_inertia } else { 0.0 },
        linear_damping: body.linear_damping,
        angular_damping: body.angular_damping,
        force: if dynamic { body.force } else { Vec2::ZERO },
        torque: if dynamic { body.torque } else { 0.0 },
        com,
        pos0: pos,
        rot0: body.rot,
        rot_tick: body.rot,
        touched: false,
        is_static: !dynamic,
    };
}

/// What [`step`] does to a body that no pair, weld or grab holds (it moves in closed form, see `integrate_free`), for a body that is left
/// out of the step: the same mirror, the same motion and the same write-back, so the body ends bit for bit where the step would have left it.
/// The resting-pellet layer coasts with it the pellets that nothing touches while their speed dies away (`pellet_sleep`).
pub fn coast_free(body: &mut PhysicsBody, config: &PhysicsConfig, dt: f32) {
    let mut solved = SolverBody::default();
    mirror_body(body, &mut solved);
    integrate_free(
        &mut solved,
        config,
        dt,
        config.max_rotation_speed.to_radians(),
    );
    if solved.com != Vec2::ZERO {
        solved.pos -= solved.com.rotate(solved.rot);
    }
    if !body.active || body.is_static {
        return;
    }
    body.pos = solved.pos;
    body.rot = solved.rot;
    body.vel = solved.vel;
    body.ang_vel = solved.ang_vel;
}

/// What [`step`] does to the solver copy of a body that no pair, weld or grab holds (the closed form of `integrate_free`, with the step's
/// own limits): the resting-corpse layer asks it whether a corpse is a fixed point of the step (SPEC-041 etapa 5).
#[inline]
pub(crate) fn free_motion(mut solved: SolverBody, config: &PhysicsConfig, dt: f32) -> SolverBody {
    integrate_free(
        &mut solved,
        config,
        dt,
        config.max_rotation_speed.to_radians(),
    );
    solved
}

/// The search for the pairs a mouth may grab runs on the pool from this many times `min_broadphase` candidate pairs (4,096 with the default
/// sizes: a pair costs a few loads when neither body has a mouth that wants to grab).
const GRAB_SCAN_PER_BROADPHASE: usize = 8;

/// Islands in a chunk of the pool's work on the islands of a step (an island is a few bodies: a chunk of fewer costs more to hand over
/// than to solve). With fewer than twice this many islands the step solves them on the calling thread.
const ISLANDS_PER_CHUNK: usize = 8;

mod broadphase;
#[cfg(test)]
mod contact_oracle;
mod islands;
mod narrowphase;
mod neighbours;
mod parts;
mod regions;
mod solver;
#[cfg(test)]
mod tests;

use broadphase::*;
use islands::*;
pub use narrowphase::*;
pub(crate) use parts::*;
use solver::*;
