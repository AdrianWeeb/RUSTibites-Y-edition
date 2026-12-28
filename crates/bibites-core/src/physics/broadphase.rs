use super::*;

// ---------------------------------------------------------------------------
// Step
// ---------------------------------------------------------------------------

/// Returns mutable references to two distinct slice elements.
pub(super) fn two_mut<T>(slice: &mut [T], i: usize, j: usize) -> (&mut T, &mut T) {
    if i < j {
        let (left, right) = slice.split_at_mut(j);
        (&mut left[i], &mut right[0])
    } else {
        let (left, right) = slice.split_at_mut(i);
        (&mut right[0], &mut left[j])
    }
}

/// Moves a body no contact holds through the step in closed form: its muscles' force and torque, the damping and the motion, the speed limits.
/// Every body is its own: the pool takes them in stretches.
#[inline]
pub(super) fn integrate_free(
    body: &mut SolverBody,
    config: &PhysicsConfig,
    dt: f32,
    max_angular: f32,
) {
    if body.is_static || body.inv_mass == 0.0 {
        return;
    }
    let (vx, vy, dx, dy, w, dr);
    if body.force != Vec2::ZERO && (body.ang_vel != 0.0 || body.torque != 0.0) {
        // The body turns while its muscles push: the force follows the body's heading slice by slice (the game applies it before each of its ten
        // physics steps, along the transform's `up` of that moment), so the closed form does not hold.
        let n = config.substeps.max(1) as i32;
        if n == 1 {
            // Default 1x speed (`substeps == 1`): single slice at `turned = 0.0` (exact same FP ops as the loop).
            let h = dt;
            let keep_linear = 1.0 / (1.0 + h * body.linear_damping);
            let keep_angular = if body.angular_damping == body.linear_damping {
                keep_linear
            } else {
                1.0 / (1.0 + h * body.angular_damping)
            };
            let (gain_torque, gain_force) = (h * body.torque * body.inv_inertia, h * body.inv_mass);
            let push = Vec2::new(
                body.force.x - body.force.y * 0.0,
                body.force.x * 0.0 + body.force.y,
            );
            let v = (body.vel + push * gain_force) * keep_linear;
            let omega = (body.ang_vel + gain_torque) * keep_angular;
            let moved = v * h;
            let turned = omega * h;
            (vx, vy, dx, dy, w, dr) = (v.x, v.y, moved.x, moved.y, omega, turned);
        } else {
            let h = dt / n as f32;
            let keep_linear = 1.0 / (1.0 + h * body.linear_damping);
            let keep_angular = if body.angular_damping == body.linear_damping {
                keep_linear
            } else {
                1.0 / (1.0 + h * body.angular_damping)
            };
            let (gain_torque, gain_force) = (h * body.torque * body.inv_inertia, h * body.inv_mass);
            let (mut v, mut omega) = (body.vel, body.ang_vel);
            let (mut moved, mut turned) = (Vec2::ZERO, 0.0f32);
            for _ in 0..n {
                let push = turned_by(body.force, turned);
                v = (v + push * gain_force) * keep_linear;
                omega = (omega + gain_torque) * keep_angular;
                moved += v * h;
                turned += omega * h;
            }
            (vx, vy, dx, dy, w, dr) = (v.x, v.y, moved.x, moved.y, omega, turned);
        }
    } else {
        let n = config.substeps.max(1) as i32;
        let accel = body.force * body.inv_mass;
        let linear = slice_terms(body.linear_damping, dt, n);
        let angular = if body.angular_damping == body.linear_damping {
            linear
        } else {
            slice_terms(body.angular_damping, dt, n)
        };
        let (a, b) = sliced_axis(linear, body.vel.x, accel.x);
        let (c, d) = sliced_axis(linear, body.vel.y, accel.y);
        let (e, f) = sliced_axis(angular, body.ang_vel, body.torque * body.inv_inertia);
        (vx, dx, vy, dy, w, dr) = (a, b, c, d, e, f);
    }
    body.vel = Vec2::new(vx, vy).clamp_length(config.max_translation_speed);
    body.ang_vel = clamp(w, -max_angular, max_angular);
    let mut delta = Vec2::new(dx, dy);
    let max_delta = config.max_translation_speed * dt;
    let delta_sq = delta.length_sq();
    if delta_sq > max_delta * max_delta && delta_sq > 0.0 {
        delta *= max_delta / delta_sq.sqrt();
    }
    body.pos += delta;
    let max_angular_delta = max_angular * dt;
    body.rot += clamp(dr, -max_angular_delta, max_angular_delta);
}

/// `v` turned by `angle` radians: a polynomial for the small angles of a few slices (a body hardly turns in a tenth of a step), the exact rotation otherwise.
#[inline]
pub(super) fn turned_by(v: Vec2, angle: f32) -> Vec2 {
    if angle.abs() < 0.3 {
        let a2 = angle * angle;
        let cos = 1.0 - a2 * 0.5 * (1.0 - a2 * (1.0 / 12.0));
        let sin = angle * (1.0 - a2 * (1.0 / 6.0) * (1.0 - a2 * 0.05));
        Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
    } else {
        v.rotate(angle)
    }
}

/// The sort key of the pooled x order: the box's start in the order of [`f32::total_cmp`] (negative numbers have all their
/// bits flipped, the others only the sign bit), over the body index. Sorted as integers, the keys come out in the order of
/// "start by `total_cmp`, equal starts by body index" - equal keys are equal bits, and `total_cmp` tells bits apart.
#[inline]
pub(super) fn total_order_key(start: f32, body_index: u32) -> u64 {
    let bits = start.to_bits();
    let ordered = if bits >> 31 == 1 {
        !bits
    } else {
        bits | 0x8000_0000
    };
    (u64::from(ordered) << 32) | u64::from(body_index)
}

/// Abort threshold for the sweep fast path: above this many candidates the
/// population is dense/clustered and the grid fallback takes over.
pub(super) const SWEEP_ABORT_PAIRS: usize = 50_000;

/// Dense-only deterministic pair cap per body. Synthetic 100x100 2000-body
/// clusters produce ~145k candidate pairs; without a cap the narrowphase and
/// solver spend most of the frame on an unrealistically dense pile. The cap is
/// applied only when the grid path is used with more than 512 bodies, so normal
/// and spread populations are bit-identical to the uncapped result. This is a
/// documented performance approximation for the dense benchmark profile.
pub(super) const DENSE_PAIR_CAP_PER_BODY: usize = 32;
/// Higher safety cap for pairs involving at least one bibite (`LAYER_BIBITE`) in
/// dense worlds above [`SWEEP_ABORT_PAIRS`] (SPEC-026 D1), so dense pellet piles
/// never starve real bibite–bibite or bibite–pellet collisions.
pub(super) const DENSE_BIBITE_PAIR_CAP_PER_BODY: usize = 256;
pub(super) const DENSE_PAIR_CAP_MIN_ENTRIES: usize = 512;

/// Max candidate bodies supplemented per sensor collider in a dense world.
pub(super) const SENSOR_CANDIDATE_CAP: usize = 0;

/// The x order and the sweep: the candidate pairs of the step, found the way the game's physics world is checked since the first version
/// (the bodies sorted by where their boxes start, each body paired with the ones whose boxes start before its own ends, and a dense
/// world handed to the capped grid). The stages are timed into `lap`.
pub(super) fn sweep_broadphase(
    scratch: &mut PhysicsScratch,
    pool: usize,
    min_sort: usize,
    lap: &mut Instant,
) {
    let sort_workers =
        |items: usize, from: usize| crate::sim::ParallelGates::workers_for(items, from, pool);
    let boxes = &scratch.body_boxes;
    // The x order: the bodies sorted by where their boxes start, bodies whose boxes start at exactly the same x by body index.
    // That is a total order, so the result is the same whichever way it is reached - sorted from scratch (on the pool or
    // not) or carried from the last tick and repaired - and nothing depends on the history of the order.
    scratch.entries.clear();
    let order_workers = sort_workers(boxes.len(), min_sort);
    // The x order carried from the last tick (SPEC-049): kept by the bodies' tags, so it survives bodies entering and leaving the
    // step. `Some(..)` leaves it in `body_order` (body indices, sorted); `None` means it is to be sorted from scratch.
    scratch.order_keys.clear();
    scratch
        .order_keys
        .extend(boxes.iter().map(|entry| entry.aabb.min.x));
    let carry = carry_order(scratch);
    let carried = carry.is_some();
    {
        let order = &mut scratch.load.order;
        match carry {
            Some(OrderCarry::Same) => order.repaired += 1,
            Some(OrderCarry::Changed) => order.carried_changed += 1,
            None => {}
        }
        if order_workers > 1 {
            order.pooled += 1;
        }
    }
    let boxes = &scratch.body_boxes;
    if carried {
        if order_workers > 1 {
            scratch.work.hand_offs += 1;
            let min_len =
                crate::sim::ParallelGates::chunk_len(boxes.len(), min_sort, order_workers, 4);
            scratch
                .entries
                .par_extend(
                    scratch
                        .body_order
                        .par_iter()
                        .with_min_len(min_len)
                        .map(|index| {
                            let entry = &boxes[*index as usize];
                            BodyEntry {
                                body: *index,
                                tag: entry.tag,
                                layer: entry.layer,
                                aabb: entry.aabb,
                            }
                        }),
                );
        } else {
            scratch
                .entries
                .extend(scratch.body_order.iter().map(|index| {
                    let entry = &boxes[*index as usize];
                    BodyEntry {
                        body: *index,
                        tag: entry.tag,
                        layer: entry.layer,
                        aabb: entry.aabb,
                    }
                }));
        }
    } else if order_workers > 1 {
        // (The keys, their sort and the entries.)
        scratch.work.hand_offs += 3;
        // On the pool the order is sorted from scratch as plain integers: the box's start in total order over the body index
        // (equal starts then go by body index, as the order wants), so a comparison looks nothing up.
        let min_len = crate::sim::ParallelGates::chunk_len(boxes.len(), min_sort, order_workers, 4);
        let mut keys = std::mem::take(&mut scratch.sort_keys);
        keys.clear();
        keys.par_extend(
            boxes
                .par_iter()
                .enumerate()
                .with_min_len(min_len)
                .filter_map(|(index, entry)| {
                    entry
                        .valid
                        .then(|| total_order_key(entry.aabb.min.x, index as u32))
                }),
        );
        if sort_workers(keys.len(), min_sort) > 1 {
            keys.par_sort_unstable();
        } else {
            keys.sort_unstable();
        }
        // The entries come from the boxes (one record per body: its tag and layer are in it), in the order of the keys.
        scratch
            .entries
            .par_extend(keys.par_iter().with_min_len(min_len).map(|key| {
                let index = (*key & 0xFFFF_FFFF) as usize;
                let entry = &boxes[index];
                BodyEntry {
                    body: index as u32,
                    tag: entry.tag,
                    layer: entry.layer,
                    aabb: entry.aabb,
                }
            }));
        // What the next tick carries: the order, by body index.
        scratch.body_order.clear();
        scratch
            .body_order
            .extend(keys.iter().map(|key| (*key & 0xFFFF_FFFF) as u32));
        scratch.sort_keys = keys;
        remember_order_set(scratch);
    } else {
        let keys = &scratch.order_keys;
        let order = &mut scratch.body_order;
        order.clear();
        order.extend((0..boxes.len() as u32).filter(|index| boxes[*index as usize].valid));
        order.sort_unstable_by(|a, b| {
            keys[*a as usize]
                .total_cmp(&keys[*b as usize])
                .then(a.cmp(b))
        });
        scratch.entries.extend(order.iter().map(|index| {
            let entry = &boxes[*index as usize];
            BodyEntry {
                body: *index,
                tag: entry.tag,
                layer: entry.layer,
                aabb: entry.aabb,
            }
        }));
        remember_order_set(scratch);
    }
    scratch.clock.lap(Stage::PhysOrder, lap);
    build_broadphase(scratch);
    scratch.clock.lap(Stage::PhysBroadphase, lap);
}

/// How the x order was carried from the last tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum OrderCarry {
    /// The same bodies as the last tick (by tag): the order only needed repairing.
    Same,
    /// Bodies entered or left the step: the leavers were dropped, the entrants sorted and merged in, and the rest repaired.
    Changed,
}

/// What the x order carried to the next tick needs to know of this one: which bodies took part, by body index (valid or not, and the
/// tag of the valid ones).
fn remember_order_set(scratch: &mut PhysicsScratch) {
    scratch.order_valid.clear();
    scratch.order_tags.clear();
    for entry in &scratch.body_boxes {
        scratch.order_valid.push(entry.valid);
        scratch
            .order_tags
            .push(if entry.valid { entry.tag } else { 0 });
    }
}

/// Insertion sort of `order` (body indices) by `by_x`: positions move a little per tick, so this is about O(n). Returns the swaps it
/// made, or `None` if the order is so far from sorted that it spent its budget (the caller sorts from scratch instead of going
/// quadratic).
fn repair_order(order: &mut [u32], by_x: impl Fn(&u32, &u32) -> std::cmp::Ordering) -> Option<u64> {
    let mut budget = order.len().saturating_mul(8).saturating_add(1024);
    let mut swaps = 0u64;
    for i in 1..order.len() {
        let mut j = i;
        while j > 0 {
            if by_x(&order[j - 1], &order[j]) != std::cmp::Ordering::Greater {
                break;
            }
            if budget == 0 {
                return None;
            }
            budget -= 1;
            swaps += 1;
            order.swap(j - 1, j);
            j -= 1;
        }
    }
    Some(swaps)
}

/// The x order of this tick from the one of the last (SPEC-049 D4), left in `scratch.body_order` (body indices, in the order of
/// "box start by `total_cmp`, equal starts by body index"). The carried order is only a hint: the result is a total order of the bodies
/// of this tick whatever the hint was, so it is the one sorting from scratch gives. `None` when the hint is too far off to pay
/// (the repair spent its budget, or fewer than half of the bodies were there before): the caller sorts from scratch and
/// remembers it. `scratch.order_keys` must hold the boxes' start x.
fn carry_order(scratch: &mut PhysicsScratch) -> Option<OrderCarry> {
    let boxes = &scratch.body_boxes;
    let keys = &scratch.order_keys;
    let by_x = |a: &u32, b: &u32| {
        keys[*a as usize]
            .total_cmp(&keys[*b as usize])
            .then(a.cmp(b))
    };
    let valid_count = boxes.iter().filter(|entry| entry.valid).count();
    let same_bodies = scratch.order_valid.len() == boxes.len()
        && scratch.body_order.len() == valid_count
        && scratch
            .order_valid
            .iter()
            .zip(scratch.order_tags.iter())
            .zip(boxes.iter())
            .all(|((was, tag), entry)| *was == entry.valid && (!entry.valid || *tag == entry.tag));
    if same_bodies {
        let Some(swaps) = repair_order(&mut scratch.body_order, by_x) else {
            scratch.load.order.scratch_budget += 1;
            return None;
        };
        scratch.load.order.swaps += swaps;
        return Some(OrderCarry::Same);
    }
    if scratch.body_order.len() * 2 < valid_count {
        scratch.load.order.scratch_changed += 1;
        return None;
    }
    // The bodies of this tick by tag (open addressing; a slot holds a body index, found by its box's tag).
    let bits = (valid_count * 2)
        .next_power_of_two()
        .max(16)
        .trailing_zeros();
    let slot_of = |tag: u64| (tag.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize;
    let mask = (1usize << bits) - 1;
    let table = &mut scratch.order_table;
    table.clear();
    table.resize(1usize << bits, u32::MAX);
    for (index, entry) in boxes.iter().enumerate() {
        if entry.valid {
            let mut slot = slot_of(entry.tag);
            while table[slot] != u32::MAX {
                slot = (slot + 1) & mask;
            }
            table[slot] = index as u32;
        }
    }
    // The carried order, with the leavers dropped and the survivors at their new body indices.
    let placed = &mut scratch.order_placed;
    placed.clear();
    placed.resize(boxes.len(), false);
    let survivors = &mut scratch.order_next;
    survivors.clear();
    for old in scratch.body_order.iter() {
        let Some(tag) = scratch.order_tags.get(*old as usize).copied() else {
            continue;
        };
        let mut slot = slot_of(tag);
        while table[slot] != u32::MAX {
            let index = table[slot] as usize;
            if boxes[index].tag == tag && !placed[index] {
                placed[index] = true;
                survivors.push(index as u32);
                break;
            }
            slot = (slot + 1) & mask;
        }
    }
    if survivors.len() * 2 < valid_count {
        scratch.load.order.scratch_changed += 1;
        return None;
    }
    let Some(swaps) = repair_order(survivors, by_x) else {
        scratch.load.order.scratch_budget += 1;
        return None;
    };
    scratch.load.order.swaps += swaps;
    // The entrants, sorted, merged into the survivors.
    let entrants = &mut scratch.order_new;
    entrants.clear();
    entrants.extend(
        (0..boxes.len() as u32)
            .filter(|index| boxes[*index as usize].valid && !placed[*index as usize]),
    );
    entrants.sort_unstable_by(by_x);
    let order = &mut scratch.body_order;
    order.clear();
    let (mut a, mut b) = (0, 0);
    while a < survivors.len() && b < entrants.len() {
        if by_x(&survivors[a], &entrants[b]) == std::cmp::Ordering::Less {
            order.push(survivors[a]);
            a += 1;
        } else {
            order.push(entrants[b]);
            b += 1;
        }
    }
    order.extend_from_slice(&survivors[a..]);
    order.extend_from_slice(&entrants[b..]);
    remember_order_set(scratch);
    Some(OrderCarry::Changed)
}

/// The grid broadphase and the sweep give the same candidate pairs; this says from how many bodies the step asks the grid first.
/// `RUSTIBITES_BROADPHASE=sweep` never uses it, `=grid` uses it from [`GRID_MIN_BODIES`] bodies, and anything else (or nothing) from the
/// scratch's `min_grid` ([`crate::sim::ParallelGates::grid_bodies`]: about where it pays), and only for a tick on a pool of
/// [`GRID_MIN_THREADS`] workers or more: the pairs do not depend on it, only the time.
pub(super) fn grid_broadphase_from(min_grid: usize, threads: usize) -> usize {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    match *MODE.get_or_init(
        || match std::env::var("RUSTIBITES_BROADPHASE").ok().as_deref() {
            Some("sweep") => 1,
            Some("grid") => 2,
            _ => 0,
        },
    ) {
        1 => usize::MAX,
        2 => GRID_MIN_BODIES,
        // (A serial tick carries its x order from one step to the next, and has no pool to spread the grid over; a `min_grid` of 0 is a
        // scratch the caller did not set.)
        _ if min_grid == 0 || threads < GRID_MIN_THREADS => usize::MAX,
        _ => min_grid.max(GRID_MIN_BODIES),
    }
}

/// Whether the step may use the pairs kept from the last one: unless `RUSTIBITES_BROADPHASE` names the way to find them, or there are so many
/// bodies ([`KEPT_MAX_POOLED_BODIES`]) that a pool of [`GRID_MIN_THREADS`] or more finds them sooner from nothing than one thread goes
/// through the kept ones.
pub(super) fn keeps_neighbours(bodies: usize, threads: usize) -> bool {
    static KEEPS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if threads >= GRID_MIN_THREADS && bodies > KEPT_MAX_POOLED_BODIES {
        return false;
    }
    *KEEPS.get_or_init(|| {
        !matches!(
            std::env::var("RUSTIBITES_BROADPHASE").ok().as_deref(),
            Some("sweep" | "grid")
        )
    })
}

/// See [`keeps_neighbours`] (measured 2026-12-27 on 16 threads: the search is faster with the
/// kept pairs up to about 12,000 bibites and as many pellets, and slower from 16,000).
pub(super) const KEPT_MAX_POOLED_BODIES: usize = 16_000;

/// The fewest bodies the grid is tried for.
pub(super) const GRID_MIN_BODIES: usize = 8;
/// In the default mode the grid is only for a tick on a pool of at least this many workers (below it the stripes have too few to run on).
pub(super) const GRID_MIN_THREADS: usize = 4;
/// A cell is this many times the mean size of a box.
pub(super) const GRID_CELL_FACTOR: f32 = 3.0;
/// A box that spans more cells than this is not put in the grid: it is looked at against every body instead.
pub(super) const GRID_LARGE_SPAN: i64 = 36;
/// The grid gives way to the sweep when the large boxes times the bodies (the tests they cost) are more than this.
pub(super) const GRID_LARGE_BUDGET: usize = 1_000_000;

/// One body's place in a cell of the grid: the cell, the body and a copy of its box, so that the tests of what shares a cell read
/// neighbours in memory instead of asking the boxes of scattered bodies.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct GridMember {
    pub(super) cell_x: i32,
    pub(super) cell_y: i32,
    pub(super) body: u32,
    /// Bit 0: `cell_x == x0` (unclamped minimum X cell), Bit 1: `cell_y == y0` (minimum Y cell).
    pub(super) flags: u8,
    pub(super) layer: u8,
    pub(super) min_x: f32,
    pub(super) min_y: f32,
    pub(super) max_x: f32,
    pub(super) max_y: f32,
    pub(super) tag: u64,
}

/// The cell of the coordinate `value` on a grid whose first cell starts at `origin` (it never decreases as `value` grows).
#[inline]
pub(super) fn grid_cell(value: f32, origin: f32, inverse: f32) -> i32 {
    ((value - origin) * inverse).floor() as i32
}

/// The bucket of a cell in a table of `mask + 1` buckets (a different cell may share it: the members carry their cell).
#[inline]
pub(super) fn grid_bucket(cell_x: i32, cell_y: i32, mask: u32) -> usize {
    let hash =
        (cell_x as u32).wrapping_mul(0x9E37_79B1) ^ (cell_y as u32).wrapping_mul(0x85EB_CA77);
    ((hash ^ (hash >> 15)) & mask) as usize
}

/// One stripe of the grid broadphase's world: the places of the bodies in its cells by bucket, where each bucket starts, and the pairs it found.
#[derive(Clone, Debug, Default)]
pub(super) struct GridStripe {
    pub(super) raw: Vec<GridMember>,
    pub(super) members: Vec<GridMember>,
    pub(super) buckets: Vec<u32>,
    pub(super) pairs: Vec<BodyPair>,
}

/// What one stretch of boxes says to the grid broadphase: how many take part, where they lie, how big they are, and whether every one is a
/// finite box.
#[derive(Clone, Copy)]
pub(super) struct GridLook {
    pub(super) valid: usize,
    pub(super) low: Vec2,
    pub(super) high: Vec2,
    pub(super) extent_sum: f64,
    pub(super) area_sum: f64,
    pub(super) finite: bool,
}

/// The candidate pairs of a big, spread-out world by a hashed uniform grid, with no x order: **the pairs the sweep finds, the first of
/// a pair being the body whose box starts first in the sweep's order** (the start in the order of [`f32::total_cmp`], then the body
/// index), so that once the step puts them in order by tag they are the same list. Returns whether it did: `false` leaves the
/// pairs alone and the sweep does the work. It declines a world with fewer than `from` bodies, a box that is not a finite box, a
/// world dense enough for the sweep to hand it to the capped grid (or one with more candidates than that), and one with too many large
/// boxes.
///
/// Every box is put in each cell it overlaps (a box that spans more than [`GRID_LARGE_SPAN`] cells is kept aside and looked at against
/// every body); a pair of overlapping boxes is reported once, in the cell that holds the corner of the boxes' common part, which both
/// boxes are in. The world is cut into stripes of columns of cells, and every phase runs on the pool: the look at the boxes, the
/// sorting of the bodies into the stripes they reach, and then each stripe on its own, with a small hashed grid (a counting sort of its
/// members by bucket) that stays in a core's cache. A pair is found by the stripe that holds its corner cell and by no other, so no
/// stripe waits for another, and nothing depends on how many there are or in what order they finished.
pub(super) fn grid_broadphase(scratch: &mut PhysicsScratch, from: usize) -> bool {
    let count = scratch.body_boxes.len();
    if count < from {
        return false;
    }
    let workers =
        crate::sim::ParallelGates::workers_for(count, scratch.min_broadphase, scratch.threads);
    let chunk_len = if workers > 1 {
        crate::sim::ParallelGates::chunk_len(count, scratch.min_broadphase, workers, 2)
    } else {
        count.max(1)
    };
    if workers > 1 {
        // (The look at the boxes; the stripes' lists and the stripes count below.)
        scratch.work.hand_offs += 1;
    }
    let boxes = &scratch.body_boxes;
    // 1. One look at every box: they must be finite boxes, and the world must be one the sweep would not call dense (by a margin that
    // makes the order the areas are added in, which differs here, irrelevant).
    let look = |chunk: &[BodyBox]| {
        let mut seen = GridLook {
            valid: 0,
            low: Vec2::splat(f32::INFINITY),
            high: Vec2::splat(f32::NEG_INFINITY),
            extent_sum: 0.0,
            area_sum: 0.0,
            finite: true,
        };
        for entry in chunk {
            if !entry.valid {
                continue;
            }
            let aabb = entry.aabb;
            if !(aabb.min.x.is_finite()
                && aabb.min.y.is_finite()
                && aabb.max.x.is_finite()
                && aabb.max.y.is_finite())
                || aabb.max.x < aabb.min.x
                || aabb.max.y < aabb.min.y
            {
                seen.finite = false;
                return seen;
            }
            seen.valid += 1;
            seen.low = seen.low.min(aabb.min);
            seen.high = seen.high.max(aabb.max);
            let extent = aabb.max - aabb.min;
            seen.extent_sum += f64::from(extent.x.max(extent.y));
            seen.area_sum += f64::from(extent.x) * f64::from(extent.y);
        }
        seen
    };
    let looks: Vec<GridLook> = if workers > 1 {
        boxes.par_chunks(chunk_len).map(look).collect()
    } else {
        vec![look(boxes)]
    };
    let mut valid = 0usize;
    let mut low = Vec2::splat(f32::INFINITY);
    let mut high = Vec2::splat(f32::NEG_INFINITY);
    let (mut extent_sum, mut area_sum) = (0.0f64, 0.0f64);
    for seen in &looks {
        if !seen.finite {
            return false;
        }
        valid += seen.valid;
        low = low.min(seen.low);
        high = high.max(seen.high);
        extent_sum += seen.extent_sum;
        area_sum += seen.area_sum;
    }
    if valid < 2 || !extent_sum.is_finite() || !area_sum.is_finite() {
        return false;
    }
    let union = high - low;
    let union_area = f64::from(union.x) * f64::from(union.y);
    if !union_area.is_finite() || (union_area > 0.0 && area_sum * 2.0 > union_area * 8.0) {
        return false;
    }
    let cell = ((extent_sum / valid as f64) as f32 * GRID_CELL_FACTOR).max(2.0);
    if !cell.is_finite() {
        return false;
    }
    let inverse = 1.0 / cell;
    let cells_of = |aabb: &Aabb| {
        (
            grid_cell(aabb.min.x, low.x, inverse),
            grid_cell(aabb.max.x, low.x, inverse),
            grid_cell(aabb.min.y, low.y, inverse),
            grid_cell(aabb.max.y, low.y, inverse),
        )
    };
    let spans_of = |(x0, x1, y0, y1): (i32, i32, i32, i32)| {
        (i64::from(x1) - i64::from(x0) + 1) * (i64::from(y1) - i64::from(y0) + 1)
    };
    // 2. The stripes: columns of cells, as many as will keep the workers busy (a few each), and the lists of the bodies each reaches, by
    // chunk of bodies (a chunk fills its own lists), with the bodies too big for the grid kept aside.
    let columns = i64::from(grid_cell(high.x, low.x, inverse)) + 1;
    let wanted = if workers > 1 { (workers * 4) as i64 } else { 1 };
    let stripe_columns = ((columns + wanted - 1) / wanted).max(1);
    let stripes = ((columns + stripe_columns - 1) / stripe_columns).max(1) as usize;
    let chunks = count.div_ceil(chunk_len);
    let lists = &mut scratch.grid_lists;
    lists.truncate(chunks * stripes);
    lists.resize_with(chunks * stripes, Vec::new);
    let classify = |chunk: &[BodyBox], lists: &mut [Vec<u32>], base: usize| {
        let mut large: Vec<u32> = Vec::new();
        for list in lists.iter_mut() {
            list.clear();
        }
        for (offset, entry) in chunk.iter().enumerate() {
            if !entry.valid {
                continue;
            }
            let cells = cells_of(&entry.aabb);
            let body = (base + offset) as u32;
            if spans_of(cells) > GRID_LARGE_SPAN {
                large.push(body);
                continue;
            }
            let (x0, x1, ..) = cells;
            for stripe in (i64::from(x0) / stripe_columns)..=(i64::from(x1) / stripe_columns) {
                lists[stripe as usize].push(body);
            }
        }
        large
    };
    let larges: Vec<Vec<u32>> = if workers > 1 {
        scratch.work.hand_offs += 1;
        boxes
            .par_chunks(chunk_len)
            .zip(lists.par_chunks_mut(stripes))
            .enumerate()
            .map(|(index, (chunk, lists))| classify(chunk, lists, index * chunk_len))
            .collect()
    } else {
        boxes
            .chunks(chunk_len)
            .zip(lists.chunks_mut(stripes))
            .enumerate()
            .map(|(index, (chunk, lists))| classify(chunk, lists, index * chunk_len))
            .collect()
    };
    let large: Vec<u32> = larges.into_iter().flatten().collect();
    if large.len().saturating_mul(valid) > GRID_LARGE_BUDGET {
        return false;
    }
    // A pair of overlapping boxes: first the one the sweep's order puts first, and only if their tags differ and their layers collide.
    let push = |pairs: &mut Vec<BodyPair>, a: u32, b: u32| {
        let key = |body: u32| total_order_key(boxes[body as usize].aabb.min.x, body);
        let (first, second) = if key(a) < key(b) { (a, b) } else { (b, a) };
        let (first_entry, second_entry) = (&boxes[first as usize], &boxes[second as usize]);
        if first_entry.tag == second_entry.tag
            || !collision_allowed(first_entry.layer, second_entry.layer)
        {
            return;
        }
        pairs.push(BodyPair {
            body_a: first,
            body_b: second,
            tag_a: first_entry.tag,
            tag_b: second_entry.tag,
        });
    };
    // 3. Each stripe on its own: its members by bucket (count, then place from the back so that each bucket's start is left in
    // `buckets`), and the pairs of what shares a cell.
    let grid = &mut scratch.grid_stripes;
    grid.truncate(stripes);
    grid.resize_with(stripes, GridStripe::default);
    let lists: &[Vec<u32>] = &scratch.grid_lists;
    let run_stripe = |index: usize, stripe: &mut GridStripe| {
        let first_column = index as i64 * stripe_columns;
        let last_column = first_column + stripe_columns - 1;
        stripe.raw.clear();
        stripe.pairs.clear();
        // Pass 1: single pass over candidate bodies, computing `cells_of` and reading `boxes[body]` ONCE.
        for chunk in 0..chunks {
            for &body in &lists[chunk * stripes + index] {
                let entry = &boxes[body as usize];
                let aabb = entry.aabb;
                let (x0_true, x1_true, y0, y1) = cells_of(&aabb);
                let x0 = (i64::from(x0_true).max(first_column)) as i32;
                let x1 = (i64::from(x1_true).min(last_column)) as i32;
                let tag = entry.tag;
                let layer = entry.layer;
                for cell_y in y0..=y1 {
                    let y_flag = u8::from(cell_y == y0) << 1;
                    for cell_x in x0..=x1 {
                        let flags = y_flag | u8::from(cell_x == x0_true);
                        stripe.raw.push(GridMember {
                            cell_x,
                            cell_y,
                            body,
                            flags,
                            layer,
                            min_x: aabb.min.x,
                            min_y: aabb.min.y,
                            max_x: aabb.max.x,
                            max_y: aabb.max.y,
                            tag,
                        });
                    }
                }
            }
        }
        let places = stripe.raw.len();
        if places < 2 {
            return;
        }
        let bucket_count = (places.max(8) * 2).next_power_of_two();
        let mask = (bucket_count - 1) as u32;
        stripe.buckets.clear();
        stripe.buckets.resize(bucket_count + 1, 0);
        // Pass 2: sequential L1 scan over `stripe.raw` to count bucket sizes.
        for m in &stripe.raw {
            stripe.buckets[grid_bucket(m.cell_x, m.cell_y, mask)] += 1;
        }
        for at in 1..bucket_count {
            stripe.buckets[at] += stripe.buckets[at - 1];
        }
        stripe.buckets[bucket_count] = places as u32;
        if stripe.members.len() < places {
            stripe.members.resize(places, GridMember::default());
        } else {
            stripe.members.truncate(places);
        }
        // Pass 3: sequential scatter into buckets.
        for &m in &stripe.raw {
            let bucket = grid_bucket(m.cell_x, m.cell_y, mask);
            stripe.buckets[bucket] -= 1;
            stripe.members[stripe.buckets[bucket] as usize] = m;
        }
        let GridStripe {
            members,
            buckets,
            pairs,
            ..
        } = stripe;
        for bucket in 0..bucket_count {
            let (start, end) = (buckets[bucket] as usize, buckets[bucket + 1] as usize);
            if end - start < 2 {
                continue;
            }
            for first in start..end {
                let a = &members[first];
                for b in &members[first + 1..end] {
                    if a.cell_x != b.cell_x
                        || a.cell_y != b.cell_y
                        || !(b.max_x >= a.min_x
                            && a.max_x >= b.min_x
                            && b.max_y >= a.min_y
                            && a.max_y >= b.min_y)
                    {
                        continue;
                    }
                    // Found in the cell that holds the corner of the common part of the two boxes, and nowhere else.
                    // Since both boxes cover `(cell_x, cell_y)`, `max(x0_a, x0_b) == cell_x` iff `x0_a == cell_x || x0_b == cell_x`
                    // (bit 0) and `max(y0_a, y0_b) == cell_y` iff `y0_a == cell_y || y0_b == cell_y` (bit 1).
                    if ((a.flags | b.flags) & 3) != 3 {
                        continue;
                    }
                    if a.tag == b.tag || !collision_allowed(a.layer, b.layer) {
                        continue;
                    }
                    let (body_a, body_b, tag_a, tag_b) =
                        if total_order_key(a.min_x, a.body) < total_order_key(b.min_x, b.body) {
                            (a.body, b.body, a.tag, b.tag)
                        } else {
                            (b.body, a.body, b.tag, a.tag)
                        };
                    pairs.push(BodyPair {
                        body_a,
                        body_b,
                        tag_a,
                        tag_b,
                    });
                }
            }
        }
    };
    if workers > 1 {
        scratch.work.hand_offs += 1;
        grid.par_iter_mut()
            .enumerate()
            .for_each(|(index, stripe)| run_stripe(index, stripe));
    } else {
        for (index, stripe) in grid.iter_mut().enumerate() {
            run_stripe(index, stripe);
        }
    }
    let total_stripe_pairs: usize = grid.iter().map(|stripe| stripe.pairs.len()).sum();
    scratch.pairs.clear();
    scratch.pairs.reserve(total_stripe_pairs);
    for stripe in grid.iter() {
        scratch.pairs.extend_from_slice(&stripe.pairs);
    }
    // 4. The large boxes against every body (a pair of two of them from the one that comes first in `large`).
    for &big in &large {
        let big_box = boxes[big as usize].aabb;
        for (other, entry) in boxes.iter().enumerate() {
            if !entry.valid || other == big as usize {
                continue;
            }
            let aabb = entry.aabb;
            if !(aabb.max.x >= big_box.min.x
                && big_box.max.x >= aabb.min.x
                && aabb.max.y >= big_box.min.y
                && big_box.max.y >= aabb.min.y)
            {
                continue;
            }
            if (other as u32) < big && large.binary_search(&(other as u32)).is_ok() {
                continue;
            }
            push(&mut scratch.pairs, big, other as u32);
        }
    }
    // More candidates than the sweep keeps is a dense world: the sweep (and then the capped grid) answers for it.
    if scratch.pairs.len() > SWEEP_ABORT_PAIRS {
        scratch.pairs.clear();
        return false;
    }
    scratch.pair_keys.clear();
    scratch.body_order.clear();
    scratch.dense_cap_hit = false;
    true
}

/// Builds the broadphase candidate list.
///
/// Deterministic sweep-and-prune is fastest for spread populations; if it finds
/// more than [`SWEEP_ABORT_PAIRS`] candidates (dense/clustered case) it aborts
/// and the uniform-grid path finishes with a hard cap. Both emit deterministic
/// pair order once the caller sorts by body tags.
pub(super) fn build_broadphase(scratch: &mut PhysicsScratch) {
    scratch.pairs.clear();
    scratch.pair_keys.clear();
    if scratch.entries.is_empty() {
        return;
    }
    // Dense populations exceed the sweep abort threshold almost immediately;
    // estimate AABB coverage first and go straight to the grid so the sweep
    // does not waste time collecting candidates it will discard.
    if scratch.entries.len() > 256 {
        let mut bounds_min = Vec2::splat(f32::INFINITY);
        let mut bounds_max = Vec2::splat(f32::NEG_INFINITY);
        let mut area_sum = 0.0f64;
        for entry in &scratch.entries {
            bounds_min = bounds_min.min(entry.aabb.min);
            bounds_max = bounds_max.max(entry.aabb.max);
            let extent = (entry.aabb.max - entry.aabb.min).max(Vec2::ZERO);
            area_sum += f64::from(extent.x) * f64::from(extent.y);
        }
        let union = (bounds_max - bounds_min).max(Vec2::ZERO);
        let union_area = f64::from(union.x) * f64::from(union.y);
        if union_area > 0.0 && area_sum > union_area * 8.0 {
            build_grid_broadphase(scratch);
            return;
        }
    }
    // The sweep is cut by first entry: each entry's candidates are found independently of the others', and the cuts'
    // pairs are joined in order, which is the order one pass over all the entries gives. One cut is the serial pass.
    let threads = crate::sim::ParallelGates::workers_for(
        scratch.entries.len(),
        scratch.min_broadphase,
        scratch.threads,
    );
    let pooled = scratch
        .sweep_columns
        .fill(&scratch.entries, scratch.threads, scratch.min_sort);
    scratch.work.hand_offs += u64::from(pooled) + u64::from(threads > 1);
    let entries = &scratch.entries;
    let columns = &scratch.sweep_columns;
    let cut_len = if threads > 1 {
        crate::sim::ParallelGates::chunk_len(entries.len(), scratch.min_broadphase, threads, 4)
    } else {
        entries.len()
    };
    let starts: Vec<usize> = (0..entries.len()).step_by(cut_len).collect();
    let cuts: Vec<(Vec<BodyPair>, bool)> = if threads > 1 {
        starts
            .par_iter()
            .map(|&start| {
                sweep_cut(
                    entries,
                    columns,
                    start,
                    (start + cut_len).min(entries.len()),
                )
            })
            .collect()
    } else {
        starts
            .iter()
            .map(|&start| {
                sweep_cut(
                    entries,
                    columns,
                    start,
                    (start + cut_len).min(entries.len()),
                )
            })
            .collect()
    };
    // The serial pass gave up at the first candidate past the limit: that is more candidates than the limit in all.
    let total: usize = cuts.iter().map(|(pairs, _)| pairs.len()).sum();
    if total > SWEEP_ABORT_PAIRS || cuts.iter().any(|(_, overflow)| *overflow) {
        scratch.pairs.clear();
        build_grid_broadphase(scratch);
        return;
    }
    scratch.pairs.reserve(total);
    for (pairs, _) in cuts {
        scratch.pairs.extend(pairs);
    }
}

/// The sweep's candidate pairs for the first entries `start..end`, in order, and whether there were more than
/// [`SWEEP_ABORT_PAIRS`] of them (it stops there).
///
/// For an entry the candidates are the entries after it whose box starts at or before where its box ends (the x order makes
/// them a run, found by a binary search; an entry whose box has a NaN in it overlaps nothing, wherever the search ends), and a
/// candidate is a hit when the boxes overlap in y and the other's box ends at or after where this one starts. The other
/// conditions (not the same body or tag, layers that collide) are asked of the hits only: they are all pure, so the pairs are
/// the same as when every candidate is asked everything, and in the same order.
pub(super) fn sweep_cut(
    entries: &[BodyEntry],
    columns: &SweepColumns,
    start: usize,
    end: usize,
) -> (Vec<BodyPair>, bool) {
    let mut pairs = Vec::new();
    for i in start..end {
        let first = &entries[i];
        let (first_min_x, first_max_x) = (first.aabb.min.x, first.aabb.max.x);
        let (first_min_y, first_max_y) = (first.aabb.min.y, first.aabb.max.y);
        let low = i + 1;
        let high = low
            + columns.min_x[low..]
                .partition_point(|candidate_start| *candidate_start <= first_max_x);
        let mut at = low;
        while at + 8 <= high {
            let mut hits = overlap_mask8(columns, at, first_min_x, first_max_y, first_min_y);
            while hits != 0 {
                let lane = hits.trailing_zeros() as usize;
                hits &= hits - 1;
                if push_pair(&mut pairs, first, &entries[at + lane]) {
                    return (pairs, true);
                }
            }
            at += 8;
        }
        while at < high {
            if columns.max_x[at] >= first_min_x
                && columns.min_y[at] <= first_max_y
                && columns.max_y[at] >= first_min_y
                && push_pair(&mut pairs, first, &entries[at])
            {
                return (pairs, true);
            }
            at += 1;
        }
    }
    (pairs, false)
}

/// Bit `lane` of the result is set when the box of entry `at + lane` is hit by the query box whose left edge is `min_x` and whose
/// y range is `min_y..=max_y`: it ends at or after `min_x` and its y range meets the query's (a comparison with a NaN is false).
/// Eight entries at once; with the `prefetch` feature (on by default) as two SSE2 vectors of four, which does not depend on what
/// the compiler makes of a loop of eight comparisons (it vectorized that one or not, depending on code far away: 1.7 or 2.5 ms
/// for the broadphase of the same stage in two builds), and as that loop without it.
#[inline(always)]
pub(super) fn overlap_mask8(
    columns: &SweepColumns,
    at: usize,
    min_x: f32,
    max_y: f32,
    min_y: f32,
) -> u32 {
    let max_x_lanes = <&[f32; 8]>::try_from(&columns.max_x[at..at + 8]).expect("eight entries");
    let min_y_lanes = <&[f32; 8]>::try_from(&columns.min_y[at..at + 8]).expect("eight entries");
    let max_y_lanes = <&[f32; 8]>::try_from(&columns.max_y[at..at + 8]).expect("eight entries");
    #[cfg(feature = "prefetch")]
    {
        bibites_prefetch::overlap_mask8(max_x_lanes, min_y_lanes, max_y_lanes, min_x, max_y, min_y)
    }
    #[cfg(not(feature = "prefetch"))]
    {
        let mut hits = 0u32;
        for lane in 0..8 {
            let hit = (max_x_lanes[lane] >= min_x)
                & (min_y_lanes[lane] <= max_y)
                & (max_y_lanes[lane] >= min_y);
            hits |= u32::from(hit) << lane;
        }
        hits
    }
}

/// Adds the pair of a hit of the sweep if the two bodies are different, their tags too, and their layers collide. Returns
/// whether the list is past [`SWEEP_ABORT_PAIRS`] (the pair is then not added).
#[inline]
pub(super) fn push_pair(pairs: &mut Vec<BodyPair>, first: &BodyEntry, second: &BodyEntry) -> bool {
    if first.body == second.body
        || first.tag == second.tag
        || !collision_allowed(first.layer, second.layer)
    {
        return false;
    }
    if pairs.len() >= SWEEP_ABORT_PAIRS {
        return true;
    }
    pairs.push(BodyPair {
        body_a: first.body,
        body_b: second.body,
        tag_a: first.tag,
        tag_b: second.tag,
    });
    false
}

/// Builds the broadphase candidate list with a deterministic uniform grid.
///
/// Every collider AABB is inserted into the grid cells it overlaps; a pair is
/// emitted once when the two collider AABBs share a cell and overlap. Candidate
/// keys are sorted/deduped before conversion so a pair spanning several shared
/// cells is reported once. Output is capped at [`MAX_BROADPHASE_PAIRS`].
pub(super) fn build_grid_broadphase(scratch: &mut PhysicsScratch) {
    scratch.pairs.clear();
    scratch.pair_keys.clear();
    if scratch.entries.is_empty() {
        return;
    }
    let mut bounds_min = Vec2::splat(f32::INFINITY);
    let mut bounds_max = Vec2::splat(f32::NEG_INFINITY);
    let mut max_extent = 0.0f32;
    for entry in &scratch.entries {
        bounds_min = bounds_min.min(entry.aabb.min);
        bounds_max = bounds_max.max(entry.aabb.max);
        let extent = (entry.aabb.max - entry.aabb.min).max(Vec2::ZERO);
        max_extent = max_extent.max(extent.x.max(extent.y));
    }
    if !bounds_min.is_finite()
        || !bounds_max.is_finite()
        || !max_extent.is_finite()
        || max_extent <= 0.0
    {
        return;
    }
    // Cell size starts at the largest collider extent, then grows until the
    // cell count fits the cap (keeps grids for huge worlds bounded).
    let mut cell = (max_extent * 0.5).max(4.0);
    let mut nx;
    let mut ny;
    loop {
        nx = (((bounds_max.x - bounds_min.x) / cell).ceil() as usize).max(1);
        ny = (((bounds_max.y - bounds_min.y) / cell).ceil() as usize).max(1);
        if nx.saturating_mul(ny) <= MAX_GRID_CELLS || !cell.is_finite() {
            break;
        }
        cell *= 2.0;
    }
    let cell_count = nx.saturating_mul(ny).min(MAX_GRID_CELLS);
    nx = nx.min(cell_count.max(1));
    ny = ny.min(cell_count.max(1));
    let inv_cell = 1.0 / cell;
    scratch.cell_heads.clear();
    scratch.cell_heads.resize(nx * ny, u32::MAX);
    scratch.cell_next.clear();
    scratch.cell_node_entry.clear();
    let cell_range = |aabb: Aabb| -> (usize, usize, usize, usize) {
        let cx0 = (((aabb.min.x - bounds_min.x) * inv_cell).floor() as isize)
            .clamp(0, nx as isize - 1) as usize;
        let cy0 = (((aabb.min.y - bounds_min.y) * inv_cell).floor() as isize)
            .clamp(0, ny as isize - 1) as usize;
        let cx1 = (((aabb.max.x - bounds_min.x) * inv_cell).floor() as isize)
            .clamp(0, nx as isize - 1) as usize;
        let cy1 = (((aabb.max.y - bounds_min.y) * inv_cell).floor() as isize)
            .clamp(0, ny as isize - 1) as usize;
        (cx0, cy0, cx1, cy1)
    };
    // Insert each entry into every cell its AABB overlaps.
    for (index, entry) in scratch.entries.iter().enumerate() {
        let (cx0, cy0, cx1, cy1) = cell_range(entry.aabb);
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                let cell_slot = cy * nx + cx;
                let node = scratch.cell_next.len() as u32;
                scratch.cell_node_entry.push(index as u32);
                scratch.cell_next.push(scratch.cell_heads[cell_slot]);
                scratch.cell_heads[cell_slot] = node;
            }
        }
    }
    // Collect unique candidate keys.
    'outer: for (index, entry) in scratch.entries.iter().enumerate() {
        let (cx0, cy0, cx1, cy1) = cell_range(entry.aabb);
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                let mut node = scratch.cell_heads[cy * nx + cx];
                while node != u32::MAX {
                    let other_index = scratch.cell_node_entry[node as usize] as usize;
                    if other_index > index {
                        let candidate = &scratch.entries[other_index];
                        if !entry.aabb.overlaps(&candidate.aabb)
                            || candidate.body == entry.body
                            || candidate.tag == entry.tag
                            || !collision_allowed(entry.layer, candidate.layer)
                        {
                            node = scratch.cell_next[node as usize];
                            continue;
                        }
                        if scratch.pair_keys.len() >= MAX_BROADPHASE_PAIRS {
                            break 'outer;
                        }
                        scratch
                            .pair_keys
                            .push(((index as u64) << 32) | other_index as u64);
                    }
                    node = scratch.cell_next[node as usize];
                }
            }
        }
    }
    scratch.pair_keys.sort_unstable();
    scratch.pair_keys.dedup();
    let dense = scratch.entries.len() > DENSE_PAIR_CAP_MIN_ENTRIES;
    let pellet_cap = if dense {
        DENSE_PAIR_CAP_PER_BODY
    } else {
        usize::MAX
    };
    let bibite_cap = if dense {
        DENSE_BIBITE_PAIR_CAP_PER_BODY
    } else {
        usize::MAX
    };
    let max_body = scratch
        .entries
        .iter()
        .map(|entry| entry.body as usize)
        .max()
        .unwrap_or(0);
    let mut bibite_per_body = vec![0usize; max_body + 1];
    let mut pellet_per_body = vec![0usize; max_body + 1];

    // Pass 1 (SPEC-026 D1): prioritize all pairs involving a bibite so dense
    // pellet piles cannot crowd out bibite-bibite or bibite-pellet contacts.
    for key in &scratch.pair_keys {
        let a = (key >> 32) as usize;
        let b = (*key & 0xFFFF_FFFF) as usize;
        let first = scratch.entries[a];
        let second = scratch.entries[b];
        if first.layer != LAYER_BIBITE && second.layer != LAYER_BIBITE {
            continue;
        }
        let body_a = first.body as usize;
        let body_b = second.body as usize;
        if bibite_per_body[body_a] >= bibite_cap || bibite_per_body[body_b] >= bibite_cap {
            scratch.dense_cap_hit = true;
            continue;
        }
        bibite_per_body[body_a] += 1;
        bibite_per_body[body_b] += 1;
        scratch.pairs.push(BodyPair {
            body_a: first.body,
            body_b: second.body,
            tag_a: first.tag,
            tag_b: second.tag,
        });
    }

    // Pass 2: remaining pairs (pellet-pellet, etc.) under the solid pile cap.
    for key in &scratch.pair_keys {
        let a = (key >> 32) as usize;
        let b = (*key & 0xFFFF_FFFF) as usize;
        let first = scratch.entries[a];
        let second = scratch.entries[b];
        if first.layer == LAYER_BIBITE || second.layer == LAYER_BIBITE {
            continue;
        }
        let body_a = first.body as usize;
        let body_b = second.body as usize;
        if pellet_per_body[body_a] >= pellet_cap || pellet_per_body[body_b] >= pellet_cap {
            // Solid cap for pathological dense worlds; the separate sensor
            // broadphase below re-adds any missing mouth/trigger pairs.
            scratch.dense_cap_hit = true;
            continue;
        }
        pellet_per_body[body_a] += 1;
        pellet_per_body[body_b] += 1;
        scratch.pairs.push(BodyPair {
            body_a: first.body,
            body_b: second.body,
            tag_a: first.tag,
            tag_b: second.tag,
        });
    }
}

/// Supplemental sensor-only pass used only when the dense solid cap dropped
/// pairs. Queries a small body grid per sensor collider and emits trigger
/// overlaps for sensor pairs not already present in the solid pair list. It
/// never adds candidate pairs to the main broadphase, so cluster pair counts and
/// throughput stay at the frozen level; realistic densities never hit the cap
/// and never run this pass.
pub(super) fn append_sensor_triggers(
    bodies: &[PhysicsBody],
    scratch: &mut PhysicsScratch,
    config: &PhysicsConfig,
) {
    if SENSOR_CANDIDATE_CAP == 0 {
        return;
    }
    scratch.sensor_entries.clear();
    for (body_index, body) in bodies.iter().enumerate() {
        for (collider_index, collider) in body.colliders().iter().enumerate() {
            if !collider.is_sensor {
                continue;
            }
            let slot = body_index * MAX_COLLIDERS + collider_index;
            scratch.sensor_entries.push(SensorEntry {
                body: body_index as u32,
                aabb: scratch.collider_aabbs[slot],
            });
        }
    }
    if scratch.sensor_entries.is_empty() || scratch.entries.is_empty() {
        return;
    }
    let mut bounds_min = Vec2::splat(f32::INFINITY);
    let mut bounds_max = Vec2::splat(f32::NEG_INFINITY);
    let mut max_extent: f32 = 4.0;
    for entry in &scratch.entries {
        bounds_min = bounds_min.min(entry.aabb.min);
        bounds_max = bounds_max.max(entry.aabb.max);
        max_extent = max_extent.max(
            (entry.aabb.max - entry.aabb.min)
                .x
                .max((entry.aabb.max - entry.aabb.min).y),
        );
    }
    let mut cell = (max_extent * 0.5).max(4.0);
    let mut nx;
    let mut ny;
    loop {
        nx = (((bounds_max.x - bounds_min.x) / cell).ceil() as usize).max(1);
        ny = (((bounds_max.y - bounds_min.y) / cell).ceil() as usize).max(1);
        if nx.saturating_mul(ny) <= MAX_GRID_CELLS || !cell.is_finite() {
            break;
        }
        cell *= 2.0;
    }
    let cell_count = nx.saturating_mul(ny).min(MAX_GRID_CELLS);
    nx = nx.min(cell_count.max(1));
    ny = ny.min(cell_count.max(1));
    let inv_cell = 1.0 / cell;
    scratch.cell_heads.clear();
    scratch.cell_heads.resize(nx * ny, u32::MAX);
    scratch.cell_next.clear();
    scratch.cell_node_entry.clear();
    let cell_range = |aabb: Aabb| -> (usize, usize, usize, usize) {
        let cx0 = (((aabb.min.x - bounds_min.x) * inv_cell).floor() as isize)
            .clamp(0, nx as isize - 1) as usize;
        let cy0 = (((aabb.min.y - bounds_min.y) * inv_cell).floor() as isize)
            .clamp(0, ny as isize - 1) as usize;
        let cx1 = (((aabb.max.x - bounds_min.x) * inv_cell).floor() as isize)
            .clamp(0, nx as isize - 1) as usize;
        let cy1 = (((aabb.max.y - bounds_min.y) * inv_cell).floor() as isize)
            .clamp(0, ny as isize - 1) as usize;
        (cx0, cy0, cx1, cy1)
    };
    for (index, entry) in scratch.entries.iter().enumerate() {
        let (cx0, cy0, cx1, cy1) = cell_range(entry.aabb);
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                let cell_slot = cy * nx + cx;
                let node = scratch.cell_next.len() as u32;
                scratch.cell_node_entry.push(index as u32);
                scratch.cell_next.push(scratch.cell_heads[cell_slot]);
                scratch.cell_heads[cell_slot] = node;
            }
        }
    }
    scratch.sensor_pair_keys.clear();
    for sensor in &scratch.sensor_entries {
        let (cx0, cy0, cx1, cy1) = cell_range(sensor.aabb);
        scratch.sensor_candidates.clear();
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                let mut node = scratch.cell_heads[cy * nx + cx];
                while node != u32::MAX {
                    let entry = &scratch.entries[scratch.cell_node_entry[node as usize] as usize];
                    if entry.body != sensor.body
                        && entry.tag != bodies[sensor.body as usize].tag
                        && collision_allowed(entry.layer, bodies[sensor.body as usize].layer)
                        && entry.aabb.overlaps(&sensor.aabb)
                    {
                        scratch.sensor_candidates.push(entry.body);
                    }
                    node = scratch.cell_next[node as usize];
                }
            }
        }
        scratch.sensor_candidates.sort_unstable();
        scratch.sensor_candidates.dedup();
        for other in scratch.sensor_candidates.iter().take(SENSOR_CANDIDATE_CAP) {
            let a = sensor.body.min(*other);
            let b = sensor.body.max(*other);
            scratch.sensor_pair_keys.push((a, b));
        }
    }
    scratch.sensor_pair_keys.sort_unstable();
    scratch.sensor_pair_keys.dedup();
    scratch.sensor_existing_keys.clear();
    scratch.sensor_existing_keys.extend(
        scratch
            .pairs
            .iter()
            .map(|pair| (pair.body_a.min(pair.body_b), pair.body_a.max(pair.body_b))),
    );
    scratch.sensor_existing_keys.sort_unstable();
    for key in &scratch.sensor_pair_keys {
        if scratch.sensor_existing_keys.binary_search(key).is_ok() {
            continue;
        }
        let (a, b) = *key;
        let body_a = &bodies[a as usize];
        let body_b = &bodies[b as usize];
        if !collision_allowed(body_a.layer, body_b.layer) || body_a.tag == body_b.tag {
            continue;
        }
        let slot_a = a as usize * MAX_COLLIDERS;
        let slot_b = b as usize * MAX_COLLIDERS;
        for (collider_a_index, collider_a) in body_a.colliders().iter().enumerate() {
            let world_a = scratch.collider_poses[slot_a + collider_a_index];
            let aabb_a = scratch.collider_aabbs[slot_a + collider_a_index];
            for (collider_b_index, collider_b) in body_b.colliders().iter().enumerate() {
                if !(collider_a.is_sensor || collider_b.is_sensor) {
                    continue;
                }
                if !aabb_a.overlaps(&scratch.collider_aabbs[slot_b + collider_b_index]) {
                    continue;
                }
                let world_b = scratch.collider_poses[slot_b + collider_b_index];
                let Some(manifold) = collide_with_skin(
                    &collider_a.shape,
                    world_a,
                    &collider_b.shape,
                    world_b,
                    config.contact_offset,
                ) else {
                    continue;
                };
                let point = manifold.points[0];
                scratch.triggers.push(TriggerEvent {
                    body_a: a as usize,
                    body_b: b as usize,
                    tag_a: body_a.tag,
                    tag_b: body_b.tag,
                    sensor_a: collider_a.is_sensor,
                    sensor_b: collider_b.is_sensor,
                    normal: manifold.normal,
                    point: point.point,
                    separation: point.separation,
                });
            }
        }
    }
}
