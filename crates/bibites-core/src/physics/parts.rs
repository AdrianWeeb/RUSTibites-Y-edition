//! What the step needs of a body nobody made (SPEC-077, D6): the box of its colliders, whether it was made after all, and what drives it.

use super::*;

/// What a kept body has that its motion does not change: its colliders as the broadphase wants them and its centre of mass (SPEC-077,
/// D6). One cache line, written when the body is given new colliders, so that the box of a body nobody else asks for costs no
/// [`PhysicsBody`].
#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(64))]
pub(crate) struct BodyParts {
    /// The body's centre of mass (see [`centre_of_mass`]).
    pub(crate) com: Vec2,
    /// The generation of the colliders (0: none were given).
    pub(crate) generation: u32,
    count: u8,
    kinds: [u8; MAX_COLLIDERS],
    /// Per collider: its offset and the two sizes of its shape.
    sizes: [[f32; 4]; MAX_COLLIDERS],
}

const _: () = assert!(std::mem::size_of::<BodyParts>() == 64);

/// Bits of `BodyParts::kinds`: the shape, and whether it is turned by [`prefab::PART_ROTATION`].
const PART_CIRCLE: u8 = 0;
const PART_CAPSULE: u8 = 1;
const PART_BOX: u8 = 2;
const PART_SHAPE: u8 = 3;
const PART_TURNED: u8 = 4;

impl BodyParts {
    /// The parts of `body`, whose colliders are of `generation`. A body whose colliders do not fit (a rotation that is neither none nor
    /// the prefab's) says so in [`BodyParts::known`].
    pub(crate) fn of(body: &PhysicsBody, generation: u32) -> Self {
        let mut parts = Self {
            com: centre_of_mass(body),
            generation,
            ..Self::default()
        };
        for (index, collider) in body.colliders().iter().enumerate() {
            let turned = if collider.rotation == 0.0 {
                0
            } else if collider.rotation.to_bits() == prefab::PART_ROTATION.to_bits() {
                PART_TURNED
            } else {
                parts.count = 0;
                return parts;
            };
            let (kind, x, y) = match collider.shape {
                Shape::Circle { radius } => (PART_CIRCLE, radius, 0.0),
                Shape::Capsule {
                    half_height,
                    radius,
                } => (PART_CAPSULE, half_height, radius),
                Shape::Box { half_extents } => (PART_BOX, half_extents.x, half_extents.y),
            };
            parts.kinds[index] = kind | turned;
            parts.sizes[index] = [collider.offset.x, collider.offset.y, x, y];
            parts.count += 1;
        }
        parts
    }

    /// Whether the box of the body can be made from its parts.
    #[inline]
    pub(crate) fn known(&self) -> bool {
        self.count > 0
    }

    /// [`PhysicsBody::swept_aabb_with_sc`] of the body at `pos` with velocity `vel`, turned by `turn` (sine, cosine), bit for bit.
    #[inline]
    pub(super) fn swept_aabb(&self, pos: Vec2, vel: Vec2, turn: (f32, f32), margin: f32) -> Aabb {
        let mut tight = Aabb::NOTHING;
        for (kind, [x, y, a, b]) in self.kinds.iter().zip(self.sizes).take(self.count as usize) {
            let shape = match kind & PART_SHAPE {
                PART_CIRCLE => Shape::Circle { radius: a },
                PART_CAPSULE => Shape::Capsule {
                    half_height: a,
                    radius: b,
                },
                _ => Shape::Box {
                    half_extents: Vec2::new(a, b),
                },
            };
            let own_turn = if kind & PART_TURNED == 0 {
                (0.0, 1.0)
            } else {
                part_turn()
            };
            tight.cover(pos, turn, Vec2::new(x, y), own_turn, shape);
        }
        let aabb = swept_by(
            vel,
            tight.min - Vec2::splat(AABB_MARGIN),
            tight.max + Vec2::splat(AABB_MARGIN),
        );
        if margin > 0.0 {
            Aabb {
                min: aabb.min - Vec2::splat(margin),
                max: aabb.max + Vec2::splat(margin),
            }
        } else {
            aabb
        }
    }
}

/// A body the caller of the step did not make (SPEC-077, D6): it only gave its box. The step makes the bodies that a candidate pair or a
/// weld names; the others move freely, and the caller moves them where their motion lives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Unmade {
    /// The sine and cosine of the body's rotation.
    pub(crate) turn: (f32, f32),
    /// Whether the body is still not made.
    pub(crate) pending: bool,
}

/// What drives a body that moves freely, as its owner keeps it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drive {
    pub(crate) pos: Vec2,
    pub(crate) rot: f32,
    pub(crate) vel: Vec2,
    pub(crate) ang_vel: f32,
    /// See [`inverse`].
    pub(crate) inv_mass: f32,
    /// See [`inverse`].
    pub(crate) inv_inertia: f32,
    pub(crate) linear_damping: f32,
    pub(crate) angular_damping: f32,
    pub(crate) force: Vec2,
    pub(crate) torque: f32,
}
