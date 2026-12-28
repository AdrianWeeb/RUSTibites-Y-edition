use super::*;

/// What names a contact event: the two bodies' tags, smaller first, and the colliders' indices in that order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ContactEventKey {
    pub(super) tag_a: u64,
    pub(super) tag_b: u64,
    pub(super) collider_a: u8,
    pub(super) collider_b: u8,
}

impl ContactEventKey {
    /// The key of an event and whether it names the pair the other way round.
    pub(super) fn of(event: &ContactEvent) -> (Self, bool) {
        if event.tag_a <= event.tag_b {
            (
                Self {
                    tag_a: event.tag_a,
                    tag_b: event.tag_b,
                    collider_a: event.collider_a,
                    collider_b: event.collider_b,
                },
                false,
            )
        } else {
            (
                Self {
                    tag_a: event.tag_b,
                    tag_b: event.tag_a,
                    collider_a: event.collider_b,
                    collider_b: event.collider_a,
                },
                true,
            )
        }
    }
}

/// Box2D's soft constraint coefficients (`b2MakeSoft`).
#[derive(Clone, Copy)]
pub(super) struct Soft {
    pub(super) bias_rate: f32,
    pub(super) mass_scale: f32,
    pub(super) impulse_scale: f32,
}

pub(super) fn make_soft(hertz: f32, damping_ratio: f32, h: f32) -> Soft {
    if hertz == 0.0 {
        return Soft {
            bias_rate: 0.0,
            mass_scale: 1.0,
            impulse_scale: 0.0,
        };
    }
    let omega = 2.0 * std::f32::consts::PI * hertz;
    let a1 = 2.0 * damping_ratio + h * omega;
    let a2 = h * omega * a1;
    let a3 = 1.0 / (1.0 + a2);
    Soft {
        bias_rate: omega / a1,
        mass_scale: a2 * a3,
        impulse_scale: a3,
    }
}

/// One solve of every contact (`b2SolveContact`): the soft push-out and the speculative allowance when `use_bias`, the plain velocity
/// constraint (the relax pass) when not.
pub(super) fn solve_contacts(
    solver: &mut [SolverBody],
    constraints: &mut [ContactConstraint],
    soft: Soft,
    soft_static: Soft,
    inv_h: f32,
    push_speed: f32,
    use_bias: bool,
) {
    for constraint in constraints.iter_mut() {
        if constraint.normal_mass == 0.0 {
            continue;
        }
        let (body_a, body_b) = two_mut(
            solver,
            constraint.body_a as usize,
            constraint.body_b as usize,
        );
        let (ra, rb) = (constraint.anchor_a, constraint.anchor_b);
        // Where the bodies are now, from the motion since the step began.
        let delta_a = body_a.pos - body_a.pos0;
        let delta_b = body_b.pos - body_b.pos0;
        let drot_a = body_a.rot - body_a.rot0;
        let drot_b = body_b.rot - body_b.rot0;
        let pr_a = if drot_a == 0.0 { ra } else { ra.rotate(drot_a) };
        let pr_b = if drot_b == 0.0 { rb } else { rb.rotate(drot_b) };
        let d = (delta_b - delta_a) + (pr_b - pr_a);
        let s = d.dot(constraint.normal) + constraint.adjusted_separation;
        let (bias, mass_scale, impulse_scale) = if s > 0.0 {
            // Speculative: the bodies may close the gap, no further.
            (s * inv_h, 1.0, 0.0)
        } else if use_bias && !constraint.welded {
            let params = if body_a.inv_mass == 0.0 || body_b.inv_mass == 0.0 {
                soft_static
            } else {
                soft
            };
            (
                (params.bias_rate * s).max(-push_speed),
                params.mass_scale,
                params.impulse_scale,
            )
        } else {
            (0.0, 1.0, 0.0)
        };
        let va = body_a.vel + ra.perp() * body_a.ang_vel;
        let vb = body_b.vel + rb.perp() * body_b.ang_vel;
        let normal_speed = (vb - va).dot(constraint.normal);
        let impulse =
            -constraint.normal_mass * mass_scale * (normal_speed - constraint.velocity_bias + bias)
                - impulse_scale * constraint.normal_impulse;
        let old = constraint.normal_impulse;
        constraint.normal_impulse = (old + impulse).max(0.0);
        let applied = constraint.normal_impulse - old;
        constraint.max_normal_impulse = constraint.max_normal_impulse.max(applied);
        constraint.total_normal_impulse += constraint.normal_impulse;
        apply_pair_impulse(body_a, body_b, ra, rb, constraint.normal, applied);
        // Friction.
        let va = body_a.vel + ra.perp() * body_a.ang_vel;
        let vb = body_b.vel + rb.perp() * body_b.ang_vel;
        let tangent_speed = (vb - va).dot(constraint.tangent);
        let max_friction = constraint.friction * constraint.normal_impulse;
        let old_tangent = constraint.tangent_impulse;
        constraint.tangent_impulse = clamp(
            old_tangent - constraint.tangent_mass * tangent_speed,
            -max_friction,
            max_friction,
        );
        let applied_tangent = constraint.tangent_impulse - old_tangent;
        apply_pair_impulse(body_a, body_b, ra, rb, constraint.tangent, applied_tangent);
    }
}

/// The soft step (`b2SolverStage`s) for the bodies the contacts hold. The contacts tie the bodies into islands (bodies that touch, directly or through
/// others); the islands do not influence each other, so each is solved by itself (on the pool when there are many) with the same result as solving them
/// all in one list: see `solve_island`.
pub(super) fn solve_soft_step(
    scratch: &mut PhysicsScratch,
    config: &PhysicsConfig,
    dt: f32,
    max_angular: f32,
    threads: usize,
    warm: Option<regions::Warm<'_>>,
) {
    let min_island_constraints = scratch.min_island_constraints.max(1);
    let substeps = config.substeps.max(1);
    let h = dt / substeps as f32;
    let inv_h = 1.0 / h;
    let contact_hertz = if config.box2d_solver {
        0.0
    } else {
        config.contact_hertz.min(0.25 * inv_h)
    };
    let params = IslandParams {
        substeps,
        h,
        inv_h,
        soft: make_soft(contact_hertz, config.contact_damping_ratio, h),
        soft_static: make_soft(2.0 * contact_hertz, config.contact_damping_ratio, h),
        push_speed: config.contact_push_speed,
        max_translation_speed: config.max_translation_speed,
        max_angular,
        bounce_threshold: config.bounce_threshold,
        joint_soft: make_soft(2.0 * contact_hertz, JOINT_DAMPING_RATIO, h),
        rigid: config.box2d_solver.then_some(RigidSolver {
            velocity_iterations: config.velocity_iterations.max(1),
            position_iterations: config.position_iterations,
            baumgarte: config.baumgarte,
            max_linear_correction: config.max_linear_correction,
            linear_slop: config.linear_slop,
            restitution_velocity_bias: config.restitution_velocity_bias,
        }),
    };
    let global = &mut scratch.solver;
    let constraints = &mut scratch.constraints;
    // The bodies the contacts hold, once each, and their places. The arrays of the step are kept between ticks (SPEC-037, stage 3): in a big world
    // they are megabytes, and asked of the system every tick they cost a page fault per page. Each is cleared and refilled as a new one would be, so
    // nothing of a past tick is read. `place` is the fine steps' map, all `u32::MAX` between steps (the held bodies' entries are put back at the end).
    let mut place = std::mem::take(&mut scratch.island_place);
    if place.len() < global.len() {
        place.resize(global.len(), u32::MAX);
    }
    let mut buffers = std::mem::take(&mut scratch.soft_step);
    let SoftStepBuffers {
        held,
        parent,
        island_of_root,
        island_of_place,
        island_bodies,
        body_start,
        island_constraints,
        constraint_start,
        new_place,
        local,
        next_body,
        sorted,
        origin,
        next_constraint,
    } = &mut buffers;
    held.clear();
    for constraint in constraints.iter() {
        if constraint.normal_mass == 0.0 {
            continue;
        }
        for body in [constraint.body_a, constraint.body_b] {
            if place[body as usize] == u32::MAX {
                place[body as usize] = held.len() as u32;
                held.push(body);
            }
        }
    }
    // Islands: union-find over the held bodies.
    parent.clear();
    parent.extend(0..held.len() as u32);
    fn find(parent: &mut [u32], mut node: u32) -> u32 {
        while parent[node as usize] != node {
            let up = parent[parent[node as usize] as usize];
            parent[node as usize] = up;
            node = up;
        }
        node
    }
    for constraint in constraints.iter() {
        if constraint.normal_mass == 0.0 {
            continue;
        }
        let a = find(parent, place[constraint.body_a as usize]);
        let b = find(parent, place[constraint.body_b as usize]);
        if a != b {
            parent[a.max(b) as usize] = a.min(b);
        }
    }
    // Island numbers in order of first appearance among the held bodies; bodies and constraints sorted by island (the order inside an island is kept).
    reset(island_of_root, held.len(), u32::MAX);
    reset(island_of_place, held.len(), 0);
    island_bodies.clear();
    for (p, island_slot) in island_of_place.iter_mut().enumerate() {
        let root = find(parent, p as u32) as usize;
        if island_of_root[root] == u32::MAX {
            island_of_root[root] = island_bodies.len() as u32;
            island_bodies.push(0);
        }
        let island = island_of_root[root];
        *island_slot = island;
        island_bodies[island as usize] += 1;
    }
    let island_count = island_bodies.len();
    if warm.is_some() {
        scratch
            .marks
            .extend(island_bodies.iter().map(|&bodies| regions::IslandMark {
                bodies,
                ..regions::IslandMark::default()
            }));
    } else {
        scratch.load.record_islands(island_bodies);
    }
    // (In and out.)
    scratch.work.copies += 2 * held.len() as u64;
    reset(body_start, island_count + 1, 0);
    for i in 0..island_count {
        body_start[i + 1] = body_start[i] + island_bodies[i];
    }
    reset(island_constraints, island_count, 0);
    for constraint in constraints.iter() {
        if constraint.normal_mass == 0.0 {
            continue;
        }
        island_constraints[island_of_place[place[constraint.body_a as usize] as usize] as usize] +=
            1;
    }
    reset(constraint_start, island_count + 1, 0);
    for i in 0..island_count {
        constraint_start[i + 1] = constraint_start[i] + island_constraints[i];
    }
    reset(new_place, held.len(), 0);
    reset(local, held.len(), SolverBody::default());
    next_body.clear();
    next_body.extend_from_slice(body_start);
    for p in 0..held.len() {
        let island = island_of_place[p] as usize;
        new_place[p] = next_body[island];
        local[next_body[island] as usize] = global[held[p] as usize];
        next_body[island] += 1;
    }
    let constraint_total = constraint_start[island_count] as usize;
    reset(sorted, constraint_total, ContactConstraint::default());
    reset(origin, constraint_total, 0);
    next_constraint.clear();
    next_constraint.extend_from_slice(constraint_start);
    for (index, constraint) in constraints.iter().enumerate() {
        if constraint.normal_mass == 0.0 {
            continue;
        }
        let p = place[constraint.body_a as usize] as usize;
        let island = island_of_place[p] as usize;
        let at = next_constraint[island] as usize;
        next_constraint[island] += 1;
        let base = body_start[island];
        let mut copy = *constraint;
        copy.body_a = new_place[p] - base;
        copy.body_b = new_place[place[constraint.body_b as usize] as usize] - base;
        sorted[at] = copy;
        origin[at] = index as u32;
    }
    {
        let carried = warm.map_or(&scratch.carried[..], |warm| warm.contacts);
        let mut pieces: Vec<(&mut [SolverBody], &mut [ContactConstraint])> =
            Vec::with_capacity(island_count);
        let (mut bodies_rest, mut cons_rest) = (&mut local[..], &mut sorted[..]);
        for island in 0..island_count {
            let (bodies, rest_b) = bodies_rest.split_at_mut(island_bodies[island] as usize);
            let (cons, rest_c) = cons_rest.split_at_mut(island_constraints[island] as usize);
            bodies_rest = rest_b;
            cons_rest = rest_c;
            pieces.push((bodies, cons));
        }
        if threads > 1
            && constraint_total >= min_island_constraints
            && island_count >= 2 * ISLANDS_PER_CHUNK
        {
            use rayon::prelude::*;
            scratch.work.hand_offs += 1;
            // The heaviest islands first (a big island that a worker picked up last was the step's tail). Each island writes only its own
            // bodies and constraints, so the order they run in changes nothing.
            pieces.sort_by_key(|(bodies, cons)| std::cmp::Reverse(bodies.len() + cons.len()));
            pieces
                .into_par_iter()
                .with_min_len(ISLANDS_PER_CHUNK)
                .for_each(|(bodies, cons)| {
                    solve_island(bodies, cons, carried, &mut [], &params, &mut Vec::new())
                });
        } else {
            for (bodies, cons) in pieces {
                solve_island(bodies, cons, carried, &mut [], &params, &mut Vec::new());
            }
        }
    }
    for p in 0..held.len() {
        global[held[p] as usize] = local[new_place[p] as usize];
    }
    for (at, solved) in sorted.iter().enumerate() {
        let target = &mut constraints[origin[at] as usize];
        let (body_a, body_b) = (target.body_a, target.body_b);
        *target = *solved;
        target.body_a = body_a;
        target.body_b = body_b;
    }
    for &body in held.iter() {
        place[body as usize] = u32::MAX;
    }
    scratch.island_place = place;
    scratch.soft_step = buffers;
}

/// Empties `buffer` and fills it with `len` copies of `value`: what `vec![value; len]` gives, in the buffer's own memory.
fn reset<T: Clone>(buffer: &mut Vec<T>, len: usize, value: T) {
    buffer.clear();
    buffer.resize(len, value);
}

/// The arrays [`solve_soft_step`] builds every step, kept between steps (SPEC-037, stage 3). What they hold between steps is never read: each is
/// cleared and refilled before use. A clone is empty, so cloning a world does not copy them.
#[derive(Default)]
pub(super) struct SoftStepBuffers {
    held: Vec<u32>,
    parent: Vec<u32>,
    island_of_root: Vec<u32>,
    island_of_place: Vec<u32>,
    island_bodies: Vec<u32>,
    body_start: Vec<u32>,
    island_constraints: Vec<u32>,
    constraint_start: Vec<u32>,
    new_place: Vec<u32>,
    local: Vec<SolverBody>,
    next_body: Vec<u32>,
    sorted: Vec<ContactConstraint>,
    origin: Vec<u32>,
    next_constraint: Vec<u32>,
}

impl Clone for SoftStepBuffers {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for SoftStepBuffers {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SoftStepBuffers")
    }
}

/// What an island's substeps need.
#[derive(Clone, Copy)]
pub(super) struct IslandParams {
    pub(super) substeps: u32,
    pub(super) h: f32,
    pub(super) inv_h: f32,
    pub(super) soft: Soft,
    pub(super) soft_static: Soft,
    pub(super) push_speed: f32,
    pub(super) max_translation_speed: f32,
    pub(super) max_angular: f32,
    pub(super) bounce_threshold: f32,
    pub(super) joint_soft: Soft,
    /// The velocity-iteration + Baumgarte position solver of Box2D 2.4 (the game at one physics step per tick) instead of the soft step: no push-out velocity, the
    /// positions integrated with the solved velocities, then the overlap removed by position iterations.
    pub(super) rigid: Option<RigidSolver>,
}

/// See [`IslandParams::rigid`].
#[derive(Clone, Copy)]
pub(super) struct RigidSolver {
    pub(super) velocity_iterations: u32,
    pub(super) position_iterations: u32,
    pub(super) baumgarte: f32,
    pub(super) max_linear_correction: f32,
    pub(super) linear_slop: f32,
    pub(super) restitution_velocity_bias: bool,
}

/// The soft step of one island: the warm start from the impulses the same contacts ended the last step with; then for each substep the velocities
/// are integrated (force, damping, speed limits), the carried impulses applied, the contacts solved with their soft push-out, the positions integrated, and the
/// contacts relaxed; after the substeps the restitution is applied.
pub(super) fn solve_island(
    solver: &mut [SolverBody],
    constraints: &mut [ContactConstraint],
    carried: &[CarriedImpulse],
    welds: &mut [WeldState],
    params: &IslandParams,
    weld_vel_cache: &mut Vec<WeldVelCache>,
) {
    let IslandParams {
        substeps,
        h,
        inv_h,
        soft,
        soft_static,
        push_speed,
        max_translation_speed,
        max_angular,
        bounce_threshold,
        joint_soft,
        rigid,
    } = *params;
    if !carried.is_empty() {
        for constraint in constraints.iter_mut() {
            if let Ok(at) = carried.binary_search_by(|entry| entry.key.cmp(&constraint.key)) {
                let entry = carried[at];
                constraint.normal_impulse = entry.normal;
                constraint.tangent_impulse = if constraint.flipped {
                    -entry.tangent
                } else {
                    entry.tangent
                };
            }
        }
    }
    if let Some(rigid) = rigid {
        // The bodies one holder holds (and the holder) are tied to each other by welds, and none of their contacts pushes (`constraint.welded`: the soft step leaves out their
        // push-out bias and the position solve below skips them). A weld anchors what is held at the holder's origin, so the pair overlaps by construction, and the weld is
        // rigid: their contacts have nothing to push apart. Left in the velocity solve they fought the weld, and the impulses they carried from tick to tick wound up by a
        // hundred or more a tick: a holder that turned (its spin on the clamp) in a pile of bodies threw the light ones near it at the speed limit, and what they hit died (the
        // glitch save of 2026-11-20; a reload cleared it, as the carried impulses are not saved). They are out of the solve altogether, with the impulses they carried. Which
        // pairs are tied is decided where the contacts are made (a weld joins them, or one holder holds both): the first version looked only at a body's first holder, and a
        // bibite that held a bibite while another held it, or a body in two mouths, kept its contacts (the glitch save of 2026-11-22).
        for constraint in constraints
            .iter_mut()
            .filter(|constraint| constraint.welded)
        {
            constraint.normal_mass = 0.0;
            constraint.normal_impulse = 0.0;
            constraint.tangent_impulse = 0.0;
        }
        // Box2D 2.4's step: integrate the velocities, warm start, the velocity iterations, integrate the positions with the solved velocities, the position iterations.
        for body in solver.iter_mut() {
            if body.is_static || body.inv_mass == 0.0 {
                continue;
            }
            body.vel = (body.vel
                + turned_by(body.force, body.rot - body.rot_tick) * (h * body.inv_mass))
                * (1.0 / (1.0 + h * body.linear_damping));
            body.ang_vel = (body.ang_vel + body.torque * (h * body.inv_inertia))
                * (1.0 / (1.0 + h * body.angular_damping));
            body.vel = body.vel.clamp_length(max_translation_speed);
            body.ang_vel = clamp(body.ang_vel, -max_angular, max_angular);
        }
        // Precompute weld arms and 3x3 inverse mass cofactors once: `body.rot` does not change during warm start or velocity iterations.
        weld_vel_cache.clear();
        if !welds.is_empty() {
            weld_vel_cache.reserve(welds.len());
            for weld in welds.iter() {
                if weld.broken {
                    weld_vel_cache.push(WeldVelCache {
                        ra: Vec2::ZERO,
                        rb: Vec2::ZERO,
                        inv_k: [0.0; 6],
                        valid: false,
                    });
                    continue;
                }
                let (ra, rb) = weld_arms(solver, weld);
                let (a, b) = (&solver[weld.holder as usize], &solver[weld.held as usize]);
                let (inv_k, valid) = match weld_inv_mass_matrix(
                    a.inv_mass,
                    b.inv_mass,
                    a.inv_inertia,
                    b.inv_inertia,
                    ra,
                    rb,
                ) {
                    Some(inv_k) => (inv_k, true),
                    None => ([0.0; 6], false),
                };
                weld_vel_cache.push(WeldVelCache {
                    ra,
                    rb,
                    inv_k,
                    valid,
                });
            }
            for (weld, cache) in welds.iter().zip(weld_vel_cache.iter()) {
                if !weld.broken {
                    warm_start_weld_cached(solver, weld, cache.ra, cache.rb);
                }
            }
        }
        // `b2ContactSolver::InitializeVelocityConstraints`: the bounce is fixed from the velocities after the forces, before the warm start.
        if rigid.restitution_velocity_bias {
            for constraint in constraints.iter_mut() {
                constraint.velocity_bias = 0.0;
                if constraint.restitution == 0.0 || constraint.normal_mass == 0.0 {
                    continue;
                }
                let (body_a, body_b) = two_mut(
                    solver,
                    constraint.body_a as usize,
                    constraint.body_b as usize,
                );
                let va = body_a.vel + constraint.anchor_a.perp() * body_a.ang_vel;
                let vb = body_b.vel + constraint.anchor_b.perp() * body_b.ang_vel;
                let closing = (vb - va).dot(constraint.normal);
                if closing < -bounce_threshold {
                    constraint.velocity_bias = -constraint.restitution * closing;
                }
            }
        }
        for constraint in constraints.iter() {
            let (body_a, body_b) = two_mut(
                solver,
                constraint.body_a as usize,
                constraint.body_b as usize,
            );
            apply_pair_impulse(
                body_a,
                body_b,
                constraint.anchor_a,
                constraint.anchor_b,
                constraint.normal,
                constraint.normal_impulse,
            );
            apply_pair_impulse(
                body_a,
                body_b,
                constraint.anchor_a,
                constraint.anchor_b,
                constraint.tangent,
                constraint.tangent_impulse,
            );
        }
        // `b2Island::Solve`: every velocity iteration solves the joints and then the contacts.
        for _ in 0..rigid.velocity_iterations {
            for (weld, cache) in welds.iter_mut().zip(weld_vel_cache.iter()) {
                if !weld.broken {
                    solve_weld_cached(solver, weld, cache, joint_soft, true);
                }
            }
            solve_contacts(
                solver,
                constraints,
                soft,
                soft_static,
                inv_h,
                push_speed,
                false,
            );
        }
        // (The iterations added the accumulated impulse each time: the step's impulse is the accumulated one.)
        for constraint in constraints.iter_mut() {
            constraint.total_normal_impulse = constraint.normal_impulse;
        }
        if !rigid.restitution_velocity_bias {
            apply_restitution(solver, constraints, bounce_threshold);
        }
        for body in solver.iter_mut() {
            if body.is_static || body.inv_mass == 0.0 {
                continue;
            }
            body.vel = body.vel.clamp_length(max_translation_speed);
            body.ang_vel = clamp(body.ang_vel, -max_angular, max_angular);
            body.pos += body.vel * h;
            body.rot += body.ang_vel * h;
        }
        for weld in welds.iter_mut().filter(|weld| !weld.broken) {
            solve_weld(solver, weld, joint_soft, false);
        }
        if !welds.is_empty() {
            // The limits hold for what the relax pass left too: it works on velocities after they were clamped, and a body that a weld pulls at a long lever must still not leave
            // the step faster than the physics lets anything move.
            for body in solver.iter_mut() {
                if body.is_static || body.inv_mass == 0.0 {
                    continue;
                }
                body.vel = body.vel.clamp_length(max_translation_speed);
                body.ang_vel = clamp(body.ang_vel, -max_angular, max_angular);
            }
        }
        for _ in 0..rigid.position_iterations {
            // (`b2WeldJoint::SolvePositionConstraints`, rigid: the whole error is taken out.)
            for weld in welds.iter().filter(|weld| !weld.broken) {
                solve_weld_position(solver, weld);
            }
            for constraint in constraints.iter() {
                if constraint.normal_mass == 0.0 || constraint.welded {
                    continue;
                }
                let (body_a, body_b) = two_mut(
                    solver,
                    constraint.body_a as usize,
                    constraint.body_b as usize,
                );
                let (ra, rb) = (constraint.anchor_a, constraint.anchor_b);
                let delta_a = body_a.pos - body_a.pos0;
                let delta_b = body_b.pos - body_b.pos0;
                let drot_a = body_a.rot - body_a.rot0;
                let drot_b = body_b.rot - body_b.rot0;
                let pr_a = if drot_a == 0.0 { ra } else { ra.rotate(drot_a) };
                let pr_b = if drot_b == 0.0 { rb } else { rb.rotate(drot_b) };
                let s = ((delta_b - delta_a) + (pr_b - pr_a)).dot(constraint.normal)
                    + constraint.adjusted_separation;
                let c = (rigid.baumgarte * (s + rigid.linear_slop))
                    .clamp(-rigid.max_linear_correction, 0.0);
                if c == 0.0 {
                    continue;
                }
                let (rn_a, rn_b) = (pr_a.cross(constraint.normal), pr_b.cross(constraint.normal));
                let k = body_a.inv_mass
                    + body_b.inv_mass
                    + body_a.inv_inertia * rn_a * rn_a
                    + body_b.inv_inertia * rn_b * rn_b;
                if k <= 0.0 {
                    continue;
                }
                let impulse = -c / k;
                body_a.pos -= constraint.normal * (impulse * body_a.inv_mass);
                body_a.rot -= body_a.inv_inertia * rn_a * impulse;
                body_b.pos += constraint.normal * (impulse * body_b.inv_mass);
                body_b.rot += body_b.inv_inertia * rn_b * impulse;
            }
        }
    } else {
        for _ in 0..substeps {
            for body in solver.iter_mut() {
                if body.is_static || body.inv_mass == 0.0 {
                    continue;
                }
                body.vel = (body.vel
                    + turned_by(body.force, body.rot - body.rot_tick) * (h * body.inv_mass))
                    * (1.0 / (1.0 + h * body.linear_damping));
                body.ang_vel = (body.ang_vel + body.torque * (h * body.inv_inertia))
                    * (1.0 / (1.0 + h * body.angular_damping));
                body.vel = body.vel.clamp_length(max_translation_speed);
                body.ang_vel = clamp(body.ang_vel, -max_angular, max_angular);
            }
            // Warm start.
            for weld in welds.iter().filter(|weld| !weld.broken) {
                warm_start_weld(solver, weld);
            }
            for constraint in constraints.iter() {
                let (body_a, body_b) = two_mut(
                    solver,
                    constraint.body_a as usize,
                    constraint.body_b as usize,
                );
                apply_pair_impulse(
                    body_a,
                    body_b,
                    constraint.anchor_a,
                    constraint.anchor_b,
                    constraint.normal,
                    constraint.normal_impulse,
                );
                apply_pair_impulse(
                    body_a,
                    body_b,
                    constraint.anchor_a,
                    constraint.anchor_b,
                    constraint.tangent,
                    constraint.tangent_impulse,
                );
            }
            for weld in welds.iter_mut().filter(|weld| !weld.broken) {
                solve_weld(solver, weld, joint_soft, true);
            }
            solve_contacts(
                solver,
                constraints,
                soft,
                soft_static,
                inv_h,
                push_speed,
                true,
            );
            for body in solver.iter_mut() {
                if body.is_static || body.inv_mass == 0.0 {
                    continue;
                }
                body.pos += body.vel * h;
                body.rot += body.ang_vel * h;
            }
            for weld in welds.iter_mut().filter(|weld| !weld.broken) {
                solve_weld(solver, weld, joint_soft, false);
            }
            solve_contacts(
                solver,
                constraints,
                soft,
                soft_static,
                inv_h,
                push_speed,
                false,
            );
            // The limits hold for what the solver left.
            for body in solver.iter_mut() {
                if body.is_static || body.inv_mass == 0.0 {
                    continue;
                }
                body.vel = body.vel.clamp_length(max_translation_speed);
                body.ang_vel = clamp(body.ang_vel, -max_angular, max_angular);
            }
        }
    }
    if rigid.is_none() {
        apply_restitution(solver, constraints, bounce_threshold);
    }
}

/// `b2ApplyRestitution`: the bounce of the contacts that closed fast enough (after the soft step; in the 2.4 solver before the positions are integrated).
pub(super) fn apply_restitution(
    solver: &mut [SolverBody],
    constraints: &mut [ContactConstraint],
    bounce_threshold: f32,
) {
    for constraint in constraints.iter_mut() {
        if constraint.restitution == 0.0
            || constraint.relative_velocity > -bounce_threshold
            || constraint.max_normal_impulse == 0.0
        {
            continue;
        }
        let (body_a, body_b) = two_mut(
            solver,
            constraint.body_a as usize,
            constraint.body_b as usize,
        );
        let (ra, rb) = (constraint.anchor_a, constraint.anchor_b);
        let va = body_a.vel + ra.perp() * body_a.ang_vel;
        let vb = body_b.vel + rb.perp() * body_b.ang_vel;
        let normal_speed = (vb - va).dot(constraint.normal);
        let impulse = -constraint.normal_mass
            * (normal_speed + constraint.restitution * constraint.relative_velocity);
        let old = constraint.normal_impulse;
        constraint.normal_impulse = (old + impulse).max(0.0);
        let applied = constraint.normal_impulse - old;
        constraint.max_normal_impulse = constraint.max_normal_impulse.max(applied);
        constraint.total_normal_impulse += applied;
        apply_pair_impulse(body_a, body_b, ra, rb, constraint.normal, applied);
    }
}

/// `b2_defaultJointDampingRatio`.
/// A weld's softness is Box2D's own for joints (`jointHertz` 60, `jointDampingRatio` 2), not the contacts' stiffness: at 1500 Hz a light body welded to a heavy one at a
/// long lever (a bibite holding a 1900-unit pellet) oscillated with growing amplitude.
pub(super) const JOINT_HERTZ: f32 = 60.0;
pub(super) const JOINT_DAMPING_RATIO: f32 = 2.0;

/// The distance (units) between a weld's two anchors above which the weld is let go of instead of solved (see `run_island`).
pub(super) const WELD_MAX_ERROR: f32 = 200.0;

/// The arms of a weld from each body's centre of mass to the anchor, in the world.
///
/// The anchor is the HOLDER's origin, as in the game (`FixedJoint2D` added to the holder: its anchor is the holder's own origin, and the connected anchor is set to the same
/// place in the held body's frame). With the anchor at the held body's origin (the first version) a light holder welded to a heavy body had the distance between them for a
/// lever: a bibite holding a giant pellet (a plant of 400,000 u^2 is 360 units across its radius) was tied to the giant's centre by a rod of 360 units, so a sliver of angle
/// error was tens of units of position error at the anchor, and the rigid solver answered with tens of units of position correction and hundreds of rad/s of spin (the
/// maze save of 2026-11-15: a bibite that grabbed a meat pellet pressed against the giant it already held left at 434 u/s, spinning at 414 rad/s).
///
/// `weld.anchor` and `weld.angle` stay what they were (the held body's origin in the holder's frame, and the relative rotation, at the moment of the grab): the holder's origin
/// in the held body's frame is `(-anchor).rotate(-angle)`.
#[inline]
pub(super) fn weld_arms(solver: &[SolverBody], weld: &WeldState) -> (Vec2, Vec2) {
    let (holder, held) = (&solver[weld.holder as usize], &solver[weld.held as usize]);
    (
        (-holder.com).rotate(holder.rot),
        (weld.holder_origin_in_held - held.com).rotate(held.rot),
    )
}

/// Applies the impulses a weld carried (`b2WeldJoint` warm start) using precomputed world arms.
#[inline]
pub(super) fn warm_start_weld_cached(
    solver: &mut [SolverBody],
    weld: &WeldState,
    ra: Vec2,
    rb: Vec2,
) {
    let (a, b) = two_mut(solver, weld.holder as usize, weld.held as usize);
    a.vel -= weld.linear * a.inv_mass;
    a.ang_vel -= a.inv_inertia * (ra.cross(weld.linear) + weld.angular);
    b.vel += weld.linear * b.inv_mass;
    b.ang_vel += b.inv_inertia * (rb.cross(weld.linear) + weld.angular);
}

/// Applies the impulses a weld carried (`b2WeldJoint` warm start).
pub(super) fn warm_start_weld(solver: &mut [SolverBody], weld: &WeldState) {
    let (ra, rb) = weld_arms(solver, weld);
    warm_start_weld_cached(solver, weld, ra, rb);
}

/// Symmetric inverse of the 3×3 weld effective-mass matrix `K`, computed in `f64` to avoid `f32`
/// determinant cancellation when a tiny body is welded at a long lever, returned in `f32`.
#[inline]
fn weld_inv_mass_matrix(
    ma: f32,
    mb: f32,
    ia: f32,
    ib: f32,
    ra: Vec2,
    rb: Vec2,
) -> Option<[f32; 6]> {
    let (ma, mb, ia, ib) = (f64::from(ma), f64::from(mb), f64::from(ia), f64::from(ib));
    let (rax, ray) = (f64::from(ra.x), f64::from(ra.y));
    let (rbx, rby) = (f64::from(rb.x), f64::from(rb.y));
    let k11 = ma + mb + ray * ray * ia + rby * rby * ib;
    let k12 = -ray * rax * ia - rby * rbx * ib;
    let k13 = -ray * ia - rby * ib;
    let k22 = ma + mb + rax * rax * ia + rbx * rbx * ib;
    let k23 = rax * ia + rbx * ib;
    let k33 = ia + ib;
    let c11 = k22 * k33 - k23 * k23;
    let c12 = k13 * k23 - k12 * k33;
    let c13 = k12 * k23 - k13 * k22;
    let det = k11 * c11 + k12 * c12 + k13 * c13;
    if det.abs() < 1e-24 {
        return None;
    }
    let c22 = k11 * k33 - k13 * k13;
    let c23 = k12 * k13 - k11 * k23;
    let c33 = k11 * k22 - k12 * k12;
    let inv = 1.0 / det;
    Some([
        (c11 * inv) as f32,
        (c12 * inv) as f32,
        (c13 * inv) as f32,
        (c22 * inv) as f32,
        (c23 * inv) as f32,
        (c33 * inv) as f32,
    ])
}

/// One solve of a weld using precomputed arms and 3×3 inverse mass matrix (bit-exact with `solve_weld`).
#[inline]
pub(super) fn solve_weld_cached(
    solver: &mut [SolverBody],
    weld: &mut WeldState,
    cache: &WeldVelCache,
    soft: Soft,
    use_bias: bool,
) {
    if !cache.valid {
        return;
    }
    let (ra, rb) = (cache.ra, cache.rb);
    let (a, b) = two_mut(solver, weld.holder as usize, weld.held as usize);
    let (bias_rate, mass_scale, impulse_scale) = if use_bias {
        (soft.bias_rate, soft.mass_scale, soft.impulse_scale)
    } else {
        (0.0, 1.0, 0.0)
    };
    let (ma, mb, ia, ib) = (a.inv_mass, b.inv_mass, a.inv_inertia, b.inv_inertia);
    let cdot = (b.vel + rb.perp() * b.ang_vel) - (a.vel + ra.perp() * a.ang_vel);
    let cdot_angle = b.ang_vel - a.ang_vel;
    let rhs = if bias_rate == 0.0 {
        [cdot.x, cdot.y, cdot_angle]
    } else {
        let c = (b.pos + rb) - (a.pos + ra);
        let c_angle = (b.rot - a.rot) - weld.angle;
        [
            cdot.x + bias_rate * c.x,
            cdot.y + bias_rate * c.y,
            cdot_angle + bias_rate * c_angle,
        ]
    };
    let [m11, m12, m13, m22, m23, m33] = cache.inv_k;
    let x = [
        m11 * rhs[0] + m12 * rhs[1] + m13 * rhs[2],
        m12 * rhs[0] + m22 * rhs[1] + m23 * rhs[2],
        m13 * rhs[0] + m23 * rhs[1] + m33 * rhs[2],
    ];
    let impulse = Vec2::new(-mass_scale * x[0], -mass_scale * x[1]) - weld.linear * impulse_scale;
    let impulse_angle = -mass_scale * x[2] - impulse_scale * weld.angular;
    weld.linear += impulse;
    weld.angular += impulse_angle;
    a.vel -= impulse * ma;
    a.ang_vel -= ia * (ra.cross(impulse) + impulse_angle);
    b.vel += impulse * mb;
    b.ang_vel += ib * (rb.cross(impulse) + impulse_angle);
}

/// One solve of a weld (`b2SolveWeldJoint` with its soft constraint): the angle first, then the two anchors' coincidence. Without `use_bias` it is the plain
/// velocity constraint (the relax pass).
pub(super) fn solve_weld(
    solver: &mut [SolverBody],
    weld: &mut WeldState,
    soft: Soft,
    use_bias: bool,
) {
    let (ra, rb) = weld_arms(solver, weld);
    let (a, b) = two_mut(solver, weld.holder as usize, weld.held as usize);
    let (bias_rate, mass_scale, impulse_scale) = if use_bias {
        (soft.bias_rate, soft.mass_scale, soft.impulse_scale)
    } else {
        (0.0, 1.0, 0.0)
    };
    // The angle and the two anchors' coincidence are one constraint of three rows, solved together (`b2WeldJoint`'s 3 x 3 block): a light body held at a long lever by a
    // heavy one couples the rows strongly, and solving them one after the other did not converge (the light body rang, and with a stiff joint it blew up).
    let (ma, mb, ia, ib) = (a.inv_mass, b.inv_mass, a.inv_inertia, b.inv_inertia);
    let Some([m11, m12, m13, m22, m23, m33]) = weld_inv_mass_matrix(ma, mb, ia, ib, ra, rb) else {
        return;
    };
    let c = (b.pos + rb) - (a.pos + ra);
    let c_angle = (b.rot - a.rot) - weld.angle;
    let cdot = (b.vel + rb.perp() * b.ang_vel) - (a.vel + ra.perp() * a.ang_vel);
    let cdot_angle = b.ang_vel - a.ang_vel;
    let rhs = [
        cdot.x + bias_rate * c.x,
        cdot.y + bias_rate * c.y,
        cdot_angle + bias_rate * c_angle,
    ];
    let x = [
        m11 * rhs[0] + m12 * rhs[1] + m13 * rhs[2],
        m12 * rhs[0] + m22 * rhs[1] + m23 * rhs[2],
        m13 * rhs[0] + m23 * rhs[1] + m33 * rhs[2],
    ];
    let impulse = Vec2::new(-mass_scale * x[0], -mass_scale * x[1]) - weld.linear * impulse_scale;
    let impulse_angle = -mass_scale * x[2] - impulse_scale * weld.angular;
    weld.linear += impulse;
    weld.angular += impulse_angle;
    a.vel -= impulse * ma;
    a.ang_vel -= ia * (ra.cross(impulse) + impulse_angle);
    b.vel += impulse * mb;
    b.ang_vel += ib * (rb.cross(impulse) + impulse_angle);
}

/// The position half of a rigid weld (`b2WeldJoint::SolvePositionConstraints`): the anchors' and the angle's error is removed with the 3 x 3 block of the velocity
/// solve, moving the bodies' positions and rotations.
pub(super) fn solve_weld_position(solver: &mut [SolverBody], weld: &WeldState) {
    let (ra, rb) = weld_arms(solver, weld);
    let (a, b) = two_mut(solver, weld.holder as usize, weld.held as usize);
    let (ma, mb, ia, ib) = (a.inv_mass, b.inv_mass, a.inv_inertia, b.inv_inertia);
    let Some([m11, m12, m13, m22, m23, m33]) = weld_inv_mass_matrix(ma, mb, ia, ib, ra, rb) else {
        return;
    };
    let c = (b.pos + rb) - (a.pos + ra);
    let c_angle = (b.rot - a.rot) - weld.angle;
    let x = [
        m11 * c.x + m12 * c.y + m13 * c_angle,
        m12 * c.x + m22 * c.y + m23 * c_angle,
        m13 * c.x + m23 * c.y + m33 * c_angle,
    ];
    let impulse = Vec2::new(-x[0], -x[1]);
    let impulse_angle = -x[2];
    a.pos -= impulse * ma;
    a.rot -= ia * (ra.cross(impulse) + impulse_angle);
    b.pos += impulse * mb;
    b.rot += ib * (rb.cross(impulse) + impulse_angle);
}

/// Applies an impulse to a body pair at contact offsets.
pub(super) fn apply_pair_impulse(
    body_a: &mut SolverBody,
    body_b: &mut SolverBody,
    ra: Vec2,
    rb: Vec2,
    direction: Vec2,
    impulse: f32,
) {
    if impulse == 0.0 {
        return;
    }
    body_a.vel -= direction * (impulse * body_a.inv_mass);
    body_a.ang_vel -= body_a.inv_inertia * ra.cross(direction) * impulse;
    body_b.vel += direction * (impulse * body_b.inv_mass);
    body_b.ang_vel += body_b.inv_inertia * rb.cross(direction) * impulse;
}
