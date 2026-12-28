//! The contacts and the solver, shared out by groups of bodies (SPEC-077, D10b).
//!
//! The candidate pairs, the welds and the grabs of a step join its bodies in *groups*. Nothing the contact tests or the solver work out in one
//! group reads or writes a body of another, so groups can be handed to the pool whole. A *region* is some whole groups: a small world of its own
//! (its bodies, pairs and welds, numbered from 0) on which one worker runs the very functions the step runs on the whole world
//! ([`super::contacts_and_solver`]). There are no borders and nothing to join afterwards.
//!
//! What a region leaves is put back in the order the whole world would have left it: triggers by pair, islands (their contacts, grabs and
//! welds) by the first thing that names one of their bodies. So the result does not depend on how many regions there are or on what is in each.

use super::*;

const NOBODY: u32 = u32::MAX;
/// A group with more than one part in this many of the step's work leaves the others waiting for it: the step is solved as a whole then, stage
/// by stage on the pool, and the groups are not looked at again for [`REST`] steps.
const BIGGEST_GROUP: usize = 8;
const REST: u32 = 64;

/// What the last step's contacts and welds ended with, which this one starts from.
#[derive(Clone, Copy)]
pub(super) struct Warm<'a> {
    pub(super) contacts: &'a [CarriedImpulse],
    pub(super) joints: &'a [(u64, u64, Vec2, f32)],
}

/// One island a region solved: where it goes among the islands of the whole step, and where its results end in the region's lists.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct IslandMark {
    pub(super) key: u64,
    pub(super) bodies: u32,
    pub(super) events: u32,
    pub(super) new_welds: u32,
    pub(super) welds: u32,
}

/// Where the things that name a region's bodies come in the whole step's lists, to give its islands their keys.
#[derive(Clone, Debug, Default)]
pub(super) struct Origins {
    /// By pair of the region: its place among the step's pairs.
    pairs: Vec<u32>,
    welds: Vec<u32>,
}

/// Follows a list made in the order of the pairs, and tells the place of each pair in the whole step.
pub(super) struct PairCursor<'a> {
    pairs: &'a [BodyPair],
    origins: &'a [u32],
    at: usize,
}

impl PairCursor<'_> {
    /// The place of the pair of `a` and `b` (either way round), which comes no earlier than the last one asked for.
    pub(super) fn place(&mut self, a: u32, b: u32) -> u32 {
        while !{
            let pair = &self.pairs[self.at];
            (pair.body_a, pair.body_b) == (a, b) || (pair.body_a, pair.body_b) == (b, a)
        } {
            self.at += 1;
        }
        self.origins[self.at]
    }
}

impl Origins {
    pub(super) fn cursor<'a>(&'a self, pairs: &'a [BodyPair]) -> PairCursor<'a> {
        PairCursor {
            pairs,
            origins: &self.pairs,
            at: 0,
        }
    }

    /// The islands are numbered by what first names one of their bodies: the contacts, then the welds, then the grabs.
    pub(super) fn contact_key(place: u32) -> u64 {
        u64::from(place)
    }

    pub(super) fn weld_key(&self, weld: usize) -> u64 {
        1 << 32 | u64::from(self.welds[weld])
    }

    pub(super) fn grab_key(place: u32) -> u64 {
        2 << 32 | u64::from(place)
    }
}

#[derive(Clone, Debug, Default)]
struct Region {
    /// The bodies, by their index in the step.
    ids: Vec<u32>,
    bodies: Vec<PhysicsBody>,
    welds: Vec<WeldDef>,
    /// By trigger that comes from a pair, and by contact outside island mode: the pair's place among the step's.
    trigger_places: Vec<u32>,
    contact_places: Vec<u32>,
    /// Pairs and welds: how much work it is.
    weight: u32,
    scratch: PhysicsScratch,
}

/// The regions of a step, kept for their memory.
#[derive(Clone, Debug, Default)]
pub(super) struct Regions {
    list: Vec<Region>,
    /// By body: the next one towards the root of its group, `NOBODY` if nothing names it.
    parent: Vec<u32>,
    /// By body: its place in its region. By root: the region of the group.
    place: Vec<u32>,
    region: Vec<u32>,
    weight: Vec<u32>,
    /// By pair of the step: its region.
    pair_region: Vec<u32>,
    marks: Vec<(u64, u32, u32)>,
    /// How many regions the next step has.
    count: usize,
    /// Steps left before the groups are looked at again.
    rest: u32,
}

fn root(parent: &mut [u32], mut body: u32) -> u32 {
    while parent[body as usize] != body {
        let up = parent[parent[body as usize] as usize];
        parent[body as usize] = up;
        body = up;
    }
    body
}

impl Regions {
    /// Finds the groups of `bodies` bodies; returns how many pairs and welds the biggest has.
    fn group(&mut self, bodies: usize, pairs: &[BodyPair], welds: &[WeldDef]) -> usize {
        // (Between steps every entry is `NOBODY`, see `forget`.)
        if self.parent.len() < bodies {
            for list in [&mut self.parent, &mut self.region, &mut self.place] {
                list.resize(bodies, NOBODY);
            }
            self.weight.resize(bodies, 0);
        }
        let parent = &mut self.parent[..];
        let mut biggest = 0;
        let named = pairs
            .iter()
            .map(|pair| (pair.body_a, pair.body_b))
            .chain(welds.iter().map(|weld| (weld.holder, weld.held)));
        for (a, b) in named.clone() {
            for body in [a, b] {
                if parent[body as usize] == NOBODY {
                    parent[body as usize] = body;
                }
            }
            let (a, b) = (root(parent, a), root(parent, b));
            if a != b {
                parent[a.max(b) as usize] = a.min(b);
            }
        }
        for (a, _) in named {
            let weight = &mut self.weight[root(parent, a) as usize];
            *weight += 1;
            biggest = biggest.max(*weight);
        }
        biggest as usize
    }

    /// Shares the groups out in about `wanted` regions.
    fn share(&mut self, pairs: &[BodyPair], welds: &[WeldDef], wanted: usize) {
        let parent = &mut self.parent[..];
        self.pair_region.clear();
        let share = (pairs.len() + welds.len()).div_ceil(wanted.max(1)).max(1) as u32;
        let mut count = 0;
        // (The region being filled; a group of a share or more gets one of its own.)
        let mut open = usize::MAX;
        for (index, pair) in pairs.iter().enumerate() {
            let group = root(parent, pair.body_a) as usize;
            if self.region[group] == NOBODY {
                self.region[group] = Self::region_for(
                    &mut self.list,
                    &mut count,
                    &mut open,
                    self.weight[group],
                    share,
                );
            }
            self.pair_region.push(self.region[group]);
            let region = &mut self.list[self.region[group] as usize];
            let [body_a, body_b] = [pair.body_a, pair.body_b].map(|body| {
                let place = &mut self.place[body as usize];
                if *place == NOBODY {
                    *place = region.ids.len() as u32;
                    region.ids.push(body);
                }
                *place
            });
            region.scratch.pairs.push(BodyPair {
                body_a,
                body_b,
                ..*pair
            });
            region.scratch.origins.pairs.push(index as u32);
        }
        for (index, weld) in welds.iter().enumerate() {
            let group = root(parent, weld.holder) as usize;
            if self.region[group] == NOBODY {
                self.region[group] = Self::region_for(
                    &mut self.list,
                    &mut count,
                    &mut open,
                    self.weight[group],
                    share,
                );
            }
            let region = &mut self.list[self.region[group] as usize];
            let [holder, held] = [weld.holder, weld.held].map(|body| {
                let place = &mut self.place[body as usize];
                if *place == NOBODY {
                    *place = region.ids.len() as u32;
                    region.ids.push(body);
                }
                *place
            });
            region.welds.push(WeldDef {
                holder,
                held,
                ..*weld
            });
            region.scratch.origins.welds.push(index as u32);
        }
        self.count = count;
    }

    /// Leaves the lists by body as they were before the step.
    fn forget(&mut self) {
        for region in &self.list[..self.count] {
            for &id in &region.ids {
                let id = id as usize;
                (self.parent[id], self.region[id], self.place[id]) = (NOBODY, NOBODY, NOBODY);
                self.weight[id] = 0;
            }
        }
    }

    /// The same, when the groups were found and not shared out.
    fn forget_groups(&mut self, pairs: &[BodyPair], welds: &[WeldDef]) {
        let named = pairs
            .iter()
            .flat_map(|pair| [pair.body_a, pair.body_b])
            .chain(welds.iter().flat_map(|weld| [weld.holder, weld.held]));
        for body in named {
            self.parent[body as usize] = NOBODY;
            self.weight[body as usize] = 0;
        }
    }

    fn region_for(
        list: &mut Vec<Region>,
        count: &mut usize,
        open: &mut usize,
        weight: u32,
        share: u32,
    ) -> u32 {
        let alone = weight >= share;
        let at = if !alone && *open != usize::MAX && list[*open].weight < share {
            *open
        } else {
            if list.len() == *count {
                list.push(Region::default());
            }
            let region = &mut list[*count];
            region.ids.clear();
            region.welds.clear();
            region.weight = 0;
            region.scratch.pairs.clear();
            region.scratch.origins.pairs.clear();
            region.scratch.origins.welds.clear();
            *count += 1;
            if !alone {
                *open = *count - 1;
            }
            *count - 1
        };
        list[at].weight += weight;
        at as u32
    }
}

impl Region {
    /// The poses, the contacts and the solver for the region's bodies.
    fn run(
        &mut self,
        bodies: &[PhysicsBody],
        solver: &[SolverBody],
        config: &PhysicsConfig,
        dt: f32,
        island_mode: bool,
        warm: Warm<'_>,
    ) {
        let scratch = &mut self.scratch;
        self.bodies.clear();
        self.bodies
            .extend(self.ids.iter().map(|&id| bodies[id as usize]));
        scratch.solver.clear();
        scratch
            .solver
            .extend(self.ids.iter().map(|&id| solver[id as usize]));
        let count = self.bodies.len();
        scratch.unmade.clear();
        scratch.unmade.resize(count, Unmade::default());
        scratch
            .collider_aabbs
            .resize(count * MAX_COLLIDERS, Aabb::default());
        scratch
            .collider_poses
            .resize(count * MAX_COLLIDERS, Pose::new(Vec2::ZERO, 0.0));
        scratch.pair_bodies.clear();
        scratch.pair_bodies.resize(count, false);
        for pair in &scratch.pairs {
            scratch.pair_bodies[pair.body_a as usize] = true;
            scratch.pair_bodies[pair.body_b as usize] = true;
        }
        for (index, body) in self.bodies.iter().enumerate() {
            if scratch.pair_bodies[index] {
                let slots = index * MAX_COLLIDERS..(index + 1) * MAX_COLLIDERS;
                place_colliders(
                    body,
                    &mut scratch.collider_poses[slots.clone()],
                    &mut scratch.collider_aabbs[slots],
                );
            }
        }
        scratch.broken_welds.clear();
        scratch.new_welds.clear();
        scratch.marks.clear();
        scratch.work = PhysicsWork::default();
        // (Without islands every trigger is a pair's.)
        scratch.paired_triggers = usize::MAX;
        scratch.joint_carried.clear();
        scratch.carried.clear();
        contacts_and_solver(
            &self.bodies,
            scratch,
            config,
            dt,
            1,
            false,
            &self.welds,
            island_mode,
            Some(warm),
            &mut Instant::now(),
        );
        if !island_mode {
            carry_impulses(scratch);
            publish_impulses(scratch);
        }
        self.name_by_step(island_mode);
    }
}

impl Region {
    /// Names the bodies of the results by their index in the step, and notes which pair each trigger and contact comes from.
    fn name_by_step(&mut self, island_mode: bool) {
        let (ids, scratch) = (&self.ids, &mut self.scratch);
        scratch.paired_triggers = scratch.paired_triggers.min(scratch.triggers.len());
        let mut cursor = scratch.origins.cursor(&scratch.pairs);
        self.trigger_places.clear();
        self.trigger_places.extend(
            scratch.triggers[..scratch.paired_triggers]
                .iter()
                .map(|trigger| cursor.place(trigger.body_a as u32, trigger.body_b as u32)),
        );
        self.contact_places.clear();
        // (Without islands the contacts are still the pairs', whatever the mode.)
        if !island_mode || scratch.marks.is_empty() {
            let mut cursor = scratch.origins.cursor(&scratch.pairs);
            self.contact_places.extend(
                scratch
                    .contacts
                    .iter()
                    .map(|event| cursor.place(event.body_a as u32, event.body_b as u32)),
            );
        }
        let named = |body: &mut usize| *body = ids[*body] as usize;
        for trigger in &mut scratch.triggers {
            named(&mut trigger.body_a);
            named(&mut trigger.body_b);
        }
        for event in &mut scratch.contacts {
            named(&mut event.body_a);
            named(&mut event.body_b);
        }
        for weld in &mut scratch.new_welds {
            (weld.holder, weld.held) = (ids[weld.holder as usize], ids[weld.held as usize]);
        }
        for (held, _) in &mut scratch.broken_welds {
            *held = ids[*held as usize];
        }
    }
}

/// The contacts and the solver of the whole step (one step a tick), by the regions of [`share_out`]. The bodies and their solver copies are
/// made already.
pub(super) fn solve_by_regions(
    bodies: &[PhysicsBody],
    scratch: &mut PhysicsScratch,
    config: &PhysicsConfig,
    dt: f32,
    island_mode: bool,
) {
    let mut regions = std::mem::take(&mut scratch.regions);
    let count = regions.count;
    let warm = Warm {
        contacts: &scratch.carried,
        joints: &scratch.joint_carried,
    };
    let solver = &scratch.solver[..];
    for region in &regions.list[..count] {
        scratch.work.region_bodies += region.ids.len() as u64;
    }
    let run = |region: &mut Region| region.run(bodies, solver, config, dt, island_mode, warm);
    if scratch.threads > 1 && count > 1 {
        scratch.work.hand_offs += 1;
        let mut order: Vec<&mut Region> = regions.list[..count].iter_mut().collect();
        order.sort_by_key(|region| std::cmp::Reverse(region.weight));
        order.into_par_iter().with_max_len(1).for_each(run);
    } else {
        regions.list[..count].iter_mut().for_each(run);
    }
    // The bodies nothing names, and that were made all the same.
    let max_angular = config.max_rotation_speed.to_radians();
    for (index, unmade) in scratch.unmade.iter().enumerate() {
        if !unmade.pending && regions.place[index] == NOBODY {
            integrate_free(&mut scratch.solver[index], config, dt, max_angular);
        }
    }
    regions.forget();
    let list = &regions.list[..count];
    let marks = &mut regions.marks;
    marks.clear();
    scratch.triggers.clear();
    scratch.constraints.clear();
    scratch.contacts.clear();
    for (at, region) in list.iter().enumerate() {
        for (&id, solved) in region.ids.iter().zip(&region.scratch.solver) {
            scratch.solver[id as usize] = *solved;
        }
        marks.extend(
            region
                .scratch
                .marks
                .iter()
                .enumerate()
                .map(|(island, mark)| (mark.key, at as u32, island as u32)),
        );
    }
    let by_island = island_mode && !marks.is_empty();
    // What comes from the pairs, in their order: each region's is in that order already.
    let mut next = vec![(0usize, 0usize); count];
    for (pair, &at) in regions.pair_region.iter().enumerate() {
        let region = &list[at as usize];
        let (trigger, contact) = &mut next[at as usize];
        while region.trigger_places.get(*trigger) == Some(&(pair as u32)) {
            scratch.triggers.push(region.scratch.triggers[*trigger]);
            *trigger += 1;
        }
        while !by_island && region.contact_places.get(*contact) == Some(&(pair as u32)) {
            scratch.contacts.push(region.scratch.contacts[*contact]);
            *contact += 1;
        }
    }
    // The mouths' overlaps go after them.
    let paired = scratch.triggers.len();
    for region in list {
        scratch
            .triggers
            .extend_from_slice(&region.scratch.triggers[region.scratch.paired_triggers..]);
    }
    scratch.triggers[paired..].sort_unstable_by_key(|trigger| (trigger.body_a, trigger.body_b));
    if by_island {
        marks.sort_unstable();
    }
    let mut sizes = Vec::with_capacity(marks.len());
    for &(_, at, island) in marks.iter() {
        let from = &list[at as usize].scratch;
        let mark = from.marks[island as usize];
        sizes.push(mark.bodies);
        if !by_island {
            continue;
        }
        let before = if island > 0 {
            from.marks[island as usize - 1]
        } else {
            IslandMark::default()
        };
        scratch
            .contacts
            .extend_from_slice(&from.contacts[before.events as usize..mark.events as usize]);
        scratch
            .new_welds
            .extend_from_slice(&from.new_welds[before.new_welds as usize..mark.new_welds as usize]);
        scratch
            .broken_welds
            .extend_from_slice(&from.broken_welds[before.welds as usize..mark.welds as usize]);
    }
    scratch.load.record_islands(&sizes);
    scratch.carried.clear();
    // (Without islands in island mode, and without it, the welds' impulses stay as they were.)
    let joints = by_island;
    if joints {
        scratch.joint_carried.clear();
    }
    for region in list {
        scratch.carried.extend_from_slice(&region.scratch.carried);
        if joints {
            scratch
                .joint_carried
                .extend_from_slice(&region.scratch.joint_carried);
        }
        scratch.work.copies += region.scratch.work.copies;
    }
    // (Each region's are in order.)
    scratch.carried.sort_by_key(|entry| entry.key);
    scratch
        .joint_carried
        .sort_unstable_by_key(|entry| (entry.0, entry.1));
    scratch.regions = regions;
}

/// Shares the step's work out in regions and returns how many there are, 0 for a step solved as a whole: a pool takes one a thread at most, with
/// `min_region_pairs` pairs each at least (one region or one thread gain nothing: the copies are for the pool), and only if no group is too big.
pub(super) fn share_out(scratch: &mut PhysicsScratch, bodies: usize, welds: &[WeldDef]) -> usize {
    let forced = scratch.forced_regions;
    let work = scratch.pairs.len();
    let wanted = if forced > 0 {
        forced
    } else {
        scratch.threads.min(work / scratch.min_region_pairs.max(1))
    };
    let regions = &mut scratch.regions;
    if forced == 0 {
        if wanted < 2 {
            return 0;
        }
        if regions.rest > 0 {
            regions.rest -= 1;
            return 0;
        }
    }
    let biggest = regions.group(bodies, &scratch.pairs, welds);
    if forced == 0 && biggest > work.div_ceil(wanted.min(BIGGEST_GROUP)) {
        regions.forget_groups(&scratch.pairs, welds);
        regions.rest = REST;
        return 0;
    }
    regions.share(&scratch.pairs, welds, wanted);
    regions.count
}

/// Tests: the step just solved with `wanted` regions (0: as a whole) leaves in `solved` what the other way leaves, item by item and in the same
/// order. `other` is the scratch as it was before the contacts.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn assert_same_either_way(
    bodies: &[PhysicsBody],
    solved: &PhysicsScratch,
    mut other: PhysicsScratch,
    config: &PhysicsConfig,
    dt: f32,
    welds: &[WeldDef],
    island_mode: bool,
    wanted: usize,
) {
    let scratch = &mut other;
    if wanted == 0 {
        scratch.forced_regions = 3;
        share_out(scratch, bodies.len(), welds);
        solve_by_regions(bodies, scratch, config, dt, island_mode);
    } else {
        for (index, body) in bodies.iter().enumerate() {
            if scratch.pair_bodies[index] {
                let slots = index * MAX_COLLIDERS..(index + 1) * MAX_COLLIDERS;
                place_colliders(
                    body,
                    &mut scratch.collider_poses[slots.clone()],
                    &mut scratch.collider_aabbs[slots],
                );
            }
        }
        contacts_and_solver(
            bodies,
            scratch,
            config,
            dt,
            1,
            false,
            welds,
            island_mode,
            None,
            &mut Instant::now(),
        );
        if !island_mode {
            carry_impulses(scratch);
            publish_impulses(scratch);
        }
    }
    let same = |what: &str, a: &dyn std::fmt::Debug, b: &dyn std::fmt::Debug| {
        assert_eq!(
            format!("{a:?}"),
            format!("{b:?}"),
            "{what}: {wanted} regions differ from the other way (island mode: {island_mode})"
        );
    };
    same("contacts", &solved.contacts, &other.contacts);
    same("triggers", &solved.triggers, &other.triggers);
    same("new welds", &solved.new_welds, &other.new_welds);
    same("broken welds", &solved.broken_welds, &other.broken_welds);
    same("carried impulses", &solved.carried, &other.carried);
    same(
        "welds' impulses",
        &solved.joint_carried,
        &other.joint_carried,
    );
    same("islands", &solved.load, &other.load);
    for (index, unmade) in solved.unmade.iter().enumerate() {
        if !unmade.pending {
            same(
                &format!("body {index}"),
                &solved.solver[index],
                &other.solver[index],
            );
        }
    }
}
