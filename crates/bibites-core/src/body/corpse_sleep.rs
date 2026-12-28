//! Resting corpses skip the physics step (SPEC-041 etapa 5).
//!
//! A corpse that lies still is a fixed point of the step: nothing pushes it (a corpse has no muscles and, since etapa 6, no mouth), and
//! once its speed has died away (to zero, or to a few subnormals that the damping can no longer shrink) the step hands back the very pose
//! it was given. Yet every tick it is built, boxed, sorted and swept by the broadphase, integrated and written back, like a living bibite.
//!
//! The bridge keeps such corpses out of the step **in place**: a sleeping corpse keeps its dense position (the bodies, the cached boxes and
//! solver copies, the rows of the sweep after the step are all by dense position), but its box is left invalid, so the broadphase pairs
//! it with nothing, and the sweep after the step leaves its record alone. Nothing is lost, because:
//!
//! - **It falls asleep** at the end of a step only if the motion the step gives a body that nothing holds (`physics::free_motion`, the
//!   closed form every untouched body goes through) hands back its pose bit for bit, with no force and no torque. That motion is a function
//!   of the pose, the mass, the inertia, the damping, the centre of mass (the colliders) and of the time step: all of them are in the rest's
//!   key (the bibite's 64-byte pose and its flags) or in the stamp (the time step and the world), so while the key holds, the step that is
//!   skipped would have handed back the same pose again.
//! - **A change of its damping alone** (SPEC-053 D7: an animated drag has new bits many times a second, and the damping is made of it) asks
//!   the same question again with the new damping: a corpse whose pose still comes back bit for bit stays asleep under a renewed key.
//! - **It is woken** before the step when any of the rest changes: the key (the build compares the pose, which the corpse's turn re-stamps every
//!   tick), the record's physics cache (a record changed outside its turn takes the slow path of the build, which wakes it), the box of any
//!   body of the step overlaps its own (a pair needs two overlapping boxes), or a joint names it (a holder's weld, a grab let go of).
//! - **Sleepers never overlap each other** nor a resting pellet (a corpse only falls asleep where no sleeper's box overlaps its own, and a
//!   pellet that rests over a sleeping corpse was in the step, with a box that woke it): so the bodies a woken corpse could pair with are all
//!   in the step already, and one round of waking finds every pair there is.
//!
//! **A sleeper is parked** (SPEC-059): its kept body (inactive), its invalid box and its static solver copy are by dense position and the
//! step leaves them alone, so the next build writes nothing for it while its rest holds: [`CorpseSleep::take_parked`] says which positions
//! hold those three entries already. The pose is still compared every tick (nobody says when a pose was written).
//!
//! The world is the same, bit for bit, as without the layer: the test `resting_corpses_leave_the_world_as_it_would_be_without_the_layer`.

use crate::math::Vec2;
use crate::physics as phys;
use crate::physics::Aabb;

/// How many `u32` words of the 64-byte pose make a rest's key: everything but `d1_size` and the stamp.
pub(super) const KEY_LEN: usize = 14;
/// The places of the linear and the angular damping in the key.
const KEY_DAMPING: std::ops::Range<usize> = 11..13;

/// Largest side of the grid in cells.
const MAX_GRID_SIDE: f32 = 512.0;
/// Smallest cell side in world units (a bibite is a few tens of units long).
const MIN_CELL: f32 = 64.0;
/// A corpse whose box covers more cells than this stays awake: the grid is for small things.
const MAX_SLEEPER_CELLS: i32 = 16;
/// A query box is widened by this much, so that rounding can never hide an overlap the broadphase would find.
const QUERY_MARGIN: f32 = 1e-3;

/// What the layer did over a run (for tests and the bench table).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CorpseSleepStats {
    /// Physics steps the layer took part in.
    pub ticks: u64,
    /// Corpse-steps left out (a sleeping corpse counted once per step it skipped).
    pub skipped: u64,
    /// Corpses that fell asleep.
    pub slept: u64,
    /// Sleepers woken by a change of their pose or record.
    pub changed: u64,
    /// Sleepers woken by the box of a body of the step, or by a joint.
    pub touched: u64,
    /// Corpses asleep now.
    pub asleep: usize,
    /// Bibites and corpses of the steps (dense positions), summed over them: what the two walks below would visit with no sleeper left out.
    pub positions: u64,
    /// Dense positions the build made a body, a box and a solver copy for, summed over the steps (SPEC-059).
    pub build_visits: u64,
    /// Records the write-back after the step worked on, summed over the steps (SPEC-059).
    pub after_visits: u64,
}

/// The state of a dense position in the build (see [`CorpseSleep`]).
pub(super) const AWAKE: u8 = 0;
/// Asleep and kept out of this step: the box is invalid.
pub(super) const ASLEEP: u8 = 1;
/// Was asleep, but its key no longer holds: in the step, and to be forgotten.
pub(super) const CHANGED: u8 = 2;
/// Asleep and kept out of this step, under a key that has an old damping: to be renewed ([`CorpseSleep::renew`]).
pub(super) const RENEWED: u8 = 3;

/// One resting corpse.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rest {
    /// The body's tag (the bibite's id: a newcomer in the slot is somebody else).
    pub(super) tag: u64,
    /// The pose words the rest holds for (see [`key_of`]) and the pose flags.
    pub(super) key: [u32; KEY_LEN],
    pub(super) flags: u16,
    /// The box the build made for the body (the one the step would use), and the `(sin, cos)` of its rotation.
    pub(super) boxed: phys::BodyBox,
    pub(super) sin: f32,
    pub(super) cos: f32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Rest {
    /// Whether the rest still holds for the body `tag` built from `pose` and `flags`: same bibite, same key, same flags.
    #[inline]
    pub(super) fn holds(&self, tag: u64, pose: &super::BodyMotion, flags: u16) -> bool {
        self.tag == tag && self.flags == flags && self.key == key_of(pose)
    }

    /// Whether the rest holds but for the damping.
    pub(super) fn holds_but_damping(&self, tag: u64, pose: &super::BodyMotion, flags: u16) -> bool {
        let key = key_of(pose);
        self.tag == tag
            && self.flags == flags
            && self.key[..KEY_DAMPING.start] == key[..KEY_DAMPING.start]
            && self.key[KEY_DAMPING.end..] == key[KEY_DAMPING.end..]
    }
}

/// The words of a bibite's pose that the motion of a free body reads: position, velocity, rotation, angular velocity, the pending force and
/// torque, mass, inertia, both dampings, and the collider generation (the centre of mass). `d1_size` and the stamp are left out.
pub(super) fn key_of(pose: &super::BodyMotion) -> [u32; KEY_LEN] {
    [
        pose.pos.x.to_bits(),
        pose.pos.y.to_bits(),
        pose.vel.x.to_bits(),
        pose.vel.y.to_bits(),
        pose.rot.to_bits(),
        pose.ang_vel.to_bits(),
        pose.pending_force.x.to_bits(),
        pose.pending_force.y.to_bits(),
        pose.pending_torque.to_bits(),
        pose.mass.to_bits(),
        pose.inertia.to_bits(),
        pose.linear_damping.to_bits(),
        pose.angular_damping.to_bits(),
        pose.colliders_gen,
    ]
}

fn overlaps(a: &Aabb, b: &Aabb) -> bool {
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

fn widened(aabb: &Aabb) -> Aabb {
    Aabb {
        min: aabb.min - Vec2::splat(QUERY_MARGIN),
        max: aabb.max + Vec2::splat(QUERY_MARGIN),
    }
}

/// The resting corpses, by record slot, with a grid of their boxes.
#[derive(Clone, Debug, Default)]
pub(crate) struct CorpseSleep {
    stamp: [u32; 2],
    enabled: bool,
    rests: Vec<Option<Rest>>,
    /// The slots asleep, in no particular order.
    listed: Vec<u32>,
    /// The boxes of the corpses that fell asleep since the bridge last asked (see [`Self::fresh`]).
    fresh: Vec<Aabb>,
    origin: f32,
    inv_cell: f32,
    side: i32,
    cells: Vec<Vec<(u32, Aabb)>>,
    occupied: Vec<u64>,
    stats: CorpseSleepStats,
    /// Per dense position of the last build: the tag of the sleeper whose entries the position holds, or 0.
    parked: Vec<u64>,
    /// Tests: the layer never puts anybody to sleep.
    #[cfg(test)]
    pub(super) off: bool,
}

impl CorpseSleep {
    pub(crate) fn stats(&self) -> CorpseSleepStats {
        CorpseSleepStats {
            asleep: self.listed.len(),
            ..self.stats
        }
    }

    /// Whether anybody is asleep.
    pub(super) fn any(&self) -> bool {
        !self.listed.is_empty()
    }

    /// The rest of the corpse in `slot`, when it sleeps.
    #[inline]
    pub(super) fn rest(&self, slot: usize) -> Option<&Rest> {
        self.rests.get(slot).and_then(Option::as_ref)
    }

    /// Brings the layer up to date at the start of a step: forgets everything when the time step or the world changed, and the
    /// sleepers whose slot no longer holds the same live bibite (`alive(slot, tag)`).
    pub(super) fn begin_tick(
        &mut self,
        stamp: [u32; 2],
        half_extent: f32,
        alive: impl Fn(usize, u64) -> bool,
    ) {
        self.stats.ticks += 1;
        if !self.enabled || self.stamp != stamp {
            let stats = self.stats;
            #[cfg(test)]
            let off = self.off;
            *self = Self::default();
            self.stats = stats;
            #[cfg(test)]
            {
                self.off = off;
            }
            self.enabled = true;
            self.stamp = stamp;
            let extent = (half_extent * 2.0 + 512.0).max(1.0);
            let cell = MIN_CELL.max(extent / MAX_GRID_SIDE);
            self.side = (extent / cell).ceil() as i32 + 1;
            self.origin = -(half_extent + 256.0);
            self.inv_cell = 1.0 / cell;
            self.cells = vec![Vec::new(); (self.side as usize) * (self.side as usize)];
            self.occupied = vec![0; self.cells.len().div_ceil(64)];
            return;
        }
        let mut index = 0;
        while index < self.listed.len() {
            let slot = self.listed[index] as usize;
            let tag = self.rests[slot].as_ref().map_or(0, |rest| rest.tag);
            if alive(slot, tag) {
                index += 1;
            } else {
                // (`forget` takes it off the list in place of `index`.)
                self.forget(slot);
            }
        }
    }

    /// The boxes of the corpses that fell asleep since [`Self::forget_fresh`].
    pub(super) fn fresh(&self) -> &[Aabb] {
        &self.fresh
    }

    pub(super) fn forget_fresh(&mut self) {
        self.fresh.clear();
    }

    fn is_occupied(&self, cell: usize) -> bool {
        (self.occupied[cell >> 6] >> (cell & 63)) & 1 == 1
    }

    fn set_occupied(&mut self, cell: usize, occupied: bool) {
        if occupied {
            self.occupied[cell >> 6] |= 1 << (cell & 63);
        } else {
            self.occupied[cell >> 6] &= !(1 << (cell & 63));
        }
    }

    fn cell_range(&self, aabb: &Aabb) -> (i32, i32, i32, i32) {
        let axis = |value: f32| {
            (((value - self.origin) * self.inv_cell).floor() as i32).clamp(0, self.side - 1)
        };
        (
            axis(aabb.min.x),
            axis(aabb.min.y),
            axis(aabb.max.x),
            axis(aabb.max.y),
        )
    }

    /// Appends to `found` the slots of the sleepers whose boxes could be paired by the broadphase with `aabb` (the box of a body of the
    /// step). Reads the grid only: a sleeper over several cells, or found for several boxes, comes more than once.
    pub(super) fn overlapping(&self, aabb: &Aabb, found: &mut Vec<u32>) {
        if self.listed.is_empty() || !aabb.min.is_finite() || !aabb.max.is_finite() {
            return;
        }
        let query = widened(aabb);
        let (x0, y0, x1, y1) = self.cell_range(&query);
        for cy in y0..=y1 {
            let row = (cy * self.side) as usize;
            for cx in x0..=x1 {
                let cell = row + cx as usize;
                if !self.is_occupied(cell) {
                    continue;
                }
                for &(slot, sleeper_aabb) in &self.cells[cell] {
                    if overlaps(&sleeper_aabb, &query) {
                        found.push(slot);
                    }
                }
            }
        }
    }

    /// Gives the sleeper in `slot` the key of its pose as it is now (its damping changed and the rest still holds).
    pub(super) fn renew(&mut self, slot: usize, pose: &super::BodyMotion) {
        if let Some(rest) = self.rests.get_mut(slot).and_then(Option::as_mut) {
            rest.key = key_of(pose);
        }
    }

    /// Forgets the sleeper in `slot` (it is in the step from now on); `touched` says whether a box or a joint woke it rather than a
    /// change of its own.
    pub(super) fn wake(&mut self, slot: usize, touched: bool) {
        if self.rest(slot).is_none() {
            return;
        }
        if touched {
            self.stats.touched += 1;
        } else {
            self.stats.changed += 1;
        }
        self.forget(slot);
    }

    fn forget(&mut self, slot: usize) {
        let Some(rest) = self.rests.get_mut(slot).and_then(Option::take) else {
            return;
        };
        for cy in rest.y0..=rest.y1 {
            let row = (cy * self.side) as usize;
            for cx in rest.x0..=rest.x1 {
                let index = row + cx as usize;
                let cell = &mut self.cells[index];
                if let Some(position) = cell.iter().position(|entry| entry.0 == slot as u32) {
                    cell.swap_remove(position);
                }
                let empty = cell.is_empty();
                self.set_occupied(index, !empty);
            }
        }
        if let Some(position) = self.listed.iter().position(|&s| s as usize == slot) {
            self.listed.swap_remove(position);
        }
    }

    /// Takes the parked tags for a build of `count` positions, of which only the first `valid` still hold what the last one wrote.
    /// Given back with [`Self::put_parked`].
    pub(super) fn take_parked(&mut self, valid: usize, count: usize) -> Vec<u64> {
        let mut parked = std::mem::take(&mut self.parked);
        parked.truncate(valid.min(count));
        parked.resize(count, 0);
        parked
    }

    /// Gives back the parked tags, as the step left them.
    pub(super) fn put_parked(&mut self, parked: Vec<u64>) {
        self.parked = parked;
    }

    /// Counts what the bridge walked in this step (see [`CorpseSleepStats`]).
    pub(super) fn count_walk(&mut self, positions: usize, build: usize, after: usize) {
        self.stats.positions += positions as u64;
        self.stats.build_visits += build as u64;
        self.stats.after_visits += after as u64;
    }

    /// Counts the sleepers left out of this step.
    pub(super) fn count_skipped(&mut self, count: usize) {
        self.stats.skipped += count as u64;
    }

    /// Puts the corpse in `slot` to sleep with `rest` (its box valid), unless its box overlaps another sleeper's or `blocked` says a
    /// resting pellet's overlaps it. Returns whether it sleeps.
    pub(super) fn settle(
        &mut self,
        slot: usize,
        mut rest: Rest,
        blocked: impl FnOnce(&Aabb) -> bool,
    ) -> bool {
        #[cfg(test)]
        if self.off {
            return false;
        }
        if !self.enabled || !rest.boxed.valid {
            return false;
        }
        let aabb = rest.boxed.aabb;
        if !aabb.min.is_finite() || !aabb.max.is_finite() {
            return false;
        }
        let (x0, y0, x1, y1) = self.cell_range(&aabb);
        if (x1 - x0 + 1) * (y1 - y0 + 1) > MAX_SLEEPER_CELLS {
            return false;
        }
        let query = widened(&aabb);
        let (qx0, qy0, qx1, qy1) = self.cell_range(&query);
        for cy in qy0..=qy1 {
            let row = (cy * self.side) as usize;
            for cx in qx0..=qx1 {
                let cell = row + cx as usize;
                if self.is_occupied(cell)
                    && self.cells[cell]
                        .iter()
                        .any(|(_, other)| overlaps(other, &query))
                {
                    return false;
                }
            }
        }
        if blocked(&aabb) {
            return false;
        }
        (rest.x0, rest.y0, rest.x1, rest.y1) = (x0, y0, x1, y1);
        if self.rests.len() <= slot {
            self.rests.resize(slot + 1, None);
        }
        for cy in y0..=y1 {
            let row = (cy * self.side) as usize;
            for cx in x0..=x1 {
                let cell = row + cx as usize;
                self.cells[cell].push((slot as u32, aabb));
                self.set_occupied(cell, true);
            }
        }
        self.fresh.push(aabb);
        self.rests[slot] = Some(rest);
        self.listed.push(slot as u32);
        self.stats.slept += 1;
        true
    }

    /// A rest for a corpse whose box and rotation are given (the cells are filled in by [`Self::settle`]).
    pub(super) fn new_rest(
        tag: u64,
        key: [u32; KEY_LEN],
        flags: u16,
        boxed: phys::BodyBox,
        sin: f32,
        cos: f32,
    ) -> Rest {
        Rest {
            tag,
            key,
            flags,
            boxed,
            sin,
            cos,
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        }
    }
}
