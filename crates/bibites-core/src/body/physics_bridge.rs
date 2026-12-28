use super::*;

/// The physics step's events cut into one row of items per bibite body: what the sweep after the step reads.
///
/// An item is `event number << 1 | side` (side 0: the bibite is body A of the event, side 1: body B). The items of a row are in
/// the order of the events, the order the events were walked in one by one, so a record sees its events as it always did. A row
/// is a linked list: `head[i]` is the first item of bibite body `i` (or [`NO_ITEM`]), `next[item]` the one after it. (Counting
/// the events into rows needed a prefix sum over every body, and almost no body has an event.)
#[derive(Clone, Debug, Default)]
pub(super) struct BridgeRows {
    pub(super) contact_head: Vec<u32>,
    pub(super) contact_next: Vec<u32>,
    /// The same for the triggers whose sensor is on the bibite's body.
    pub(super) trigger_head: Vec<u32>,
    pub(super) trigger_next: Vec<u32>,
    /// Dense index of every record slot (`u32::MAX`: no live bibite), for the sweep over slot ranges.
    pub(super) rank: Vec<u32>,
}

/// The collider pairs that touched in a step: only asked about (never walked), and asked about for every contact of every step.
pub(super) type CollisionSet =
    std::collections::HashSet<(u64, u64, u8, u8), std::hash::BuildHasherDefault<FastHasher>>;

/// A fast hasher for the keys of [`CollisionSet`]: the standard one costs more than the rest of the loop it is used in. The
/// sets are only asked whether they hold a key, so the hash does not decide anything but speed.
#[derive(Clone, Copy, Default)]
pub(super) struct FastHasher(u64);

impl FastHasher {
    #[inline]
    pub(super) fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl std::hash::Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.add(u64::from(*byte));
        }
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.add(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }
}

/// The end of a row of [`BridgeRows`].
pub(super) const NO_ITEM: u32 = u32::MAX;

impl BridgeRows {
    /// Cuts the events into rows; `bibite_count` bodies (the first of the step) have one.
    pub(super) fn cut(
        &mut self,
        bibite_count: usize,
        contacts: &[phys::ContactEvent],
        triggers: &[phys::TriggerEvent],
    ) {
        cut_rows(
            bibite_count,
            contacts,
            |contact| [Some(contact.body_a), Some(contact.body_b)],
            &mut self.contact_head,
            &mut self.contact_next,
        );
        cut_rows(
            bibite_count,
            triggers,
            |trigger| {
                [
                    trigger.sensor_a.then_some(trigger.body_a),
                    trigger.sensor_b.then_some(trigger.body_b),
                ]
            },
            &mut self.trigger_head,
            &mut self.trigger_next,
        );
    }
}

/// Links the events that name each of the first `count` bodies into rows: the events are walked backwards and each item is put
/// at the head of its row, so a row reads in the order of the events (and, within an event, side 0 before side 1).
pub(super) fn cut_rows<E>(
    count: usize,
    events: &[E],
    sides: impl Fn(&E) -> [Option<usize>; 2],
    head: &mut Vec<u32>,
    next: &mut Vec<u32>,
) {
    head.clear();
    head.resize(count, NO_ITEM);
    next.clear();
    next.resize(events.len() * 2, NO_ITEM);
    for (number, event) in events.iter().enumerate().rev() {
        let bodies = sides(event);
        for side in (0..2usize).rev() {
            if let Some(body) = bodies[side]
                && body < count
            {
                let item = ((number as u32) << 1) | side as u32;
                next[item as usize] = head[body];
                head[body] = item;
            }
        }
    }
}

/// What the sweep after the physics step shares between the records (read only).
pub(super) struct AfterStep<'a> {
    /// Per dense position: `corpse_sleep::ASLEEP` for a corpse the step left out (its record is left as it is).
    pub(super) asleep: &'a [u8],
    pub(super) bodies: &'a [phys::PhysicsBody],
    /// Where the step left every body (the bibites' bodies were not written back).
    pub(super) solver: &'a [phys::SolverBody],
    pub(super) contacts: &'a [phys::ContactEvent],
    pub(super) triggers: &'a [phys::TriggerEvent],
    pub(super) rows: &'a BridgeRows,
    /// Bodies `0..bibite_count` are bibites, `bibite_count..pellet_end` pellets, the rest eggs.
    pub(super) bibite_count: usize,
    pub(super) pellet_end: usize,
    pub(super) settings: &'a SimSettings,
    /// The epoch of the body tick: a row stamped with it has its rigid body, and the record its sizes, already.
    pub(super) epoch: u32,
    /// By dense position: the bodies the step never made (SPEC-077, D6), which move here, and the parts of all.
    pub(super) unmade: &'a [phys::Unmade],
    pub(super) parts: &'a [phys::BodyParts],
    pub(super) config: &'a phys::PhysicsConfig,
    pub(super) dt: f32,
    /// How far from the centre the world wraps a point (`None`: it does not).
    pub(super) wrap_from: Option<f32>,
}

impl AfterStep<'_> {
    /// Where the step ends for bibite body `index`: what the solver left, or the free motion of a body the step never made.
    #[inline]
    fn pose(&self, index: usize, motion: &BodyMotion) -> BridgePose {
        let unmade = self.unmade[index];
        if unmade.pending {
            BridgePose::of(&free_step(
                motion,
                self.parts[index].com,
                unmade.turn,
                self.config,
                self.dt,
            ))
        } else {
            BridgePose::of(&self.solver[index])
        }
    }

    /// Whether the step leaves nothing to do to the record of bibite body `index` but its motion: nothing touched it or its mouth, nothing
    /// did before (the row's summary says so), its rigid body is in the column and `pose`, where it ends, is not one the world wraps.
    #[inline]
    fn motion_only(
        &self,
        index: usize,
        motion: &BodyMotion,
        flags: u16,
        pose: &BridgePose,
    ) -> bool {
        motion.phys_stamp == self.epoch
            && flags & (POSE_SUMMARY_VALID | POSE_STEP_MARKS) == POSE_SUMMARY_VALID
            && self.rows.contact_head[index] == NO_ITEM
            && self.rows.trigger_head[index] == NO_ITEM
            // (A bibite wraps from the threshold on, less its own length; one of no known size is left to the record.)
            && self
                .wrap_from
                .is_none_or(|from| motion.d1_size >= 0.0 && pose.pos.length() < from)
    }

    /// What the step leaves to do to bibite body `index`, in `slot`: to its motion, and to its record when there is any.
    #[inline]
    fn settle(
        &self,
        (slot, index): (u32, usize),
        entry: &mut Option<BibiteRecord>,
        motion: &mut BodyMotion,
        flags: &mut u16,
        out: &mut SweptStretch,
    ) {
        let pose = self.pose(index, motion);
        if self.motion_only(index, motion, *flags, &pose) {
            #[cfg(test)]
            assert_eq!(
                Some(*flags),
                entry.as_ref().map(summary_flags),
                "the summary of slot {slot} is not its record's"
            );
            out.visits += 1;
            if land(motion, pose) {
                out.lost.push(index as u32);
            }
            return;
        }
        let Some(record) = entry.as_mut() else {
            return;
        };
        debug_assert_eq!(record.id.handle().slot(), slot);
        out.visits += 1;
        if after_step(record, motion, index, pose, self) {
            out.lost.push(index as u32);
        }
        motion.describe(flags, record);
        if record.n_mouth_targets > 0 {
            out.mouthed.push(slot);
        }
    }
}

/// The step of a body that nothing holds, worked out from its row of motion (SPEC-077, D6): what the solver would have left of it.
#[inline]
fn free_step(
    motion: &BodyMotion,
    com: Vec2,
    turn: (f32, f32),
    config: &phys::PhysicsConfig,
    dt: f32,
) -> phys::SolverBody {
    let drive = phys::Drive {
        pos: motion.pos,
        rot: motion.rot,
        vel: motion.vel,
        ang_vel: motion.ang_vel,
        inv_mass: phys::inverse(motion.mass.max(0.000_1)),
        inv_inertia: phys::inverse(motion.inertia.max(0.000_1)),
        linear_damping: motion.linear_damping,
        angular_damping: motion.angular_damping,
        force: motion.pending_force,
        torque: motion.pending_torque,
    };
    phys::free_motion(phys::SolverBody::from_drive(&drive, com, turn), config, dt)
}

/// `BibitePropulsion.cs:298-306`: the wrap is the `else` of the shade avoidance branch (which always wins beyond the wrap radius).
fn wraps_world(settings: &SimSettings) -> bool {
    settings.scenario.world_wrapping
        && settings.scenario.shade_outside_of_bounds
        && !settings.scenario.shade_avoidance
}

/// Everything the physics step leaves to do to the record of bibite body `index`, in the order the serial bridge did it: the
/// contact counters of the last step and the tags it touched (for the enter events of the next one), the pose and the rigid-body
/// cache from the body, and the mouth's target list from the triggers. Reads and writes this record only.
///
/// Returns whether the step left the bibite with a pose that is not a number (see [`write_back_bibite_pose`]).
pub(super) fn after_step(
    record: &mut BibiteRecord,
    motion: &mut BodyMotion,
    index: usize,
    pose: BridgePose,
    after: &AfterStep<'_>,
) -> bool {
    // A sleeping corpse had no contact, no trigger and no motion when it fell asleep, and the step it was left out of would have
    // handed it back the same (see `corpse_sleep`): there is nothing to write.
    if after.asleep.get(index) == Some(&corpse_sleep::ASLEEP) {
        return false;
    }
    // The counters and sums of the last step are set together (a contact sets the count and the rest in the same turn), so with
    // none counted they are all zero already.
    if record.last_contact_count != 0 {
        record.last_contact_count = 0;
        record.last_contact_impulse = 0.0;
        record.last_contact_bibite = 0;
        record.last_contact_pellet = 0;
        record.last_contact_egg = 0;
        record.last_contact_collider = [0; 3];
        record.last_contact_enter_count = 0;
        record.last_contact_enter_impulse = 0.0;
    }
    let mut current_tags = [0u64; 8];
    let mut current_count = 0usize;
    let rows = after.rows;
    let mut item = rows.contact_head[index];
    let touched = item != NO_ITEM;
    while item != NO_ITEM {
        let current = item;
        item = rows.contact_next[current as usize];
        let item = current;
        let contact = &after.contacts[(item >> 1) as usize];
        let (other_index, collider_index) = if item & 1 == 0 {
            (contact.body_b, contact.collider_a as usize)
        } else {
            (contact.body_a, contact.collider_b as usize)
        };
        let other_tag = after
            .bodies
            .get(other_index)
            .map(|body| body.tag)
            .unwrap_or(u64::MAX);
        record.last_contact_count = record.last_contact_count.saturating_add(1);
        record.last_contact_impulse += contact.normal_impulse.abs();
        if collider_index < record.last_contact_collider.len() {
            record.last_contact_collider[collider_index] =
                record.last_contact_collider[collider_index].saturating_add(1);
        }
        if other_index < after.bibite_count {
            record.last_contact_bibite = record.last_contact_bibite.saturating_add(1);
        } else if other_index < after.pellet_end {
            record.last_contact_pellet = record.last_contact_pellet.saturating_add(1);
        } else {
            record.last_contact_egg = record.last_contact_egg.saturating_add(1);
        }
        if !record.prev_contact_tags[..record.n_prev_contact_tags as usize].contains(&other_tag) {
            record.last_contact_enter_count = record.last_contact_enter_count.saturating_add(1);
            record.last_contact_enter_impulse += contact.normal_impulse.abs();
        }
        if current_count < current_tags.len() && !current_tags[..current_count].contains(&other_tag)
        {
            current_tags[current_count] = other_tag;
            current_count += 1;
        }
    }
    // A bibite with no contact now and none before has nothing to forget: the list is zeroes already.
    if touched || record.n_prev_contact_tags != 0 {
        record.prev_contact_tags = [0; 8];
        record.prev_contact_tags[..current_count].copy_from_slice(&current_tags[..current_count]);
        record.n_prev_contact_tags = current_count as u8;
    }
    // Write the pose back (a bibite's body is always active and dynamic; the step's `write-back` skips the bibites completely).
    let cache_valid = motion.phys_stamp == after.epoch;
    let lost = write_back_bibite_pose(
        record,
        motion,
        pose,
        &after.bodies[index],
        after.settings,
        cache_valid,
    );
    // Mouth trigger lists from sensor overlaps. A trigger event is emitted once per collider pair, but a sensor-sensor pair
    // (mouth vs mouth) belongs to both bodies: each sensor adds the other body as a target.
    let mut item = rows.trigger_head[index];
    let triggered = item != NO_ITEM;
    while item != NO_ITEM {
        let current = item;
        item = rows.trigger_next[current as usize];
        let item = current;
        let trigger = &after.triggers[(item >> 1) as usize];
        record.push_mouth_target(if item & 1 == 0 {
            trigger.tag_b
        } else {
            trigger.tag_a
        });
    }
    // With no target before and no trigger now there is nothing to prune (`mouth.n_in_mouth` is zero with the count).
    if triggered || record.n_mouth_targets != 0 {
        record.prune_mouth_targets();
    }
    lost
}

/// The serial loops that [`after_step`] and its sweep replaced, as they were, on a copy of the records (tests compare the two).
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn after_step_reference(
    records: &mut [Option<BibiteRecord>],
    motions: &mut [BodyMotion],
    ids: &[BibiteId],
    bodies: &[phys::PhysicsBody],
    contacts: &[phys::ContactEvent],
    triggers: &[phys::TriggerEvent],
    pellet_end: usize,
    settings: &SimSettings,
) {
    let slot = |id: &BibiteId| id.handle().slot() as usize;
    for id in ids {
        if let Some(record) = records[slot(id)].as_mut() {
            record.last_contact_count = 0;
            record.last_contact_impulse = 0.0;
            record.last_contact_bibite = 0;
            record.last_contact_pellet = 0;
            record.last_contact_egg = 0;
            record.last_contact_collider = [0; 3];
            record.last_contact_enter_count = 0;
            record.last_contact_enter_impulse = 0.0;
        }
    }
    let mut current_tags = vec![[0u64; 8]; ids.len()];
    let mut current_counts = vec![0u8; ids.len()];
    for contact in contacts {
        for (self_index, other_index) in [
            (contact.body_a, contact.body_b),
            (contact.body_b, contact.body_a),
        ] {
            if self_index >= ids.len() {
                continue;
            }
            let other_tag = bodies
                .get(other_index)
                .map(|body| body.tag)
                .unwrap_or(u64::MAX);
            let Some(record) = records[slot(&ids[self_index])].as_mut() else {
                continue;
            };
            record.last_contact_count = record.last_contact_count.saturating_add(1);
            record.last_contact_impulse += contact.normal_impulse.abs();
            let collider_index = if self_index == contact.body_a {
                contact.collider_a as usize
            } else {
                contact.collider_b as usize
            };
            if collider_index < record.last_contact_collider.len() {
                record.last_contact_collider[collider_index] =
                    record.last_contact_collider[collider_index].saturating_add(1);
            }
            if other_index < ids.len() {
                record.last_contact_bibite = record.last_contact_bibite.saturating_add(1);
            } else if other_index < pellet_end {
                record.last_contact_pellet = record.last_contact_pellet.saturating_add(1);
            } else {
                record.last_contact_egg = record.last_contact_egg.saturating_add(1);
            }
            if !record.prev_contact_tags[..record.n_prev_contact_tags as usize].contains(&other_tag)
            {
                record.last_contact_enter_count = record.last_contact_enter_count.saturating_add(1);
                record.last_contact_enter_impulse += contact.normal_impulse.abs();
            }
            let count = current_counts[self_index] as usize;
            if count < current_tags[self_index].len()
                && !current_tags[self_index][..count].contains(&other_tag)
            {
                current_tags[self_index][count] = other_tag;
                current_counts[self_index] += 1;
            }
        }
    }
    for (self_index, id) in ids.iter().enumerate() {
        if let Some(record) = records[slot(id)].as_mut() {
            let count = current_counts[self_index] as usize;
            record.prev_contact_tags = [0; 8];
            record.prev_contact_tags[..count].copy_from_slice(&current_tags[self_index][..count]);
            record.n_prev_contact_tags = count as u8;
        }
    }
    for (index, id) in ids.iter().enumerate() {
        if let Some(record) = records[slot(id)].as_mut() {
            let body = &bodies[index];
            let pose = BridgePose {
                pos: body.pos,
                rot: body.rot,
                vel: body.vel,
                ang_vel: body.ang_vel,
            };
            let motion = &mut motions[slot(id)];
            let _ = write_back_bibite_pose(record, motion, pose, body, settings, false);
        }
    }
    for trigger in triggers {
        let mut add_target = |bibite_index: usize, other_tag: u64| {
            if bibite_index >= ids.len() {
                return;
            }
            if let Some(record) = records[slot(&ids[bibite_index])].as_mut() {
                record.push_mouth_target(other_tag);
            }
        };
        if trigger.sensor_a {
            add_target(trigger.body_a, trigger.tag_b);
        }
        if trigger.sensor_b {
            add_target(trigger.body_b, trigger.tag_a);
        }
    }
    for id in ids {
        if let Some(record) = records[slot(id)].as_mut() {
            record.prune_mouth_targets();
        }
    }
}

/// Every field the sweep after the step writes, as bits (tests compare records with it).
#[cfg(test)]
pub(super) fn bridge_trace(record: &BibiteRecord, motion: &BodyMotion) -> Vec<u64> {
    let f = |value: f32| u64::from(value.to_bits());
    let mut trace = vec![
        f(motion.pos.x),
        f(motion.pos.y),
        f(motion.rot),
        f(motion.vel.x),
        f(motion.vel.y),
        f(motion.ang_vel),
        f(motion.pending_force.x),
        f(motion.pending_force.y),
        f(motion.pending_torque),
        f(motion.mass),
        f(motion.inertia),
        f(motion.linear_damping),
        f(motion.angular_damping),
        f(record.derived.d1_size),
        f(record.derived.d2_size),
        f(record.derived.base_body_area),
        f(record.derived.body_length),
        u64::from(record.last_contact_count),
        f(record.last_contact_impulse),
        u64::from(record.last_contact_bibite),
        u64::from(record.last_contact_pellet),
        u64::from(record.last_contact_egg),
        u64::from(record.last_contact_collider[0]),
        u64::from(record.last_contact_collider[1]),
        u64::from(record.last_contact_collider[2]),
        u64::from(record.last_contact_enter_count),
        f(record.last_contact_enter_impulse),
        u64::from(record.n_prev_contact_tags),
        u64::from(record.n_mouth_targets),
        record.mouth.n_in_mouth as u64,
    ];
    trace.extend(record.prev_contact_tags);
    trace.extend(record.mouth_targets);
    trace.extend(record.mouth_target_ages.iter().map(|age| u64::from(*age)));
    trace
}

/// Where the step left a bibite.
#[derive(Clone, Copy)]
pub(super) struct BridgePose {
    pub(super) pos: Vec2,
    pub(super) rot: f32,
    pub(super) vel: Vec2,
    pub(super) ang_vel: f32,
}

impl From<BridgePose> for PelletPose {
    fn from(pose: BridgePose) -> Self {
        Self {
            pos: pose.pos,
            velocity: pose.vel,
            rotation: pose.rot,
            angular_velocity: pose.ang_vel,
        }
    }
}

impl BridgePose {
    /// Of a body the solver, or its free motion, is done with (its origin, from the centre of mass the solver works on).
    #[inline]
    fn of(solved: &phys::SolverBody) -> Self {
        Self {
            pos: solved.own_position(),
            rot: solved.rot,
            vel: solved.vel,
            ang_vel: solved.ang_vel,
        }
    }
}

/// Writes the pose of the step into a row of motion, whose pushes are spent. Returns `true` when the pose is not a number (see
/// [`write_back_bibite_pose`]): the bibite stays where it was, at rest.
#[inline]
fn land(motion: &mut BodyMotion, pose: BridgePose) -> bool {
    // One test for the six numbers: a NaN or an infinity in any of them makes the sum one (and a sum of finite poses overflows only
    // at 1e38 units, a pose that is lost as well).
    let lost =
        !(pose.pos.x + pose.pos.y + pose.rot + pose.vel.x + pose.vel.y + pose.ang_vel).is_finite();
    if lost {
        motion.vel = Vec2::ZERO;
        motion.ang_vel = 0.0;
    } else {
        motion.pos = pose.pos;
        motion.rot = pose.rot;
        motion.vel = pose.vel;
        motion.ang_vel = pose.ang_vel;
    }
    motion.pending_force = Vec2::ZERO;
    motion.pending_torque = 0.0;
    lost
}

/// Writes the pose of the step into the motion column. `cache_valid`: the turn left the rigid body and the geometry copies
/// as the body has them (see [`BibiteRecord::refresh_physics_cache`]), so they are not written again.
///
/// Returns `true` when the pose the step left is not a number (a position, a rotation or a speed that is NaN or infinite): it is not
/// written (the bibite keeps its last pose and stands still) and the caller kills the bibite. A body with a NaN pose stays NaN for
/// good (every number made from it is), touches nothing and is touched by nothing, so it can neither eat nor be eaten nor be hurt,
/// and the eggs it lays are born at NaN: in the glitch save of 2026-11-13 such bibites had made 257,000 more.
pub(super) fn write_back_bibite_pose(
    record: &mut BibiteRecord,
    motion: &mut BodyMotion,
    pose: BridgePose,
    body: &phys::PhysicsBody,
    settings: &SimSettings,
    cache_valid: bool,
) -> bool {
    let lost = land(motion, pose);
    if !cache_valid {
        // The bridge already built this rigid body; publish the current cache here
        // instead of rebuilding it at the end of every body tick.
        motion.set_rigid_body(RigidBodyProperties {
            mass: body.mass,
            inertia: body.inertia,
            linear_damping: body.linear_damping,
            angular_damping: body.angular_damping,
        });
        record.sync_derived_geometry();
    }
    record.age_mouth_targets();
    // The wrap only moves `rb.position`, keeping velocity.
    if wraps_world(settings) {
        let sim_size = settings.independents.simulation_size;
        if let Some(wrapped) =
            world_wrap_position(motion.pos, record.body.geometry.body_length, sim_size)
        {
            motion.pos = wrapped;
        }
    }
    lost
}

/// The place of the pellet `id` in `ids`, the pellets of the step in dense order (every one of them live): the answer of a search through
/// the list from the front, found by halving it, since a holder asks for each pellet it holds and a world with thousands of grabbers and
/// tens of thousands of awake pellets made those searches the most expensive thing the bridge did. A stale id (its slot holds a newer
/// pellet) is not in the list, as before.
/// One weld of the physics build: the frame the weld keeps (`(held tag, holder tag, anchor, angle)`), the weld for the step, and
/// `(held body, holder, held tag)` for the sweep after it.
#[derive(Clone, Copy)]
pub(super) struct HeldWeld {
    pub(super) frame: (u64, u64, Vec2, f32),
    pub(super) weld: phys::WeldDef,
    pub(super) info: (u32, BibiteId, u64),
}

// (The physics build works the welds out on the pool from a quarter of `ParallelGates::records` holders (64 with the default sizes), and makes
// the promoted sleepers' bodies there from `records` of them (256).)

#[inline]
pub(super) fn pellet_offset(slot_offsets: &[u32], ids: &[PelletId], id: PelletId) -> Option<usize> {
    let slot = id.handle().slot() as usize;
    let found = slot_offsets.get(slot).copied().and_then(|at| {
        let at = at as usize;
        (ids.get(at) == Some(&id)).then_some(at)
    });
    #[cfg(test)]
    assert_eq!(
        found,
        ids.iter().position(|other| *other == id),
        "pellet_body_offset disagrees with linear lookup"
    );
    found
}

/// The physics body of one pellet (`None` when the id is not in the store).
pub(super) fn build_pellet_physics_body(
    pellets: &PelletStore,
    id: PelletId,
    settings: &SimSettings,
) -> Option<phys::PhysicsBody> {
    let view = pellets.get(id)?;
    let scale = (view.amount / 20.0).max(0.0).sqrt();
    let radius = phys::prefab::PELLET_CIRCLE_RADIUS * scale;
    let density = pellets.materials().get(view.material).mass_density;
    let mass = (view.amount * density).max(0.000_1);
    let mut body = phys::PhysicsBody::new_dynamic(
        pellet_tag(id),
        phys::LAYER_PELLETS,
        mass,
        mass * 0.5 * radius * radius,
    );
    let pose = pellets.pose(id).unwrap_or_default();
    body.pos = pose.pos;
    body.rot = pose.rotation;
    body.vel = pose.velocity;
    body.ang_vel = pose.angular_velocity;
    body.linear_damping = settings.scenario.drag_coefficient * scale / mass;
    if settings.scenario.disable_drag_on_held_pellet && pellets.is_held(id) {
        body.linear_damping = 0.0;
    }
    body.angular_damping = settings.scenario.drag_coefficient / 2.0;
    let (friction, restitution) = match view.material {
        MaterialKind::Plant => (
            phys::prefab::PLANT_FRICTION,
            phys::prefab::PLANT_RESTITUTION,
        ),
        MaterialKind::Meat => (phys::prefab::MEAT_FRICTION, phys::prefab::MEAT_RESTITUTION),
        _ => (
            phys::prefab::CORPS_FRICTION,
            phys::prefab::CORPS_RESTITUTION,
        ),
    };
    // `Rigidbody2D.freezeRotation`: the pellet's own flag (`PelletStore::rotation_frozen`), set by `MatterPellet.ToggleCollision` when it was
    // created and by `UpdatePelletRotation` / `UpdatePelletCollision` when those settings change. A frozen body has no spin; the rotation
    // `UpdatePelletRotation` zeroes is zeroed in the store when the setting changes, not here.
    if pellets.is_rotation_frozen(id) {
        body.inv_inertia = 0.0;
        body.ang_vel = 0.0;
    }
    // `MatterPellet.ToggleCollision`: without pellet collision the collider is a trigger.
    let collider = if settings.scenario.pellet_collision {
        phys::Collider::solid(phys::Shape::circle(radius)).with_material(friction, restitution)
    } else {
        body.inv_inertia = 0.0;
        body.ang_vel = 0.0;
        phys::Collider::sensor(phys::Shape::circle(radius))
    };
    let _ = body.add_collider(collider);
    body.grabbable = true;
    Some(body)
}

/// The physics body of an egg (`EggHatching.UpdateDrag`, cs:154-157).
pub(super) fn build_egg_physics_body(
    egg: &EggRecord,
    id: EggId,
    settings: &SimSettings,
) -> phys::PhysicsBody {
    let scale = egg.size_gene.max(0.0);
    let radius = phys::prefab::EGG_CIRCLE_RADIUS * scale;
    let mass = (egg.genome.area_at_birth() * settings.scenario.bibite_mass_density).max(0.000_1);
    let mut body = phys::PhysicsBody::new_dynamic(
        egg_tag(id),
        phys::LAYER_BIBITE,
        mass,
        mass * 0.5 * radius * radius,
    );
    body.pos = egg.pos;
    body.rot = egg.rot;
    body.vel = egg.vel;
    body.ang_vel = egg.ang_vel;
    body.linear_damping = settings.scenario.drag_coefficient * scale / mass;
    body.angular_damping = 1.0;
    let _ = body.add_collider(
        phys::Collider::solid(phys::Shape::circle(radius))
            .with_offset(phys::prefab::EGG_CIRCLE_OFFSET * scale)
            .with_material(
                phys::prefab::CORPS_FRICTION,
                phys::prefab::CORPS_RESTITUTION,
            ),
    );
    body
}

/// Whether a pellet has any speed at all, down to the subnormals: what the drag acts on.
fn has_speed(pose: &PelletPose) -> bool {
    pose.velocity != Vec2::ZERO || pose.angular_velocity != 0.0
}

/// What the resting-pellet layer is set up for (world size, pellet physics toggles, time step and drag).
pub(super) fn pellet_sleep_stamp(settings: &SimSettings) -> [u32; STAMP_LEN] {
    // `pelletRotation` is not here: it acts through each pellet's own frozen flag, which marks the pellets it changes.
    let flags = (u32::from(settings.scenario.pellet_collision) << 1)
        | (u32::from(settings.scenario.pellet_merge) << 2);
    // The time step and the drag are the inputs of a coaster's motion (see `pellet_sleep`): a new time step starts the layer afresh, a new
    // drag concerns the pellets with a residual speed only (SPEC-053: an animated drag used to wake every pellet, tick after tick).
    [
        settings.independents.simulation_size.to_bits(),
        flags,
        settings.step_dt().to_bits(),
        settings.scenario.drag_coefficient.to_bits(),
    ]
}

/// Whether the motion the step gives a body that nothing holds hands the pose of `body` back bit for bit; `(sin, cos)` is of its rotation.
fn is_fixed_point(
    body: &phys::PhysicsBody,
    com: Vec2,
    (sin, cos): (f32, f32),
    config: &phys::PhysicsConfig,
    dt: f32,
) -> bool {
    let same = |a: f32, b: f32| a.to_bits() == b.to_bits();
    let solved = phys::SolverBody::from_body_with_com_sc(body, com, sin, cos);
    let moved = phys::free_motion(solved, config, dt);
    let own = moved.own_position();
    same(own.x, body.pos.x)
        && same(own.y, body.pos.y)
        && same(moved.rot, body.rot)
        && same(moved.vel.x, body.vel.x)
        && same(moved.vel.y, body.vel.y)
        && same(moved.ang_vel, body.ang_vel)
}

/// What becomes of the corpse that slept under `rest` now that the build made `body` from its `pose` (see `corpse_sleep`): asleep, asleep
/// under a key to be renewed (only its damping changed, and it is a fixed point of the step all the same), or changed.
fn rest_state(
    rest: &corpse_sleep::Rest,
    body: &phys::PhysicsBody,
    com: Vec2,
    pose: &BodyMotion,
    flags: u16,
    config: &phys::PhysicsConfig,
    dt: f32,
) -> u8 {
    if rest.holds(body.tag, pose, flags) {
        corpse_sleep::ASLEEP
    } else if rest.holds_but_damping(body.tag, pose, flags)
        && is_fixed_point(body, com, (rest.sin, rest.cos), config, dt)
    {
        corpse_sleep::RENEWED
    } else {
        corpse_sleep::CHANGED
    }
}

/// What becomes of a sleeper parked at this position (see `corpse_sleep`): `ASLEEP` with nothing written, `RENEWED` with the new damping
/// put into its parked body and solver copy, or `None` when it has to be built in full.
#[allow(clippy::too_many_arguments)]
#[inline]
fn parked_state(
    rest: &corpse_sleep::Rest,
    tag: u64,
    pose: &BodyMotion,
    flags: u16,
    body: &mut phys::PhysicsBody,
    solved: &mut phys::SolverBody,
    com: Vec2,
    config: &phys::PhysicsConfig,
    dt: f32,
) -> Option<u8> {
    if rest.holds(tag, pose, flags) {
        return Some(corpse_sleep::ASLEEP);
    }
    if !rest.holds_but_damping(tag, pose, flags) {
        return None;
    }
    body.linear_damping = pose.linear_damping;
    body.angular_damping = pose.angular_damping;
    // (The question is about the motion of an active body.)
    body.active = true;
    let fixed = is_fixed_point(body, com, (rest.sin, rest.cos), config, dt);
    body.active = false;
    if !fixed {
        return None;
    }
    *solved = phys::SolverBody::from_body_with_com_sc(body, com, rest.sin, rest.cos);
    Some(corpse_sleep::RENEWED)
}

/// Puts the sleeping corpse at dense position `at` back into the step: its box is the one the build made when it fell asleep.
#[allow(clippy::too_many_arguments)]
fn wake_resting_corpse(
    corpse: &mut corpse_sleep::CorpseSleep,
    state: &mut [u8],
    parked: &mut [u64],
    (boxes, solver, _): (
        &mut Vec<phys::BodyBox>,
        &mut Vec<phys::SolverBody>,
        &mut Vec<phys::Unmade>,
    ),
    bodies: &mut [phys::PhysicsBody],
    parts: &[phys::BodyParts],
    dense: &[u32],
    at: usize,
) {
    if state.get(at) != Some(&corpse_sleep::ASLEEP) {
        return;
    }
    let slot = dense[at] as usize;
    if let Some(rest) = corpse.rest(slot) {
        bodies[at].active = true;
        parked[at] = 0;
        boxes[at] = rest.boxed;
        solver[at] =
            phys::SolverBody::from_body_with_com_sc(&bodies[at], parts[at].com, rest.sin, rest.cos);
    }
    state[at] = corpse_sleep::AWAKE;
    corpse.wake(slot, true);
}

/// The rigid body a bibite's physics body is made of: from the motion column when its turn left it there, else from its
/// organs.
pub(super) fn bibite_rigid_body(
    record: &BibiteRecord,
    motion: &BodyMotion,
    settings: &SimSettings,
    bs: &BodySettings,
    epoch: u32,
) -> RigidBodyProperties {
    if motion.phys_stamp == epoch {
        // The turn left the rigid body in the column, clamped the way the body wants it.
        #[cfg(test)]
        {
            let fresh = record.rigid_body_now(
                settings,
                bs,
                &organ_material(&settings.materials.fat),
                &organ_material(&settings.materials.armor),
            );
            assert_eq!(
                [
                    motion.mass.to_bits(),
                    motion.inertia.to_bits(),
                    motion.linear_damping.to_bits(),
                    motion.angular_damping.to_bits(),
                ],
                [
                    fresh.mass.max(0.000_1).to_bits(),
                    fresh.inertia.max(0.000_1).to_bits(),
                    fresh.linear_damping.to_bits(),
                    fresh.angular_damping.to_bits(),
                ],
                "a stamped physics cache is not the record's rigid body"
            );
        }
        motion.rigid_body()
    } else {
        record.rigid_body_now(
            settings,
            bs,
            &organ_material(&settings.materials.fat),
            &organ_material(&settings.materials.armor),
        )
    }
}

/// The physics body of a bibite, made from its record.
#[inline]
pub(super) fn build_bibite_physics_body(
    record: &BibiteRecord,
    motion: &BodyMotion,
    settings: &SimSettings,
    bs: &BodySettings,
    dt: f32,
    epoch: u32,
) -> phys::PhysicsBody {
    let rb = bibite_rigid_body(record, motion, settings, bs, epoch);
    let mass = rb.mass.max(0.000_1);
    let inertia = rb.inertia.max(0.000_1);
    let mut body =
        phys::PhysicsBody::new_dynamic(bibite_tag(record.id), phys::LAYER_BIBITE, mass, inertia);
    body.pos = motion.pos;
    body.rot = motion.rot;
    body.vel = motion.vel;
    body.ang_vel = motion.ang_vel;
    body.force = motion.pending_force;
    body.torque = motion.pending_torque;
    body.linear_damping = rb.linear_damping;
    body.angular_damping = rb.angular_damping;
    for collider in record.colliders() {
        // `BibiteMouth.OnDeathStatusChange`: `mouthTrigger.enabled = alive`. A corpse has no mouth trigger (SPEC-041 etapa 6).
        if record.body.dead && collider.is_sensor {
            continue;
        }
        let _ = body.add_collider(collider);
    }
    body.grabbable = true;
    set_grab_reach(&mut body, record, motion, dt, epoch);
    body
}

/// What a mouth that wants to grab needs of the broadphase: its box reaches as far as it (and what it meets) can move in a tick.
pub(super) fn set_grab_reach(
    body: &mut phys::PhysicsBody,
    record: &BibiteRecord,
    motion: &BodyMotion,
    dt: f32,
    epoch: u32,
) {
    body.grab_slots = grab_slots_of(record, motion, epoch);
    body.box_margin = if body.grab_slots > 0 {
        (motion.vel.length() + GRAB_REACH_SPEED) * dt
    } else {
        0.0
    };
}

/// The speed (u/s) of what a grabbing mouth may meet, on top of its own, for the box it asks the broadphase for.
pub(super) const GRAB_REACH_SPEED: f32 = 30.0;

/// How many more bodies the bibite's mouth takes this tick: `desireToGrab >= 0.15` and links left (`links` holds ten).
pub(super) fn grab_slots_of(record: &BibiteRecord, motion: &BodyMotion, epoch: u32) -> u8 {
    let wants_grab = if motion.phys_stamp == epoch {
        #[cfg(test)]
        debug_assert_eq!(
            record.cached_wants_grab,
            record.mouth.desire_grab >= MOUTH_DEAD_ZONE,
            "cached_wants_grab is stale for a stamped record"
        );
        record.cached_wants_grab
    } else {
        record.mouth.desire_grab >= MOUTH_DEAD_ZONE
    };
    if wants_grab && !record.is_corpse {
        (record.held_targets.len() as u8).saturating_sub(record.n_held_targets)
    } else {
        0
    }
}

/// Brings the physics body `body` of a bibite up to date: the body [`build_bibite_physics_body`] makes, but a body that still belongs to
/// the bibite (its tag) and has the record's colliders (`colliders_gen`) is updated in place; only the pose, the velocities, the mass
/// and the damping are given again, and the colliders (108 of its 192 bytes) are not touched until the bibite's size changes.
#[allow(clippy::too_many_arguments)]
pub(super) fn update_bibite_physics_body(
    body: &mut phys::PhysicsBody,
    parts: &mut phys::BodyParts,
    record: &BibiteRecord,
    motion: &BodyMotion,
    settings: &SimSettings,
    bs: &BodySettings,
    dt: f32,
    epoch: u32,
) {
    body.attached_to = 0;
    if body.tag != bibite_tag(record.id) || parts.generation != record.colliders_gen {
        *body = build_bibite_physics_body(record, motion, settings, bs, dt, epoch);
        *parts = phys::BodyParts::of(body, record.colliders_gen);
        return;
    }
    let rb = bibite_rigid_body(record, motion, settings, bs, epoch);
    let mass = rb.mass.max(0.000_1);
    let inertia = rb.inertia.max(0.000_1);
    if body.mass != mass || body.inertia != inertia {
        body.set_mass(mass, inertia);
    }
    body.pos = motion.pos;
    body.rot = motion.rot;
    body.vel = motion.vel;
    body.ang_vel = motion.ang_vel;
    body.force = motion.pending_force;
    body.torque = motion.pending_torque;
    body.linear_damping = rb.linear_damping;
    body.angular_damping = rb.angular_damping;
    set_grab_reach(body, record, motion, dt, epoch);
}

/// Fast-path update of a kept bibite [`phys::PhysicsBody`] from its row of motion and the slot's flags, without touching the 1.8 KB [`BibiteRecord`].
///
/// Caller must verify `pose.phys_stamp == epoch && body.tag == bibite_tag(id) && parts.generation == pose.colliders_gen`.
#[inline(always)]
pub(super) fn update_bibite_physics_body_from_pose(
    body: &mut phys::PhysicsBody,
    pose: &BodyMotion,
    flags: u16,
    dt: f32,
) {
    body.attached_to = 0;
    let mass = pose.mass.max(0.000_1);
    let inertia = pose.inertia.max(0.000_1);
    if body.mass != mass || body.inertia != inertia {
        body.set_mass(mass, inertia);
    }
    body.pos = pose.pos;
    body.rot = pose.rot;
    body.vel = pose.vel;
    body.ang_vel = pose.ang_vel;
    body.force = pose.pending_force;
    body.torque = pose.pending_torque;
    body.linear_damping = pose.linear_damping;
    body.angular_damping = pose.angular_damping;
    (body.grab_slots, body.box_margin) = grab_reach_of(pose, flags, dt);
}

/// `grab_slots` and `box_margin` of the body of a bibite from its row of motion and the slot's flags (see [`set_grab_reach`]).
#[inline(always)]
fn grab_reach_of(pose: &BodyMotion, flags: u16, dt: f32) -> (u8, f32) {
    let wants_grab = flags & POSE_WANTS_GRAB != 0;
    let is_corpse = flags & POSE_IS_CORPSE != 0;
    let slots = if wants_grab && !is_corpse {
        MAX_HELD_TARGETS.saturating_sub((flags & POSE_HELD_MASK) as u8)
    } else {
        0
    };
    let margin = if slots > 0 {
        (pose.vel.length() + GRAB_REACH_SPEED) * dt
    } else {
        0.0
    };
    (slots, margin)
}

/// What the build may leave unmade (SPEC-077, D6): the box of a living bibite whose row holds, and how many more bodies its mouth takes.
/// `None`: the body has to be made (the row or the parts do not hold, or it is a corpse, which may rest).
#[inline(always)]
fn box_of_row(
    pose: &BodyMotion,
    flags: u16,
    parts: &phys::BodyParts,
    tag: u64,
    epoch: u32,
    dt: f32,
) -> Option<(phys::BodyBox, phys::Unmade, u8)> {
    if pose.phys_stamp != epoch
        || parts.generation != pose.colliders_gen
        || !parts.known()
        || flags & POSE_IS_CORPSE != 0
    {
        return None;
    }
    let (slots, margin) = grab_reach_of(pose, flags, dt);
    let turn = pose.rot.sin_cos();
    let boxed = phys::BodyBox::of_parts(
        parts,
        (tag, phys::LAYER_BIBITE),
        (pose.pos, pose.vel),
        turn,
        margin,
    );
    let unmade = phys::Unmade {
        turn,
        pending: true,
    };
    Some((boxed, unmade, slots))
}

/// Tests: nothing asleep touches the box of a body that was not asked about.
#[cfg(test)]
fn assert_alone(
    sleep: &crate::pellet_sleep::PelletSleep,
    corpse: &corpse_sleep::CorpseSleep,
    aabb: &phys::Aabb,
) {
    let mut found = Vec::new();
    sleep.overlapping(aabb, &mut found);
    corpse.overlapping(aabb, &mut found);
    assert!(
        found.is_empty(),
        "a body said to be alone touches {found:?}, which rest"
    );
}

/// What one stretch of bibites leaves from the sweep after the step.
#[derive(Default)]
struct SweptStretch {
    /// The slots with something in the mouth.
    mouthed: Vec<u32>,
    /// The dense positions whose pose was lost.
    lost: Vec<u32>,
    /// How many bibites it worked on.
    visits: usize,
}

impl BibiteScratch {
    /// What the resting-corpse layer did and what the bridge walked (SPEC-059 D1; observational only).
    pub(crate) fn corpse_walk_stats(&self) -> corpse_sleep::CorpseSleepStats {
        self.corpse_sleep.stats()
    }
}

// ---------------------------------------------------------------------------
// B2b physics bridge
// ---------------------------------------------------------------------------

impl BibiteStore {
    /// Builds the physics mirrors, steps the solver and writes poses back.
    ///
    /// Call order per tick: `world.set_senses(...)` → `store.tick(ctx)` →
    /// `store.step_physics(...)`. The bridge applies pending movement forces as
    /// velocity deltas before the step, routes solid contacts to two-sided
    /// collision damage (BQ-4: `dot(normal, relativeVelocity)` is approach
    /// positive, so the closing speed is `-(normal · (v_b − v_a))`), and
    /// rebuilds each bibite's mouth target list from the sensor triggers.
    ///
    /// Held pellets are pinned to the holder's mouth while the grab lasts (the
    /// body-side impulse constraint approximation documented in B2b).
    pub fn step_physics(
        &mut self,
        pellets: &mut PelletStore,
        eggs: &mut EggStore,
        settings: &SimSettings,
        rng: &mut crate::rng::Rng,
        scratch: &mut BibiteScratch,
        events: &mut Vec<BibiteEvent>,
    ) {
        self.step_physics_inner(pellets, eggs, settings, rng, scratch, events, None);
    }

    /// Bridge step with a world-owned executor (physics parallel stages).
    #[allow(clippy::too_many_arguments)]
    pub fn step_physics_with_executor(
        &mut self,
        pellets: &mut PelletStore,
        eggs: &mut EggStore,
        settings: &SimSettings,
        rng: &mut crate::rng::Rng,
        scratch: &mut BibiteScratch,
        events: &mut Vec<BibiteEvent>,
        executor: crate::sim::ParallelExecutor<'_>,
    ) {
        self.step_physics_inner(
            pellets,
            eggs,
            settings,
            rng,
            scratch,
            events,
            Some(executor),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_physics_inner(
        &mut self,
        pellets: &mut PelletStore,
        eggs: &mut EggStore,
        settings: &SimSettings,
        rng: &mut crate::rng::Rng,
        scratch: &mut BibiteScratch,
        events: &mut Vec<BibiteEvent>,
        executor: Option<crate::sim::ParallelExecutor<'_>>,
    ) {
        let mut lap = std::time::Instant::now();
        let bs = BodySettings::from_sim_settings(settings);
        let dt = settings.step_dt();
        let epoch = self.epoch;
        let config = phys::PhysicsConfig {
            held_drag_off: settings.scenario.disable_drag_on_held_pellet,
            ..phys::PhysicsConfig::default()
        };
        let mut bodies = std::mem::take(&mut scratch.physics_bodies);
        let mut parts = std::mem::take(&mut scratch.bibite_body_parts);
        let threads = executor.map_or(1, |executor| executor.threads());
        let record_workers =
            crate::sim::ParallelGates::workers_for(self.dense.len(), self.gates.records, threads);
        let parallel = record_workers > 1;
        // Both on the pool and serially, the bibites' bodies of the last step are kept (the pellets' and eggs' bodies behind them
        // go): each is updated in place when it is still the same bibite's with the same colliders. A step that returns early
        // leaves nothing to keep.
        let kept = scratch.kept_bibite_bodies.min(bodies.len());
        scratch.kept_bibite_bodies = 0;
        // (A position's id must name its kept body.)
        scratch.bibite_ids.truncate(kept);
        let mut bibite_ids = std::mem::take(&mut scratch.bibite_ids);
        // Corpses at rest are kept out of the step in place (see `corpse_sleep`): their dense positions stay, with an invalid box.
        let mut corpse = std::mem::take(&mut scratch.corpse_sleep);
        let mut corpse_state = std::mem::take(&mut scratch.corpse_state);
        corpse.begin_tick(
            [
                settings.independents.simulation_size.to_bits(),
                dt.to_bits(),
            ],
            settings.independents.simulation_size * crate::world::SHADE_START_FACTOR
                + crate::world::PELLET_CULL_MARGIN,
            |slot, tag| {
                self.dense_pos.get(slot).is_some_and(|at| *at != u32::MAX)
                    && self
                        .records
                        .get(slot)
                        .and_then(Option::as_ref)
                        .is_some_and(|record| bibite_tag(record.id) == tag)
            },
        );
        corpse_state.clear();
        corpse_state.resize(self.dense.len(), corpse_sleep::AWAKE);
        // The bodies are built straight into place in dense order (each one reads only its own 64-byte pose),
        // pre-filling both `body_boxes` and `solver` with a single `(sin, cos)` and cached `centre_of_mass`.
        scratch.physics.work.hand_offs += u64::from(parallel);
        let (boxes, solver, unmades) = scratch.physics.boxes_and_solver_for_next_step();
        // The bibites that hold something, as dense positions, found by the build, which looks at every record anyway.
        let held_dense: Option<Vec<u32>>;
        let any_grab: bool;
        // The corpses among the bodies (the resting-pellet layer's rule counts the living only, SPEC-041 etapa 6).
        let corpses: usize;
        // The dense positions the build worked on (SPEC-059).
        let build_visits: usize;
        let count = self.dense.len();
        // (What lies behind the kept bodies is of other steps: `parts` and the ids say that it is nobody's.)
        let blank_body = phys::PhysicsBody::new_static(0, phys::LAYER_BIBITE);
        if bodies.len() < count {
            bodies.resize(count, blank_body);
        }
        parts.truncate(kept);
        parts.resize(count, phys::BodyParts::default());
        // What the last step left by position (boxes, solver copies, ids) stays where it is: a parked sleeper's is not written again.
        let parked_valid = kept
            .min(boxes.len())
            .min(solver.len())
            .min(bibite_ids.len());
        let mut parked = corpse.take_parked(parked_valid, count);
        boxes.resize(count, phys::BodyBox::INVALID);
        unmades.clear();
        unmades.resize(count, phys::Unmade::default());
        solver.resize(count, phys::SolverBody::default());
        bibite_ids.resize(count, BibiteId::from_handle(Handle::new(0, 0)));
        if parallel {
            let records = &self.records;
            let motions = &self.motions;
            let pose_flags = &self.pose_flags;
            let generations = &self.generations;
            let corpses_ref: &corpse_sleep::CorpseSleep = &corpse;
            let min_len =
                crate::sim::ParallelGates::chunk_len(count, self.gates.records, record_workers, 4);
            let held_parts: Vec<(Vec<u32>, bool, usize, usize)> = bodies[..count]
                .par_chunks_mut(min_len)
                .zip(parts.par_chunks_mut(min_len))
                .zip(unmades.par_chunks_mut(min_len))
                .zip(boxes.par_chunks_mut(min_len))
                .zip(solver.par_chunks_mut(min_len))
                .zip(bibite_ids.par_chunks_mut(min_len))
                .zip(self.dense.par_chunks(min_len))
                .zip(corpse_state.par_chunks_mut(min_len))
                .zip(parked.par_chunks_mut(min_len))
                .enumerate()
                .map(
                    |(
                        chunk,
                        (
                            (
                                ((((((bodies, parts), unmades), boxes), solveds), ids), slots),
                                states,
                            ),
                            parks,
                        ),
                    )| {
                        let mut held = Vec::new();
                        let mut local_grab = false;
                        let mut local_corpses = 0usize;
                        let mut local_visits = 0usize;
                        for (
                            offset,
                            (
                                (
                                    (
                                        (((((body, parts), unmade), boxed), solved), id_out),
                                        &slot_u32,
                                    ),
                                    state,
                                ),
                                park,
                            ),
                        ) in bodies
                            .iter_mut()
                            .zip(parts)
                            .zip(unmades)
                            .zip(boxes)
                            .zip(solveds)
                            .zip(ids)
                            .zip(slots)
                            .zip(states)
                            .zip(parks)
                            .enumerate()
                        {
                            let slot = slot_u32 as usize;
                            let id =
                                BibiteId::from_handle(Handle::new(slot_u32, generations[slot]));
                            let pose = &motions[slot];
                            if *park == bibite_tag(id)
                                && pose.phys_stamp == epoch
                                && parts.generation == pose.colliders_gen
                                && let Some(rest) = corpses_ref.rest(slot)
                                && let Some(still) = parked_state(
                                    rest,
                                    *park,
                                    pose,
                                    pose_flags[slot],
                                    body,
                                    solved,
                                    parts.com,
                                    &config,
                                    dt,
                                )
                            {
                                *state = still;
                                local_corpses += 1;
                                continue;
                            }
                            *park = 0;
                            local_visits += 1;
                            let flags = pose_flags[slot];
                            if *id_out == id
                                && let Some((row_box, late, slots)) =
                                    box_of_row(pose, flags, parts, bibite_tag(id), epoch, dt)
                            {
                                (*boxed, *unmade) = (row_box, late);
                                local_grab |= slots > 0;
                                if flags & POSE_HELD_MASK != 0 {
                                    held.push((chunk * min_len + offset) as u32);
                                }
                                continue;
                            }
                            body.active = true;
                            if pose.phys_stamp == epoch
                                && body.tag == bibite_tag(id)
                                && parts.generation == pose.colliders_gen
                            {
                                update_bibite_physics_body_from_pose(body, pose, flags, dt);
                                if let Some(rest) = corpses_ref.rest(slot) {
                                    *state =
                                        rest_state(rest, body, parts.com, pose, flags, &config, dt);
                                }
                                if matches!(*state, corpse_sleep::ASLEEP | corpse_sleep::RENEWED) {
                                    // (Both are made for the step below, where the body is out of it.)
                                    *boxed = phys::BodyBox::INVALID;
                                    *solved = phys::SolverBody::default();
                                } else {
                                    let (sin, cos) = body.rot.sin_cos();
                                    *boxed = phys::BodyBox::of_with_sc(body, sin, cos);
                                    *solved = phys::SolverBody::from_body_with_com_sc(
                                        body, parts.com, sin, cos,
                                    );
                                }
                                *id_out = id;
                                local_grab |= body.grab_slots > 0;
                                local_corpses += usize::from(flags & POSE_IS_CORPSE != 0);
                                if flags & POSE_HELD_MASK != 0 {
                                    held.push((chunk * min_len + offset) as u32);
                                }
                            } else {
                                let record = records[slot]
                                    .as_ref()
                                    .expect("every dense slot holds a record");
                                update_bibite_physics_body(
                                    body, parts, record, pose, settings, &bs, dt, epoch,
                                );
                                let (sin, cos) = body.rot.sin_cos();
                                *boxed = phys::BodyBox::of_with_sc(body, sin, cos);
                                *solved = phys::SolverBody::from_body_with_com_sc(
                                    body, parts.com, sin, cos,
                                );
                                *id_out = record.id;
                                local_grab |= body.grab_slots > 0;
                                local_corpses += usize::from(record.is_corpse);
                                if corpses_ref.rest(slot).is_some() {
                                    *state = corpse_sleep::CHANGED;
                                }
                                if record.n_held_targets > 0 {
                                    held.push((chunk * min_len + offset) as u32);
                                }
                            }
                        }
                        (held, local_grab, local_corpses, local_visits)
                    },
                )
                .collect();
            any_grab = held_parts.iter().any(|(_, grab, _, _)| *grab);
            corpses = held_parts.iter().map(|(_, _, dead, _)| dead).sum();
            build_visits = held_parts.iter().map(|(_, _, _, visits)| visits).sum();
            let mut held_all = Vec::new();
            for (part, _, _, _) in held_parts {
                held_all.extend(part);
            }
            held_dense = Some(held_all);
        } else {
            let mut held = Vec::new();
            let mut local_grab = false;
            let mut local_corpses = 0usize;
            let mut local_visits = 0usize;
            for (index, ((body, parts), &slot_u32)) in bodies
                .iter_mut()
                .zip(parts.iter_mut())
                .zip(self.dense.iter())
                .enumerate()
            {
                let slot = slot_u32 as usize;
                let id = self.id_at_slot(slot);
                let pose = &self.motions[slot];
                if parked[index] == bibite_tag(id)
                    && pose.phys_stamp == epoch
                    && parts.generation == pose.colliders_gen
                    && let Some(rest) = corpse.rest(slot)
                    && let Some(still) = parked_state(
                        rest,
                        parked[index],
                        pose,
                        self.pose_flags[slot],
                        body,
                        &mut solver[index],
                        parts.com,
                        &config,
                        dt,
                    )
                {
                    corpse_state[index] = still;
                    local_corpses += 1;
                    continue;
                }
                parked[index] = 0;
                local_visits += 1;
                let flags = self.pose_flags[slot];
                if bibite_ids[index] == id
                    && let Some((row_box, late, slots)) =
                        box_of_row(pose, flags, parts, bibite_tag(id), epoch, dt)
                {
                    (boxes[index], unmades[index]) = (row_box, late);
                    local_grab |= slots > 0;
                    if flags & POSE_HELD_MASK != 0 {
                        held.push(index as u32);
                    }
                    continue;
                }
                body.active = true;
                if pose.phys_stamp == epoch
                    && body.tag == bibite_tag(id)
                    && parts.generation == pose.colliders_gen
                {
                    update_bibite_physics_body_from_pose(body, pose, flags, dt);
                    if let Some(rest) = corpse.rest(slot) {
                        corpse_state[index] =
                            rest_state(rest, body, parts.com, pose, flags, &config, dt);
                    }
                    if matches!(
                        corpse_state[index],
                        corpse_sleep::ASLEEP | corpse_sleep::RENEWED
                    ) {
                        boxes[index] = phys::BodyBox::INVALID;
                        solver[index] = phys::SolverBody::default();
                    } else {
                        let (sin, cos) = body.rot.sin_cos();
                        boxes[index] = phys::BodyBox::of_with_sc(body, sin, cos);
                        solver[index] =
                            phys::SolverBody::from_body_with_com_sc(body, parts.com, sin, cos);
                    }
                    local_grab |= body.grab_slots > 0;
                    local_corpses += usize::from(flags & POSE_IS_CORPSE != 0);
                    if flags & POSE_HELD_MASK != 0 {
                        held.push(index as u32);
                    }
                    bibite_ids[index] = id;
                } else {
                    let record = self.records[slot]
                        .as_ref()
                        .expect("every dense slot holds a record");
                    update_bibite_physics_body(body, parts, record, pose, settings, &bs, dt, epoch);
                    let (sin, cos) = body.rot.sin_cos();
                    boxes[index] = phys::BodyBox::of_with_sc(body, sin, cos);
                    solver[index] =
                        phys::SolverBody::from_body_with_com_sc(body, parts.com, sin, cos);
                    local_grab |= body.grab_slots > 0;
                    local_corpses += usize::from(record.is_corpse);
                    if corpse.rest(slot).is_some() {
                        corpse_state[index] = corpse_sleep::CHANGED;
                    }
                    if record.n_held_targets > 0 {
                        held.push(index as u32);
                    }
                    bibite_ids[index] = record.id;
                }
            }
            any_grab = local_grab;
            corpses = local_corpses;
            build_visits = local_visits;
            held_dense = Some(held);
        }
        #[cfg(test)]
        for (index, slot) in self.dense.iter().enumerate() {
            let record = self.records[*slot as usize]
                .as_ref()
                .expect("every dense slot holds a record");
            let fresh = build_bibite_physics_body(
                record,
                &self.motions[*slot as usize],
                settings,
                &bs,
                dt,
                epoch,
            );
            let mut kept_body = bodies[index];
            let motion = &self.motions[*slot as usize];
            kept_body.active |= parked[index] != 0;
            if scratch.physics.unmade()[index].pending {
                kept_body.active = true;
                let flags = self.pose_flags[*slot as usize];
                update_bibite_physics_body_from_pose(&mut kept_body, motion, flags, dt);
            }
            assert_eq!(
                format!("{kept_body:?}"),
                format!("{fresh:?}"),
                "the physics body kept for dense position {index} is not the one a fresh build makes"
            );
        }
        // A rest that no longer holds is forgotten: the corpse is in the step, with the box the build made. One whose damping alone changed
        // takes the new key, and sleeps on.
        if corpse.any() {
            for (index, state) in corpse_state.iter_mut().enumerate() {
                let slot = self.dense[index] as usize;
                if *state == corpse_sleep::CHANGED {
                    corpse.wake(slot, false);
                    *state = corpse_sleep::AWAKE;
                } else if *state == corpse_sleep::RENEWED {
                    corpse.renew(slot, &self.motions[slot]);
                    *state = corpse_sleep::ASLEEP;
                }
            }
        }
        let corpse_query = corpse.any();
        let mut corpse_hits: Vec<u32> = Vec::new();
        let bibite_count = count;
        let free = |unmade: &[phys::Unmade]| unmade.iter().filter(|one| one.pending).count();
        let built = build_visits - free(scratch.physics.unmade());
        scratch.clock.lap(crate::sim::Stage::PhysBuild, &mut lap);
        // Pellets. With enough of them, the ones at rest are left out of the step (see `pellet_sleep`): only the awake ones are
        // built here, and the sleepers that a body of the step overlaps join it below.
        let mut pellet_ids = std::mem::take(&mut scratch.pellet_ids);
        pellet_ids.clear();
        let mut sleep = std::mem::take(&mut scratch.sleep);
        let sleep_gate = self.gates.sleep_pellets;
        // The layer costs a grid query for every body of the step and saves the physics of the pellets at rest, a few hundred
        // nanoseconds each: it pays when the pellets are a good part of the bibites (a quarter to start, an eighth to go on) and
        // loses when they are a few in a hundred. Only the living count: a corpse is a body at rest, like a pellet (a world full of corpses
        // with a few pellets used to turn the layer off).
        let bibites = self.dense.len().saturating_sub(corpses);
        let sleep_wanted = sleep_gate != usize::MAX
            && if sleep.enabled() {
                pellets.len().saturating_mul(2) >= sleep_gate
                    && pellets.len().saturating_mul(8) >= bibites
            } else {
                pellets.len() >= sleep_gate && pellets.len().saturating_mul(4) >= bibites
            };
        if !sleep_wanted {
            sleep.disable();
        }
        let relaxed = self.gates.settle_rotation;
        sleep.set_relaxed(relaxed);
        if sleep_wanted {
            sleep.begin_tick(
                pellets,
                pellet_sleep_stamp(settings),
                // Pellets are culled beyond `1.5 S + 500` (`S` is the half-size of the world).
                settings.independents.simulation_size * crate::world::SHADE_START_FACTOR
                    + crate::world::PELLET_CULL_MARGIN,
            );
            let mut awake: Vec<(u32, u32)> = sleep
                .awake_slots()
                .iter()
                .filter_map(|&slot| {
                    pellets
                        .dense_position(slot as usize)
                        .map(|dense| (dense, slot))
                })
                .collect();
            awake.sort_unstable();
            pellet_ids.extend(
                awake
                    .iter()
                    .filter_map(|&(_, slot)| pellets.live_id(slot as usize)),
            );
        } else {
            pellet_ids.extend(pellets.ids());
        }
        // Only their boxes: the step asks for the bodies it needs (see `pellet_rows`).
        let mut rows = std::mem::take(&mut scratch.pellet_rows);
        rows.begin_tick(
            pellets,
            settings,
            sleep_wanted.then(|| sleep.written_slots()),
        );
        for &id in &pellet_ids {
            rows.refresh(pellets, id, settings);
            #[cfg(test)]
            rows.check(pellets, id, settings, &config, dt);
        }
        // By place in the step: where each pellet is when it starts. (The columns of the store are read once: every look at a pellet there
        // is a cache miss for each of them.)
        let mut starts = std::mem::take(&mut scratch.pellet_starts);
        starts.clear();
        let unmade_pellet = phys::Unmade {
            turn: (0.0, 1.0),
            pending: true,
        };
        {
            let pellet_workers = crate::sim::ParallelGates::workers_for(
                pellet_ids.len(),
                self.gates.bodies,
                threads,
            );
            scratch.physics.work.hand_offs += u64::from(pellet_workers > 1);
            let (boxes, _, unmades) = scratch.physics.boxes_and_solver_for_next_step();
            let (pellets, rows): (&PelletStore, _) = (pellets, &rows);
            let look = |id: &PelletId| {
                let pose = pellets.pose(*id).unwrap_or_default();
                (rows.boxed(pellets, *id, &pose, settings), pose)
            };
            if pellet_workers > 1 {
                let chunk = crate::sim::ParallelGates::chunk_len(
                    pellet_ids.len(),
                    self.gates.bodies,
                    pellet_workers,
                    1,
                );
                boxes.resize(bibite_count + pellet_ids.len(), phys::BodyBox::INVALID);
                starts.resize(pellet_ids.len(), PelletPose::default());
                boxes[bibite_count..]
                    .par_iter_mut()
                    .zip(&mut starts)
                    .zip(&pellet_ids)
                    .with_min_len(chunk)
                    .for_each(|((boxed, start), id)| (*boxed, *start) = look(id));
            } else {
                for id in &pellet_ids {
                    let (boxed, start) = look(id);
                    boxes.push(boxed);
                    starts.push(start);
                }
            }
            unmades.resize(bibite_count + pellet_ids.len(), unmade_pellet);
        }
        let pellet_start = bibite_count;
        scratch
            .clock
            .lap(crate::sim::Stage::PhysBuildPellets, &mut lap);
        // Eggs.
        let mut egg_ids = std::mem::take(&mut scratch.egg_ids);
        egg_ids.clear();
        let mut sub = std::time::Instant::now();
        let mut egg_bodies = std::mem::take(&mut scratch.egg_bodies);
        egg_bodies.clear();
        for id in eggs.ids() {
            let Some(egg) = eggs.get(id) else {
                continue;
            };
            egg_bodies.push(build_egg_physics_body(egg, id, settings));
            egg_ids.push(id);
        }
        scratch
            .physics
            .boxes_and_solver_for_next_step()
            .0
            .extend(egg_bodies.iter().map(phys::BodyBox::of));
        let boxes_made = bibite_count + pellet_ids.len() + egg_ids.len();
        scratch.physics.boxes_ready(boxes_made);
        // What a holder holds is welded to it (the game's `FixedJoint2D`: the held body keeps the pose it had when it was grabbed, the joint gives
        // way at `breakForce`). The pairs collide, as the game's joints are made with `enableCollision`.
        let holders_now: Vec<BibiteId> = match &held_dense {
            Some(held) => held
                .iter()
                .map(|index| bibite_ids[*index as usize])
                .collect(),
            None => self.holders(executor.unwrap_or(crate::sim::ParallelExecutor::Serial)),
        };
        #[cfg(test)]
        assert_eq!(
            holders_now,
            self.holders(crate::sim::ParallelExecutor::Serial),
            "the holders the build listed are not the ones a scan finds"
        );
        scratch
            .clock
            .lap(crate::sim::Stage::PhysEggBodies, &mut sub);
        // Most bodies have nothing asleep near, and are known not to while they stay inside their enlarged boxes (SPEC-077, D8).
        {
            let (sleep_grid, corpse_grid) = (&sleep, &corpse);
            let fresh = sleep_grid.fresh().iter().chain(corpse_grid.fresh());
            scratch.physics.neighbours.note_resting(fresh, |aabb| {
                let mut found = Vec::new();
                sleep_grid.overlapping(aabb, &mut found);
                if found.is_empty() {
                    corpse_grid.overlapping(aabb, &mut found);
                }
                !found.is_empty()
            });
            sleep.forget_fresh();
            corpse.forget_fresh();
        }
        if sleep_wanted {
            // The sleepers that a body of the step overlaps join it, in the place the dense order gives them (a pair needs
            // two overlapping boxes, and a sleeper nobody overlaps would not have taken part in anything).
            let promotion_workers = crate::sim::ParallelGates::workers_for(
                boxes_made,
                self.gates.bodies,
                executor.map_or(1, |executor| executor.threads()),
            );
            if promotion_workers > 1 {
                scratch.physics.work.hand_offs += 1;
                // Asking the grid reads it only: the pool takes the boxes in stretches, and the sleepers are
                // marked afterwards in the order of the stretches, which is the order the plain loop marks them in.
                let stretch = crate::sim::ParallelGates::chunk_len(
                    boxes_made,
                    self.gates.bodies,
                    promotion_workers,
                    4,
                );
                let grid: &crate::pellet_sleep::PelletSleep = &sleep;
                let corpse_grid: &corpse_sleep::CorpseSleep = &corpse;
                let neighbours = &scratch.physics.neighbours;
                let answers: Vec<(Vec<u32>, Vec<u32>)> = scratch
                    .physics
                    .ready_boxes()
                    .par_chunks(stretch)
                    .enumerate()
                    .map(|(index, chunk)| {
                        let mut found = Vec::new();
                        let mut corpses_found = Vec::new();
                        let mut alone = neighbours.alone(index * stretch);
                        for boxed in chunk.iter().filter(|boxed| boxed.valid) {
                            if alone.is(boxed) {
                                #[cfg(test)]
                                assert_alone(grid, corpse_grid, &boxed.aabb);
                                continue;
                            }
                            grid.overlapping(&boxed.aabb, &mut found);
                            if corpse_query {
                                corpse_grid.overlapping(&boxed.aabb, &mut corpses_found);
                            }
                        }
                        (found, corpses_found)
                    })
                    .collect();
                for (answer, hits) in &answers {
                    sleep.promote_slots(answer);
                    corpse_hits.extend_from_slice(hits);
                }
            } else {
                let boxes = scratch.physics.ready_boxes();
                let mut alone = scratch.physics.neighbours.alone(0);
                for boxed in boxes.iter().filter(|boxed| boxed.valid) {
                    if alone.is(boxed) {
                        #[cfg(test)]
                        assert_alone(&sleep, &corpse, &boxed.aabb);
                        continue;
                    }
                    sleep.promote_overlapping(&boxed.aabb);
                    if corpse_query {
                        corpse.overlapping(&boxed.aabb, &mut corpse_hits);
                    }
                }
            }
            // A pellet let go of this tick keeps its joint for the tick's steps: it takes part in them whether or not it was resting.
            for &(_, tag) in &scratch.pending_releases {
                if let Some(pellet_id) = pellet_id_from_tag(tag) {
                    let slot = pellet_id.handle().slot();
                    if sleep.is_asleep(slot as usize) {
                        sleep.promote_slots(&[slot]);
                    }
                }
            }
            // Relaxed mode: the sleepers that overlap a promoted sleeper come with it (a pile of resting pellets is in the step whole).
            sleep.close_promoted();
            if !sleep.promoted().is_empty() {
                // The promoted sleepers take their places among the awake pellets, in dense order. The awake ones are in that order already,
                // so the promoted are sorted and merged in, and every box is moved once.
                let mut promoted: Vec<(u32, PelletId, phys::BodyBox, PelletPose)> = Vec::new();
                for &slot in sleep.promoted() {
                    if let Some(id) = pellets.live_id(slot as usize) {
                        rows.refresh(pellets, id, settings);
                        #[cfg(test)]
                        rows.check(pellets, id, settings, &config, dt);
                        let pose = pellets.pose(id).unwrap_or_default();
                        promoted.push((
                            pellets.dense_position(slot as usize).unwrap_or(u32::MAX),
                            id,
                            rows.boxed(pellets, id, &pose, settings),
                            pose,
                        ));
                    }
                }
                promoted.sort_unstable_by_key(|entry| entry.0);
                // (A resting pellet overlaps no sleeping corpse, see `corpse_sleep`; asked all the same, it costs a few boxes.)
                if corpse_query {
                    for (_, _, boxed, _) in promoted.iter().filter(|entry| entry.2.valid) {
                        corpse.overlapping(&boxed.aabb, &mut corpse_hits);
                    }
                }
                // Merged in place from the back: the eggs' boxes move up by the number promoted, then each place from the end takes the
                // awake pellet or the promoted one that comes last in dense order (an awake pellet before a promoted one of the same
                // place, as a merge from the front has it).
                let added = promoted.len();
                if added > 0 {
                    let awake = pellet_ids.len();
                    let (boxes, _, unmades) = scratch.physics.boxes_and_solver_for_next_step();
                    boxes.resize(boxes_made + added, phys::BodyBox::INVALID);
                    boxes.copy_within(
                        pellet_start + awake..boxes_made,
                        pellet_start + awake + added,
                    );
                    pellet_ids.resize(awake + added, promoted[0].1);
                    starts.resize(awake + added, promoted[0].3);
                    unmades.resize(pellet_start + awake + added, unmade_pellet);
                    let (mut i, mut j, mut w) = (awake, added, awake + added);
                    while j > 0 {
                        w -= 1;
                        let awake_first = i > 0
                            && pellets
                                .dense_position(pellet_ids[i - 1].handle().slot() as usize)
                                .unwrap_or(u32::MAX)
                                > promoted[j - 1].0;
                        if awake_first {
                            boxes[pellet_start + w] = boxes[pellet_start + i - 1];
                            pellet_ids[w] = pellet_ids[i - 1];
                            starts[w] = starts[i - 1];
                            i -= 1;
                        } else {
                            boxes[pellet_start + w] = promoted[j - 1].2;
                            pellet_ids[w] = promoted[j - 1].1;
                            starts[w] = promoted[j - 1].3;
                            j -= 1;
                        }
                    }
                }
                #[cfg(test)]
                assert!(
                    pellet_ids.windows(2).all(|pair| {
                        let place =
                            |id: &PelletId| pellets.dense_position(id.handle().slot() as usize);
                        place(&pair[0]) < place(&pair[1])
                    }),
                    "the pellets of the step are not in dense order after the promoted sleepers joined them"
                );
            }
            sleep.clear_promoted();
        }
        if corpse_query && !sleep_wanted {
            let boxes = scratch.physics.ready_boxes();
            let mut alone = scratch.physics.neighbours.alone(0);
            for boxed in boxes.iter().filter(|boxed| boxed.valid) {
                if alone.is(boxed) {
                    #[cfg(test)]
                    assert_alone(&sleep, &corpse, &boxed.aabb);
                    continue;
                }
                corpse.overlapping(&boxed.aabb, &mut corpse_hits);
            }
        }
        // The step's bodies: the bibites' as kept, the pellets' whatever they were (none is made yet) and the eggs'.
        let egg_start = pellet_start + pellet_ids.len();
        let body_count = egg_start + egg_bodies.len();
        let mut all_bodies = bodies;
        if all_bodies.len() < body_count {
            all_bodies.resize(body_count, blank_body);
        }
        let bodies = &mut all_bodies[..body_count];
        bodies[egg_start..].copy_from_slice(&egg_bodies);
        scratch
            .physics
            .boxes_and_solver_for_next_step()
            .1
            .resize(egg_start, phys::SolverBody::default());
        scratch.physics.boxes_ready(body_count);
        scratch.physics.solver_ready(egg_start, any_grab);
        scratch.physics.unmade_ready(egg_start);
        scratch.physics.skip_write_back_of(egg_start);
        // The sleeping corpses that a body of the step overlaps are in it, with their boxes (a pair needs two overlapping boxes).
        for &slot in &corpse_hits {
            if let Some(&at) = self.dense_pos.get(slot as usize) {
                wake_resting_corpse(
                    &mut corpse,
                    &mut corpse_state,
                    &mut parked,
                    scratch.physics.boxes_and_solver_for_next_step(),
                    bodies,
                    &parts,
                    &self.dense,
                    at as usize,
                );
            }
        }
        scratch.clock.lap(crate::sim::Stage::PhysPromote, &mut sub);
        if !holders_now.is_empty() || !scratch.pending_releases.is_empty() {
            let mut max_slot = 0usize;
            for id in &pellet_ids {
                max_slot = max_slot.max(id.handle().slot() as usize + 1);
            }
            if scratch.pellet_body_offset.len() < max_slot {
                scratch.pellet_body_offset.resize(max_slot, u32::MAX);
            }
            for (offset, id) in pellet_ids.iter().enumerate() {
                scratch.pellet_body_offset[id.handle().slot() as usize] = offset as u32;
            }
        }
        let pellet_slot_offsets: &[u32] = &scratch.pellet_body_offset;
        let mut weld_info: Vec<(u32, BibiteId, u64)> = Vec::new();
        // The bodies the tick's joints name (a sleeping corpse among them is woken).
        let mut joint_bodies: Vec<u32> = Vec::new();
        let mut frames_now: Vec<(u64, u64, Vec2, f32)> = Vec::new();
        // The welds of each holder: what it holds, where, and the frame the weld keeps. A holder's record and its look-ups are cache misses, so
        // with many holders the pool works them out in runs of holders; they are put in place below in the holders' order, the plain loop's.
        let weld_frames: &[(u64, u64, Vec2, f32)] = &scratch.weld_frames;
        let welds_of = |id: BibiteId, out: &mut Vec<HeldWeld>| {
            let Some(record) = self.get(id) else {
                return;
            };
            let holder_at = self
                .dense_pos
                .get(id.handle().slot() as usize)
                .copied()
                .unwrap_or(u32::MAX) as usize;
            if holder_at >= bodies.len() {
                return;
            }
            let holder_tag = bibite_tag(id);
            // The joint's `breakForce` (and `breakTorque`) is what `BibiteMouth.FixedUpdate` sets on every link each tick while the grab output is up:
            // `jawStrength * max(diet, 0.1) * desireToGrab / nHeld` (`grab_break_force`). A herbivore's grip is a tenth of a carnivore's: a shrek (diet 0) holding a plant
            // pellet in front of its mouth lets go of it within ten ticks of the first acceleration in the game (measured 2026-11-18 on 49 identical shrek, each with one
            // 70-unit pellet in its mouth: the hold is gone by tick 8 and is not made again), which a weld that never gave way did not reproduce: 63 % of the shrek of
            // `shrekvssabertoothtest1` held something at every moment here against 5 % in the game.
            // (The game only writes the new value while the grab output is at least 0.15 and leaves the last one in place below that: no value below the 0.15 one is ever set.)
            let break_force = crate::organs::grab_break_force(
                record.mouth_derived.jaw_strength,
                record.genome.gene(Gene::Diet),
                record.mouth.desire_grab.max(0.15),
                record.n_held_targets as usize,
            );
            for &tag in &record.held_targets[..record.n_held_targets as usize] {
                let held_at = if let Some(prey) = bibite_id_from_tag(tag) {
                    // A prey that is gone is gone: its slot may already hold a newcomer (a hatchling takes the slot of what was just eaten, in the same tick), and a
                    // weld to the newcomer joined the holder to a bibite from anywhere in the world, with the frame the prey had: the rigid weld pulled the pair
                    // together across thousands of units in one step, and what the solver did with that threw bodies out of the world (the glitch save of 2026-11-13).
                    match self.dense_position_of(prey) {
                        Some(at) => at,
                        None => continue,
                    }
                } else if let Some(pellet_id) = pellet_id_from_tag(tag) {
                    match pellet_offset(pellet_slot_offsets, &pellet_ids, pellet_id) {
                        Some(offset) => pellet_start + offset,
                        None => continue,
                    }
                } else {
                    continue;
                };
                if held_at >= bodies.len() || held_at == holder_at {
                    continue;
                }
                let known = weld_frames
                    .binary_search_by_key(&(tag, holder_tag), |frame| (frame.0, frame.1))
                    .ok();
                let (anchor, angle) = match known {
                    Some(at) => (weld_frames[at].2, weld_frames[at].3),
                    None => {
                        // (A bibite's body may be unmade: its pose is in the motion column.)
                        let pose_of = |at: usize| match self.dense.get(at) {
                            Some(slot) => {
                                let motion = &self.motions[*slot as usize];
                                (motion.pos, motion.rot)
                            }
                            None => match starts.get(at - pellet_start) {
                                Some(pose) => (pose.pos, pose.rotation),
                                None => (bodies[at].pos, bodies[at].rot),
                            },
                        };
                        let ((holder, holder_rot), (held, held_rot)) =
                            (pose_of(holder_at), pose_of(held_at));
                        ((held - holder).rotate(-holder_rot), held_rot - holder_rot)
                    }
                };
                out.push(HeldWeld {
                    frame: (tag, holder_tag, anchor, angle),
                    weld: phys::WeldDef {
                        held: held_at as u32,
                        holder: holder_at as u32,
                        anchor,
                        angle,
                        break_force,
                    },
                    info: (held_at as u32, id, tag),
                });
            }
        };
        let weld_workers = executor.map_or(1, |executor| executor.threads());
        let mut held_welds: Vec<HeldWeld> = Vec::new();
        if weld_workers > 1 && holders_now.len() >= (self.gates.records / 4).max(1) {
            scratch.physics.work.hand_offs += 1;
            let run = holders_now.len().div_ceil(weld_workers * 4).max(16);
            let parts: Vec<Vec<HeldWeld>> = holders_now
                .par_chunks(run)
                .map(|chunk| {
                    let mut out = Vec::new();
                    for &id in chunk {
                        welds_of(id, &mut out);
                    }
                    out
                })
                .collect();
            for part in parts {
                held_welds.extend(part);
            }
        } else {
            for &id in &holders_now {
                welds_of(id, &mut held_welds);
            }
        }
        for held in held_welds {
            joint_bodies.push(held.weld.held);
            joint_bodies.push(held.weld.holder);
            frames_now.push(held.frame);
            scratch.physics.add_weld(held.weld);
            weld_info.push(held.info);
        }
        // In order of (held tag, holder tag): looked up below, and kept so for the next tick's look-ups.
        frames_now.sort_unstable_by_key(|frame| (frame.0, frame.1));
        // The joints of the grabs let go of this tick are still there (the game destroys them at the end of the frame): welded for this tick's steps, forgotten after.
        for index in 0..scratch.pending_releases.len() {
            let (holder_tag, tag) = scratch.pending_releases[index];
            if frames_now
                .binary_search_by_key(&(tag, holder_tag), |frame| (frame.0, frame.1))
                .is_ok()
            {
                continue;
            }
            let Some(holder_id) = bibite_id_from_tag(holder_tag) else {
                continue;
            };
            let Some(holder_at) = self.dense_position_of(holder_id) else {
                continue;
            };
            let held_at = if let Some(prey) = bibite_id_from_tag(tag) {
                match self.dense_position_of(prey) {
                    Some(at) => at,
                    None => continue,
                }
            } else if let Some(pellet_id) = pellet_id_from_tag(tag) {
                match pellet_offset(pellet_slot_offsets, &pellet_ids, pellet_id) {
                    Some(offset) => pellet_start + offset,
                    None => continue,
                }
            } else {
                continue;
            };
            if holder_at >= bodies.len() || held_at >= bodies.len() || held_at == holder_at {
                continue;
            }
            let Some(at) = scratch
                .weld_frames
                .binary_search_by_key(&(tag, holder_tag), |frame| (frame.0, frame.1))
                .ok()
            else {
                continue;
            };
            let (anchor, angle) = (scratch.weld_frames[at].2, scratch.weld_frames[at].3);
            joint_bodies.push(held_at as u32);
            joint_bodies.push(holder_at as u32);
            scratch.physics.add_weld(phys::WeldDef {
                held: held_at as u32,
                holder: holder_at as u32,
                anchor,
                angle,
                break_force: 0.0,
            });
        }
        scratch.pending_releases.clear();
        scratch.weld_frames = frames_now;
        scratch.clock.lap(crate::sim::Stage::PhysWelds, &mut sub);
        scratch
            .clock
            .lap(crate::sim::Stage::PhysBuildEggs, &mut lap);
        scratch.physics.threads = executor.map_or(1, |executor| executor.threads());
        scratch.physics.min_bodies = self.gates.bodies;
        scratch.physics.min_broadphase = self.gates.broadphase;
        scratch.physics.min_narrow_pairs = self.gates.narrow_pairs;
        scratch.physics.min_sort = self.gates.sorts;
        scratch.physics.min_island_bodies = self.gates.island_bodies;
        scratch.physics.min_island_constraints = self.gates.island_constraints;
        scratch.physics.min_region_pairs = self.gates.region_pairs;
        scratch.physics.forced_regions = self.gates.regions;
        scratch.physics.min_grid = self.gates.grid_bodies;
        if corpse.any() {
            for &at in &joint_bodies {
                wake_resting_corpse(
                    &mut corpse,
                    &mut corpse_state,
                    &mut parked,
                    scratch.physics.boxes_and_solver_for_next_step(),
                    bodies,
                    &parts,
                    &self.dense,
                    at as usize,
                );
            }
            // The sleepers are out of the step: inactive (no box, no motion, no write-back). The newly fallen are parked here.
            let mut skipped = 0;
            let solver = scratch.physics.boxes_and_solver_for_next_step().1;
            for (at, state) in corpse_state.iter().enumerate() {
                if *state == corpse_sleep::ASLEEP {
                    skipped += 1;
                    if parked[at] != 0 {
                        continue;
                    }
                    bodies[at].active = false;
                    let (sin, cos) = corpse
                        .rest(self.dense[at] as usize)
                        .map_or((0.0, 1.0), |rest| (rest.sin, rest.cos));
                    solver[at] = phys::SolverBody::from_body_with_com_sc(
                        &bodies[at],
                        parts[at].com,
                        sin,
                        cos,
                    );
                    parked[at] = bodies[at].tag;
                }
            }
            corpse.count_skipped(skipped);
        }
        // Tests: no body of the step overlaps a sleeping corpse (else a pair would be lost).
        #[cfg(test)]
        if corpse.any() {
            let mut hits = Vec::new();
            let boxes = scratch.physics.ready_boxes();
            for boxed in boxes.iter().filter(|boxed| boxed.valid) {
                corpse.overlapping(&boxed.aabb, &mut hits);
            }
            for slot in hits {
                let at = self.dense_pos[slot as usize] as usize;
                assert_ne!(
                    corpse_state[at],
                    corpse_sleep::ASLEEP,
                    "a body of the step overlaps the sleeping corpse at dense position {at}"
                );
            }
        }
        phys::step_making(
            bodies,
            &config,
            dt,
            &mut scratch.physics,
            &|index, (sin, cos), body, solved| {
                let Some(&slot) = self.dense.get(index) else {
                    let place = index - pellet_start;
                    let pellet = (pellet_ids[place], &starts[place]);
                    rows.make(pellets, pellet, settings, body, solved);
                    return;
                };
                let slot = slot as usize;
                body.active = true;
                let (motion, flags) = (&self.motions[slot], self.pose_flags[slot]);
                update_bibite_physics_body_from_pose(body, motion, flags, dt);
                *solved = phys::SolverBody::from_body_with_com_sc(body, parts[index].com, sin, cos);
            },
        );
        // The joints that gave way (`OnLinkBroke`): the holder lets go.
        for &(held_at, holder_tag) in scratch.physics.broken_welds() {
            // (A body can be held by several holders: the weld that gave way is the one of the holder the step names, not the first of the held body's.)
            let Some(&(_, holder_id, tag)) = weld_info
                .iter()
                .find(|info| info.0 == held_at && bibite_tag(info.1) == holder_tag)
            else {
                continue;
            };
            if let Some(record) = self.get_mut(holder_id) {
                let count = record.n_held_targets as usize;
                if let Some(at) = record.held_targets[..count].iter().position(|t| *t == tag) {
                    record.held_targets[at] = record.held_targets[count - 1];
                    record.n_held_targets -= 1;
                    record.mouth.n_held = record.n_held_targets as usize;
                }
            }
            if let Some(pellet_id) = pellet_id_from_tag(tag) {
                pellets.set_held(pellet_id, false);
            }
        }
        // The grabs the steps made (the mouth saw the trigger enter at some step and grabbed in the next): they are held from now on.
        let made: Vec<phys::NewWeld> = scratch.physics.new_welds().to_vec();
        let mut added_frames: Vec<(u64, u64, Vec2, f32)> = Vec::new();
        for weld in made {
            let holder_at = weld.holder as usize;
            if holder_at >= bibite_count || weld.held as usize >= bodies.len() {
                continue;
            }
            let (holder_tag, tag) = (bodies[holder_at].tag, bodies[weld.held as usize].tag);
            let Some(record) = self.get_mut(bibite_ids[holder_at]) else {
                continue;
            };
            if record.is_held(tag) || record.n_held_targets as usize >= record.held_targets.len() {
                continue;
            }
            if let Some(pellet_id) = pellet_id_from_tag(tag) {
                pellets.set_held(pellet_id, true);
            }
            record.add_held(tag);
            if let Ok(at) = scratch
                .weld_frames
                .binary_search_by_key(&(tag, holder_tag), |frame| (frame.0, frame.1))
            {
                scratch.weld_frames[at] = (tag, holder_tag, weld.anchor, weld.angle);
            } else {
                added_frames.push((tag, holder_tag, weld.anchor, weld.angle));
            }
        }
        if !added_frames.is_empty() {
            scratch.weld_frames.extend(added_frames);
            scratch
                .weld_frames
                .sort_unstable_by_key(|frame| (frame.0, frame.1));
        }
        // The step timed its own stages; the bridge's second half starts here.
        // The stage's clock starts before its parts' (`sub`), so that they never add up to more than it.
        lap = std::time::Instant::now();
        let mut sub = lap;
        let pellet_end = bibite_count + pellet_ids.len();
        #[cfg(test)]
        let reference = (self.dense.len() <= 300).then(|| {
            let mut records = self.records.clone();
            let mut motions = self.motions.clone();
            // The reference loops read the bibites' final poses from the bodies, where the step did not put them.
            let mut written_back = bodies.to_vec();
            for (index, body) in written_back.iter_mut().enumerate().take(bibite_count) {
                let unmade = scratch.physics.unmade()[index];
                let solved = &if unmade.pending {
                    let slot = self.dense[index] as usize;
                    let motion = &self.motions[slot];
                    update_bibite_physics_body_from_pose(body, motion, self.pose_flags[slot], dt);
                    free_step(motion, parts[index].com, unmade.turn, &config, dt)
                } else {
                    scratch.physics.solved()[index]
                };
                body.pos = solved.own_position();
                body.rot = solved.rot;
                body.vel = solved.vel;
                body.ang_vel = solved.ang_vel;
            }
            after_step_reference(
                &mut records,
                &mut motions,
                &bibite_ids,
                &written_back,
                scratch.physics.contacts(),
                scratch.physics.triggers(),
                pellet_end,
                settings,
            );
            (records, motions)
        });
        // What the step leaves to do to a bibite's record (the contact bookkeeping, the pose, the mouth's trigger list) reads that
        // record, its body and its own events, and writes nothing else: with enough bibites the pool does it, one stretch of
        // records each, after the events were cut into one row of items per bibite (in the order of the events).
        scratch.bridge.cut(
            bibite_count,
            scratch.physics.contacts(),
            scratch.physics.triggers(),
        );
        let bridge_workers =
            crate::sim::ParallelGates::workers_for(self.records.len(), self.gates.bodies, threads);
        let pooled = parallel && bridge_workers > 1;
        if pooled {
            scratch.physics.work.hand_offs += 1;
            self.copy_dense_ranks(&mut scratch.bridge.rank);
        }
        let after = AfterStep {
            asleep: &corpse_state,
            bodies,
            solver: scratch.physics.solved(),
            contacts: scratch.physics.contacts(),
            triggers: scratch.physics.triggers(),
            rows: &scratch.bridge,
            bibite_count,
            pellet_end,
            settings,
            epoch,
            unmade: scratch.physics.unmade(),
            parts: &parts,
            config: &config,
            dt,
            wrap_from: wraps_world(settings).then(|| {
                crate::organs::world_wrap_threshold(settings.independents.simulation_size)
            }),
        };
        let mut swept = SweptStretch::default();
        if pooled {
            let rank: &[u32] = &scratch.bridge.rank;
            let chunk_len = crate::sim::ParallelGates::chunk_len(
                self.records.len(),
                self.gates.bodies,
                bridge_workers,
                SWEEP_CHUNKS_PER_THREAD,
            );
            let stretches: Vec<SweptStretch> = self
                .records
                .par_chunks_mut(chunk_len)
                .zip(self.motions.par_chunks_mut(chunk_len))
                .zip(self.pose_flags.par_chunks_mut(chunk_len))
                .enumerate()
                .map(|(stretch, ((chunk, motion_chunk), flag_chunk))| {
                    let mut out = SweptStretch::default();
                    for (offset, ((entry, motion), flags)) in chunk
                        .iter_mut()
                        .zip(motion_chunk.iter_mut())
                        .zip(flag_chunk.iter_mut())
                        .enumerate()
                    {
                        // The rank and the sleep state first: a sleeper's record is not even read.
                        let slot = (stretch * chunk_len + offset) as u32;
                        let index = rank.get(slot as usize).copied().unwrap_or(u32::MAX);
                        if index != u32::MAX
                            && after.asleep.get(index as usize) != Some(&corpse_sleep::ASLEEP)
                        {
                            after.settle((slot, index as usize), entry, motion, flags, &mut out);
                        }
                    }
                    out
                })
                .collect();
            self.mouth_candidates.clear();
            for stretch in stretches {
                swept.visits += stretch.visits;
                self.mouth_candidates.extend(stretch.mouthed);
                swept.lost.extend(stretch.lost);
            }
            self.mouth_candidates_valid = true;
            // The stretches are slot ranges: dense order is restored here.
            swept.lost.sort_unstable();
        } else {
            self.mouth_candidates_valid = false;
            for (index, &slot) in self.dense.iter().enumerate() {
                if corpse_state.get(index) == Some(&corpse_sleep::ASLEEP) {
                    continue;
                }
                let at = slot as usize;
                after.settle(
                    (slot, index),
                    &mut self.records[at],
                    &mut self.motions[at],
                    &mut self.pose_flags[at],
                    &mut swept,
                );
            }
        }
        let SweptStretch {
            lost: lost_poses,
            visits: after_visits,
            ..
        } = swept;

        // The bibites the step left with a pose that is not a number die here, in dense order (a death in the step like a collision's).
        for index in lost_poses {
            scratch.deaths.push(PendingDeath {
                id: bibite_ids[index as usize],
                cause: DeathCause::Hazard,
                swallowed: false,
            });
        }
        #[cfg(test)]
        if let Some((reference, reference_motions)) = reference {
            for (slot, (got, want)) in self.records.iter().zip(&reference).enumerate() {
                assert_eq!(
                    got.as_ref()
                        .map(|record| bridge_trace(record, &self.motions[slot])),
                    want.as_ref()
                        .map(|record| bridge_trace(record, &reference_motions[slot])),
                    "slot {slot}: the sweep after the step differs from the serial loops it replaced"
                );
            }
        }
        scratch
            .clock
            .lap(crate::sim::Stage::PhysAfterBibites, &mut sub);
        // Pellets. A pellet whose pose the step left as it was, and that nobody holds, rests from now on.
        let (unmade, solved) = (scratch.physics.unmade(), scratch.physics.solved());
        for (index, id) in pellet_ids.iter().enumerate() {
            let before = starts[index];
            let mut pose = if unmade[pellet_start + index].pending {
                let start = rows.body_pose(*id, before);
                rows.free_step(*id, &start, settings, &config, dt)
            } else {
                BridgePose::of(&solved[pellet_start + index]).into()
            };
            let left = pose;
            if !(pose.pos.is_finite()
                && pose.velocity.is_finite()
                && pose.rotation.is_finite()
                && pose.angular_velocity.is_finite())
            {
                // What the step left of this pellet is not a number: it stays where it was, at rest (a NaN pellet stays NaN for good).
                pose = PelletPose {
                    pos: before.pos,
                    velocity: Vec2::ZERO,
                    rotation: before.rotation,
                    angular_velocity: 0.0,
                };
            }
            if sleep_wanted {
                let held = pellets.is_held(*id);
                let unchanged = !held
                    && {
                        before.pos.x.to_bits() == pose.pos.x.to_bits()
                            && before.pos.y.to_bits() == pose.pos.y.to_bits()
                            && before.velocity.x.to_bits() == pose.velocity.x.to_bits()
                            && before.velocity.y.to_bits() == pose.velocity.y.to_bits()
                            // (Relaxed mode: a rotation that moved by rounding noise did not move.)
                            && (before.rotation.to_bits() == pose.rotation.to_bits()
                                || (relaxed
                                    && (before.rotation - pose.rotation).abs() < REST_ROTATION_NOISE))
                            && before.angular_velocity.to_bits() == pose.angular_velocity.to_bits()
                    };
                // Only its speed changed (the drag takes it away): it coasts (see `pellet_sleep`).
                let coasts = !held && {
                    before.pos.x.to_bits() == pose.pos.x.to_bits()
                        && before.pos.y.to_bits() == pose.pos.y.to_bits()
                        && before.rotation.to_bits() == pose.rotation.to_bits()
                };
                let _ = pellets.set_pose_from_physics(*id, pose);
                let aabb = rows.aabb(pellets, *id, &left, settings);
                sleep.settle(
                    id.handle().slot() as usize,
                    unchanged,
                    coasts,
                    has_speed(&pose),
                    aabb,
                );
            } else {
                let _ = pellets.set_pose_from_physics(*id, pose);
            }
        }
        // The coasting pellets that were not in the step: the motion the step gives a body nothing holds, bit for bit (see `pellet_sleep`).
        if sleep_wanted {
            let mut due = std::mem::take(&mut scratch.coast_due);
            sleep.due_coasters(&mut due);
            for &slot in &due {
                let slot = slot as usize;
                let Some(id) = pellets.live_id(slot) else {
                    sleep.drop_coaster(slot);
                    continue;
                };
                rows.refresh(pellets, id, settings);
                #[cfg(test)]
                rows.check(pellets, id, settings, &config, dt);
                let before = rows.body_pose(id, pellets.pose(id).unwrap_or_default());
                let mut pose = rows.free_step(id, &before, settings, &config, dt);
                if !(pose.pos.is_finite()
                    && pose.velocity.is_finite()
                    && pose.rotation.is_finite()
                    && pose.angular_velocity.is_finite())
                {
                    // As for a pellet of the step: it stays where it was, at rest.
                    pose = PelletPose {
                        pos: before.pos,
                        velocity: Vec2::ZERO,
                        rotation: before.rotation,
                        angular_velocity: 0.0,
                    };
                }
                let moved = before.pos.x.to_bits() != pose.pos.x.to_bits()
                    || before.pos.y.to_bits() != pose.pos.y.to_bits()
                    || before.rotation.to_bits() != pose.rotation.to_bits();
                let rests = before.velocity.x.to_bits() == pose.velocity.x.to_bits()
                    && before.velocity.y.to_bits() == pose.velocity.y.to_bits()
                    && before.angular_velocity.to_bits() == pose.angular_velocity.to_bits();
                let _ = pellets.set_pose_from_physics(id, pose);
                sleep.coasted(slot, rests, has_speed(&pose), moved);
            }
            scratch.coast_due = due;
        }
        scratch
            .clock
            .lap(crate::sim::Stage::PhysAfterPellets, &mut sub);
        // Eggs.
        for (index, id) in egg_ids.iter().enumerate() {
            let body = &bodies[egg_start + index];
            if let Some(egg) = eggs.get_mut(*id) {
                if body.pos.is_finite()
                    && body.vel.is_finite()
                    && body.rot.is_finite()
                    && body.ang_vel.is_finite()
                {
                    egg.pos = body.pos;
                    egg.rot = body.rot;
                    egg.vel = body.vel;
                    egg.ang_vel = body.ang_vel;
                } else {
                    // Not a number: the egg stays where it was, at rest.
                    egg.vel = Vec2::ZERO;
                    egg.ang_vel = 0.0;
                }
            }
        }
        scratch
            .clock
            .lap(crate::sim::Stage::PhysAfterEggs, &mut sub);
        // Solid contacts → two-sided collision damage.
        // `OnCollisionEnter2D` fires once when a collider pair starts
        // touching and the game reads `GetContact(0)` only, so damage is
        // applied for the first event of each pair that was not in contact on
        // the previous step.
        scratch.cur_collisions.clear();
        for contact in scratch.physics.contacts() {
            let key = if contact.tag_a <= contact.tag_b {
                (
                    contact.tag_a,
                    contact.tag_b,
                    contact.collider_a,
                    contact.collider_b,
                )
            } else {
                (
                    contact.tag_b,
                    contact.tag_a,
                    contact.collider_b,
                    contact.collider_a,
                )
            };
            if !scratch.cur_collisions.insert(key) {
                continue;
            }
            // `MatterPellet.OnCollisionEnter2D` with `pelletMerge`: of two pellets of one material that touch, the one that is not smaller takes the other's
            // amount and momentum (when both are as big the first callback wins: here the lower tag). Checked before `prev_collisions` so pellets already
            // touching on load or when `pelletMerge` is toggled on still merge instead of staying stuck overlapping forever.
            if settings.scenario.pellet_merge
                && let (Some(a), Some(b)) = (
                    pellet_id_from_tag(contact.tag_a),
                    pellet_id_from_tag(contact.tag_b),
                )
            {
                let (first, second) = if contact.tag_a <= contact.tag_b {
                    (a, b)
                } else {
                    (b, a)
                };
                if pellets.try_merge(first, second).is_none() {
                    let _ = pellets.try_merge(second, first);
                }
                continue;
            }
            if scratch.suppress_collision_damage || scratch.prev_collisions.contains(&key) {
                continue;
            }
            // Pellets (e.g. overlapping meat clumps waking from sleep) must not deal
            // high-speed collision damage to bibites.
            if pellet_id_from_tag(contact.tag_a).is_some()
                || pellet_id_from_tag(contact.tag_b).is_some()
            {
                continue;
            }
            let closing = -(contact.normal.dot(contact.relative_velocity));
            for victim_tag in [contact.tag_a, contact.tag_b] {
                let Some(victim_id) = bibite_id_from_tag(victim_tag) else {
                    continue;
                };
                let Some((record, motion)) = self.get_with_motion_mut(victim_id) else {
                    continue;
                };
                let self_mass = motion.mass.max(0.000_1);
                let damage = collision_damage(closing, self_mass, &bs, CollisionSign::AsIs);
                // `Hurting` calls `Die` at once, so a second hit in the same step meets the corpse (full health), not the dying body.
                if damage > 0.0 && record.body.hurt(damage).died {
                    self.die_now(
                        victim_id,
                        DeathCause::Collision,
                        false,
                        pellets,
                        eggs,
                        scratch.population,
                        rng,
                        settings,
                        events,
                    );
                }
            }
        }
        std::mem::swap(&mut scratch.prev_collisions, &mut scratch.cur_collisions);
        scratch.suppress_collision_damage = false;
        let deaths = std::mem::take(&mut scratch.deaths);
        for death in &deaths {
            self.die_now(
                death.id,
                death.cause,
                false,
                pellets,
                eggs,
                scratch.population,
                rng,
                settings,
                events,
            );
        }
        scratch.deaths = deaths;
        scratch.pellet_ids = pellet_ids;
        scratch.egg_ids = egg_ids;
        // The corpses the step handed back as it found them, and that the step's free motion would hand back again, rest from now on.
        self.settle_resting_corpses(
            &mut corpse,
            &corpse_state,
            &sleep,
            &bibite_ids,
            bodies,
            &parts,
            &config,
            settings,
            dt,
        );
        corpse.put_parked(parked);
        corpse.count_walk(bibite_count, build_visits, after_visits);
        let unmade = scratch.physics.unmade();
        let free_bibites = free(&unmade[..bibite_count]);
        let free_pellets = free(&unmade[pellet_start..egg_start]);
        let others = body_count - bibite_count;
        let work = &mut scratch.physics.work;
        work.steps += 1;
        work.bodies += (build_visits + others) as u64;
        work.bibites += build_visits as u64;
        work.free += (free_bibites + free_pellets) as u64;
        // (Free bibites move where their motion lives. A bibite the build made: its body and the solver's copy; the step counts the same for
        // each body it made itself. A pellet: where it starts. An egg: its body. On the way out, the motion of each body that is not free.)
        let pellets_in = egg_start - pellet_start;
        let free_bodies = free_bibites + free_pellets;
        work.copies += (2 * built + pellets_in + egg_bodies.len() + after_visits + others
            - free_bodies) as u64;
        scratch.corpse_sleep = corpse;
        scratch.corpse_state = corpse_state;
        scratch.bibite_ids = bibite_ids;
        scratch.sleep = sleep;
        scratch.physics_bodies = all_bodies;
        scratch.egg_bodies = egg_bodies;
        scratch.pellet_rows = rows;
        scratch.pellet_starts = starts;
        scratch.bibite_body_parts = parts;
        scratch.kept_bibite_bodies = bibite_count;
        scratch
            .clock
            .lap(crate::sim::Stage::PhysAfterContacts, &mut sub);
        scratch.clock.lap(crate::sim::Stage::PhysBridge, &mut lap);
    }

    /// The end of the step for the resting-corpse layer (see `corpse_sleep`): a corpse of the step whose pose the step left as it was, with
    /// no contact and nothing in its mouth or held, falls asleep when the motion the step gives a body nothing holds hands its next pose
    /// back bit for bit.
    #[allow(clippy::too_many_arguments)]
    fn settle_resting_corpses(
        &self,
        corpse: &mut corpse_sleep::CorpseSleep,
        corpse_state: &[u8],
        sleep: &PelletSleep,
        bibite_ids: &[BibiteId],
        bodies: &[phys::PhysicsBody],
        parts: &[phys::BodyParts],
        config: &phys::PhysicsConfig,
        settings: &SimSettings,
        dt: f32,
    ) {
        let same = |a: f32, b: f32| a.to_bits() == b.to_bits();
        let wraps = wraps_world(settings);
        let mut pellets_found = Vec::new();
        for (index, id) in bibite_ids.iter().enumerate() {
            if corpse_state.get(index) != Some(&corpse_sleep::AWAKE) || index >= bodies.len() {
                continue;
            }
            let slot = id.handle().slot() as usize;
            if self.slot_of(*id) != Some(slot) {
                continue;
            }
            let flags = self.pose_flags[slot];
            if flags & POSE_IS_CORPSE == 0 {
                continue;
            }
            let pose = &self.motions[slot];
            let body = &bodies[index];
            if !(pose.pos.is_finite()
                && pose.vel.is_finite()
                && pose.rot.is_finite()
                && pose.ang_vel.is_finite())
                || !(same(pose.pos.x, body.pos.x)
                    && same(pose.pos.y, body.pos.y)
                    && same(pose.rot, body.rot)
                    && same(pose.vel.x, body.vel.x)
                    && same(pose.vel.y, body.vel.y)
                    && same(pose.ang_vel, body.ang_vel))
            {
                continue;
            }
            let Some(record) = self.records[slot].as_ref() else {
                continue;
            };
            if !record.is_corpse
                || record.last_contact_count != 0
                || record.n_prev_contact_tags != 0
                || record.n_mouth_targets != 0
                || record.n_held_targets != 0
            {
                continue;
            }
            if wraps
                && world_wrap_position(
                    pose.pos,
                    record.body.geometry.body_length,
                    settings.independents.simulation_size,
                )
                .is_some()
            {
                continue;
            }
            // The body the next build makes from this pose, and what the step does to it when nothing holds it.
            let mut next = *body;
            update_bibite_physics_body_from_pose(&mut next, pose, flags, dt);
            let (sin, cos) = next.rot.sin_cos();
            if !is_fixed_point(&next, parts[index].com, (sin, cos), config, dt) {
                continue;
            }
            let rest = corpse_sleep::CorpseSleep::new_rest(
                next.tag,
                corpse_sleep::key_of(pose),
                flags,
                phys::BodyBox::of_with_sc(&next, sin, cos),
                sin,
                cos,
            );
            corpse.settle(slot, rest, |aabb| {
                pellets_found.clear();
                sleep.overlapping(aabb, &mut pellets_found);
                !pellets_found.is_empty()
            });
        }
    }

    #[allow(clippy::too_many_arguments)] // body-store method mirrors the shared death path
    pub(super) fn die_now(
        &mut self,
        id: BibiteId,
        cause: DeathCause,
        swallowed: bool,
        pellets: &mut PelletStore,
        eggs: &mut EggStore,
        population: usize,
        rng: &mut crate::rng::Rng,
        settings: &SimSettings,
        events: &mut Vec<BibiteEvent>,
    ) {
        let (report, pos, radius) = {
            let Some((record, motion)) = self.get_with_motion_mut(id) else {
                return;
            };
            if record.body.dead {
                return;
            }
            // `BibiteEggLayingOrgan.OnDeathStatusChange` runs inside `Die`, before the body bursts into meat (corpses off) or is destroyed
            // (swallowed): the completed eggs of the womb are laid then, under the birth limit. A body that stays as a corpse lays them on its
            // first turn instead (`tick.rs`), the same tick.
            if (!settings.scenario.corpses_enabled || swallowed)
                && record.born
                && record.egg_layer.n_eggs() > 0
                && !birth_limit_hit(settings, population, eggs.len())
            {
                let count = record.egg_layer.n_eggs();
                let laid = lay_eggs_into(record, motion, eggs, rng, settings, events, count);
                if laid > 0 {
                    record.egg_layer.on_eggs_laid(laid);
                }
            }
            let extra = record.egg_layer.progress * record.egg_layer.egg_energy
                + record.fat.amount * settings.materials.fat.energy_density;
            let had_numbers = body_has_numbers(&record.body);
            let report = record.body.die(
                settings.scenario.corpses_enabled,
                record.born,
                swallowed,
                extra,
            );
            let report = report_for_numbers(report, had_numbers);
            record.let_go_on_death(pellets);
            record.mouth_off_on_death();
            (report, motion.pos, record.body.geometry.body_length / 2.0)
        };
        if let Some(energy) = report.meat_energy {
            // One burst per death, however many hurts the body took this tick (deviation D33).
            let _ = pellets.spawn_meat_pile_with_radius(
                pos,
                energy,
                radius,
                rng,
                settings.scenario.min_pellet_size,
            );
            if !swallowed && let Some((record, motion)) = self.get_with_motion(id) {
                spill_stomach(record, motion, pellets, settings);
            }
        }
        events.push(BibiteEvent::Death { bibite: id, cause });
        if report.swallowed_and_destroyed || report.unborn_no_meat || report.meat_energy.is_some() {
            self.remove(id);
        } else if let Some(record) = self.get_mut(id) {
            record.is_corpse = true;
            record.death_cause = None;
        }
    }
}

impl BibiteRecord {
    /// Ages retained mouth targets by one physics tick. Seen targets reset to
    /// age 0 in [`BibiteRecord::push_mouth_target`]; unseen targets older than
    /// [`MOUTH_CONTACT_GRACE_TICKS`] are pruned after the trigger pass.
    pub(super) fn age_mouth_targets(&mut self) {
        for index in 0..self.n_mouth_targets as usize {
            self.mouth_target_ages[index] = self.mouth_target_ages[index].saturating_add(1);
        }
    }

    /// Drops mouth targets that missed more than
    /// [`MOUTH_CONTACT_GRACE_TICKS`] physics ticks and compacts the array.
    pub(super) fn prune_mouth_targets(&mut self) {
        self.prune_mouth_targets_within(mouth_contact_grace_ticks());
    }

    /// [`Self::prune_mouth_targets`] with the grace given.
    pub(super) fn prune_mouth_targets_within(&mut self, grace: u8) {
        let count = self.n_mouth_targets as usize;
        let mut write = 0;
        for read in 0..count {
            if self.mouth_target_ages[read] <= grace {
                self.mouth_targets[write] = self.mouth_targets[read];
                self.mouth_target_ages[write] = self.mouth_target_ages[read];
                write += 1;
            }
        }
        for index in write..count {
            self.mouth_targets[index] = 0;
            self.mouth_target_ages[index] = 0;
        }
        self.n_mouth_targets = write as u8;
        self.mouth.n_in_mouth = self.n_mouth_targets as usize;
    }

    pub(super) fn push_mouth_target(&mut self, tag: u64) {
        let count = self.n_mouth_targets as usize;
        if let Some(index) = self.mouth_targets[..count]
            .iter()
            .position(|target| *target == tag)
        {
            self.mouth_target_ages[index] = 0;
            return;
        }
        if count >= self.mouth_targets.len() {
            return;
        }
        self.mouth_targets[count] = tag;
        self.mouth_target_ages[count] = 0;
        self.n_mouth_targets += 1;
        self.mouth.n_in_mouth = self.n_mouth_targets as usize;
    }
}

#[cfg(test)]
pub(super) fn mouth_tip(record: &BibiteRecord, motion: &BodyMotion) -> Vec2 {
    let d1 = record.body.geometry.d1_size;
    let offset = phys::prefab::mouth_offset(d1);
    motion.pos + offset.rotate(motion.rot)
}
