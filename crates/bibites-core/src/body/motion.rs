//! The motion column of the bibites (SPEC-077, D5): one 64-byte row per slot of the store, the only home of where a body is, how it
//! moves, what pushes it and the rigid body it moves as. A [`BibiteRecord`] holds none of it: code that needs a bibite's organs and
//! its motion receives both.
//!
//! A row also carries a short summary of its record (`d1_size`, `colliders_gen`, and the slot's flags in
//! `BibiteStore::pose_flags`), so that the physics build, the spatial hash and the viewer's culling do not have to open the record.
//! The record owns those; [`BodyMotion::describe`] writes the summary and the flags say whether it holds.

use super::*;

/// Maximum number of targets a bibite mouth can hold simultaneously (matches `BibiteRecord::held_targets`).
pub(super) const MAX_HELD_TARGETS: u8 = 10;

/// Bitmask for `n_held_targets` (0..=10) inside `BibiteStore::pose_flags`.
pub(super) const POSE_HELD_MASK: u16 = 0x00FF;
/// Bit flag for `BibiteRecord::cached_wants_grab` inside `BibiteStore::pose_flags`.
pub(super) const POSE_WANTS_GRAB: u16 = 1 << 8;
/// Bit flag for `BibiteRecord::is_corpse` inside `BibiteStore::pose_flags`.
pub(super) const POSE_IS_CORPSE: u16 = 1 << 9;
/// Bit flag meaning that the row's summary (`d1_size`, `colliders_gen` and the flags above) is the record's (cleared by any mutable
/// borrow of the record from outside a turn, so that readers ask the record instead).
pub(super) const POSE_SUMMARY_VALID: u16 = 1 << 10;
/// Bit flag: the record holds something of a physics step (contacts of the last one, or a target in the mouth) that the next step has to
/// bring up to date even if nothing touches the bibite.
pub(super) const POSE_STEP_MARKS: u16 = 1 << 11;

/// The motion and the rigid body of one bibite: a row of the store's motion column, one cache line.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(64))]
pub struct BodyMotion {
    /// Position.
    pub pos: Vec2,
    /// Velocity.
    pub vel: Vec2,
    /// Rotation (radians).
    pub rot: f32,
    /// Angular velocity (rad/s).
    pub ang_vel: f32,
    /// Movement force for the next physics step.
    pub pending_force: Vec2,
    /// Movement torque for the next physics step.
    pub pending_torque: f32,
    /// `body.mass` including mass-bearing organs (g).
    pub mass: f32,
    /// `rb2d.inertia` (mass·u²).
    pub inertia: f32,
    /// `rb2d.linearDamping`.
    pub linear_damping: f32,
    /// `rb2d.angularDamping`.
    pub angular_damping: f32,
    /// Summary: the record's `derived.d1_size`.
    pub(super) d1_size: f32,
    /// The epoch of the body tick whose turn left the rigid body here, and the geometry copies in the record's `derived`, as the
    /// physics body and the sweep after the step want them; `0`, or an older epoch, when anything may have touched the bibite since
    /// (see [`BibiteRecord::refresh_physics_cache`]).
    pub(super) phys_stamp: u32,
    /// Summary: the record's `colliders_gen`.
    pub(super) colliders_gen: u32,
}

const _: () = assert!(std::mem::size_of::<BodyMotion>() == 64);

impl BodyMotion {
    /// The rigid body, as the last turn or the last step left it.
    #[must_use]
    pub fn rigid_body(&self) -> RigidBodyProperties {
        RigidBodyProperties {
            mass: self.mass,
            inertia: self.inertia,
            linear_damping: self.linear_damping,
            angular_damping: self.angular_damping,
        }
    }

    /// Replaces the rigid body.
    pub(super) fn set_rigid_body(&mut self, rb: RigidBodyProperties) {
        self.mass = rb.mass;
        self.inertia = rb.inertia;
        self.linear_damping = rb.linear_damping;
        self.angular_damping = rb.angular_damping;
    }

    /// Writes the summary of `record` into the row and its flags.
    #[inline(always)]
    pub(super) fn describe(&mut self, flags: &mut u16, record: &BibiteRecord) {
        self.d1_size = record.derived.d1_size;
        self.colliders_gen = record.colliders_gen;
        *flags = summary_flags(record);
    }
}

/// The flags of a slot whose summary holds.
#[inline(always)]
pub(super) fn summary_flags(record: &BibiteRecord) -> u16 {
    let mut flags = POSE_SUMMARY_VALID | (u16::from(record.n_held_targets) & POSE_HELD_MASK);
    if record.cached_wants_grab {
        flags |= POSE_WANTS_GRAB;
    }
    if record.is_corpse {
        flags |= POSE_IS_CORPSE;
    }
    if record.last_contact_count != 0
        || record.n_prev_contact_tags != 0
        || record.n_mouth_targets != 0
    {
        flags |= POSE_STEP_MARKS;
    }
    flags
}

impl BibiteStore {
    /// The motion of a bibite.
    pub fn motion(&self, id: BibiteId) -> Option<&BodyMotion> {
        self.slot_of(id).map(|slot| &self.motions[slot])
    }

    /// The motion of a bibite, to change it. The rigid body is worked out again before the next step.
    pub fn motion_mut(&mut self, id: BibiteId) -> Option<&mut BodyMotion> {
        self.get_with_motion_mut(id).map(|(_, motion)| motion)
    }

    /// The motion and the 1-D size of a bibite, for the scans that look at many and keep few: the record is not opened while the
    /// summary holds.
    pub(crate) fn motion_and_size(&self, id: BibiteId) -> Option<(&BodyMotion, f32)> {
        let slot = id.handle().slot() as usize;
        if self.generations.get(slot) != Some(&id.handle().generation())
            || self.dense_pos.get(slot).is_none_or(|at| *at == u32::MAX)
        {
            return None;
        }
        let motion = &self.motions[slot];
        let d1_size = if self.pose_flags[slot] & POSE_SUMMARY_VALID != 0 {
            motion.d1_size
        } else {
            self.records[slot].as_ref()?.derived.d1_size
        };
        Some((motion, d1_size))
    }

    /// The record of a bibite and its motion.
    pub fn get_with_motion(&self, id: BibiteId) -> Option<(&BibiteRecord, &BodyMotion)> {
        let slot = self.slot_of(id)?;
        Some((self.records[slot].as_ref()?, &self.motions[slot]))
    }

    /// The record of a bibite and its motion, to change them (see [`BibiteStore::get_mut`]).
    pub fn get_with_motion_mut(
        &mut self,
        id: BibiteId,
    ) -> Option<(&mut BibiteRecord, &mut BodyMotion)> {
        let slot = self.slot_of(id)?;
        self.touch_summary(slot);
        self.pose_flags[slot] = 0;
        let motion = &mut self.motions[slot];
        // Whatever the caller does, the physics cache is not known to hold afterwards (see `refresh_physics_cache`).
        motion.phys_stamp = 0;
        let record = self.records[slot].as_mut()?;
        record.cached_outputs_valid = false;
        Some((record, motion))
    }

    /// Dense iteration over `(id, record, motion)`.
    pub fn iter_with_motion(
        &self,
    ) -> impl Iterator<Item = (BibiteId, &BibiteRecord, &BodyMotion)> + '_ {
        self.dense.iter().map(move |slot| {
            let slot = *slot as usize;
            (
                self.id_at_slot(slot),
                self.records[slot].as_ref().unwrap(),
                &self.motions[slot],
            )
        })
    }

    /// Visits every live bibite's `(id, pos, 4.5 * d1_size)` in dense order from the motion column (the size comes from the record
    /// only when the summary does not hold), avoiding record cache misses during
    /// [`crate::world::World::refresh_bibite_hash`].
    pub(crate) fn for_each_hash_place(&self, mut f: impl FnMut(BibiteId, Vec2, f32)) {
        for &slot in &self.dense {
            let slot = slot as usize;
            let motion = &self.motions[slot];
            let summarized = self.pose_flags[slot] & POSE_SUMMARY_VALID != 0;
            #[cfg(test)]
            assert!(
                !summarized
                    || self.records[slot].as_ref().is_some_and(|record| record
                        .derived
                        .d1_size
                        .to_bits()
                        == motion.d1_size.to_bits()),
                "the size in the summary of slot {slot} is not the record's"
            );
            let d1_size = if summarized {
                motion.d1_size
            } else if let Some(record) = self.records[slot].as_ref() {
                record.derived.d1_size
            } else {
                continue;
            };
            f(self.id_at_slot(slot), motion.pos, 4.5 * d1_size);
        }
    }

    /// Visits every live bibite whose conservative bounding box overlaps `[view_min, view_max]`
    /// in dense order. Off-screen bibites are rejected from the motion column, without touching their records.
    pub fn for_each_visible_render(
        &self,
        view_min: Vec2,
        view_max: Vec2,
        radius_scale: f32,
        mut f: impl FnMut(BibiteId, &BibiteRecord, &BodyMotion),
    ) {
        for &slot in &self.dense {
            let slot = slot as usize;
            let motion = &self.motions[slot];
            if self.pose_flags[slot] & POSE_SUMMARY_VALID != 0 {
                let d1 = motion.d1_size;
                if !d1.is_finite() || d1 <= 0.0 {
                    continue;
                }
                let r = d1 * radius_scale;
                if motion.pos.x + r < view_min.x
                    || motion.pos.x - r > view_max.x
                    || motion.pos.y + r < view_min.y
                    || motion.pos.y - r > view_max.y
                {
                    continue;
                }
            }
            if let Some(record) = self.records[slot].as_ref() {
                f(self.id_at_slot(slot), record, motion);
            }
        }
    }
}
