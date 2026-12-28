use super::*;
use std::cmp::Reverse;

/// The bodies the tick's near contacts hold, stepped `config.fine_steps` times (the game's ten physics steps per tick) with the contacts found again at
/// every step. Bodies that touch, directly or through others, form islands that do not influence each other; each island is stepped by itself (on the
/// pool when there are many), its colliders' poses, the contacts of its candidate pairs and the soft step of one substep made again at every step, its
/// muscles' force turning with the body from step to step. The impulses of the steps are added to the contact events of the tick, and the last step's
/// impulses are what the next tick warm starts from.
#[allow(clippy::too_many_arguments)]
pub(super) fn fine_steps(
    bodies: &[PhysicsBody],
    scratch: &mut PhysicsScratch,
    config: &PhysicsConfig,
    dt: f32,
    max_angular: f32,
    threads: usize,
    welds: &[WeldDef],
    grabs: &[GrabPair],
    warm: Option<regions::Warm<'_>>,
) {
    let mut sub = Instant::now();
    let min_island_bodies = scratch.min_island_bodies.max(1);
    // One step per tick (the game at 1x) with the Box2D 2.4 solver: the same islands, one step, the rigid solver and rigid joints.
    let one_step = config.fine_steps <= 1;
    let steps = if one_step {
        1
    } else {
        config.fine_steps.max(2)
    };
    let h = dt / steps as f32;
    let inv_h = 1.0 / h;
    let rigid_solver = config.box2d_solver && one_step;
    let contact_hertz = if rigid_solver {
        0.0
    } else {
        config.contact_hertz.min(0.25 * inv_h)
    };
    let params = IslandParams {
        substeps: 1,
        h,
        inv_h,
        soft: make_soft(contact_hertz, config.contact_damping_ratio, h),
        soft_static: make_soft(2.0 * contact_hertz, config.contact_damping_ratio, h),
        push_speed: config.contact_push_speed,
        max_translation_speed: config.max_translation_speed,
        max_angular,
        bounce_threshold: config.bounce_threshold,
        joint_soft: if rigid_solver {
            make_soft(0.0, JOINT_DAMPING_RATIO, h)
        } else {
            make_soft(JOINT_HERTZ, JOINT_DAMPING_RATIO, h)
        },
        rigid: rigid_solver.then_some(RigidSolver {
            velocity_iterations: config.velocity_iterations.max(1),
            position_iterations: config.position_iterations,
            baumgarte: config.baumgarte,
            max_linear_correction: config.max_linear_correction,
            linear_slop: config.linear_slop,
            restitution_velocity_bias: config.restitution_velocity_bias,
        }),
    };
    let global = &mut scratch.solver;
    let constraints = &scratch.constraints;
    let holds = |constraint: &ContactConstraint| constraint.normal_mass != 0.0 && constraint.near;
    // The bodies the near contacts hold, once each, and their places (reuse persistent scratch map to avoid O(N) alloc/memset).
    let mut place = std::mem::take(&mut scratch.island_place);
    if place.len() < global.len() {
        place.resize(global.len(), u32::MAX);
    }
    let mut held: Vec<u32> = Vec::new();
    // In a region: by held body, the place in the whole step of what named it first.
    let mut keys: Vec<u64> = Vec::new();
    let origins = &scratch.origins;
    let mut cursor = origins.cursor(&scratch.pairs);
    for constraint in constraints.iter().filter(|constraint| holds(constraint)) {
        if warm.is_some() {
            let key =
                regions::Origins::contact_key(cursor.place(constraint.body_a, constraint.body_b));
            for body in [constraint.body_a, constraint.body_b] {
                if place[body as usize] == u32::MAX {
                    keys.push(key);
                }
            }
        }
        for body in [constraint.body_a, constraint.body_b] {
            if place[body as usize] == u32::MAX {
                place[body as usize] = held.len() as u32;
                held.push(body);
            }
        }
    }
    for (index, weld) in welds.iter().enumerate() {
        for body in [weld.holder, weld.held] {
            if warm.is_some() && place[body as usize] == u32::MAX {
                keys.push(origins.weld_key(index));
            }
            if place[body as usize] == u32::MAX {
                place[body as usize] = held.len() as u32;
                held.push(body);
            }
        }
    }
    let mut cursor = origins.cursor(&scratch.pairs);
    for grab in grabs {
        // (The bodies of a welded one are in already.)
        let key = if warm.is_some() && !grab.welded {
            regions::Origins::grab_key(cursor.place(grab.holder, grab.target))
        } else {
            0
        };
        for body in [grab.holder, grab.target] {
            if warm.is_some() && place[body as usize] == u32::MAX {
                keys.push(key);
            }
            if place[body as usize] == u32::MAX {
                place[body as usize] = held.len() as u32;
                held.push(body);
            }
        }
    }
    if held.is_empty() {
        scratch.island_place = place;
        scratch.carried.clear();
        return;
    }
    let mut parent: Vec<u32> = (0..held.len() as u32).collect();
    fn find(parent: &mut [u32], mut node: u32) -> u32 {
        while parent[node as usize] != node {
            let up = parent[parent[node as usize] as usize];
            parent[node as usize] = up;
            node = up;
        }
        node
    }
    for constraint in constraints.iter().filter(|constraint| holds(constraint)) {
        let a = find(&mut parent, place[constraint.body_a as usize]);
        let b = find(&mut parent, place[constraint.body_b as usize]);
        if a != b {
            parent[a.max(b) as usize] = a.min(b);
        }
    }
    for weld in welds {
        let a = find(&mut parent, place[weld.holder as usize]);
        let b = find(&mut parent, place[weld.held as usize]);
        if a != b {
            parent[a.max(b) as usize] = a.min(b);
        }
    }
    for grab in grabs {
        if one_step && !grab.welded && !grab.overlaps {
            continue;
        }
        let a = find(&mut parent, place[grab.holder as usize]);
        let b = find(&mut parent, place[grab.target as usize]);
        if a != b {
            parent[a.max(b) as usize] = a.min(b);
        }
    }
    let mut island_of_root = vec![u32::MAX; held.len()];
    let mut island_of_place = vec![0u32; held.len()];
    let mut island_bodies: Vec<u32> = Vec::new();
    let mut island_keys: Vec<u64> = Vec::new();
    for (p, island_slot) in island_of_place.iter_mut().enumerate() {
        let root = find(&mut parent, p as u32) as usize;
        if island_of_root[root] == u32::MAX {
            island_of_root[root] = island_bodies.len() as u32;
            island_bodies.push(0);
            if warm.is_some() {
                island_keys.push(keys[p]);
            }
        }
        *island_slot = island_of_root[root];
        island_bodies[island_of_root[root] as usize] += 1;
    }
    let island_count = island_bodies.len();
    if warm.is_none() {
        scratch.load.record_islands(&island_bodies);
    }
    // (The solver's copy and the body in, the solver's copy out.)
    scratch.work.copies += 3 * held.len() as u64;
    let mut body_start = vec![0u32; island_count + 1];
    for i in 0..island_count {
        body_start[i + 1] = body_start[i] + island_bodies[i];
    }
    let mut new_place = vec![0u32; held.len()];
    let mut local: Vec<SolverBody> = vec![SolverBody::default(); held.len()];
    let mut local_bodies: Vec<PhysicsBody> = Vec::with_capacity(held.len());
    let mut next_body = body_start.clone();
    let mut order: Vec<u32> = vec![0; held.len()];
    for p in 0..held.len() {
        let island = island_of_place[p] as usize;
        new_place[p] = next_body[island];
        order[next_body[island] as usize] = p as u32;
        local[next_body[island] as usize] = global[held[p] as usize];
        next_body[island] += 1;
    }
    let mut global_of_local: Vec<u32> = Vec::with_capacity(held.len());
    for &p in &order {
        local_bodies.push(bodies[held[p as usize] as usize]);
        global_of_local.push(held[p as usize]);
    }
    // The candidate pairs of each island, with the bodies' places inside it (the constraints of a pair follow each other): the contacts' pairs
    // first, in the constraints' order, then the pairs the welds and the grabs add. They end up in one array, island by island (a list per island
    // was 7,000 allocations a tick in a world of 30,000 bibites, made and freed on one thread).
    let mut last_pair: Vec<(u32, u32)> = vec![(u32::MAX, u32::MAX); island_count];
    let mut contact_pairs: Vec<(u32, BodyPair)> = Vec::new();
    // Which pairs an island has, asked for the bodies of the welds and the grabs (see `KnownPairs`).
    let mut known = KnownPairs::new(held.len());
    for weld in welds {
        known.mark(place[weld.holder as usize]);
        known.mark(place[weld.held as usize]);
    }
    for grab in grabs {
        if one_step && !grab.welded && !grab.overlaps {
            continue;
        }
        known.mark(place[grab.holder as usize]);
        known.mark(place[grab.target as usize]);
    }
    for constraint in constraints.iter().filter(|constraint| holds(constraint)) {
        let pa = place[constraint.body_a as usize] as usize;
        let pb = place[constraint.body_b as usize] as usize;
        let island = island_of_place[pa] as usize;
        let base = body_start[island];
        let (la, lb) = (new_place[pa] - base, new_place[pb] - base);
        if last_pair[island] == (la, lb) {
            continue;
        }
        last_pair[island] = (la, lb);
        known.insert(pa as u32, pb as u32);
        contact_pairs.push((
            island as u32,
            BodyPair {
                body_a: la,
                body_b: lb,
                tag_a: local_bodies[new_place[pa] as usize].tag,
                tag_b: local_bodies[new_place[pb] as usize].tag,
            },
        ));
    }
    // By island, each island's in the order they came (a counting sort).
    let mut contact_start = vec![0u32; island_count + 1];
    for (island, _) in &contact_pairs {
        contact_start[*island as usize + 1] += 1;
    }
    for island in 0..island_count {
        contact_start[island + 1] += contact_start[island];
    }
    let mut island_contact_pairs = vec![BodyPair::default(); contact_pairs.len()];
    {
        let mut next = contact_start.clone();
        for (island, pair) in &contact_pairs {
            island_contact_pairs[next[*island as usize] as usize] = *pair;
            next[*island as usize] += 1;
        }
    }
    // The pairs the welds and the grabs add (one the island has already is not added again), each island's a list threaded through one array.
    let mut extras = ExtraPairs {
        pairs: Vec::new(),
        next: Vec::new(),
        head: vec![u32::MAX; island_count],
        tail: vec![u32::MAX; island_count],
    };
    // The welds: their pair collides too (the game's joints are made with `enableCollision`), and what they carried from the last step.
    // Flat array indexed by `weld_start[island]..weld_start[island + 1]` (avoids `island_count` heap `Vec` allocations every tick).
    let mut weld_items: Vec<(u32, WeldState)> = Vec::with_capacity(welds.len());
    for weld in welds {
        let (pa, pb) = (
            place[weld.holder as usize] as usize,
            place[weld.held as usize] as usize,
        );
        let island = island_of_place[pa] as usize;
        let base = body_start[island];
        let (la, lb) = (new_place[pa] - base, new_place[pb] - base);
        extras.add(
            island,
            BodyPair {
                body_a: la,
                body_b: lb,
                tag_a: local_bodies[new_place[pa] as usize].tag,
                tag_b: local_bodies[new_place[pb] as usize].tag,
            },
            (pa as u32, pb as u32),
            &mut known,
        );
        let tag = local_bodies[new_place[pb] as usize].tag;
        let holder_tag = local_bodies[new_place[pa] as usize].tag;
        let (mut linear, mut angular) = (Vec2::ZERO, 0.0);
        let joints = warm.map_or(&scratch.joint_carried[..], |warm| warm.joints);
        if let Ok(at) = joints.binary_search_by_key(&(tag, holder_tag), |entry| (entry.0, entry.1))
        {
            (linear, angular) = (joints[at].2, joints[at].3);
        }
        weld_items.push((
            island as u32,
            WeldState {
                holder: la,
                held: lb,
                angle: weld.angle,
                holder_origin_in_held: (-weld.anchor).rotate(-weld.angle),
                break_force: weld.break_force,
                linear,
                angular,
                broken: false,
                held_global: weld.held,
                tag,
                holder_tag,
            },
        ));
    }
    let mut weld_start = vec![0u32; island_count + 1];
    for (island, _) in &weld_items {
        weld_start[*island as usize + 1] += 1;
    }
    for island in 0..island_count {
        weld_start[island + 1] += weld_start[island];
    }
    let mut island_welds_flat: Vec<WeldState> = vec![
        WeldState {
            holder: 0,
            held: 0,
            angle: 0.0,
            holder_origin_in_held: Vec2::ZERO,
            break_force: 0.0,
            linear: Vec2::ZERO,
            angular: 0.0,
            broken: false,
            held_global: 0,
            tag: 0,
            holder_tag: 0,
        };
        weld_items.len()
    ];
    {
        let mut next = weld_start.clone();
        for (island, weld) in weld_items {
            island_welds_flat[next[island as usize] as usize] = weld;
            next[island as usize] += 1;
        }
    }
    // The grabs: a pair that may be grabbed collides too, and its mouth's trigger is tested at every step.
    let mut grab_items: Vec<(u32, LocalGrab)> = Vec::with_capacity(grabs.len());
    for grab in grabs {
        if one_step && !grab.welded && !grab.overlaps {
            continue;
        }
        let (pa, pb) = (
            place[grab.holder as usize] as usize,
            place[grab.target as usize] as usize,
        );
        let island = island_of_place[pa] as usize;
        let base = body_start[island];
        let (la, lb) = (new_place[pa] - base, new_place[pb] - base);
        extras.add(
            island,
            BodyPair {
                body_a: la,
                body_b: lb,
                tag_a: local_bodies[new_place[pa] as usize].tag,
                tag_b: local_bodies[new_place[pb] as usize].tag,
            },
            (pa as u32, pb as u32),
            &mut known,
        );
        grab_items.push((
            island as u32,
            LocalGrab {
                holder: la,
                target: lb,
                sensor: grab.sensor,
                welded: grab.welded,
                inside: grab.overlaps,
            },
        ));
    }
    // Island `i`'s pairs are `all_pairs[pair_start[i]..pair_start[i + 1]]`: its contacts' pairs, then the ones the welds and the grabs added.
    let mut pair_start = vec![0u32; island_count + 1];
    let mut all_pairs: Vec<BodyPair> =
        Vec::with_capacity(island_contact_pairs.len() + extras.pairs.len());
    let mut extra_start = vec![0u32; island_count + 1];
    let mut all_extra_pairs: Vec<BodyPair> = Vec::with_capacity(extras.pairs.len());
    for island in 0..island_count {
        all_pairs.extend_from_slice(
            &island_contact_pairs
                [contact_start[island] as usize..contact_start[island + 1] as usize],
        );
        let mut at = extras.head[island];
        while at != u32::MAX {
            let p = extras.pairs[at as usize];
            all_pairs.push(p);
            all_extra_pairs.push(p);
            at = extras.next[at as usize];
        }
        pair_start[island + 1] = all_pairs.len() as u32;
        extra_start[island + 1] = all_extra_pairs.len() as u32;
    }
    // When `steps == 1 && !config.catch_fast_approach`, `PhysNarrow` already ran on the exact initial poses for every pair in
    // `island_contact_pairs`. Bucket those precomputed constraints & contact events by island so `run_island` only runs
    // `narrow_phase_into` on `all_extra_pairs` (weld/grab pairs not already in `island_contact_pairs`).
    let reuse_narrow = one_step && !config.catch_fast_approach;
    let mut con_start = vec![0u32; if reuse_narrow { island_count + 1 } else { 1 }];
    let mut ev_start = vec![0u32; if reuse_narrow { island_count + 1 } else { 1 }];
    let mut island_constraints: Vec<ContactConstraint> = Vec::new();
    let mut island_events: Vec<ContactEvent> = Vec::new();
    if reuse_narrow {
        let contacts = &scratch.contacts;
        let mut last_ev = vec![u32::MAX; island_count];
        for constraint in constraints.iter().filter(|constraint| holds(constraint)) {
            let pa = place[constraint.body_a as usize] as usize;
            let island = island_of_place[pa] as usize;
            con_start[island + 1] += 1;
            if constraint.event != u32::MAX && last_ev[island] != constraint.event {
                last_ev[island] = constraint.event;
                ev_start[island + 1] += 1;
            }
        }
        for island in 0..island_count {
            con_start[island + 1] += con_start[island];
            ev_start[island + 1] += ev_start[island];
        }
        let total_con = con_start[island_count] as usize;
        let total_ev = ev_start[island_count] as usize;
        if total_con > 0 {
            island_constraints = vec![constraints[0]; total_con];
            island_events = vec![ContactEvent::default(); total_ev];
            let mut next_con = con_start.clone();
            let mut next_ev = ev_start.clone();
            last_ev.fill(u32::MAX);
            for constraint in constraints.iter().filter(|constraint| holds(constraint)) {
                let pa = place[constraint.body_a as usize] as usize;
                let pb = place[constraint.body_b as usize] as usize;
                let island = island_of_place[pa] as usize;
                let base = body_start[island];
                let (la, lb) = (new_place[pa] - base, new_place[pb] - base);
                let local_ev = if constraint.event == u32::MAX {
                    u32::MAX
                } else {
                    if last_ev[island] != constraint.event {
                        last_ev[island] = constraint.event;
                        let mut ev = contacts[constraint.event as usize];
                        ev.body_a = la as usize;
                        ev.body_b = lb as usize;
                        island_events[next_ev[island] as usize] = ev;
                        next_ev[island] += 1;
                    }
                    (next_ev[island] - 1) - ev_start[island]
                };
                let mut c = *constraint;
                c.body_a = la;
                c.body_b = lb;
                c.event = local_ev;
                island_constraints[next_con[island] as usize] = c;
                next_con[island] += 1;
            }
        }
    }
    // Island `i`'s grabs are `island_grabs[grab_start[i]..grab_start[i + 1]]`, in the order they came (a stable sort by island).
    grab_items.sort_by_key(|(island, _)| *island);
    let mut grab_start = vec![0u32; island_count + 1];
    for (island, _) in &grab_items {
        grab_start[*island as usize + 1] += 1;
    }
    for island in 0..island_count {
        grab_start[island + 1] += grab_start[island];
    }
    let mut island_grabs: Vec<LocalGrab> = grab_items.into_iter().map(|(_, grab)| grab).collect();
    #[cfg(test)]
    {
        // The lists a list per island gave (the code these arrays replaced): the same pairs in the same order, the same grabs.
        let mut old_pairs: Vec<Vec<BodyPair>> = vec![Vec::new(); island_count];
        for constraint in constraints.iter().filter(|constraint| holds(constraint)) {
            let pa = place[constraint.body_a as usize] as usize;
            let pb = place[constraint.body_b as usize] as usize;
            let island = island_of_place[pa] as usize;
            let base = body_start[island];
            let (la, lb) = (new_place[pa] - base, new_place[pb] - base);
            let pairs = &mut old_pairs[island];
            if pairs
                .last()
                .is_some_and(|last| last.body_a == la && last.body_b == lb)
            {
                continue;
            }
            pairs.push(BodyPair {
                body_a: la,
                body_b: lb,
                tag_a: local_bodies[new_place[pa] as usize].tag,
                tag_b: local_bodies[new_place[pb] as usize].tag,
            });
        }
        let mut old_grabs: Vec<Vec<(u32, u32, u8, bool)>> = vec![Vec::new(); island_count];
        let joined = welds
            .iter()
            .map(|weld| (weld.holder, weld.held, None))
            .chain(
                grabs
                    .iter()
                    .filter(|grab| !(one_step && !grab.welded && !grab.overlaps))
                    .map(|grab| (grab.holder, grab.target, Some(*grab))),
            );
        for (holder, other, grab) in joined {
            let (pa, pb) = (
                place[holder as usize] as usize,
                place[other as usize] as usize,
            );
            let island = island_of_place[pa] as usize;
            let base = body_start[island];
            let (la, lb) = (new_place[pa] - base, new_place[pb] - base);
            let pairs = &mut old_pairs[island];
            if !pairs.iter().any(|pair| {
                (pair.body_a == la && pair.body_b == lb) || (pair.body_a == lb && pair.body_b == la)
            }) {
                pairs.push(BodyPair {
                    body_a: la,
                    body_b: lb,
                    tag_a: local_bodies[new_place[pa] as usize].tag,
                    tag_b: local_bodies[new_place[pb] as usize].tag,
                });
            }
            if let Some(grab) = grab {
                old_grabs[island].push((la, lb, grab.sensor, grab.welded));
            }
        }
        for island in 0..island_count {
            assert_eq!(
                &all_pairs[pair_start[island] as usize..pair_start[island + 1] as usize],
                &old_pairs[island][..],
                "island {island}: the candidate pairs differ from the ones a list per island gave"
            );
            let flat: Vec<(u32, u32, u8, bool)> = island_grabs
                [grab_start[island] as usize..grab_start[island + 1] as usize]
                .iter()
                .map(|grab| (grab.holder, grab.target, grab.sensor, grab.welded))
                .collect();
            assert_eq!(
                flat, old_grabs[island],
                "island {island}: the grabs differ from the ones a list per island gave"
            );
        }
    }
    for &body in &held {
        place[body as usize] = u32::MAX;
    }
    scratch.island_place = place;
    scratch.clock.lap(Stage::PhysSolveSetup, &mut sub);
    let carried_global = std::mem::take(&mut scratch.carried);
    // (In a region: where each island's results end.)
    let mut ends: Vec<(usize, usize, usize)> = Vec::new();
    let outputs: Vec<IslandOutput> = {
        let mut pieces: Vec<IslandPiece<'_>> = Vec::with_capacity(island_count);
        let (mut solver_rest, mut bodies_rest, mut index_rest, mut grabs_rest) = (
            &mut local[..],
            &local_bodies[..],
            &global_of_local[..],
            &mut island_grabs[..],
        );
        for island in 0..island_count {
            let count = island_bodies[island] as usize;
            let (solver_part, rest_s) = solver_rest.split_at_mut(count);
            let (bodies_part, rest_b) = bodies_rest.split_at(count);
            let (index_part, rest_i) = index_rest.split_at(count);
            let (grab_part, rest_g) =
                grabs_rest.split_at_mut((grab_start[island + 1] - grab_start[island]) as usize);
            solver_rest = rest_s;
            bodies_rest = rest_b;
            index_rest = rest_i;
            grabs_rest = rest_g;
            pieces.push(IslandPiece {
                solver: solver_part,
                bodies: bodies_part,
                pairs: &all_pairs[pair_start[island] as usize..pair_start[island + 1] as usize],
                extra_pairs: &all_extra_pairs
                    [extra_start[island] as usize..extra_start[island + 1] as usize],
                pre_constraints: if reuse_narrow && !island_constraints.is_empty() {
                    &island_constraints[con_start[island] as usize..con_start[island + 1] as usize]
                } else {
                    &[]
                },
                pre_events: if reuse_narrow && !island_events.is_empty() {
                    &island_events[ev_start[island] as usize..ev_start[island + 1] as usize]
                } else {
                    &[]
                },
                indices: index_part,
                welds: &island_welds_flat
                    [weld_start[island] as usize..weld_start[island + 1] as usize],
                grabs: grab_part,
            });
        }
        let carried = warm.map_or(&carried_global[..], |warm| warm.contacts);
        let global_poses = &scratch.collider_poses[..];
        let global_aabbs = &scratch.collider_aabbs[..];
        let pair_bodies = &scratch.pair_bodies[..];
        if threads > 1 && island_count >= 2 * ISLANDS_PER_CHUNK && held.len() >= min_island_bodies {
            use rayon::prelude::*;
            scratch.work.hand_offs += 1;
            // Runs of islands in their order, each about an even share of the work (an island bigger than a share is a run of its own), started
            // the heaviest first: a big island that one worker picked up last was the whole step's tail. The outputs are put back in the
            // islands' order, so what the step leaves is the serial one's (each island writes only its own bodies and its own output).
            let weights: Vec<usize> = pieces
                .iter()
                .map(|piece| piece.solver.len() + piece.pairs.len())
                .collect();
            let runs = island_runs(&weights, threads * 8, ISLANDS_PER_CHUNK);
            let mut tasks: Vec<(usize, usize, &mut [IslandPiece<'_>])> =
                Vec::with_capacity(runs.len());
            let mut rest = &mut pieces[..];
            for (index, &(len, weight)) in runs.iter().enumerate() {
                let (run, tail) = rest.split_at_mut(len);
                rest = tail;
                tasks.push((index, weight, run));
            }
            tasks.sort_by_key(|&(index, weight, _)| (Reverse(weight), index));
            let mut done: Vec<(usize, IslandOutput)> = tasks
                .into_par_iter()
                .with_max_len(1)
                .map_init(IslandScratch::default, |work, (index, _, run)| {
                    let mut out = IslandOutput::default();
                    for piece in run.iter_mut() {
                        run_island(
                            work,
                            piece,
                            carried,
                            global_poses,
                            global_aabbs,
                            pair_bodies,
                            config,
                            &params,
                            steps,
                            reuse_narrow,
                            &mut out,
                        );
                    }
                    (index, out)
                })
                .collect();
            done.sort_unstable_by_key(|&(index, _)| index);
            done.into_iter().map(|(_, out)| out).collect()
        } else {
            let mut work = IslandScratch::default();
            let mut out = IslandOutput::default();
            for piece in pieces.iter_mut() {
                run_island(
                    &mut work,
                    piece,
                    carried,
                    global_poses,
                    global_aabbs,
                    pair_bodies,
                    config,
                    &params,
                    steps,
                    reuse_narrow,
                    &mut out,
                );
                if warm.is_some() {
                    ends.push((out.events.len(), out.new_welds.len(), out.welds.len()));
                }
            }
            vec![out]
        }
    };
    scratch.clock.lap(Stage::PhysSolveIslands, &mut sub);
    for p in 0..held.len() {
        global[held[p] as usize] = local[new_place[p] as usize];
    }
    // The grabs made inside the steps; the mouths' trigger lists are what the last step saw.
    let mut finals: Vec<(u32, u32, bool)> = Vec::new();
    for out in &outputs {
        scratch.new_welds.extend_from_slice(&out.new_welds);
        finals.extend_from_slice(&out.overlaps);
    }
    scratch.paired_triggers = scratch.triggers.len();
    if !finals.is_empty() {
        finals.sort_unstable_by_key(|entry| (entry.0, entry.1));
        let known = |holder: usize, target: usize| {
            finals
                .binary_search_by_key(&(holder as u32, target as u32), |entry| (entry.0, entry.1))
                .is_ok()
        };
        for trigger in scratch.triggers.iter_mut() {
            if trigger.sensor_a && known(trigger.body_a, trigger.body_b) {
                trigger.sensor_a = false;
            }
            if trigger.sensor_b && known(trigger.body_b, trigger.body_a) {
                trigger.sensor_b = false;
            }
        }
        scratch
            .triggers
            .retain(|trigger| trigger.sensor_a || trigger.sensor_b);
        scratch.paired_triggers = scratch.triggers.len();
        for &(holder, target, inside) in &finals {
            if inside {
                scratch.triggers.push(TriggerEvent {
                    body_a: holder as usize,
                    body_b: target as usize,
                    tag_a: bodies[holder as usize].tag,
                    tag_b: bodies[target as usize].tag,
                    sensor_a: true,
                    sensor_b: false,
                    ..TriggerEvent::default()
                });
            }
        }
    }
    // What the last step's contacts carried is what the next tick warm starts from.
    let mut carried_next = carried_global;
    carried_next.clear();
    for out in &outputs {
        carried_next.extend_from_slice(&out.carried);
    }
    carried_next.sort_unstable_by_key(|a| a.key);
    scratch.carried = carried_next;
    // What the welds carried is what the next tick warm starts them from; the ones that gave way are reported.
    scratch.joint_carried.clear();
    for out in &outputs {
        for weld in &out.welds {
            if weld.broken {
                scratch
                    .broken_welds
                    .push((weld.held_global, weld.holder_tag));
            } else {
                scratch
                    .joint_carried
                    .push((weld.tag, weld.holder_tag, weld.linear, weld.angular));
            }
        }
    }
    scratch
        .joint_carried
        .sort_unstable_by_key(|entry| (entry.0, entry.1));
    if warm.is_some() {
        // (A region works in one output.)
        let welds = &outputs[0].welds;
        let (mut from, mut broken) = (0, 0);
        for (island, &(events, new_welds, end)) in ends.iter().enumerate() {
            broken += welds[from..end].iter().filter(|weld| weld.broken).count();
            from = end;
            scratch.marks.push(regions::IslandMark {
                key: island_keys[island],
                bodies: island_bodies[island],
                events: events as u32,
                new_welds: new_welds as u32,
                welds: broken as u32,
            });
        }
    }
    // The contacts of the tick are those the steps found (a contact the tick's motion was thought to bring about, and did not, is none).
    scratch.contacts.clear();
    for out in &outputs {
        scratch.contacts.extend_from_slice(&out.events);
    }
    scratch.clock.lap(Stage::PhysSolveMerge, &mut sub);
}

/// Cuts islands (their weights, in order) into runs of consecutive islands for the pool: about `shares` runs of an even share of the total weight
/// each, at least `min_len` islands a run unless one island alone is a share or more (it is a run of its own). Gives each run's length and weight.
pub(super) fn island_runs(weights: &[usize], shares: usize, min_len: usize) -> Vec<(usize, usize)> {
    let total: usize = weights.iter().sum();
    let share = total.div_ceil(shares.max(1)).max(1);
    let mut runs = Vec::new();
    let (mut len, mut weight) = (0, 0);
    for &island in weights {
        if len > 0 && (island >= share || (len >= min_len && weight + island > share)) {
            runs.push((len, weight));
            (len, weight) = (0, 0);
        }
        len += 1;
        weight += island;
        if island >= share {
            runs.push((len, weight));
            (len, weight) = (0, 0);
        }
    }
    if len > 0 {
        runs.push((len, weight));
    }
    runs
}

/// The buffers one worker reuses for the islands it steps.
#[derive(Default)]
pub(super) struct IslandScratch {
    pub(super) poses: Vec<Pose>,
    pub(super) aabbs: Vec<Aabb>,
    pub(super) narrow: NarrowOutput,
    pub(super) extra_narrow: NarrowOutput,
    pub(super) carried: Vec<CarriedImpulse>,
    /// Every step's contact events, with their key and step (one event per contact is made of them at the end).
    pub(super) seen: Vec<(ContactEventKey, u32, ContactEvent)>,
    /// The links each mouth has left.
    pub(super) slots_left: Vec<u8>,
    /// The grabs whose trigger shows the target, nearest first per holder.
    pub(super) ready: Vec<(u32, f32, u64, usize)>,
    /// Working weld list for the current island (reused across islands to avoid per-island `Vec` allocations).
    pub(super) welds: Vec<WeldState>,
    /// Adjacency list `body -> list of holders` for O(1) `tied(a, b)` contact-weld filtering.
    pub(super) holders_head: Vec<u32>,
    pub(super) holders_val: Vec<u32>,
    pub(super) holders_next: Vec<u32>,
    /// Precomputed per-weld velocity-iteration cache (reused across islands).
    pub(super) weld_vel_cache: Vec<WeldVelCache>,
}

/// One island's share of the fine steps' arrays: its bodies (solver state and physics bodies, by place in the island), its candidate pairs, the
/// bodies' global indices, its initial welds and its grabs.
pub(super) struct IslandPiece<'a> {
    pub(super) solver: &'a mut [SolverBody],
    pub(super) bodies: &'a [PhysicsBody],
    pub(super) pairs: &'a [BodyPair],
    pub(super) extra_pairs: &'a [BodyPair],
    pub(super) pre_constraints: &'a [ContactConstraint],
    pub(super) pre_events: &'a [ContactEvent],
    pub(super) indices: &'a [u32],
    pub(super) welds: &'a [WeldState],
    pub(super) grabs: &'a mut [LocalGrab],
}

/// The pairs the welds and the grabs of the fine steps add to the islands: a list per island threaded through one array (`head`/`tail` per
/// island, `next` per pair), in the order they were added.
pub(super) struct ExtraPairs {
    pub(super) pairs: Vec<BodyPair>,
    pub(super) next: Vec<u32>,
    pub(super) head: Vec<u32>,
    pub(super) tail: Vec<u32>,
}

impl ExtraPairs {
    /// Adds `pair` to `island`'s list unless the island has it already, either way round: among its contacts' pairs or the ones added. `places` are
    /// the pair's bodies by place among the held bodies, as `known` has them.
    pub(super) fn add(
        &mut self,
        island: usize,
        pair: BodyPair,
        places: (u32, u32),
        known: &mut KnownPairs,
    ) {
        if known.contains(places.0, places.1) {
            return;
        }
        known.insert(places.0, places.1);
        let index = self.pairs.len() as u32;
        self.pairs.push(pair);
        self.next.push(u32::MAX);
        match self.tail[island] {
            u32::MAX => self.head[island] = index,
            tail => self.next[tail as usize] = index,
        }
        self.tail[island] = index;
    }
}

/// The pairs the bodies of the welds and the grabs have (by place among the held bodies), so that a weld or a grab does not add a pair its island
/// has already. Only those bodies are *marked* and only their pairs are kept, as a list per body threaded through one array: asking is a look
/// through one body's contacts. (The first version looked through all of the island's pairs for every weld and grab: in an island of a thousand
/// bodies with hundreds of mouths on pellets that was a million comparisons a tick, on one thread, before the islands went to the pool.)
pub(super) struct KnownPairs {
    marked: Vec<bool>,
    head: Vec<u32>,
    next: Vec<u32>,
    other: Vec<u32>,
}

impl KnownPairs {
    /// No body marked among `bodies` held bodies.
    pub(super) fn new(bodies: usize) -> Self {
        Self {
            marked: vec![false; bodies],
            head: vec![u32::MAX; bodies],
            next: Vec::new(),
            other: Vec::new(),
        }
    }

    /// Keeps the pairs of the body at `place` from now on.
    pub(super) fn mark(&mut self, place: u32) {
        self.marked[place as usize] = true;
    }

    /// Notes the pair of the bodies at `a` and `b` (kept for whichever of the two is marked).
    pub(super) fn insert(&mut self, a: u32, b: u32) {
        for (from, to) in [(a, b), (b, a)] {
            if self.marked[from as usize] {
                self.other.push(to);
                self.next.push(self.head[from as usize]);
                self.head[from as usize] = (self.other.len() - 1) as u32;
            }
        }
    }

    /// Whether the pair of the bodies at `a` (marked) and `b` was noted, either way round.
    pub(super) fn contains(&self, a: u32, b: u32) -> bool {
        debug_assert!(self.marked[a as usize]);
        let mut at = self.head[a as usize];
        while at != u32::MAX {
            if self.other[at as usize] == b {
                return true;
            }
            at = self.next[at as usize];
        }
        false
    }
}

/// What the fine steps of islands leave behind (a run of islands writes one, island after island): the last step's impulses by contact and its
/// contact events.
#[derive(Default)]
pub(super) struct IslandOutput {
    pub(super) carried: Vec<CarriedImpulse>,
    /// The island's contact events: each contact as it was when the step that first reported it began (its relative velocity is what the collision
    /// damage reads), with the impulses of all the steps added up. Bodies by index in the slice given to `step`.
    pub(super) events: Vec<ContactEvent>,
    /// The grabs made in the steps.
    pub(super) new_welds: Vec<NewWeld>,
    /// For each grab pair (holder, target by index in the slice given to `step`): whether the mouth's trigger overlapped the body at the start of the last step.
    pub(super) overlaps: Vec<(u32, u32, bool)>,
    /// Final weld states after stepping (for `joint_carried` and `broken_welds`).
    pub(super) welds: Vec<WeldState>,
}

/// Whether collider `sensor` of body `holder` overlaps any collider of body `target` (indices inside the island; `poses` and `aabbs` by collider slot).
pub(super) fn sensor_overlaps(
    bodies: &[PhysicsBody],
    aabbs: &[Aabb],
    poses: &[Pose],
    holder: usize,
    target: usize,
    sensor: usize,
    skin: f32,
) -> bool {
    let mouth = &bodies[holder].colliders()[sensor];
    let (mouth_box, mouth_pose) = (
        aabbs[holder * MAX_COLLIDERS + sensor],
        poses[holder * MAX_COLLIDERS + sensor],
    );
    bodies[target]
        .colliders()
        .iter()
        .enumerate()
        .any(|(collider_index, collider)| {
            mouth_box.overlaps(&aabbs[target * MAX_COLLIDERS + collider_index])
                && collide_with_skin(
                    &mouth.shape,
                    mouth_pose,
                    &collider.shape,
                    poses[target * MAX_COLLIDERS + collider_index],
                    skin,
                )
                .is_some()
        })
}

/// A body's origin (the solver keeps the centre of mass).
pub(super) fn own_position(body: &SolverBody) -> Vec2 {
    if body.com == Vec2::ZERO {
        body.pos
    } else {
        body.pos - body.com.rotate(body.rot)
    }
}

/// One island's fine steps (see `fine_steps`): `solver` and `bodies` are the island's bodies, `pairs` its candidate pairs by their places in it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn run_island(
    work: &mut IslandScratch,
    piece: &mut IslandPiece<'_>,
    carried_global: &[CarriedImpulse],
    global_poses: &[Pose],
    global_aabbs: &[Aabb],
    pair_bodies: &[bool],
    config: &PhysicsConfig,
    params: &IslandParams,
    steps: u32,
    reuse_narrow: bool,
    output: &mut IslandOutput,
) {
    let IslandPiece {
        solver,
        bodies,
        pairs,
        extra_pairs,
        pre_constraints,
        pre_events,
        indices: global_index,
        welds: initial_welds,
        grabs,
        ..
    } = piece;
    let (solver, bodies, pairs, extra_pairs, pre_constraints, pre_events, global_index): (
        &mut [SolverBody],
        &[PhysicsBody],
        &[BodyPair],
        &[BodyPair],
        &[ContactConstraint],
        &[ContactEvent],
        &[u32],
    ) = (
        solver,
        bodies,
        pairs,
        extra_pairs,
        pre_constraints,
        pre_events,
        global_index,
    );
    let grabs: &mut [LocalGrab] = grabs;
    let slots = bodies.len() * MAX_COLLIDERS;
    let IslandScratch {
        poses,
        aabbs,
        narrow,
        extra_narrow,
        carried,
        seen,
        slots_left,
        ready,
        welds,
        holders_head,
        holders_val,
        holders_next,
        weld_vel_cache,
    } = work;
    welds.clear();
    welds.extend_from_slice(initial_welds);
    let need_poses = !reuse_narrow || !grabs.is_empty() || !extra_pairs.is_empty();
    if need_poses {
        poses.clear();
        poses.resize(slots, Pose::new(Vec2::ZERO, 0.0));
        aabbs.clear();
        aabbs.resize(slots, Aabb::default());
    }
    carried.clear();
    seen.clear();
    slots_left.clear();
    if !grabs.is_empty() {
        slots_left.extend(bodies.iter().map(|body| body.grab_slots));
    }
    for step in 0..steps {
        if !need_poses {
            for body in solver.iter_mut() {
                body.pos0 = body.pos;
                body.rot0 = body.rot;
            }
        } else if reuse_narrow && step == 0 {
            for (index, (body, source)) in solver.iter_mut().zip(bodies).enumerate() {
                body.pos0 = body.pos;
                body.rot0 = body.rot;
                let g = global_index[index] as usize;
                let dst = index * MAX_COLLIDERS;
                if pair_bodies.get(g).copied().unwrap_or(false) {
                    let src = g * MAX_COLLIDERS;
                    poses[dst..dst + MAX_COLLIDERS]
                        .copy_from_slice(&global_poses[src..src + MAX_COLLIDERS]);
                    aabbs[dst..dst + MAX_COLLIDERS]
                        .copy_from_slice(&global_aabbs[src..src + MAX_COLLIDERS]);
                } else {
                    let own = if body.com == Vec2::ZERO {
                        body.pos
                    } else {
                        body.pos - body.com.rotate(body.rot)
                    };
                    let pose = Pose::new(own, body.rot);
                    let (sin, cos) = body.rot.sin_cos();
                    for (collider_index, collider) in source.colliders().iter().enumerate() {
                        let wp = collider.world_pose_sc(pose, sin, cos);
                        poses[dst + collider_index] = wp;
                        aabbs[dst + collider_index] = collider.aabb_from_world_pose(wp);
                    }
                }
            }
        } else {
            for (index, (body, source)) in solver.iter_mut().zip(bodies).enumerate() {
                body.pos0 = body.pos;
                body.rot0 = body.rot;
                let own = if body.com == Vec2::ZERO {
                    body.pos
                } else {
                    body.pos - body.com.rotate(body.rot)
                };
                let pose = Pose::new(own, body.rot);
                let (sin, cos) = body.rot.sin_cos();
                for (collider_index, collider) in source.colliders().iter().enumerate() {
                    let wp = collider.world_pose_sc(pose, sin, cos);
                    poses[index * MAX_COLLIDERS + collider_index] = wp;
                    aabbs[index * MAX_COLLIDERS + collider_index] =
                        collider.aabb_from_world_pose(wp);
                }
            }
        }
        if !grabs.is_empty() {
            // With ONE step per tick the game welds at the start of the step in which the trigger overlap shows.
            // Non-welded grabs already had `grab.inside` computed in `grabs_of` when `steps == 1`; only welded grabs need checking here.
            if steps == 1 {
                for grab in grabs.iter_mut() {
                    if grab.welded {
                        grab.inside = sensor_overlaps(
                            bodies,
                            aabbs,
                            poses,
                            grab.holder as usize,
                            grab.target as usize,
                            grab.sensor as usize,
                            config.contact_offset,
                        );
                    }
                }
            }
            // The mouths grab what their triggers met at an earlier step (the game's `UpdateOrgan` runs before each physics step and the trigger events of
            // the step before it have arrived): the nearest first, while the mouth has links left; the pose at this moment is the one the joint freezes.
            if step > 0 || steps == 1 {
                ready.clear();
                for (at, grab) in grabs.iter().enumerate() {
                    if grab.welded || !grab.inside || slots_left[grab.holder as usize] == 0 {
                        continue;
                    }
                    let mouth =
                        poses[grab.holder as usize * MAX_COLLIDERS + grab.sensor as usize].pos;
                    ready.push((
                        grab.holder,
                        (own_position(&solver[grab.target as usize]) - mouth).length_sq(),
                        bodies[grab.target as usize].tag,
                        at,
                    ));
                }
                ready.sort_unstable_by(|a, b| {
                    a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2))
                });
                for &(holder, _, _, at) in ready.iter() {
                    if slots_left[holder as usize] == 0 {
                        continue;
                    }
                    slots_left[holder as usize] -= 1;
                    let target = grabs[at].target;
                    grabs[at].welded = true;
                    let (holder_body, target_body) =
                        (&solver[holder as usize], &solver[target as usize]);
                    let anchor = (own_position(target_body) - own_position(holder_body))
                        .rotate(-holder_body.rot);
                    let angle = target_body.rot - holder_body.rot;
                    welds.push(WeldState {
                        holder,
                        held: target,
                        angle,
                        holder_origin_in_held: (-anchor).rotate(-angle),
                        break_force: 0.0,
                        linear: Vec2::ZERO,
                        angular: 0.0,
                        broken: false,
                        held_global: global_index[target as usize],
                        tag: bodies[target as usize].tag,
                        holder_tag: bodies[holder as usize].tag,
                    });
                    output.new_welds.push(NewWeld {
                        holder: global_index[holder as usize],
                        held: global_index[target as usize],
                        anchor,
                        angle,
                    });
                    if config.held_drag_off && bodies[target as usize].layer == LAYER_PELLETS {
                        solver[target as usize].linear_damping = 0.0;
                    }
                }
            }
            if steps > 1 {
                for grab in grabs.iter_mut() {
                    grab.inside = sensor_overlaps(
                        bodies,
                        aabbs,
                        poses,
                        grab.holder as usize,
                        grab.target as usize,
                        grab.sensor as usize,
                        config.contact_offset,
                    );
                }
            }
        }
        // A weld whose two anchors are far apart is not a weld of this pair (a holder that was wrapped across the world, or a body the weld was never made
        // with): the rigid solver takes the whole error out in one step, pulling the pair together across the distance, and what it leaves in the velocities
        // threw bodies out of the world (the glitch save of 2026-11-13 had welds with errors of 4,000 and 21,000 units). Such a weld is let go of, as a weld
        // that gave way is (the holder lets go). It cannot be a real one: the position solver takes the error out at every step, and a held body is where it
        // was a tick ago.
        for weld in welds.iter_mut() {
            if !weld.broken {
                let (ra, rb) = weld_arms(solver, weld);
                let (holder, held) = (&solver[weld.holder as usize], &solver[weld.held as usize]);
                let error = (held.pos + rb) - (holder.pos + ra);
                #[allow(clippy::neg_cmp_op_on_partial_ord)]
                if !(error.length() <= WELD_MAX_ERROR) {
                    weld.broken = true;
                }
            }
        }
        if reuse_narrow {
            narrow.contacts.clear();
            narrow.constraints.clear();
            narrow.triggers.clear();
            narrow.contacts.extend_from_slice(pre_events);
            narrow.constraints.extend_from_slice(pre_constraints);
            if !extra_pairs.is_empty() {
                narrow_phase_into(
                    extra_pairs,
                    bodies,
                    solver,
                    aabbs,
                    poses,
                    config,
                    params.h,
                    true,
                    extra_narrow,
                );
                let base_ev = narrow.contacts.len() as u32;
                narrow.contacts.extend_from_slice(&extra_narrow.contacts);
                for mut c in extra_narrow.constraints.drain(..) {
                    if c.event != u32::MAX {
                        c.event += base_ev;
                    }
                    narrow.constraints.push(c);
                }
            }
        } else {
            narrow_phase_into(
                pairs, bodies, solver, aabbs, poses, config, params.h, true, narrow,
            );
        }
        let NarrowOutput {
            contacts: events,
            constraints,
            ..
        } = narrow;
        if !welds.is_empty() {
            // Two bodies are tied to each other when a weld joins them (the holder and what it holds: `collideConnected` is off for the game's joints) or when one holder
            // holds both (what a holder holds overlaps by construction and moves as one with it): none of their contacts pushes.
            // Build `holders_of[body]` linked list in O(W) so each contact check is O(1) instead of O(W^2).
            holders_head.clear();
            holders_head.resize(bodies.len(), u32::MAX);
            holders_val.clear();
            holders_next.clear();
            for weld in welds.iter() {
                let idx = holders_val.len() as u32;
                holders_val.push(weld.holder);
                let held = weld.held as usize;
                holders_next.push(holders_head[held]);
                holders_head[held] = idx;
            }
            let has_holder = |body: u32, holder: u32| -> bool {
                let mut at = holders_head[body as usize];
                while at != u32::MAX {
                    if holders_val[at as usize] == holder {
                        return true;
                    }
                    at = holders_next[at as usize];
                }
                false
            };
            let tied = |a: u32, b: u32| -> bool {
                if has_holder(b, a) || has_holder(a, b) {
                    return true;
                }
                let mut at = holders_head[a as usize];
                while at != u32::MAX {
                    if has_holder(b, holders_val[at as usize]) {
                        return true;
                    }
                    at = holders_next[at as usize];
                }
                false
            };
            for constraint in constraints.iter_mut() {
                constraint.welded = tied(constraint.body_a, constraint.body_b);
            }
        }
        solve_island(
            solver,
            constraints,
            if step == 0 { carried_global } else { carried },
            &mut welds[..],
            params,
            weld_vel_cache,
        );
        for weld in welds.iter_mut() {
            if !weld.broken
                && weld.break_force > 0.0
                && (weld.linear.length() * params.inv_h > weld.break_force
                    || weld.angular.abs() * params.inv_h > weld.break_force)
            {
                weld.broken = true;
            }
        }
        for constraint in constraints.iter() {
            if let Some(event) = events.get_mut(constraint.event as usize) {
                event.normal_impulse += constraint.total_normal_impulse;
                event.tangent_impulse += constraint.tangent_impulse;
            }
        }
        for event in events.iter() {
            let (key, _) = ContactEventKey::of(event);
            seen.push((key, step, *event));
        }
        carried.clear();
        for constraint in constraints.iter() {
            if constraint.normal_mass == 0.0 {
                continue;
            }
            carried.push(CarriedImpulse {
                key: constraint.key,
                normal: constraint.normal_impulse,
                tangent: if constraint.flipped {
                    -constraint.tangent_impulse
                } else {
                    constraint.tangent_impulse
                },
            });
        }
        carried.sort_unstable_by_key(|a| a.key);
        carried.dedup_by(|a, b| a.key == b.key);
    }
    // One event per contact: as the first step to report it saw it, the impulses of the steps added up (a contact keeps the orientation of its first report).
    seen.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut last_key: Option<ContactEventKey> = None;
    for &(key, _, event) in seen.iter() {
        if last_key == Some(key) {
            // (The last event of the output is this island's: `last_key` is set once the island has pushed one.)
            let first = output.events.last_mut().expect("a first report");
            let same_way = first.tag_a == event.tag_a;
            first.normal_impulse += event.normal_impulse;
            first.tangent_impulse += if same_way {
                event.tangent_impulse
            } else {
                -event.tangent_impulse
            };
        } else {
            let mut event = event;
            event.body_a = global_index[event.body_a] as usize;
            event.body_b = global_index[event.body_b] as usize;
            output.events.push(event);
            last_key = Some(key);
        }
    }
    output.overlaps.extend(grabs.iter().map(|grab| {
        (
            global_index[grab.holder as usize],
            global_index[grab.target as usize],
            grab.inside,
        )
    }));
    output.carried.extend_from_slice(carried);
    output.welds.extend_from_slice(welds);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_runs_cover_every_island_in_order_and_give_a_heavy_island_a_run_of_its_own() {
        // 40 islands of 10 and one of 900 among them: 1,300 in all, about 100 a share.
        let mut weights = vec![10usize; 40];
        weights.insert(17, 900);
        let runs = island_runs(&weights, 13, 8);
        assert_eq!(runs.iter().map(|run| run.0).sum::<usize>(), weights.len());
        assert_eq!(runs.iter().map(|run| run.1).sum::<usize>(), 1_300);
        let mut at = 0;
        for &(len, weight) in &runs {
            assert_eq!(weights[at..at + len].iter().sum::<usize>(), weight);
            if weights[at..at + len].contains(&900) {
                assert_eq!((len, weight), (1, 900), "the heavy island runs alone");
            } else {
                assert!(
                    weight <= 100,
                    "a run of small islands is a share at most: {weight}"
                );
                assert!(
                    len >= 8 || at + len == 17 || at + len == weights.len(),
                    "{len} at {at}"
                );
            }
            at += len;
        }
        // Nothing to cut, and one island.
        assert!(island_runs(&[], 8, 8).is_empty());
        assert_eq!(island_runs(&[5], 8, 8), vec![(1, 5)]);
    }

    #[test]
    fn known_pairs_answer_for_the_marked_bodies_either_way_round() {
        let mut known = KnownPairs::new(6);
        known.mark(0);
        known.mark(3);
        known.insert(0, 1);
        known.insert(2, 3);
        known.insert(4, 5);
        assert!(known.contains(0, 1));
        assert!(
            known.contains(3, 2),
            "kept for the marked body, either way round"
        );
        assert!(!known.contains(0, 2));
        assert!(!known.contains(3, 4));
        known.insert(0, 3);
        assert!(known.contains(0, 3) && known.contains(3, 0));
    }

    #[test]
    fn a_weld_or_a_grab_adds_a_pair_its_island_lacks_once() {
        let mut known = KnownPairs::new(4);
        for place in 0..4 {
            known.mark(place);
        }
        known.insert(0, 1);
        let mut extras = ExtraPairs {
            pairs: Vec::new(),
            next: Vec::new(),
            head: vec![u32::MAX; 1],
            tail: vec![u32::MAX; 1],
        };
        let pair = |a: u32, b: u32| BodyPair {
            body_a: a,
            body_b: b,
            tag_a: u64::from(a),
            tag_b: u64::from(b),
        };
        extras.add(0, pair(1, 0), (1, 0), &mut known);
        extras.add(0, pair(2, 3), (2, 3), &mut known);
        extras.add(0, pair(3, 2), (3, 2), &mut known);
        extras.add(0, pair(0, 2), (0, 2), &mut known);
        let added: Vec<(u32, u32)> = extras.pairs.iter().map(|p| (p.body_a, p.body_b)).collect();
        assert_eq!(added, vec![(2, 3), (0, 2)]);
        assert_eq!(extras.next, vec![1, u32::MAX]);
    }
}
