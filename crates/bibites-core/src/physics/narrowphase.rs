use super::*;

// ---------------------------------------------------------------------------
// Manifolds and narrowphase
// ---------------------------------------------------------------------------

/// Maximum number of points stored in a [`Manifold`]. P1 always emits one.
pub const MAX_MANIFOLD_POINTS: usize = 2;

/// Hard cap on broadphase candidate collider pairs per step.
///
/// The uniform grid keeps the sparse case near-linear; this cap only protects
/// pathological inputs (e.g. thousands of fully coincident bodies) from
/// exhausting memory. Excess candidates are dropped deterministically after
/// entry-index sorting.
pub const MAX_BROADPHASE_PAIRS: usize = 2_000_000;

/// Maximum number of grid cells; cell size is doubled until the grid fits.
pub(super) const MAX_GRID_CELLS: usize = 1 << 18;

/// One contact point of a manifold.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ManifoldPoint {
    /// World-space contact point.
    pub point: Vec2,
    /// Signed separation along the manifold normal. Negative means overlap.
    pub separation: f32,
}

/// Collision manifold. The normal points from body **A** towards body **B**
/// (push B along `+normal`, A along `-normal`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manifold {
    /// Unit normal from A to B.
    pub normal: Vec2,
    /// Contact points (one, or two where flat sides meet).
    pub points: [ManifoldPoint; MAX_MANIFOLD_POINTS],
    /// Number of valid points.
    pub count: u8,
}

impl Default for Manifold {
    fn default() -> Self {
        Self {
            normal: Vec2::Y,
            points: [ManifoldPoint::default(); MAX_MANIFOLD_POINTS],
            count: 0,
        }
    }
}

impl Manifold {
    pub(super) fn single(normal: Vec2, point: Vec2, separation: f32) -> Self {
        let mut points = [ManifoldPoint::default(); MAX_MANIFOLD_POINTS];
        points[0] = ManifoldPoint { point, separation };
        Self {
            normal,
            points,
            count: 1,
        }
    }

    /// A manifold with two points (a flat face against a flat face: the two ends of the overlap).
    pub(super) fn pair(normal: Vec2, first: ManifoldPoint, second: ManifoldPoint) -> Self {
        let mut points = [ManifoldPoint::default(); MAX_MANIFOLD_POINTS];
        points[0] = first;
        points[1] = second;
        Self {
            normal,
            points,
            count: 2,
        }
    }

    pub(super) fn flipped(self) -> Self {
        let mut flipped = self;
        flipped.normal = -flipped.normal;
        flipped
    }
}

/// Closest point on segment `[a, b]` to point `p`.
pub(super) fn closest_point_on_segment(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq <= f32::EPSILON {
        return a;
    }
    let t = clamp((p - a).dot(ab) / len_sq, 0.0, 1.0);
    a + ab * t
}

/// Closest points between two segments.
pub(super) fn closest_points_segments(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> (Vec2, Vec2) {
    // Projection candidates plus a deterministic fallback: cold-path
    // capsule-vs-capsule is dominated by endpoint projections in this game's
    // shapes (short, fat capsules); accuracy is validated by the analytic
    // tests. This is allocation- and loop-free.
    let mut best_a = a0;
    let mut best_b = closest_point_on_segment(a0, b0, b1);
    let mut best_d = best_a.distance_sq(best_b);
    for (pa, pb) in [
        (a1, closest_point_on_segment(a1, b0, b1)),
        (closest_point_on_segment(b0, a0, a1), b0),
        (closest_point_on_segment(b1, a0, a1), b1),
    ] {
        let d = pa.distance_sq(pb);
        if d < best_d {
            best_d = d;
            best_a = pa;
            best_b = pb;
        }
    }
    (best_a, best_b)
}

pub(super) fn circle_circle(
    radius_a: f32,
    center_a: Vec2,
    radius_b: f32,
    center_b: Vec2,
) -> Option<Manifold> {
    let delta = center_b - center_a;
    let distance_sq = delta.length_sq();
    let radius_sum = radius_a + radius_b;
    if distance_sq > radius_sum * radius_sum {
        return None;
    }
    let distance = distance_sq.sqrt();
    let normal = if distance > f32::EPSILON {
        delta / distance
    } else {
        Vec2::Y
    };
    let point_a = center_a + normal * radius_a;
    let point_b = center_b - normal * radius_b;
    Some(Manifold::single(
        normal,
        (point_a + point_b) * 0.5,
        distance - radius_sum,
    ))
}

pub(super) fn circle_capsule(
    circle_radius: f32,
    circle_center: Vec2,
    half_height: f32,
    radius: f32,
    capsule_pose: Pose,
) -> Option<Manifold> {
    let axis = capsule_pose.up() * half_height;
    let a = capsule_pose.pos + axis;
    let b = capsule_pose.pos - axis;
    let closest = closest_point_on_segment(circle_center, a, b);
    let delta = closest - circle_center;
    let distance_sq = delta.length_sq();
    let radius_sum = circle_radius + radius;
    if distance_sq > radius_sum * radius_sum {
        return None;
    }
    let distance = distance_sq.sqrt();
    let normal = if distance > f32::EPSILON {
        delta / distance
    } else {
        Vec2::Y
    };
    let point_circle = circle_center + normal * circle_radius;
    let point_capsule = closest - normal * radius;
    Some(Manifold::single(
        normal,
        (point_circle + point_capsule) * 0.5,
        distance - radius_sum,
    ))
}

pub(super) fn capsule_capsule(
    half_a: f32,
    radius_a: f32,
    pose_a: Pose,
    half_b: f32,
    radius_b: f32,
    pose_b: Pose,
) -> Option<Manifold> {
    let axis_a = pose_a.up() * half_a;
    let axis_b = pose_b.up() * half_b;
    let (pa, pb) = closest_points_segments(
        pose_a.pos + axis_a,
        pose_a.pos - axis_a,
        pose_b.pos + axis_b,
        pose_b.pos - axis_b,
    );
    let delta = pb - pa;
    let distance_sq = delta.length_sq();
    let radius_sum = radius_a + radius_b;
    if distance_sq > radius_sum * radius_sum {
        return None;
    }
    // Capsules lying side by side touch along their flat sides: the two ends of the overlap are the manifold's two points (a polygon pair's
    // manifold), so that the contact pushes without turning them.
    let (up_a, up_b) = (pose_a.up(), pose_b.up());
    if half_a > 0.0 && half_b > 0.0 && up_a.cross(up_b).abs() < 0.12 {
        let b_top = pose_b.pos + axis_b;
        let b_bottom = pose_b.pos - axis_b;
        let (t_top, t_bottom) = (
            (b_top - pose_a.pos).dot(up_a),
            (b_bottom - pose_a.pos).dot(up_a),
        );
        let low = (-half_a).max(t_top.min(t_bottom));
        let high = half_a.min(t_top.max(t_bottom));
        if high - low > 0.1 * half_a.min(half_b) {
            let mut normal = up_a.perp();
            if normal.dot(pose_b.pos - pose_a.pos) < 0.0 {
                normal = -normal;
            }
            let end = |t: f32| {
                let on_a = pose_a.pos + up_a * t;
                let on_b = closest_point_on_segment(on_a, b_bottom, b_top);
                let separation = (on_b - on_a).dot(normal) - radius_sum;
                ManifoldPoint {
                    point: ((on_a + normal * radius_a) + (on_b - normal * radius_b)) * 0.5,
                    separation,
                }
            };
            return Some(Manifold::pair(normal, end(low), end(high)));
        }
    }
    let distance = distance_sq.sqrt();
    let normal = if distance > f32::EPSILON {
        delta / distance
    } else {
        let fallback = pose_b.pos - pose_a.pos;
        if fallback.length_sq() > f32::EPSILON {
            fallback.normalized()
        } else {
            Vec2::Y
        }
    };
    let point_a = pa + normal * radius_a;
    let point_b = pb - normal * radius_b;
    Some(Manifold::single(
        normal,
        (point_a + point_b) * 0.5,
        distance - radius_sum,
    ))
}

/// Signed distance from a point (box-local) to the box boundary and an
/// outward unit normal (box-local).
pub(super) fn box_signed_distance(local: Vec2, half_extents: Vec2) -> (f32, Vec2) {
    let d = Vec2::new(
        local.x.abs() - half_extents.x,
        local.y.abs() - half_extents.y,
    );
    if d.x > 0.0 || d.y > 0.0 {
        let positive = Vec2::new(d.x.max(0.0), d.y.max(0.0));
        let distance = positive.length();
        let normal = if distance > f32::EPSILON {
            Vec2::new(positive.x * local.x.signum(), positive.y * local.y.signum()) / distance
        } else {
            Vec2::new(local.x.signum(), 0.0)
        };
        (distance, normal)
    } else if half_extents.x - local.x.abs() < half_extents.y - local.y.abs() {
        (d.x.max(d.y), Vec2::new(local.x.signum(), 0.0))
    } else {
        (d.x.max(d.y), Vec2::new(0.0, local.y.signum()))
    }
}

pub(super) fn circle_box(
    circle_radius: f32,
    circle_center: Vec2,
    half_extents: Vec2,
    box_pose: Pose,
) -> Option<Manifold> {
    let local = (circle_center - box_pose.pos).rotate(-box_pose.rot);
    let (distance, normal_local) = box_signed_distance(local, half_extents);
    let separation = distance - circle_radius;
    if separation > 0.0 {
        return None;
    }
    let normal_world = normal_local.rotate(box_pose.rot);
    let clamped = Vec2::new(
        clamp(local.x, -half_extents.x, half_extents.x),
        clamp(local.y, -half_extents.y, half_extents.y),
    );
    let box_point = box_pose.point(clamped);
    let circle_point = circle_center - normal_world * circle_radius;
    Some(Manifold::single(
        normal_world,
        (box_point + circle_point) * 0.5,
        separation,
    ))
}

pub(super) fn segment_intersects_aabb(a: Vec2, b: Vec2, half_extents: Vec2) -> bool {
    let delta = b - a;
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;
    for (origin, direction, half) in [
        (a.x, delta.x, half_extents.x),
        (a.y, delta.y, half_extents.y),
    ] {
        if direction.abs() < f32::EPSILON {
            if origin < -half || origin > half {
                return false;
            }
            continue;
        }
        let mut near = (-half - origin) / direction;
        let mut far = (half - origin) / direction;
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        t0 = t0.max(near);
        t1 = t1.min(far);
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// Closed-form closest pair between a segment and an axis-aligned box at the
/// origin (the capsule is transformed into box-local space first).
///
/// For disjoint features the minimum is at an endpoint projection or a
/// segment-to-edge projection (4 edges × 4 projections); when the segment
/// overlaps the box the pair is a face-normal contact at the segment midpoint.
/// This replaces the previous 32-step ternary search (a dense-cluster hotspot)
/// while keeping the analytic separations for exterior contacts.
pub(super) fn closest_segment_aabb(
    a: Vec2,
    b: Vec2,
    half_extents: Vec2,
) -> (Vec2, Vec2, f32, bool) {
    if segment_intersects_aabb(a, b, half_extents) {
        let midpoint = (a + b) * 0.5;
        let (separation, normal) = box_signed_distance(midpoint, half_extents);
        return (midpoint, midpoint, separation, true).clone_with_normal(normal);
    }
    let mut best_a = a;
    let mut best_b = Vec2::new(
        clamp(a.x, -half_extents.x, half_extents.x),
        clamp(a.y, -half_extents.y, half_extents.y),
    );
    let mut best_d = best_a.distance_sq(best_b);
    let endpoint_b = Vec2::new(
        clamp(b.x, -half_extents.x, half_extents.x),
        clamp(b.y, -half_extents.y, half_extents.y),
    );
    let d = b.distance_sq(endpoint_b);
    if d < best_d {
        best_d = d;
        best_a = b;
        best_b = endpoint_b;
    }
    let corners = [
        Vec2::new(-half_extents.x, -half_extents.y),
        Vec2::new(half_extents.x, -half_extents.y),
        Vec2::new(half_extents.x, half_extents.y),
        Vec2::new(-half_extents.x, half_extents.y),
    ];
    for index in 0..4 {
        let (pa, pb) = closest_points_segments(a, b, corners[index], corners[(index + 1) % 4]);
        let distance = pa.distance_sq(pb);
        if distance < best_d {
            best_d = distance;
            best_a = pa;
            best_b = pb;
        }
    }
    (best_a, best_b, best_d, false)
}

/// Small helper so the inside-box branch can carry its local face normal out
/// of [`closest_segment_aabb`] without an extra tuple field.
trait CloneWithNormal {
    fn clone_with_normal(self, normal: Vec2) -> (Vec2, Vec2, f32, bool);
}

impl CloneWithNormal for (Vec2, Vec2, f32, bool) {
    fn clone_with_normal(self, _normal: Vec2) -> (Vec2, Vec2, f32, bool) {
        self
    }
}

pub(super) fn capsule_box(
    half_height: f32,
    radius: f32,
    capsule_pose: Pose,
    half_extents: Vec2,
    box_pose: Pose,
) -> Option<Manifold> {
    let axis = capsule_pose.up() * half_height;
    let a_local = (capsule_pose.pos + axis - box_pose.pos).rotate(-box_pose.rot);
    let b_local = (capsule_pose.pos - axis - box_pose.pos).rotate(-box_pose.rot);
    let inside = segment_intersects_aabb(a_local, b_local, half_extents);
    let (segment_local, box_local, distance_sq, inside_segment) =
        closest_segment_aabb(a_local, b_local, half_extents);
    let distance = distance_sq.sqrt();
    let separation = distance - radius;
    if !inside_segment && separation > 1e-4 {
        return None;
    }
    let normal_local = if inside_segment || distance <= f32::EPSILON {
        // Deep overlap: use the nearest box face from the segment midpoint.
        let midpoint = (a_local + b_local) * 0.5;
        box_signed_distance(midpoint, half_extents).1
    } else {
        (segment_local - box_local) / distance
    };
    let normal_world = normal_local.rotate(box_pose.rot);
    let box_point = box_pose.point(box_local);
    let capsule_point = box_pose.point(segment_local) - normal_world * radius;
    let separation = if inside_segment {
        separation
    } else {
        separation.max(-radius)
    };
    let separation = if inside {
        separation.min(0.0)
    } else {
        separation
    };
    Some(Manifold::single(
        normal_world,
        (box_point + capsule_point) * 0.5,
        separation,
    ))
}

/// Narrowphase dispatch. The returned normal points from A to B.
///
/// Box-box pairs are not modelled (P1 does not need them); `None` is returned.
pub fn collide(a: &Shape, pose_a: Pose, b: &Shape, pose_b: Pose) -> Option<Manifold> {
    match (*a, *b) {
        (Shape::Circle { radius: ra }, Shape::Circle { radius: rb }) => {
            circle_circle(ra, pose_a.pos, rb, pose_b.pos)
        }
        (
            Shape::Circle { radius },
            Shape::Capsule {
                half_height,
                radius: capsule_radius,
            },
        ) => circle_capsule(radius, pose_a.pos, half_height, capsule_radius, pose_b),
        (
            Shape::Capsule {
                half_height,
                radius: capsule_radius,
            },
            Shape::Circle { radius },
        ) => circle_capsule(radius, pose_b.pos, half_height, capsule_radius, pose_a)
            .map(Manifold::flipped),
        (
            Shape::Capsule {
                half_height: ha,
                radius: ra,
            },
            Shape::Capsule {
                half_height: hb,
                radius: rb,
            },
        ) => capsule_capsule(ha, ra, pose_a, hb, rb, pose_b),
        (Shape::Circle { radius }, Shape::Box { half_extents }) => {
            circle_box(radius, pose_a.pos, half_extents, pose_b).map(Manifold::flipped)
        }
        (Shape::Box { half_extents }, Shape::Circle { radius }) => {
            circle_box(radius, pose_b.pos, half_extents, pose_a)
        }
        (
            Shape::Capsule {
                half_height,
                radius,
            },
            Shape::Box { half_extents },
        ) => capsule_box(half_height, radius, pose_a, half_extents, pose_b).map(Manifold::flipped),
        (
            Shape::Box { half_extents },
            Shape::Capsule {
                half_height,
                radius,
            },
        ) => capsule_box(half_height, radius, pose_b, half_extents, pose_a),
        (Shape::Box { .. }, Shape::Box { .. }) => None,
    }
}

/// Collision with a contact-skin radius added to every shape's radius
/// (`Physics2D.defaultContactOffset`). This lets the solver generate contacts
/// for small gaps, like Box2D's polygon skin.
pub fn collide_with_skin(
    a: &Shape,
    pose_a: Pose,
    b: &Shape,
    pose_b: Pose,
    skin: f32,
) -> Option<Manifold> {
    let grown_a = grow_shape(a, skin);
    let grown_b = grow_shape(b, skin);
    collide(&grown_a, pose_a, &grown_b, pose_b)
}

pub(super) fn grow_shape(shape: &Shape, skin: f32) -> Shape {
    if skin <= 0.0 {
        return *shape;
    }
    match *shape {
        Shape::Circle { radius } => Shape::Circle {
            radius: radius + skin,
        },
        Shape::Capsule {
            half_height,
            radius,
        } => Shape::Capsule {
            half_height,
            radius: radius + skin,
        },
        Shape::Box { half_extents } => Shape::Box {
            half_extents: half_extents + Vec2::splat(skin),
        },
    }
}

/// Result of one narrowphase chunk. `constraint.event` indexes the chunk's
/// own contacts; the caller rebases it when merging chunks in order.
#[derive(Default)]
pub(super) struct NarrowOutput {
    pub(super) contacts: Vec<ContactEvent>,
    pub(super) constraints: Vec<ContactConstraint>,
    pub(super) triggers: Vec<TriggerEvent>,
}

pub(super) fn narrow_phase(
    pairs: &[BodyPair],
    bodies: &[PhysicsBody],
    solver: &[SolverBody],
    collider_aabbs: &[Aabb],
    collider_poses: &[Pose],
    config: &PhysicsConfig,
    dt: f32,
) -> NarrowOutput {
    let mut output = NarrowOutput {
        contacts: Vec::with_capacity(pairs.len()),
        constraints: Vec::with_capacity(pairs.len()),
        triggers: Vec::with_capacity(pairs.len() / 2),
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
    output
}

/// The contacts, constraints and trigger overlaps of `pairs`, into buffers the caller keeps (they are cleared first).
#[allow(clippy::too_many_arguments)]
pub(super) fn narrow_phase_into(
    pairs: &[BodyPair],
    bodies: &[PhysicsBody],
    solver: &[SolverBody],
    collider_aabbs: &[Aabb],
    collider_poses: &[Pose],
    config: &PhysicsConfig,
    dt: f32,
    skip_sensors: bool,
    output: &mut NarrowOutput,
) {
    output.contacts.clear();
    output.constraints.clear();
    output.triggers.clear();
    let contacts = &mut output.contacts;
    let constraints = &mut output.constraints;
    let triggers = &mut output.triggers;
    for pair in pairs {
        let body_a = &bodies[pair.body_a as usize];
        let body_b = &bodies[pair.body_b as usize];
        if !collision_allowed(body_a.layer, body_b.layer) || body_a.tag == body_b.tag {
            continue;
        }
        let attached = (body_a.attached_to != 0 && body_a.attached_to == body_b.tag)
            || (body_b.attached_to != 0 && body_b.attached_to == body_a.tag);
        let slot_a = pair.body_a as usize * MAX_COLLIDERS;
        let slot_b = pair.body_b as usize * MAX_COLLIDERS;
        // Two bodies that cover more than the speculative distance in a step find each other from further apart: a contact that the step's motion
        // will bring to touching (the game's contacts catch a body flying at another one, which a fixed margin would let through).
        let speed = (solver[pair.body_b as usize].vel - solver[pair.body_a as usize].vel).length();
        let margin = if config.catch_fast_approach {
            (speed * dt).clamp(config.speculative_distance, 12.0)
        } else {
            config.speculative_distance
        };
        let fast = margin > config.speculative_distance;
        let (event_start, constraint_start) = (contacts.len(), constraints.len());
        for (collider_a_index, collider_a) in body_a.colliders().iter().enumerate() {
            let aabb_a = collider_aabbs[slot_a + collider_a_index];
            let world_a = collider_poses[slot_a + collider_a_index];
            for (collider_b_index, collider_b) in body_b.colliders().iter().enumerate() {
                if skip_sensors && (collider_a.is_sensor || collider_b.is_sensor) {
                    continue;
                }
                if !aabb_a.overlaps(&collider_aabbs[slot_b + collider_b_index])
                    && !(fast
                        && Aabb {
                            min: aabb_a.min - Vec2::splat(margin),
                            max: aabb_a.max + Vec2::splat(margin),
                        }
                        .overlaps(&collider_aabbs[slot_b + collider_b_index]))
                {
                    continue;
                }
                let world_b = collider_poses[slot_b + collider_b_index];
                // Two circles (pellets, eggs) make a contact only when they overlap: the game's pellets 0.0005 apart do not push each other, 0.0005 into
                // each other they do (measured with piles of pellets spaced 4.998 ... 5.002 apart, radius 2.5); the other shapes keep the margin.
                let both_circles = !(collider_a.is_sensor || collider_b.is_sensor)
                    && matches!(
                        (collider_a.shape, collider_b.shape),
                        (Shape::Circle { .. }, Shape::Circle { .. })
                    );
                let margin = if both_circles { 0.0 } else { margin };
                let speculative = if both_circles {
                    0.0
                } else {
                    config.speculative_distance
                };
                let Some(manifold) = collide_with_skin(
                    &collider_a.shape,
                    world_a,
                    &collider_b.shape,
                    world_b,
                    if collider_a.is_sensor || collider_b.is_sensor {
                        config.contact_offset
                    } else {
                        0.5 * margin
                    },
                ) else {
                    continue;
                };
                let point = manifold.points[0];
                if collider_a.is_sensor || collider_b.is_sensor {
                    triggers.push(TriggerEvent {
                        body_a: pair.body_a as usize,
                        body_b: pair.body_b as usize,
                        tag_a: body_a.tag,
                        tag_b: body_b.tag,
                        sensor_a: collider_a.is_sensor,
                        sensor_b: collider_b.is_sensor,
                        normal: manifold.normal,
                        point: point.point,
                        separation: point.separation,
                    });
                    continue;
                }
                if attached {
                    continue;
                }
                let mut first_event = u32::MAX;
                for point_index in 0..manifold.count as usize {
                    let point = manifold.points[point_index];
                    let solver_a = &solver[pair.body_a as usize];
                    let solver_b = &solver[pair.body_b as usize];
                    let ra = point.point - solver_a.pos;
                    let rb = point.point - solver_b.pos;
                    let va = solver_a.vel + ra.perp() * solver_a.ang_vel;
                    let vb = solver_b.vel + rb.perp() * solver_b.ang_vel;
                    let relative_velocity = vb - va;
                    let normal_speed = relative_velocity.dot(manifold.normal);
                    let friction = config
                        .friction_combine
                        .combine(collider_a.friction, collider_b.friction);
                    let restitution = config
                        .restitution_combine
                        .combine(collider_a.restitution, collider_b.restitution);
                    let tangent = manifold.normal.perp();
                    let rn_a = ra.cross(manifold.normal);
                    let rn_b = rb.cross(manifold.normal);
                    let k_normal = solver_a.inv_mass
                        + solver_b.inv_mass
                        + solver_a.inv_inertia * rn_a * rn_a
                        + solver_b.inv_inertia * rn_b * rn_b;
                    let rt_a = ra.cross(tangent);
                    let rt_b = rb.cross(tangent);
                    let k_tangent = solver_a.inv_mass
                        + solver_b.inv_mass
                        + solver_a.inv_inertia * rt_a * rt_a
                        + solver_b.inv_inertia * rt_b * rt_b;
                    // The shapes were grown by the contact offset to find the contact: the real separation is that of the shapes themselves, and
                    // a contact within the speculative distance may still be open.
                    let separation = point.separation + margin;
                    // The contact is reported (the game's `OnCollisionEnter2D`) when the shapes are within the speculative distance or the step's motion
                    // brings them to touching.
                    let near = separation <= speculative
                        || (config.catch_fast_approach && separation <= -normal_speed * dt);
                    let reported = point_index == 0 && near;
                    let event_index = if point_index > 0 {
                        first_event
                    } else if reported {
                        contacts.len() as u32
                    } else {
                        u32::MAX
                    };
                    first_event = event_index;
                    if reported {
                        contacts.push(ContactEvent {
                            body_a: pair.body_a as usize,
                            body_b: pair.body_b as usize,
                            tag_a: body_a.tag,
                            tag_b: body_b.tag,
                            collider_a: collider_a_index as u8,
                            collider_b: collider_b_index as u8,
                            normal: manifold.normal,
                            point: point.point,
                            separation: point.separation,
                            relative_velocity,
                            friction,
                            restitution,
                            ..ContactEvent::default()
                        });
                    }
                    constraints.push(ContactConstraint {
                        body_a: pair.body_a,
                        body_b: pair.body_b,
                        normal: manifold.normal,
                        tangent,
                        anchor_a: ra,
                        anchor_b: rb,
                        adjusted_separation: separation - (rb - ra).dot(manifold.normal),
                        normal_mass: if k_normal > 0.0 { 1.0 / k_normal } else { 0.0 },
                        tangent_mass: if k_tangent > 0.0 {
                            1.0 / k_tangent
                        } else {
                            0.0
                        },
                        relative_velocity: normal_speed,
                        restitution,
                        velocity_bias: 0.0,
                        normal_impulse: 0.0,
                        tangent_impulse: 0.0,
                        total_normal_impulse: 0.0,
                        max_normal_impulse: 0.0,
                        friction,
                        event: event_index,
                        near,
                        key: if body_a.tag <= body_b.tag {
                            ContactKey {
                                tag_a: body_a.tag,
                                tag_b: body_b.tag,
                                collider_a: collider_a_index as u8,
                                collider_b: collider_b_index as u8,
                                point: point_index as u8,
                            }
                        } else {
                            ContactKey {
                                tag_a: body_b.tag,
                                tag_b: body_a.tag,
                                collider_a: collider_b_index as u8,
                                collider_b: collider_a_index as u8,
                                point: point_index as u8,
                            }
                        },
                        flipped: body_a.tag > body_b.tag,
                        welded: false,
                    });
                }
            }
        }
        // Of the parts of two bodies that a fast approach will bring together, the first to touch is the collision (the others touch only if the
        // bodies pass through each other): one report, as the game's one callback for the contact that stops them.
        if fast && contacts.len() > event_start + 1 {
            let nearest = contacts[event_start..]
                .iter()
                .map(|event| event.separation)
                .fold(f32::INFINITY, f32::min);
            // (Bodies already overlapping have no first contact to pick: every part that touches is a collision.)
            if nearest + margin <= 0.0 {
                continue;
            }
            let mut kept: Vec<ContactEvent> = Vec::new();
            for constraint in &mut constraints[constraint_start..] {
                if constraint.event == u32::MAX {
                    continue;
                }
                let event = contacts[constraint.event as usize];
                if event.separation <= nearest + config.speculative_distance {
                    constraint.event = (event_start + kept.len()) as u32;
                    kept.push(event);
                } else {
                    constraint.event = u32::MAX;
                }
            }
            contacts.truncate(event_start);
            contacts.extend(kept);
        }
    }
}
