use super::*;

/// Entity classes tracked by the spatial hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpatialClass {
    /// Bibite bodies (colliders live on body parts in the game).
    Bibite,
    /// Plant/meat pellets.
    Pellet,
    /// Pheromone spots.
    Pheromone,
    /// Eggs.
    Egg,
}

impl SpatialClass {
    /// Number of classes (size of the per-class slot maps).
    pub const COUNT: usize = 4;

    /// Canonical serialization/array order for the per-class slot maps.
    /// Capture and restore must both use this order (task-126 audit).
    pub(crate) const ORDER: [SpatialClass; Self::COUNT] =
        [Self::Bibite, Self::Pellet, Self::Pheromone, Self::Egg];

    /// Dense index of this class, used for the per-class slot maps.
    #[inline]
    pub const fn index(self) -> usize {
        match self {
            Self::Bibite => 0,
            Self::Pellet => 1,
            Self::Pheromone => 2,
            Self::Egg => 3,
        }
    }

    /// Single-class mask for this class.
    #[inline]
    pub const fn mask(self) -> ClassMask {
        ClassMask(1 << self.index())
    }
}

/// A bitmask of [`SpatialClass`]es for spatial queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassMask(u8);

impl ClassMask {
    /// Empty mask (matches nothing).
    pub const NONE: Self = Self(0);
    /// Matches bibite bodies only.
    pub const BIBITE: Self = Self(1);
    /// Matches pellets only.
    pub const PELLET: Self = Self(1 << 1);
    /// Matches pheromone spots only.
    pub const PHEROMONE: Self = Self(1 << 2);
    /// Matches eggs only.
    pub const EGG: Self = Self(1 << 3);
    /// Matches every class.
    pub const ALL: Self = Self(0b1111);

    /// Creates a mask from a class.
    #[inline]
    pub const fn from_class(class: SpatialClass) -> Self {
        class.mask()
    }

    /// Union of two masks.
    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns `true` if `class` is selected by this mask.
    #[inline]
    pub const fn contains(self, class: SpatialClass) -> bool {
        self.0 & class.mask().0 != 0
    }

    /// Returns `true` if the mask selects nothing.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Raw bits (for save/debug output).
    #[inline]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl core::ops::BitOr for ClassMask {
    type Output = Self;

    #[inline]
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl core::ops::BitOrAssign for ClassMask {
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// One query result entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryHit {
    /// Entity handle (typed by the owning store).
    pub handle: Handle,
    /// Class of the entity.
    pub class: SpatialClass,
    /// Precomputed sort key `(class, slot)`; slots are unique per class among
    /// live entries, so this is equivalent to `(class, slot, generation)` for a
    /// single query while letting the hot sort compare `u64`s.
    pub(super) key: u64,
}

impl QueryHit {
    #[inline]
    pub(super) fn new(handle: Handle, class: SpatialClass) -> Self {
        Self {
            handle,
            class,
            key: ((class.index() as u64) << 32) | u64::from(handle.slot()),
        }
    }

    /// Sort key used by [`QueryScratch::finish`].
    #[inline]
    pub(super) fn sort_key(&self) -> u64 {
        self.key
    }
}

/// One spatial-hash entry.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    pub(super) handle: Handle,
    pub(super) class: SpatialClass,
    pub(super) pos: Vec2,
    pub(super) radius: f32,
    pub(super) cell: u32,
    pub(super) cell_slot: u32,
}

/// Reusable query output buffer (cap defaults to [`DEFAULT_QUERY_CAP`]).
///
/// The world owns one or more of these and passes them to query methods; the
/// buffer capacity **is** the result cap. Sorting happens in place, so queries
/// do not allocate once the buffer has reached its cap.
pub struct QueryScratch {
    pub(super) hits: Vec<QueryHit>,
    pub(super) truncated: bool,
}

impl QueryScratch {
    /// Creates a scratch buffer with the game's default cap (128).
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_QUERY_CAP)
    }

    /// Creates a scratch buffer with an explicit cap.
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            hits: Vec::with_capacity(cap),
            truncated: false,
        }
    }

    /// The result cap (buffer capacity).
    #[inline]
    pub fn cap(&self) -> usize {
        self.hits.capacity()
    }

    /// Number of hits from the last query.
    #[inline]
    pub fn len(&self) -> usize {
        self.hits.len()
    }

    /// `true` if the last query returned no hits.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }

    /// `true` if the last query hit the cap and stopped scanning early.
    #[inline]
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Hits from the last query, in deterministic sorted order.
    #[inline]
    pub fn as_slice(&self) -> &[QueryHit] {
        &self.hits
    }

    /// Clears the buffer (capacity is retained).
    #[inline]
    pub fn clear(&mut self) {
        self.hits.clear();
        self.truncated = false;
    }

    #[inline]
    pub(super) fn begin(&mut self) {
        self.hits.clear();
        self.truncated = false;
    }

    #[inline]
    pub(super) fn push(&mut self, hit: QueryHit) -> bool {
        if self.hits.len() >= self.hits.capacity() {
            self.truncated = true;
            return false;
        }
        self.hits.push(hit);
        true
    }

    #[inline]
    pub(super) fn finish(&mut self) -> QueryResult<'_> {
        self.hits.sort_unstable_by_key(QueryHit::sort_key);
        QueryResult {
            hits: &self.hits,
            truncated: self.truncated,
        }
    }

    /// Finishes without sorting (per-bibite FOV accumulation only): the hash's
    /// iteration order is deterministic for a given world history and each
    /// bibite's senses are computed independently, so serial and parallel runs
    /// still agree. Avoids the per-query 128-hit sort that dominated sensing.
    #[inline]
    pub(super) fn finish_unsorted(&mut self) -> QueryResult<'_> {
        QueryResult {
            hits: &self.hits,
            truncated: self.truncated,
        }
    }
}

impl Default for QueryScratch {
    fn default() -> Self {
        Self::new()
    }
}

/// A query result borrowing the scratch buffer it was written into.
#[derive(Debug)]
pub struct QueryResult<'a> {
    /// Sorted hits.
    pub hits: &'a [QueryHit],
    /// Whether the query hit the scratch cap and stopped early.
    pub truncated: bool,
}

impl QueryResult<'_> {
    /// Number of hits.
    #[inline]
    pub fn len(&self) -> usize {
        self.hits.len()
    }

    /// `true` if there were no hits.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }
}

/// Radius of a pheromone spot's trigger collider: 0.001 for the spots bibites emit, 0.1 for a tower's (read from the two `PheromoneSpot` prefabs).
/// `Pherosense` finds spots with `Physics2D.OverlapCircleNonAlloc`, so a spot whose collider touches the sense circle counts although its
/// centre lies outside it; the strength it adds still comes from the centre.
pub(super) fn pheromone_spot_radius(tower: bool) -> f32 {
    if tower { 0.1 } else { 0.001 }
}

/// Inline compact entry stored directly inside each spatial hash cell (`32 B` aligned,
/// eliminating random `self.entries[entry_index]` indirection during queries with zero per-tick rebuild).
#[derive(Clone, Copy, PartialEq)]
pub(super) struct CellEntry {
    pub(super) pos: Vec2,
    pub(super) radius: f32,
    pub(super) entry_index: u32,
    pub(super) handle: Handle,
    pub(super) class: SpatialClass,
}

/// A uniform-grid spatial hash over a rectangular world region.
///
/// Entities are inserted per class with a bounding radius; queries use the
/// largest tracked radius to expand the candidate cell range so that large
/// entities whose centres lie outside the query shape are still considered and
/// then exact-tested.
#[derive(Clone)]
pub struct SpatialHash {
    pub(super) min: Vec2,
    pub(super) inv_cell: f32,
    pub(super) cell_size: f32,
    pub(super) nx: u32,
    pub(super) ny: u32,
    pub(super) cells: Vec<Vec<CellEntry>>,
    /// Per-cell 4-bit class presence mask (`ClassMask::bits`) maintained incrementally in O(1),
    /// skipping empty or non-matching cells in a single L1 byte load.
    pub(super) cell_class_mask: Vec<u8>,
    pub(super) entries: Vec<Entry>,
    pub(super) free_entries: Vec<u32>,
    /// Per-class maps from handle slot to entry index (`u32::MAX` = absent).
    pub(super) slot_maps: [Vec<u32>; SpatialClass::COUNT],
    pub(super) len: usize,
    pub(super) max_radius: f32,
    /// Per-class maximum radius so pheromone/pellet queries do not expand cell AABBs by the largest bibite's radius.
    pub(super) max_radius_by_class: [f32; SpatialClass::COUNT],
    /// Reusable scratch for [`SpatialHash::retain`] (no allocation after warm-up).
    pub(super) retain_scratch: Vec<u32>,
}

impl SpatialHash {
    /// Creates a grid covering `min..max` with the given cell size.
    ///
    /// # Panics
    ///
    /// Panics if `cell_size` is not finite/positive, or if either axis of
    /// `min..max` is not positive/finite.
    pub fn new(min: Vec2, max: Vec2, cell_size: f32) -> Self {
        assert!(
            cell_size.is_finite() && cell_size > 0.0,
            "spatial hash cell size must be positive and finite"
        );
        assert!(
            min.is_finite() && max.is_finite() && max.x > min.x && max.y > min.y,
            "spatial hash bounds must be finite and strictly ordered"
        );
        let nx = (((max.x - min.x) / cell_size).ceil() as u32).max(1);
        let ny = (((max.y - min.y) / cell_size).ceil() as u32).max(1);
        let cell_count = nx as usize * ny as usize;
        Self {
            min,
            inv_cell: 1.0 / cell_size,
            cell_size,
            nx,
            ny,
            cells: vec![Vec::new(); cell_count],
            cell_class_mask: vec![0; cell_count],
            entries: Vec::new(),
            free_entries: Vec::new(),
            slot_maps: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            len: 0,
            max_radius: 0.0,
            max_radius_by_class: [0.0; SpatialClass::COUNT],
            retain_scratch: Vec::new(),
        }
    }

    #[inline]
    pub(super) fn recompute_cell_mask(&mut self, cell: usize) {
        let mut mask = 0u8;
        for ce in &self.cells[cell] {
            mask |= ce.class.mask().bits();
        }
        self.cell_class_mask[cell] = mask;
    }

    /// Creates a grid and reserves `entries` slots.
    pub fn with_capacity(entries: usize, min: Vec2, max: Vec2, cell_size: f32) -> Self {
        let mut hash = Self::new(min, max, cell_size);
        hash.entries.reserve(entries);
        hash.free_entries.reserve(entries);
        hash
    }

    /// The cell size in world units.
    #[inline]
    pub fn cell_size(&self) -> f32 {
        self.cell_size
    }

    /// Grid dimensions `(nx, ny)`.
    #[inline]
    pub fn grid_dimensions(&self) -> (u32, u32) {
        (self.nx, self.ny)
    }

    /// The grid's lower-left corner.
    #[inline]
    pub fn min(&self) -> Vec2 {
        self.min
    }

    /// Number of tracked entities.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// `true` if no entities are tracked.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Largest bounding radius currently tracked (never shrinks until
    /// [`SpatialHash::clear`]; conservative expansion for queries).
    #[inline]
    pub fn max_entry_radius(&self) -> f32 {
        self.max_radius
    }

    /// Inserts an entity. Returns `false` if the handle is already present in
    /// that class, or the position/radius is not finite/negative.
    pub fn insert(&mut self, handle: Handle, class: SpatialClass, pos: Vec2, radius: f32) -> bool {
        if !pos.is_finite() || !radius.is_finite() || radius < 0.0 {
            return false;
        }
        if self.contains(handle, class) {
            return false;
        }
        // SPEC-058: a slot holds one entry. An older generation of this slot still hashed (its entity was removed and the
        // slot reused before the end-of-tick sync) would otherwise stay in its cell, unreachable, for ever.
        if let Some(&stale) = self.slot_maps[class.index()].get(handle.slot() as usize)
            && stale != u32::MAX
        {
            self.remove_entry(stale);
        }
        let cell = self.cell_of(pos);
        let entry_index = if let Some(index) = self.free_entries.pop() {
            index
        } else {
            self.entries.push(Entry {
                handle,
                class,
                pos,
                radius,
                cell,
                cell_slot: 0,
            });
            (self.entries.len() - 1) as u32
        };
        let cell_slot = self.cells[cell as usize].len() as u32;
        self.cells[cell as usize].push(CellEntry {
            pos,
            radius,
            entry_index,
            handle,
            class,
        });
        self.cell_class_mask[cell as usize] |= class.mask().bits();
        {
            let entry = &mut self.entries[entry_index as usize];
            entry.handle = handle;
            entry.class = class;
            entry.pos = pos;
            entry.radius = radius;
            entry.cell = cell;
            entry.cell_slot = cell_slot;
        }

        let map = &mut self.slot_maps[class.index()];
        let slot = handle.slot() as usize;
        if map.len() <= slot {
            map.resize(slot + 1, u32::MAX);
        }
        map[slot] = entry_index;

        self.len += 1;
        self.max_radius = self.max_radius.max(radius);
        self.max_radius_by_class[class.index()] =
            self.max_radius_by_class[class.index()].max(radius);
        true
    }

    /// Removes an entity. Returns `false` if it is not present.
    pub fn remove(&mut self, handle: Handle, class: SpatialClass) -> bool {
        let Some(entry_index) = self.entry_index(handle, class) else {
            return false;
        };
        self.remove_entry(entry_index);
        true
    }

    /// Fast-path in-place update when an existing entity remains in the same spatial cell.
    /// Returns `true` if updated in place (order-independent); returns `false` if the entity is
    /// absent, invalid, or crossed into a different cell (caller must run the ordered `update`).
    #[inline]
    pub(crate) fn update_if_same_cell(
        &mut self,
        handle: Handle,
        class: SpatialClass,
        pos: Vec2,
        radius: f32,
    ) -> bool {
        if !pos.is_finite() || !radius.is_finite() || radius < 0.0 {
            return false;
        }
        let Some(entry_index) = self.entry_index(handle, class) else {
            return false;
        };
        let new_cell = self.cell_of(pos);
        let entry = &mut self.entries[entry_index as usize];
        if entry.cell != new_cell {
            return false;
        }
        entry.pos = pos;
        entry.radius = radius;
        let ce = &mut self.cells[new_cell as usize][entry.cell_slot as usize];
        ce.pos = pos;
        ce.radius = radius;
        self.max_radius = self.max_radius.max(radius);
        self.max_radius_by_class[class.index()] =
            self.max_radius_by_class[class.index()].max(radius);
        true
    }

    /// Moves an entity to a new position/radius, inserting it if absent.
    ///
    /// Returns `false` only when the position/radius is invalid.
    pub fn update(&mut self, handle: Handle, class: SpatialClass, pos: Vec2, radius: f32) -> bool {
        if !pos.is_finite() || !radius.is_finite() || radius < 0.0 {
            return false;
        }
        let Some(entry_index) = self.entry_index(handle, class) else {
            return self.insert(handle, class, pos, radius);
        };
        // An entry that already holds this position and radius has nothing to be written: whoever wrote it left it in
        // `cell_of(pos)`, mirrored there, with the largest radius at least as large (most bodies of a crowded world are
        // corpses that lie still).
        let held = &self.entries[entry_index as usize];
        if held.pos.x.to_bits() == pos.x.to_bits()
            && held.pos.y.to_bits() == pos.y.to_bits()
            && held.radius.to_bits() == radius.to_bits()
        {
            #[cfg(test)]
            {
                let mirror = &self.cells[held.cell as usize][held.cell_slot as usize];
                assert_eq!(held.cell, self.cell_of(pos));
                assert_eq!(
                    [mirror.pos.x, mirror.pos.y, mirror.radius].map(f32::to_bits),
                    [pos.x, pos.y, radius].map(f32::to_bits)
                );
                assert!(self.max_radius >= radius);
                assert!(self.max_radius_by_class[class.index()] >= radius);
            }
            return true;
        }
        self.max_radius = self.max_radius.max(radius);
        self.max_radius_by_class[class.index()] =
            self.max_radius_by_class[class.index()].max(radius);
        let new_cell = self.cell_of(pos);
        let (old_cell, old_slot) = {
            let entry = &mut self.entries[entry_index as usize];
            entry.pos = pos;
            entry.radius = radius;
            if entry.cell == new_cell {
                let ce = &mut self.cells[new_cell as usize][entry.cell_slot as usize];
                ce.pos = pos;
                ce.radius = radius;
                return true;
            }
            (entry.cell, entry.cell_slot)
        };

        // Detach from the old cell.
        let last = self.cells[old_cell as usize].len() - 1;
        self.cells[old_cell as usize].swap_remove(old_slot as usize);
        if (old_slot as usize) < last {
            let moved_entry = self.cells[old_cell as usize][old_slot as usize].entry_index;
            self.entries[moved_entry as usize].cell_slot = old_slot;
        }
        self.recompute_cell_mask(old_cell as usize);

        // Attach to the new cell.
        let new_slot = self.cells[new_cell as usize].len() as u32;
        self.cells[new_cell as usize].push(CellEntry {
            pos,
            radius,
            entry_index,
            handle,
            class,
        });
        self.cell_class_mask[new_cell as usize] |= class.mask().bits();
        let entry = &mut self.entries[entry_index as usize];
        entry.cell = new_cell;
        entry.cell_slot = new_slot;
        true
    }

    /// Removes all entries while retaining allocated capacity.
    pub fn clear(&mut self) {
        for cell in &mut self.cells {
            cell.clear();
        }
        self.cell_class_mask.fill(0);
        self.entries.clear();
        self.free_entries.clear();
        for map in &mut self.slot_maps {
            map.clear();
        }
        self.len = 0;
        self.max_radius = 0.0;
        self.max_radius_by_class = [0.0; SpatialClass::COUNT];
    }

    /// Moves this hash out (for the parallel sensing snapshot) and leaves an
    /// empty hash with the same grid layout in place.
    #[cfg(test)]
    pub(crate) fn take_same_layout(&mut self) -> Self {
        let min = self.min;
        let cell_size = self.cell_size;
        let max = Vec2::new(
            min.x + self.nx as f32 * cell_size,
            min.y + self.ny as f32 * cell_size,
        );
        core::mem::replace(self, Self::new(min, max, cell_size))
    }

    /// The handle of the entity of `class` tracked under the handle slot `slot`, if any.
    pub(crate) fn handle_at_slot(&self, class: SpatialClass, slot: usize) -> Option<Handle> {
        let index = *self.slot_maps[class.index()].get(slot)?;
        (index != u32::MAX).then(|| self.entries[index as usize].handle)
    }

    /// Whether `other` is the very same structure: entries, the order inside every cell, the free lists.
    #[cfg(test)]
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        self.min.x.to_bits() == other.min.x.to_bits()
            && self.min.y.to_bits() == other.min.y.to_bits()
            && self.nx == other.nx
            && self.ny == other.ny
            && self.cells == other.cells
            && self.free_entries == other.free_entries
            && self.slot_maps == other.slot_maps
            && self.len == other.len
            && self.max_radius.to_bits() == other.max_radius.to_bits()
            && self.entries.len() == other.entries.len()
            && self.entries.iter().zip(&other.entries).all(|(a, b)| {
                a.handle == b.handle
                    && a.class == b.class
                    && a.pos.x.to_bits() == b.pos.x.to_bits()
                    && a.pos.y.to_bits() == b.pos.y.to_bits()
                    && a.radius.to_bits() == b.radius.to_bits()
                    && a.cell == b.cell
                    && a.cell_slot == b.cell_slot
            })
    }

    /// Returns `true` if `handle` is tracked in `class`.
    pub fn contains(&self, handle: Handle, class: SpatialClass) -> bool {
        self.entry_index(handle, class).is_some()
    }

    /// Position of a tracked entity.
    pub fn pos_of(&self, handle: Handle, class: SpatialClass) -> Option<Vec2> {
        self.entry_index(handle, class)
            .map(|index| self.entries[index as usize].pos)
    }

    /// Bounding radius of a tracked entity.
    pub fn radius_of(&self, handle: Handle, class: SpatialClass) -> Option<f32> {
        self.entry_index(handle, class)
            .map(|index| self.entries[index as usize].radius)
    }

    /// Removes every entry of `class` for which `keep(handle)` returns `false`.
    ///
    /// Used to reconcile the hash after a store removes entities outside the
    /// hash's knowledge (pellet decay, eaten/swallowed pellets, dissipated
    /// pheromone spots). Allocation-free after the internal scratch has grown.
    pub fn retain(&mut self, class: SpatialClass, mut keep: impl FnMut(Handle) -> bool) {
        self.retain_scratch.clear();
        {
            let map = &self.slot_maps[class.index()];
            for &index in map {
                if index == u32::MAX {
                    continue;
                }
                let handle = self.entries[index as usize].handle;
                if !keep(handle) {
                    self.retain_scratch.push(index);
                }
            }
        }
        for i in 0..self.retain_scratch.len() {
            let index = self.retain_scratch[i];
            let entry = self.entries[index as usize];
            let slot = entry.handle.slot() as usize;
            // The entry may have been removed indirectly by an earlier removal
            // in this pass (slot map swap) — only remove if still live.
            if self.slot_maps[entry.class.index()].get(slot).copied() == Some(index) {
                self.remove_entry(index);
            }
        }
    }

    /// Circle query: returns entities whose bounding circle overlaps the query
    /// circle (`distance <= query_radius + entry_radius`).
    ///
    /// A non-positive radius still returns entities containing the centre point.
    pub fn query_circle<'a>(
        &self,
        center: Vec2,
        radius: f32,
        mask: ClassMask,
        scratch: &'a mut QueryScratch,
    ) -> QueryResult<'a> {
        scratch.begin();
        if !center.is_finite() || !radius.is_finite() || radius < 0.0 {
            return scratch.finish();
        }
        let expand = radius + self.max_radius_for(mask);
        let (min, max) = (
            Vec2::new(center.x - expand, center.y - expand),
            Vec2::new(center.x + expand, center.y + expand),
        );
        self.for_cells_in_aabb(min, max, mask, &mut |entry| {
            if !mask.contains(entry.class) {
                return true;
            }
            let reach = radius + entry.radius;
            !(entry.pos.distance_sq(center) <= reach * reach
                && !scratch.push(QueryHit::new(entry.handle, entry.class)))
        });
        scratch.finish()
    }

    /// Conservative maximum radius among classes present in `mask`.
    #[inline]
    pub(super) fn max_radius_for(&self, mask: ClassMask) -> f32 {
        let mut r = 0.0_f32;
        if mask.contains(SpatialClass::Bibite) {
            r = r.max(self.max_radius_by_class[SpatialClass::Bibite.index()]);
        }
        if mask.contains(SpatialClass::Pellet) {
            r = r.max(self.max_radius_by_class[SpatialClass::Pellet.index()]);
        }
        if mask.contains(SpatialClass::Pheromone) {
            r = r.max(self.max_radius_by_class[SpatialClass::Pheromone.index()]);
        }
        if mask.contains(SpatialClass::Egg) {
            r = r.max(self.max_radius_by_class[SpatialClass::Egg.index()]);
        }
        r
    }

    /// Circle query without the deterministic slot sort.
    ///
    /// Used by the per-bibite FOV accumulation, where each query's hits are
    /// summed independently: the hash iteration order is deterministic for a
    /// given world history and does not depend on the number of worker threads,
    /// so serial/parallel results stay identical while skipping the per-query
    /// sort (the dominant sensing cost). All other systems use the sorted
    /// [`SpatialHash::query_circle`].
    pub fn query_circle_unsorted<'a>(
        &self,
        center: Vec2,
        radius: f32,
        mask: ClassMask,
        scratch: &'a mut QueryScratch,
    ) -> QueryResult<'a> {
        scratch.begin();
        if !center.is_finite() || !radius.is_finite() || radius < 0.0 {
            return scratch.finish_unsorted();
        }
        let expand = radius + self.max_radius_for(mask);
        let (min, max) = (
            Vec2::new(center.x - expand, center.y - expand),
            Vec2::new(center.x + expand, center.y + expand),
        );
        self.for_cells_in_aabb(min, max, mask, &mut |entry| {
            if !mask.contains(entry.class) {
                return true;
            }
            let reach = radius + entry.radius;
            !(entry.pos.distance_sq(center) <= reach * reach
                && !scratch.push(QueryHit::new(entry.handle, entry.class)))
        });
        scratch.finish_unsorted()
    }

    /// AABB query: returns entities whose bounding box overlaps the query box.
    pub fn query_aabb<'a>(
        &self,
        min: Vec2,
        max: Vec2,
        mask: ClassMask,
        scratch: &'a mut QueryScratch,
    ) -> QueryResult<'a> {
        scratch.begin();
        if !min.is_finite() || !max.is_finite() || max.x < min.x || max.y < min.y {
            return scratch.finish();
        }
        let expand = self.max_radius_for(mask);
        let cell_min = Vec2::new(min.x - expand, min.y - expand);
        let cell_max = Vec2::new(max.x + expand, max.y + expand);
        self.for_cells_in_aabb(cell_min, cell_max, mask, &mut |entry| {
            if !mask.contains(entry.class) {
                return true;
            }
            if entry.pos.x + entry.radius >= min.x
                && entry.pos.x - entry.radius <= max.x
                && entry.pos.y + entry.radius >= min.y
                && entry.pos.y - entry.radius <= max.y
                && !scratch.push(QueryHit::new(entry.handle, entry.class))
            {
                return false;
            }
            true
        });
        scratch.finish()
    }

    /// Rotated-box query (the game's FOV cone is a rotated `OverlapBox`).
    ///
    /// `half_extents` are the box half sizes; `rotation` is in radians (CCW).
    /// Returns entities whose bounding circle overlaps the rotated box.
    pub fn query_rotated_box<'a>(
        &self,
        center: Vec2,
        half_extents: Vec2,
        rotation: f32,
        mask: ClassMask,
        scratch: &'a mut QueryScratch,
    ) -> QueryResult<'a> {
        scratch.begin();
        if !center.is_finite()
            || !half_extents.is_finite()
            || half_extents.x < 0.0
            || half_extents.y < 0.0
            || !rotation.is_finite()
        {
            return scratch.finish();
        }
        let (sin, cos) = rotation.sin_cos();
        // World-space AABB of the rotated box, expanded by the largest radius.
        let extent = Vec2::new(
            half_extents.x * cos.abs() + half_extents.y * sin.abs(),
            half_extents.x * sin.abs() + half_extents.y * cos.abs(),
        );
        let r_max = self.max_radius_for(mask);
        let expand = Vec2::new(extent.x + r_max, extent.y + r_max);
        let cell_min = Vec2::new(center.x - expand.x, center.y - expand.y);
        let cell_max = Vec2::new(center.x + expand.x, center.y + expand.y);
        self.for_cells_in_aabb(cell_min, cell_max, mask, &mut |entry| {
            if !mask.contains(entry.class) {
                return true;
            }
            let local = entry.pos - center;
            let local_x = local.x * cos + local.y * sin;
            let local_y = -local.x * sin + local.y * cos;
            !(local_x.abs() <= half_extents.x + entry.radius
                && local_y.abs() <= half_extents.y + entry.radius
                && !scratch.push(QueryHit::new(entry.handle, entry.class)))
        });
        scratch.finish()
    }

    /// Iterates the cells covering `min..max` in deterministic (row-major) order,
    /// skipping cells whose `cell_class_mask` has no overlap with `mask`,
    /// and calls `visit(entry)` for each inline cell entry. `visit` returns `false` to
    /// stop iteration (used for query caps).
    pub(super) fn for_cells_in_aabb(
        &self,
        min: Vec2,
        max: Vec2,
        mask: ClassMask,
        visit: &mut impl FnMut(&CellEntry) -> bool,
    ) {
        let mask_bits = mask.bits();
        if mask_bits == 0 {
            return;
        }
        let (x0, y0) = self.cell_coords(min);
        let (x1, y1) = self.cell_coords(max);
        for y in y0..=y1 {
            let row = (y * self.nx) as usize;
            for x in x0..=x1 {
                let cell = row + x as usize;
                if (self.cell_class_mask[cell] & mask_bits) == 0 {
                    continue;
                }
                for entry in &self.cells[cell] {
                    if !visit(entry) {
                        return;
                    }
                }
            }
        }
    }

    #[inline]
    pub(super) fn cell_coords(&self, pos: Vec2) -> (u32, u32) {
        let x = ((pos.x - self.min.x) * self.inv_cell).floor();
        let y = ((pos.y - self.min.y) * self.inv_cell).floor();
        let x = x.clamp(0.0, (self.nx - 1) as f32) as u32;
        let y = y.clamp(0.0, (self.ny - 1) as f32) as u32;
        (x, y)
    }

    #[inline]
    pub(super) fn cell_of(&self, pos: Vec2) -> u32 {
        let (x, y) = self.cell_coords(pos);
        y * self.nx + x
    }

    #[inline]
    pub(super) fn entry_index(&self, handle: Handle, class: SpatialClass) -> Option<u32> {
        let map = &self.slot_maps[class.index()];
        let slot = handle.slot() as usize;
        let index = *map.get(slot)?;
        if index == u32::MAX {
            return None;
        }
        let entry = &self.entries[index as usize];
        if entry.handle == handle {
            Some(index)
        } else {
            None
        }
    }

    pub(super) fn remove_entry(&mut self, entry_index: u32) {
        let entry = self.entries[entry_index as usize];
        // Detach from its cell.
        let cell = entry.cell as usize;
        let cell_slot = entry.cell_slot as usize;
        let last = self.cells[cell].len() - 1;
        self.cells[cell].swap_remove(cell_slot);
        if cell_slot < last {
            let moved = self.cells[cell][cell_slot].entry_index;
            self.entries[moved as usize].cell_slot = cell_slot as u32;
        }
        self.recompute_cell_mask(cell);
        // Clear the class slot map.
        let map = &mut self.slot_maps[entry.class.index()];
        let slot = entry.handle.slot() as usize;
        if slot < map.len() {
            map[slot] = u32::MAX;
        }
        self.free_entries.push(entry_index);
        self.len -= 1;
        // max_radius intentionally stays conservative until clear().
    }
}

/// Shade starts at `1.5 · simulation_size`
/// (`BackgroundManager.shadeStart`; spec §0.2).
pub const SHADE_START_FACTOR: f32 = 1.5;

/// Constant shade fade band width (`BackgroundManager.shadeFadeLength`).
pub const SHADE_FADE_LENGTH: f32 = 1000.0;

/// Pellets with `|pos| > 1.5·S + 500` are culled when shade is enabled
/// (`ZoneManager.RefreshPelletBiomassCounter`; spec §2.7).
pub const PELLET_CULL_MARGIN: f32 = 500.0;

/// Default material decay period in ticks (`ScenarioIndependentSettings.decayTPS`
/// default 2; spec §2.4). TEMP until `SimSettings` lands.
pub const DEFAULT_DECAY_TPS: u32 = 2;

/// Margin added around the shade radius when sizing the spatial hash so
/// out-of-bounds entities still land in a valid cell.
pub(super) const HASH_EXTENT_MARGIN: f32 = 512.0;

/// A growable bitset addressed by slot index, shared by the entity stores.
///
/// Not part of the public API (`pub(crate)`); stores use it for their `alive`,
/// `held` and `decaying` flags.
#[derive(Clone, Debug, Default)]
pub(crate) struct BitSet {
    pub(super) words: Vec<u64>,
    /// How many bits are set (kept by [`Self::set`] and [`Self::clear`]).
    pub(super) ones: usize,
}

impl BitSet {
    /// Creates an empty bitset.
    pub(crate) const fn new() -> Self {
        Self {
            words: Vec::new(),
            ones: 0,
        }
    }

    /// How many bits are set.
    #[inline]
    pub(crate) const fn ones(&self) -> usize {
        self.ones
    }

    /// Ensures at least `bits` bits exist (extra bits are zeroed on growth).
    pub(crate) fn ensure(&mut self, bits: usize) {
        let words = bits.div_ceil(64);
        if self.words.len() < words {
            self.words.resize(words, 0);
        }
    }

    /// Returns the bit at `bit` (out-of-range reads are `false`).
    #[inline]
    pub(crate) fn get(&self, bit: usize) -> bool {
        let word = bit / 64;
        match self.words.get(word) {
            Some(value) => (value >> (bit % 64)) & 1 != 0,
            None => false,
        }
    }

    /// Sets or clears the bit at `bit`, growing the bitset when needed.
    #[inline]
    pub(crate) fn set(&mut self, bit: usize, value: bool) {
        self.ensure(bit + 1);
        let word = &mut self.words[bit / 64];
        let mask = 1u64 << (bit % 64);
        let had = *word & mask != 0;
        if value {
            *word |= mask;
        } else {
            *word &= !mask;
        }
        self.ones = self.ones + usize::from(value) - usize::from(had);
    }

    /// Clears all bits while retaining capacity.
    ///
    /// Used by the store reset paths once world orchestration lands; exercised
    /// by the unit tests meanwhile.
    #[allow(dead_code)]
    pub(crate) fn clear(&mut self) {
        self.words.fill(0);
        self.ones = 0;
    }
}

// ---------------------------------------------------------------------------
// Checkpoint P2: exact spatial-hash layout (task-103)
// ---------------------------------------------------------------------------

impl SpatialHash {
    /// Captures the exact grid/entry layout so query iteration order survives a
    /// resume (float summation order is behaviour).
    pub(super) fn capture_checkpoint_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.nx.to_le_bytes());
        out.extend_from_slice(&self.ny.to_le_bytes());
        out.extend_from_slice(&self.min.x.to_bits().to_le_bytes());
        out.extend_from_slice(&self.min.y.to_bits().to_le_bytes());
        out.extend_from_slice(&self.cell_size.to_bits().to_le_bytes());
        out.extend_from_slice(&self.inv_cell.to_bits().to_le_bytes());
        out.extend_from_slice(&self.max_radius.to_bits().to_le_bytes());
        out.extend_from_slice(&(self.len as u32).to_le_bytes());
        out.extend_from_slice(&(self.cells.len() as u32).to_le_bytes());
        for cell in &self.cells {
            out.extend_from_slice(&(cell.len() as u32).to_le_bytes());
            for entry in cell {
                out.extend_from_slice(&entry.entry_index.to_le_bytes());
            }
        }
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for entry in &self.entries {
            out.extend_from_slice(&entry.handle.slot().to_le_bytes());
            out.extend_from_slice(&entry.handle.generation().to_le_bytes());
            out.push(match entry.class {
                SpatialClass::Bibite => 0,
                SpatialClass::Pellet => 1,
                SpatialClass::Egg => 2,
                SpatialClass::Pheromone => 3,
            });
            out.extend_from_slice(&entry.pos.x.to_bits().to_le_bytes());
            out.extend_from_slice(&entry.pos.y.to_bits().to_le_bytes());
            out.extend_from_slice(&entry.radius.to_bits().to_le_bytes());
            out.extend_from_slice(&entry.cell.to_le_bytes());
            out.extend_from_slice(&entry.cell_slot.to_le_bytes());
        }
        out.extend_from_slice(&(self.free_entries.len() as u32).to_le_bytes());
        for entry in &self.free_entries {
            out.extend_from_slice(&entry.to_le_bytes());
        }
        for class in SpatialClass::ORDER {
            let map = &self.slot_maps[class.index()];
            out.extend_from_slice(&(map.len() as u32).to_le_bytes());
            for entry in map {
                out.extend_from_slice(&entry.to_le_bytes());
            }
        }
        out
    }

    pub(super) fn restore_checkpoint_bytes(&mut self, bytes: &[u8]) -> crate::error::Result<()> {
        let mut reader = CheckpointReader::new(bytes);
        let nx = reader.u32()?;
        let ny = reader.u32()?;
        let min = reader.vec2()?;
        let cell_size = reader.f32()?;
        let inv_cell = reader.f32()?;
        if nx != self.nx
            || ny != self.ny
            || min.x.to_bits() != self.min.x.to_bits()
            || min.y.to_bits() != self.min.y.to_bits()
            || cell_size.to_bits() != self.cell_size.to_bits()
            || inv_cell.to_bits() != self.inv_cell.to_bits()
        {
            return Err(crate::error::Error::invalid_data(
                "checkpoint spatial-hash geometry does not match world",
            ));
        }
        self.max_radius = reader.f32()?;
        self.max_radius_by_class = [self.max_radius; SpatialClass::COUNT];
        self.len = reader.u32()? as usize;
        let cell_count = reader.u32()? as usize;
        if cell_count != self.cells.len() {
            return Err(crate::error::Error::invalid_data(
                "checkpoint spatial-hash cell count mismatch",
            ));
        }
        let mut raw_cells = Vec::with_capacity(cell_count);
        for _ in 0..cell_count {
            let n = reader.u32()? as usize;
            let mut cell = Vec::with_capacity(n);
            for _ in 0..n {
                cell.push(reader.u32()?);
            }
            raw_cells.push(cell);
        }
        let entry_count = reader.u32()? as usize;
        self.entries = Vec::with_capacity(entry_count);
        for _ in 0..entry_count {
            let slot = reader.u32()?;
            let generation = reader.u32()?;
            let class = match reader.u8()? {
                0 => SpatialClass::Bibite,
                1 => SpatialClass::Pellet,
                2 => SpatialClass::Egg,
                3 => SpatialClass::Pheromone,
                _ => {
                    return Err(crate::error::Error::invalid_data(
                        "invalid spatial-hash class tag",
                    ));
                }
            };
            self.entries.push(Entry {
                handle: Handle::new(slot, generation),
                class,
                pos: reader.vec2()?,
                radius: reader.f32()?,
                cell: reader.u32()?,
                cell_slot: reader.u32()?,
            });
        }
        self.cells = Vec::with_capacity(cell_count);
        self.cell_class_mask = vec![0; cell_count];
        for (cell_idx, raw) in raw_cells.into_iter().enumerate() {
            let mut cell = Vec::with_capacity(raw.len());
            let mut mask = 0u8;
            for entry_index in raw {
                let entry = self.entries.get(entry_index as usize).ok_or_else(|| {
                    crate::error::Error::invalid_data(
                        "checkpoint spatial-hash entry index out of range",
                    )
                })?;
                mask |= entry.class.mask().bits();
                cell.push(CellEntry {
                    pos: entry.pos,
                    radius: entry.radius,
                    entry_index,
                    handle: entry.handle,
                    class: entry.class,
                });
            }
            self.cell_class_mask[cell_idx] = mask;
            self.cells.push(cell);
        }
        let free_count = reader.u32()? as usize;
        self.free_entries = Vec::with_capacity(free_count);
        for _ in 0..free_count {
            self.free_entries.push(reader.u32()?);
        }
        for class in SpatialClass::ORDER {
            let count = reader.u32()? as usize;
            let map = &mut self.slot_maps[class as usize];
            map.clear();
            map.reserve(count);
            for _ in 0..count {
                map.push(reader.u32()?);
            }
        }
        self.drop_unreachable_entries();
        Ok(())
    }

    /// SPEC-058: drops the entries no slot map points at (ghosts an earlier build left when a slot was reused before the
    /// end-of-tick sync), cell by cell in grid order. A hash without ghosts is left untouched.
    pub(super) fn drop_unreachable_entries(&mut self) {
        let reachable = |hash: &Self, index: u32| {
            let entry = &hash.entries[index as usize];
            hash.slot_maps[entry.class.index()]
                .get(entry.handle.slot() as usize)
                .is_some_and(|&mapped| mapped == index)
        };
        for cell in 0..self.cells.len() {
            let mut slot = 0;
            let mut removed = false;
            while slot < self.cells[cell].len() {
                let index = self.cells[cell][slot].entry_index;
                if reachable(self, index) {
                    slot += 1;
                    continue;
                }
                let last = self.cells[cell].len() - 1;
                self.cells[cell].swap_remove(slot);
                if slot < last {
                    let moved = self.cells[cell][slot].entry_index;
                    self.entries[moved as usize].cell_slot = slot as u32;
                }
                self.free_entries.push(index);
                self.len -= 1;
                removed = true;
            }
            if removed {
                self.recompute_cell_mask(cell);
            }
        }
    }
}

/// Checkpoint extension tag: per-bibite brain runtime (task-103 P2).
pub const CHECKPOINT_BRAIN_TAG: u16 = 0x010C;

pub(super) fn capture_brain_checkpoint(world: &World) -> Vec<u8> {
    let mut out = Vec::new();
    let mut entries: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    for (id, record) in world.bibites.iter() {
        entries.push((
            id.handle().slot(),
            id.handle().generation(),
            record.brain.capture_checkpoint().encode(),
        ));
    }
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (slot, generation, bytes) in entries {
        out.extend_from_slice(&slot.to_le_bytes());
        out.extend_from_slice(&generation.to_le_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&bytes);
    }
    out
}

pub(super) fn restore_brain_checkpoint(
    world: &mut World,
    bytes: &[u8],
) -> crate::error::Result<()> {
    let mut reader = CheckpointReader::new(bytes);
    let count = reader.u32()? as usize;
    for _ in 0..count {
        let slot = reader.u32()?;
        let generation = reader.u32()?;
        let len = reader.u32()? as usize;
        let bytes = reader.take(len)?;
        let id = BibiteId::from_handle(Handle::new(slot, generation));
        let record = world.bibites.get_mut(id).ok_or_else(|| {
            crate::error::Error::invalid_data(format!(
                "brain checkpoint references missing bibite slot {slot} gen {generation}"
            ))
        })?;
        let checkpoint = crate::brain::BrainCheckpoint::decode(bytes)?;
        record.brain.restore_checkpoint(checkpoint)?;
    }
    Ok(())
}
