//! Kept neighbours (SPEC-077, D8): the candidate pairs of a step from those of the last one.
//!
//! Every body has an *enlarged box*, and the pairs of bodies whose enlarged boxes overlap are kept. While a body's box stays inside its
//! enlarged one, whatever its box overlaps is among its kept pairs, so the step only tests those again (the exact test, as ever). A body
//! that is new, or whose box left the enlarged one, gets a new one and asks a grid of them for its pairs. The margin is the body's own: it
//! grows while the body keeps leaving and shrinks when it stays, and it reaches further the way the body was going.
//!
//! None of that changes the answer: the pairs are the sweep's ([`super::broadphase::sweep_broadphase`]) whatever the margins, the grid and
//! the past were. A dense world, whose pairs are capped in the sweep's order (D12), and a box that is not finite are left to the sweep.

use super::*;
use std::collections::HashMap;

/// Fewer bodies than this are swept: there is nothing to gain.
const MIN_BODIES: usize = 64;
/// The margin of a new body, and the limits it stays within (world units).
const FIRST_MARGIN: f32 = 1.0;
const LEAST_MARGIN: f32 = 0.5;
const MOST_MARGIN: f32 = 8.0;
/// An enlarged box that lasted fewer ticks than this was too small, and one that lasted more than [`LONG_STAY`] too big.
const SHORT_STAY: u32 = 8;
const LONG_STAY: u32 = 64;
/// The enlarged box reaches where the body would be after this many ticks, but no further than [`MOST_AHEAD`].
const TICKS_AHEAD: f32 = 20.0;
const MOST_AHEAD: f32 = 48.0;
/// A cell of the grid is this many times the mean size of the enlarged boxes.
const CELL_FACTOR: f32 = 4.0;
/// An enlarged box over more cells than this is kept out of the grid, in a list of its own.
const MOST_CELLS: i64 = 36;
/// When this many of every eight bodies leave their enlarged boxes, tick after tick ([`RESTLESS_TICKS`]), keeping them does not pay.
const RESTLESS_EIGHTHS: usize = 4;
const RESTLESS_TICKS: u32 = 8;
/// How many steps the sweep takes over after a world that was too dense or too restless.
const REST: u32 = 128;

/// What every step reads of one body, in the order of the step's bodies, so that a step reads them one after the other.
#[derive(Clone, Copy, Debug)]
struct Row {
    /// The enlarged box.
    wide: Aabb,
    tag: u64,
    /// The body's own number while it is kept ([`NOBODY`]: the body takes no part).
    place: u32,
    layer: u8,
}

/// No body, no place and no entry.
const NOBODY: u32 = u32::MAX;

const NO_ROW: Row = Row {
    wide: Aabb::NOTHING,
    tag: 0,
    place: NOBODY,
    layer: 0,
};

/// The enlarged box of one body, by place, and how it was made.
#[derive(Clone, Copy, Debug)]
struct Made {
    wide: Aabb,
    /// The step it was made in (0: there is none yet), and the centre of the body's box then.
    step: u32,
    from: Vec2,
    margin: f32,
    layer: u8,
    large: bool,
}

/// The grid of the enlarged boxes: cells by hash, each a chain of entries.
#[derive(Clone, Debug, Default)]
struct WideGrid {
    /// By hash of the cell (a power of two of them): the first entry of its chain.
    heads: Vec<u32>,
    entries: Vec<Placed>,
    /// The first unused entry (the others follow by `next`).
    unused: u32,
    /// 1 / the side of a cell.
    inverse: f32,
}

/// The place of an enlarged box in one cell of the grid.
#[derive(Clone, Copy, Debug)]
struct Placed {
    wide: Aabb,
    cell: (i32, i32),
    place: u32,
    next: u32,
    layer: u8,
}

impl WideGrid {
    fn clear(&mut self, buckets: usize, side: f32) {
        self.heads.clear();
        self.heads.resize(buckets.next_power_of_two(), NOBODY);
        self.entries.clear();
        self.unused = NOBODY;
        self.inverse = 1.0 / side;
    }

    #[inline]
    fn bucket(&self, cell: (i32, i32)) -> usize {
        grid_bucket(cell.0, cell.1, self.heads.len() as u32 - 1)
    }

    fn put(&mut self, cell: (i32, i32), place: u32, layer: u8, wide: Aabb) {
        let bucket = self.bucket(cell);
        let entry = Placed {
            wide,
            cell,
            place,
            next: self.heads[bucket],
            layer,
        };
        self.heads[bucket] = if self.unused == NOBODY {
            self.entries.push(entry);
            self.entries.len() as u32 - 1
        } else {
            let at = self.unused;
            self.unused = self.entries[at as usize].next;
            self.entries[at as usize] = entry;
            at
        };
    }

    fn take(&mut self, cell: (i32, i32), place: u32) {
        let bucket = self.bucket(cell);
        let (mut before, mut at) = (NOBODY, self.heads[bucket]);
        while at != NOBODY {
            let entry = self.entries[at as usize];
            if entry.place == place && entry.cell == cell {
                if before == NOBODY {
                    self.heads[bucket] = entry.next;
                } else {
                    self.entries[before as usize].next = entry.next;
                }
                self.entries[at as usize].next = self.unused;
                self.unused = at;
                return;
            }
            (before, at) = (at, entry.next);
        }
    }
}

/// The bodies of the last step and their neighbours.
#[derive(Clone, Debug, Default)]
pub(crate) struct Neighbours {
    /// By body index in the last step, and the ones being made for this step.
    rows: Vec<Row>,
    next_rows: Vec<Row>,
    /// By place: the body's index in this step ([`NOBODY`]: it is not in it), and in the last one.
    bodies: Vec<u32>,
    last_bodies: Vec<u32>,
    /// By place: the kept pairs do not hold (the body left its enlarged box, or the step).
    stale: Vec<bool>,
    made: Vec<Made>,
    /// By place: a resting body (which is out of the step) may touch the enlarged box, and the places where that was not asked yet.
    near_resting: Vec<bool>,
    unasked: Vec<u32>,
    /// Places that hold no body.
    vacant: Vec<u32>,
    by_tag: HashMap<u64, u32>,
    /// Stretches of `rows` that the bodies of this step skipped: only those can be gone.
    skipped: Vec<(u32, u32)>,
    /// The pairs (of places) whose enlarged boxes overlap, each once.
    pairs: Vec<(u32, u32)>,
    /// The places that need a new enlarged box.
    remade: Vec<u32>,
    grid: WideGrid,
    /// The places whose enlarged boxes are too large for the grid.
    large: Vec<u32>,
    step: u32,
    restless: u32,
    /// Steps left to the sweep.
    rest: u32,
}

#[inline]
fn inside(inner: &Aabb, outer: &Aabb) -> bool {
    inner.min.x >= outer.min.x
        && inner.min.y >= outer.min.y
        && inner.max.x <= outer.max.x
        && inner.max.y <= outer.max.y
}

/// The cells (first and last column, first and last row) an enlarged box lies over. (The cast saturates: a box beyond the last cell is in it.)
#[inline]
fn cells_of(wide: &Aabb, inverse: f32) -> (i32, i32, i32, i32) {
    let cell = |value: f32| (value * inverse).floor().clamp(-1e9, 1e9) as i32;
    (
        cell(wide.min.x),
        cell(wide.max.x),
        cell(wide.min.y),
        cell(wide.max.y),
    )
}

/// Whether an enlarged box over these cells is kept out of the grid.
#[inline]
fn is_large((x0, x1, y0, y1): (i32, i32, i32, i32)) -> bool {
    (i64::from(x1) - i64::from(x0) + 1) * (i64::from(y1) - i64::from(y0) + 1) > MOST_CELLS
}

impl Neighbours {
    /// Forgets every body.
    pub(super) fn clear(&mut self) {
        self.rows.clear();
        self.bodies.clear();
        self.last_bodies.clear();
        self.stale.clear();
        self.made.clear();
        self.near_resting.clear();
        self.unasked.clear();
        self.vacant.clear();
        self.by_tag.clear();
        self.pairs.clear();
        self.grid.heads.clear();
        self.large.clear();
        self.restless = 0;
    }

    fn leave_to_sweep(&mut self) -> bool {
        self.clear();
        self.rest = REST;
        false
    }

    /// The step's candidate pairs, in no particular order, in `pairs`; or `false` (and nothing in `pairs`) when the sweep has to find them.
    /// `work` counts the enlarged boxes made.
    pub(super) fn find(
        &mut self,
        boxes: &[BodyBox],
        pairs: &mut Vec<BodyPair>,
        work: &mut PhysicsWork,
    ) -> bool {
        pairs.clear();
        if self.rest > 0 {
            self.rest -= 1;
            return false;
        }
        if boxes.len() < MIN_BODIES {
            self.clear();
            return false;
        }
        if self.step == u32::MAX {
            self.clear();
            self.step = 0;
        }
        self.step += 1;
        let first_time = self.rows.is_empty();
        let Some(taking_part) = self.look(boxes) else {
            return self.leave_to_sweep();
        };
        work.neighbour_lists += self.remade.len() as u64;
        if !first_time && self.remade.len() * 8 > taking_part * RESTLESS_EIGHTHS {
            self.restless += 1;
            if self.restless > RESTLESS_TICKS {
                return self.leave_to_sweep();
            }
        } else {
            self.restless = 0;
        }
        self.drop_the_gone();
        self.keep_pairs(boxes, pairs);
        self.remake(boxes, pairs);
        std::mem::swap(&mut self.rows, &mut self.next_rows);
        if pairs.len() > SWEEP_ABORT_PAIRS {
            pairs.clear();
            return self.leave_to_sweep();
        }
        true
    }

    /// Finds each body of the step among the kept, and lists in `remade` the ones that are new or left their enlarged box. Returns how many
    /// take part, or `None` if the sweep has to answer for this step.
    fn look(&mut self, boxes: &[BodyBox]) -> Option<usize> {
        self.next_rows.clear();
        self.next_rows.reserve(boxes.len());
        self.remade.clear();
        self.skipped.clear();
        std::mem::swap(&mut self.bodies, &mut self.last_bodies);
        self.bodies.clear();
        self.bodies.resize(self.made.len(), NOBODY);
        let (mut low, mut high) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
        let mut area = 0.0f64;
        let mut taking_part = 0;
        // (The bodies come in nearly the order of the last step: the one after the last found is tried before the table.)
        let mut expected = 0;
        for (body, entry) in boxes.iter().enumerate() {
            if !entry.valid {
                self.next_rows.push(NO_ROW);
                continue;
            }
            let now = entry.aabb;
            // (A NaN fails the comparisons.)
            if !(now.min.x > f32::NEG_INFINITY
                && now.min.y > f32::NEG_INFINITY
                && now.max.x < f32::INFINITY
                && now.max.y < f32::INFINITY
                && now.min.x <= now.max.x
                && now.min.y <= now.max.y)
            {
                return None;
            }
            taking_part += 1;
            low = low.min(now.min);
            high = high.max(now.max);
            let extent = now.max - now.min;
            area += f64::from(extent.x) * f64::from(extent.y);
            while self
                .rows
                .get(expected)
                .is_some_and(|row| row.place == NOBODY)
            {
                expected += 1;
            }
            let mut row = match self.rows.get(expected) {
                Some(row) if row.tag == entry.tag => {
                    expected += 1;
                    *row
                }
                _ => match self.by_tag.get(&entry.tag) {
                    // Two bodies of one tag.
                    Some(&place) if self.bodies[place as usize] != NOBODY => return None,
                    Some(&place) => {
                        let was = self.last_bodies[place as usize] as usize;
                        if was > expected {
                            self.skipped.push((expected as u32, was as u32));
                        }
                        expected = was + 1;
                        self.rows[was]
                    }
                    None => self.newcomer(entry),
                },
            };
            let place = row.place as usize;
            if self.bodies[place] != NOBODY {
                // Two bodies of one tag.
                return None;
            }
            self.bodies[place] = body as u32;
            if row.layer != entry.layer || !inside(&now, &row.wide) {
                row.layer = entry.layer;
                self.stale[place] = true;
                self.remade.push(row.place);
            }
            self.next_rows.push(row);
        }
        self.skipped.push((expected as u32, self.rows.len() as u32));
        // The sweep's rule for a dense world, with room to spare for the order the areas are added in (see `build_broadphase`).
        let union = high - low;
        let union_area = f64::from(union.x) * f64::from(union.y);
        if taking_part < 2
            || !union_area.is_finite()
            || (union_area > 0.0 && area * 2.0 > union_area * 8.0)
        {
            return None;
        }
        Some(taking_part)
    }

    /// A place for a body that was not kept. Its enlarged box is empty, so its box is outside of it.
    #[cold]
    fn newcomer(&mut self, entry: &BodyBox) -> Row {
        let made = Made {
            wide: Aabb::NOTHING,
            step: 0,
            from: Vec2::ZERO,
            margin: FIRST_MARGIN,
            layer: entry.layer,
            large: false,
        };
        let place = if let Some(place) = self.vacant.pop() {
            self.made[place as usize] = made;
            place
        } else {
            self.made.push(made);
            self.stale.push(true);
            self.near_resting.push(true);
            self.bodies.push(NOBODY);
            self.made.len() as u32 - 1
        };
        self.by_tag.insert(entry.tag, place);
        Row {
            wide: Aabb::NOTHING,
            tag: entry.tag,
            place,
            layer: entry.layer,
        }
    }

    /// Takes the bodies that are not in this step any more out of everything but `pairs`, where they are stale.
    fn drop_the_gone(&mut self) {
        for index in 0..self.skipped.len() {
            let (from, to) = self.skipped[index];
            for at in from..to {
                let Row { place, tag, .. } = self.rows[at as usize];
                // (The body may have been found out of its turn, and a stretch may be skipped twice.)
                if place == NOBODY || self.bodies[place as usize] != NOBODY {
                    continue;
                }
                self.rows[at as usize].place = NOBODY;
                self.stale[place as usize] = true;
                self.by_tag.remove(&tag);
                self.take_out(place);
                self.vacant.push(place);
            }
        }
    }

    /// Goes through the kept pairs: those of a stale body are dropped, and the bodies of the others whose boxes overlap now are candidates.
    fn keep_pairs(&mut self, boxes: &[BodyBox], found: &mut Vec<BodyPair>) {
        let (stale, bodies) = (&self.stale, &self.bodies);
        self.pairs.retain(|&(a, b)| {
            if stale[a as usize] || stale[b as usize] {
                return false;
            }
            meet(boxes, bodies[a as usize], bodies[b as usize], found);
            true
        });
    }

    /// Gives the bodies in `remade` their new enlarged boxes, and finds the pairs of each.
    fn remake(&mut self, boxes: &[BodyBox], found: &mut Vec<BodyPair>) {
        let mut remade = std::mem::take(&mut self.remade);
        for &place in &remade {
            if self.made[place as usize].step != 0 {
                self.take_out(place);
            }
            let body = self.bodies[place as usize] as usize;
            let BodyBox {
                aabb: now, layer, ..
            } = boxes[body];
            let made = &mut self.made[place as usize];
            let centre = (now.min + now.max) * 0.5;
            let mut ahead = Vec2::ZERO;
            if made.step != 0 {
                let stay = self.step - made.step;
                if stay < SHORT_STAY {
                    made.margin = (made.margin * 2.0).min(MOST_MARGIN);
                } else if stay > LONG_STAY {
                    made.margin = (made.margin * 0.5).max(LEAST_MARGIN);
                }
                let far = |value: f32| {
                    (value * (TICKS_AHEAD / stay.max(1) as f32)).clamp(-MOST_AHEAD, MOST_AHEAD)
                };
                let went = centre - made.from;
                ahead = Vec2::new(far(went.x), far(went.y));
            }
            let margin = Vec2::splat(made.margin);
            made.wide = Aabb {
                min: now.min - margin + ahead.min(Vec2::ZERO),
                max: now.max + margin + ahead.max(Vec2::ZERO),
            };
            made.from = centre;
            made.step = self.step;
            made.layer = layer;
            self.next_rows[body].wide = made.wide;
        }
        if self.grid.heads.len() < self.made.len() {
            self.build_grid();
        } else {
            for &place in &remade {
                self.put_in(place);
            }
        }
        for &place in &remade {
            self.ask_grid(place, boxes, found);
        }
        for &place in &remade {
            self.stale[place as usize] = false;
        }
        // (One of them may be listed already, or be gone by the time it is asked.)
        self.unasked.extend_from_slice(&remade);
        remade.clear();
        self.remade = remade;
    }

    /// Brings up to date which bodies have a resting one near, before a step: `fresh` are the boxes of everything that fell asleep since the
    /// last call, and `touches` says whether anything asleep now touches a box.
    pub(crate) fn note_resting<'a>(
        &mut self,
        fresh: impl Iterator<Item = &'a Aabb>,
        touches: impl Fn(&Aabb) -> bool,
    ) {
        if self.rows.is_empty() {
            return;
        }
        for place in self.unasked.drain(..) {
            self.near_resting[place as usize] = touches(&self.made[place as usize].wide);
        }
        for resting in fresh {
            for &place in &self.large {
                self.near_resting[place as usize] |=
                    self.made[place as usize].wide.overlaps(resting);
            }
            let (x0, x1, y0, y1) = cells_of(resting, self.grid.inverse);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let mut at = self.grid.heads[self.grid.bucket((x, y))];
                    while at != NOBODY {
                        let entry = &self.grid.entries[at as usize];
                        if entry.wide.overlaps(resting) {
                            self.near_resting[entry.place as usize] = true;
                        }
                        at = entry.next;
                    }
                }
            }
        }
    }

    /// Tells which of the next step's bodies, asked in their order from the one at index `from`, have nothing asleep near.
    pub(crate) fn alone(&self, from: usize) -> Alone<'_> {
        Alone {
            neighbours: self,
            expected: from,
        }
    }

    /// Builds the grid afresh for the bodies of this step (`next_rows`), with room for more.
    fn build_grid(&mut self) {
        let (mut size, mut count) = (0.0f64, 0u32);
        for row in self.next_rows.iter().filter(|row| row.place != NOBODY) {
            size += f64::from(
                (row.wide.max - row.wide.min)
                    .x
                    .max((row.wide.max - row.wide.min).y),
            );
            count += 1;
        }
        let side = (size / f64::from(count.max(1))) as f32 * CELL_FACTOR;
        self.grid
            .clear(self.made.len() + self.made.len() / 2, side.clamp(2.0, 1e6));
        self.large.clear();
        for at in 0..self.next_rows.len() {
            if self.next_rows[at].place != NOBODY {
                self.put_in(self.next_rows[at].place);
            }
        }
    }

    /// Puts an enlarged box into the grid.
    fn put_in(&mut self, place: u32) {
        let made = &mut self.made[place as usize];
        let cells = cells_of(&made.wide, self.grid.inverse);
        made.large = is_large(cells);
        if made.large {
            self.large.push(place);
            return;
        }
        let (x0, x1, y0, y1) = cells;
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.grid.put((x, y), place, made.layer, made.wide);
            }
        }
    }

    /// Takes the enlarged box a body has out of the grid.
    fn take_out(&mut self, place: u32) {
        let made = &self.made[place as usize];
        if made.large {
            self.large.retain(|other| *other != place);
            return;
        }
        let (x0, x1, y0, y1) = cells_of(&made.wide, self.grid.inverse);
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.grid.take((x, y), place);
            }
        }
    }

    /// Finds the pairs of a body with a new enlarged box. (Of two such bodies, the one of the lower place finds the pair.)
    fn ask_grid(&mut self, place: u32, boxes: &[BodyBox], found: &mut Vec<BodyPair>) {
        let Made {
            wide, layer, large, ..
        } = self.made[place as usize];
        let (stale, bodies, pairs) = (&self.stale, &self.bodies, &mut self.pairs);
        let mut keep = |other: u32| {
            if other == place || (stale[other as usize] && other < place) {
                return;
            }
            pairs.push((place, other));
            meet(boxes, bodies[place as usize], bodies[other as usize], found);
        };
        if large {
            for row in self.next_rows.iter().filter(|row| row.place != NOBODY) {
                if row.wide.overlaps(&wide) && collision_allowed(layer, row.layer) {
                    keep(row.place);
                }
            }
            return;
        }
        for &other in &self.large {
            let it = &self.made[other as usize];
            if it.wide.overlaps(&wide) && collision_allowed(layer, it.layer) {
                keep(other);
            }
        }
        let (x0, x1, y0, y1) = cells_of(&wide, self.grid.inverse);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let mut at = self.grid.heads[self.grid.bucket((x, y))];
                while at != NOBODY {
                    let entry = &self.grid.entries[at as usize];
                    at = entry.next;
                    if !entry.wide.overlaps(&wide)
                        || entry.cell != (x, y)
                        || !collision_allowed(layer, entry.layer)
                    {
                        continue;
                    }
                    // (Two boxes that share several cells meet in the one with the lower corner of their common part.)
                    let corner = entry.wide.min.max(wide.min);
                    let (cx, _, cy, _) = cells_of(
                        &Aabb {
                            min: corner,
                            max: corner,
                        },
                        self.grid.inverse,
                    );
                    if (cx, cy) == (x, y) {
                        keep(entry.place);
                    }
                }
            }
        }
    }
}

/// See [`Neighbours::alone`].
pub(crate) struct Alone<'a> {
    neighbours: &'a Neighbours,
    expected: usize,
}

impl Alone<'_> {
    /// Whether nothing asleep can touch this body: it is inside its enlarged box, and nothing asleep is near that. (`false` when nobody knows.)
    /// Valid between [`Neighbours::note_resting`] and the step.
    #[inline]
    pub(crate) fn is(&mut self, entry: &BodyBox) -> bool {
        let rows = &self.neighbours.rows;
        if rows.is_empty() {
            return false;
        }
        let row = match rows.get(self.expected) {
            Some(row) if row.tag == entry.tag && row.place != NOBODY => row,
            _ => {
                let Some(&place) = self.neighbours.by_tag.get(&entry.tag) else {
                    return false;
                };
                self.expected = self.neighbours.bodies[place as usize] as usize;
                &rows[self.expected]
            }
        };
        self.expected += 1;
        // (The layers of the resting widen what they are asked by a thousandth.)
        let (now, wide) = (&entry.aabb, &row.wide);
        const SLACK: f32 = 0.01;
        now.min.x - SLACK >= wide.min.x
            && now.min.y - SLACK >= wide.min.y
            && now.max.x + SLACK <= wide.max.x
            && now.max.y + SLACK <= wide.max.y
            && !self.neighbours.near_resting[row.place as usize]
    }
}

/// Adds the candidate pair of the bodies `a` and `b` if their boxes overlap: first the one the sweep's order has first.
#[inline]
fn meet(boxes: &[BodyBox], a: u32, b: u32, found: &mut Vec<BodyPair>) {
    let (box_a, box_b) = (&boxes[a as usize], &boxes[b as usize]);
    if !box_a.aabb.overlaps(&box_b.aabb) {
        return;
    }
    let (first, second) =
        if total_order_key(box_a.aabb.min.x, a) < total_order_key(box_b.aabb.min.x, b) {
            (a, b)
        } else {
            (b, a)
        };
    found.push(BodyPair {
        body_a: first,
        body_b: second,
        tag_a: boxes[first as usize].tag,
        tag_b: boxes[second as usize].tag,
    });
}

/// Tests: the candidate pairs of `boxes` by a plain search of them all, in the step's order.
#[cfg(test)]
pub(super) fn all_pairs(boxes: &[BodyBox]) -> Vec<BodyPair> {
    let mut order: Vec<u32> = (0..boxes.len() as u32)
        .filter(|index| boxes[*index as usize].valid)
        .collect();
    order.sort_by_key(|index| total_order_key(boxes[*index as usize].aabb.min.x, *index));
    let mut pairs = Vec::new();
    for (at, &first) in order.iter().enumerate() {
        let a = &boxes[first as usize];
        for &second in &order[at + 1..] {
            let b = &boxes[second as usize];
            if b.aabb.min.x > a.aabb.max.x {
                break;
            }
            if a.aabb.overlaps(&b.aabb) && a.tag != b.tag && collision_allowed(a.layer, b.layer) {
                pairs.push(BodyPair {
                    body_a: first,
                    body_b: second,
                    tag_a: a.tag,
                    tag_b: b.tag,
                });
            }
        }
    }
    pairs.sort_unstable_by_key(|pair| (pair.tag_a, pair.tag_b, pair.body_a, pair.body_b));
    pairs
}
