use super::*;

/// Core-neutral bibite template used by the world spawner.
///
/// `bibites-io` decodes `templates/*.bb8` into its own `LoadedGenome`, then
/// converts it into this struct (genome + meta + brain + display name) so the
/// core never parses files. See `World::set_templates` / `World::step_spawner`.
#[derive(Clone, Debug)]
pub struct TemplateSource {
    /// Template display/file name (matched against spawn-row `path`).
    pub name: String,
    /// Genome.
    pub genome: Genome,
    /// Genome metadata (generation/species/tags/egg flags).
    pub meta: GenomeMeta,
    /// Brain.
    pub brain: Brain,
    /// Brain-editor node anchors keyed by node innovation (`nodeAnchors`).
    /// Layout-only state; io supplies it from `TemplateMeta::node_anchors`.
    pub node_anchors: std::collections::BTreeMap<i64, (f32, f32)>,
    /// `BibiteTemplate.speciesName`: a template that names a species joins it (`FindSpeciesFromTemplate`) instead of being placed by genetic distance.
    pub species_name: Option<String>,
}

impl TemplateSource {
    /// The species name of this template (`BibiteTemplate.speciesName`): the name its file carries, else its own name in species format (`ToSpeciesFormat`: "Basic bibite" for
    /// `Basic bibite.bb8template`). Every template has one: a bibite placed from it joins the species of that name, and the first one founds it.
    #[must_use]
    pub fn game_species_name(&self) -> String {
        match self.species_name.as_deref().filter(|name| !name.is_empty()) {
            Some(name) => name.to_owned(),
            None => crate::species::to_species_format(
                self.name
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(&self.name)
                    .trim_end_matches(".bb8template")
                    .trim_end_matches(".bb8"),
            ),
        }
    }

    /// Creates a template source.
    #[must_use]
    pub fn new(name: impl Into<String>, genome: Genome, meta: GenomeMeta, brain: Brain) -> Self {
        Self {
            name: name.into(),
            genome,
            meta,
            brain,
            node_anchors: std::collections::BTreeMap::new(),
            species_name: None,
        }
    }

    /// The species the template names.
    #[must_use]
    pub fn with_species_name(mut self, name: Option<String>) -> Self {
        self.species_name = name.filter(|name| !name.is_empty());
        self
    }

    /// Replaces the brain-editor node anchors (builder style).
    #[must_use]
    pub fn with_node_anchors(
        mut self,
        anchors: std::collections::BTreeMap<i64, (f32, f32)>,
    ) -> Self {
        self.node_anchors = anchors;
        self
    }

    /// Saved editor position for a node innovation, if any.
    #[must_use]
    pub fn node_anchor(&self, innovation: i64) -> Option<(f32, f32)> {
        self.node_anchors.get(&innovation).copied()
    }

    /// Creates the official starter bibite template (Basic bibite genome +
    /// brain, empty meta). This is the core-side equivalent of the game's
    /// `BibiteTemplate` created for a new library/editor entry.
    #[must_use]
    pub fn starter(name: impl Into<String>) -> Self {
        Self::new(
            name,
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter(),
        )
    }

    /// [`TemplateSource::starter`] with an explicit brain period (usually
    /// `2 / sim_tps`); useful for editor previews.
    #[must_use]
    pub fn starter_with_period(name: impl Into<String>, period: f32) -> Self {
        Self::new(
            name,
            crate::genome::Genome::starter(),
            crate::genome::GenomeMeta::default(),
            crate::brain::Brain::starter_with_period(period),
        )
    }

    /// Deep copy of this template (genome, metadata and brain); editing the
    /// copy does not affect the source. Equivalent to `Clone`, exposed by name
    /// for viewer/library call sites.
    #[must_use]
    pub fn duplicate(&self) -> Self {
        self.clone()
    }
}

/// Round-trip state of the save's `scene.bb8scene` section that is owned by the
/// world (metadata + simulated time; tools/entities live in their stores).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldScene {
    /// Scenario/game display name.
    pub name: String,
    /// Scenario version string.
    pub version: String,
    /// Simulated time in seconds (`simulatedTime`).
    pub simulated_time: f64,
    /// Free-form scenario tags.
    pub tags: Vec<String>,
    /// Bibite spawn rows persisted in the settings file.
    pub bibite_spawns: Vec<SpawnRow>,
}

/// Serialized pellet state for [`WorldContents`] (`pellets.bb8scene`).
///
/// Preserves position, velocity, rotation (radians), angular velocity (rad/s),
/// amount, material, owner bucket, and decay state across save/load.
/// `owner_zone` is the zone **list index** (`None` = free pellets); io
/// resolves the bucket name to this index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PelletRecord {
    /// Material.
    pub material: MaterialKind,
    /// Amount in `u²`.
    pub amount: f32,
    /// Position.
    pub pos: Vec2,
    /// Linear velocity (`u/s`).
    pub velocity: Vec2,
    /// Z rotation in radians.
    pub rotation: f32,
    /// Angular velocity in `rad/s`.
    pub angular_velocity: f32,
    /// Owning zone list index (`None` = free pellet).
    pub owner_zone: Option<u32>,
    /// Held by a mouth at save time.
    pub held: bool,
    /// Fresh time remaining (`matterDecay.timeAlive` → `freshTime − timeAlive`);
    /// `None` for non-decaying pellets.
    pub fresh_time_remaining: Option<f32>,
    /// Accumulated rot (`matterDecay.rotAmount`).
    pub rot_amount: f32,
}

/// Serialized pheromone spot for [`WorldContents`] (`pheromones.bb8scene`).
///
/// `heading` is always lost by the game serializer (§5.5); the record keeps it
/// so io can reproduce the on-disk shape (or the zero it loads).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PheromoneRecord {
    /// Position.
    pub pos: Vec2,
    /// Heading (`Vector2.zero` after a real-game load).
    pub heading: Vec2,
    /// Per-channel strengths `[r, g, b]` (may be negative in real saves).
    pub strength: [f32; 3],
    /// Dissipation flag (not serialized; prefab default true for bibite spots).
    pub dissipate: bool,
    /// Owning tool, if any (runtime only).
    pub owner_tool: Option<ToolId>,
}

/// Every section `bibites-io` serializes for a world save, in core plain types
/// (no serde). This is the I4 boundary: io maps `SaveBundle` JSON ↔ this struct,
/// and the CLI calls [`World::from_contents`] / [`World::to_contents`].
#[derive(Clone)]
pub struct WorldContents {
    /// Effective simulation settings.
    pub settings: SimSettings,
    /// RNG seed for the reconstructed world (not serialized by the game; the CLI
    /// supplies it, defaulting to the capture seed).
    pub seed: u64,
    /// Scene metadata (name/version/simulatedTime/tags/spawn rows).
    pub scene: WorldScene,
    /// Explicit zones in list order (`ScenarioSettings.zones`).
    pub zones: Vec<settings::ZoneSettings>,
    /// Zone groups, each with the zones it generated (`ZoneGroupSettings.zones`: a group saved without them gets them generated on
    /// load). The zone ids (the targets, the pellets' owners, the spawn rows' zones) number the explicit zones first and then the
    /// groups' zones in turn (`ScenarioSettings.UpdateAllZonesList`): see [`WorldContents::all_zones`].
    pub zone_groups: Vec<settings::ZoneGroupSettings>,
    /// `settingsChangers` animators (from the settings file).
    pub settings_changers: Vec<SettingsChanger>,
    /// Challenge definition (`ScenarioSettings.challengeParameters`), when the scenario is a challenge.
    pub challenge: Option<ChallengeParameters>,
    /// Radiation towers (`radTowers`).
    pub rad_towers: Vec<RadTower>,
    /// Pheromone towers (`pheroTowers`; runtime spot ids are not serialized).
    pub phero_towers: Vec<PheroTower>,
    /// Colour killers (`colorSelectors`).
    pub color_killers: Vec<ColorKiller>,
    /// Pellets (`pellets.bb8scene`).
    pub pellets: Vec<PelletRecord>,
    /// Pheromone spots (`pheromones.bb8scene`).
    pub pheromones: Vec<PheromoneRecord>,
    /// Bibites (`bibites/*.bb8`), in save order.
    pub bibites: Vec<BibiteSave>,
    /// Eggs (`eggs/*.bb8`), in save order.
    pub eggs: Vec<EggSave>,
    /// `[parent1, parent2]` of each bibite of `bibites` as positions in that list, empty when the links are not known
    /// (`SaveSystem.LoadWorld`: `parent1ID` is looked up among the bibites, and `parent2ID` only when the first was found).
    pub bibite_parents: Vec<[Option<u32>; 2]>,
    /// The same for the eggs of `eggs` (the parents of an egg are bibites).
    pub egg_parents: Vec<[Option<u32>; 2]>,
    /// Species/lineage registry (`speciesData.json`), when present.
    pub species: Option<LineageRecordIo>,
    /// Opaque `data.bin` history blob (M1 pass-through).
    pub data_bin: Vec<u8>,
    /// `img.png` of a save: the 400 x 400 screenshot of the whole world that `SceneScreenShotHandler.SaveScreenshotToZip` writes into
    /// every save. The core has no picture of the world; the window sets it. `None` keeps the one the loaded save had (a save made
    /// without a window).
    pub img_png: Option<Vec<u8>>,
}

impl WorldContents {
    /// Every zone in id order: the explicit zones, then each group's zones in turn (`ScenarioSettings.UpdateAllZonesList`). The ids a save
    /// refers to zones by (targets, the pellets' owners, the towers' attached zone, the spawn rows' zone) number this list.
    #[must_use]
    pub fn all_zones(&self) -> Vec<settings::ZoneSettings> {
        let mut all = self.zones.clone();
        for group in &self.zone_groups {
            all.extend(group.zones.iter().cloned());
        }
        all
    }

    /// Whether any of the bibites is a corpse.
    #[must_use]
    pub fn has_corpses(&self) -> bool {
        self.bibites.iter().any(|bibite| bibite.dead)
    }

    /// Replaces every corpse with the meat it was going to leave: one meat pellet and one spill of its stomach, at its place, under the rules
    /// of a burst (the minimum pellet size included) and without random numbers. The parent links to a corpse are dropped. The viewer's saves
    /// and loads go through here (deviation D34); the command line and the checkpoints keep the corpses.
    ///
    /// # Errors
    ///
    /// Returns an error for a corpse no world could be built with (an invalid saved size).
    pub fn corpses_to_meat(&mut self) -> Result<()> {
        if !self.has_corpses() {
            return Ok(());
        }
        let mut bodies = crate::body::BibiteStore::with_settings(self.settings.clone());
        let mut remains = PelletStore::new();
        *remains.materials_mut() = material_table_from_settings(&self.settings);
        // The place of each bibite in the list without the corpses.
        let mut slots: Vec<Option<u32>> = Vec::with_capacity(self.bibites.len());
        let mut living = Vec::new();
        for mut save in std::mem::take(&mut self.bibites) {
            if !save.dead {
                slots.push(Some(living.len() as u32));
                living.push(save);
                continue;
            }
            slots.push(None);
            save.genome.cap();
            let id = bodies.spawn_loaded(save)?;
            if let Some((corpse, motion)) = bodies.get_with_motion(id) {
                crate::body::leave_remains(corpse, motion, &mut remains, &self.settings);
            }
            bodies.remove(id);
        }
        self.bibites = living;
        self.pellets.extend(
            remains
                .ids()
                .filter_map(|id| pellet_record(&remains, id, None)),
        );

        // `SaveSystem.LoadWorld`: the second parent is only looked up when the first was found.
        let moved = |links: &[Option<u32>; 2]| -> [Option<u32>; 2] {
            let find = |slot: Option<u32>| slot.and_then(|slot| *slots.get(slot as usize)?);
            let first = find(links[0]);
            [first, first.and_then(|_| find(links[1]))]
        };
        if self.bibite_parents.len() == slots.len() {
            self.bibite_parents = self
                .bibite_parents
                .iter()
                .zip(&slots)
                .filter(|(_, slot)| slot.is_some())
                .map(|(links, _)| moved(links))
                .collect();
        }
        for links in &mut self.egg_parents {
            *links = moved(links);
        }
        Ok(())
    }
}

/// The saved state of a pellet; `owner_zone` is the index of its zone in the saved list.
fn pellet_record(
    pellets: &PelletStore,
    id: PelletId,
    owner_zone: Option<u32>,
) -> Option<PelletRecord> {
    let view = pellets.get(id)?;
    let fresh_time_remaining = if pellets.is_decaying(id) {
        pellets.fresh_time_remaining(id)
    } else {
        None
    };
    let pose = pellets.pose(id).unwrap_or_default();
    Some(PelletRecord {
        material: view.material,
        amount: view.amount,
        pos: view.pos,
        velocity: pose.velocity,
        rotation: pose.rotation,
        angular_velocity: pose.angular_velocity,
        owner_zone,
        held: view.held,
        fresh_time_remaining,
        rot_amount: pellets.rot_amount(id).unwrap_or(0.0),
    })
}

/// Plain-data scenario content handed from `bibites-io` to [`World::new`].
///
/// This is the canonical boundary between the file layer and the simulation: it
/// contains **only core types** (no serde) and enough data to build every store
/// without body/io templates except bibite templates (spawn rows reference
/// template files; loading those templates and spawning is done by the caller
/// after construction, see [`World::new`]).
///
/// Settings-derived scenario payload for the viewer's scenario editor / save
/// path. Mirrors the mutable fields an editor can change; io combines it with a
/// loaded `ScenarioSettingsFile` to preserve unknown keys, groups and challenge
/// data.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldScenarioSettings {
    /// Effective simulation settings (scenario + independent + materials).
    pub settings: SimSettings,
    /// Zone configs in runtime order (file zone ids preserved).
    pub zones: Vec<settings::ZoneSettings>,
    /// Spawn rows in list order (runtime counters included).
    pub spawn_rows: Vec<SpawnRow>,
    /// Settings animators / changers.
    pub settings_changers: Vec<SettingsChanger>,
}

/// Serialization mapping (`scene.bb8scene` + `zoneData.bb8zoneData`):
/// `name`/`version` from the scene header, `zones`/`zone_groups` from the zone
/// lists, `bibite_spawns` from `bibiteSpawnList`, `initial_pellets` from the
/// initial pellet list, `rad_towers`/`phero_towers`/`color_killers` from the
/// `tools` arrays, `tags` from the scene tag list.
#[derive(Clone, Debug, Default)]
pub struct ScenarioData {
    /// Scenario display name (scene header; may be empty).
    pub name: String,
    /// Scenario version string as stored in the scene (may be empty).
    pub version: String,
    /// Explicit zones, in file order.
    pub zones: Vec<settings::ZoneSettings>,
    /// Zone groups; generated zones are appended after the explicit ones.
    pub zone_groups: Vec<settings::ZoneGroupSettings>,
    /// Bibite spawn rows (template path + counts/priority/tagging).
    pub bibite_spawns: Vec<SpawnRow>,
    /// Initial pellets created at construction (already in world coordinates).
    pub initial_pellets: Vec<PelletSpawn>,
    /// Radiation towers.
    pub rad_towers: Vec<RadTower>,
    /// Pheromone towers.
    pub phero_towers: Vec<PheroTower>,
    /// Colour killers.
    pub color_killers: Vec<ColorKiller>,
    /// Settings animators (`settingsChangers`, spec 04 §7.1).
    pub settings_changers: Vec<SettingsChanger>,
    /// Challenge definition, when the scenario is a challenge.
    pub challenge: Option<ChallengeParameters>,
    /// Scenario tags (free-form strings).
    pub tags: Vec<String>,
}

impl ScenarioData {
    /// An empty scenario that produces just the default settings' world (no
    /// zones, pellets or tools).
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Scenario with the game-default zone group (10 relative-radius zones).
    #[must_use]
    pub fn with_default_zone_group() -> Self {
        Self {
            zone_groups: vec![settings::ZoneGroupSettings::game_defaults()],
            ..Self::default()
        }
    }

    /// Validates every piece of scenario data before it reaches the stores.
    ///
    /// Checks all zone/group/spawn numeric fields, pellet amounts/materials/
    /// positions, and tool parameters. `World::new` calls this first.
    pub fn validate(&self) -> Result<()> {
        for zone in &self.zones {
            zone.validate()?;
        }
        for group in &self.zone_groups {
            group.validate()?;
        }
        for changer in &self.settings_changers {
            changer.validate()?;
        }
        for spawn in &self.bibite_spawns {
            spawn.validate()?;
        }
        for pellet in &self.initial_pellets {
            if !pellet.material.is_world_pellet() {
                return Err(Error::invalid_data(format!(
                    "initial pellet has non-world material {:?}",
                    pellet.material
                )));
            }
            if !pellet.amount.is_finite() || pellet.amount <= 0.0 {
                return Err(Error::invalid_data(format!(
                    "initial pellet has invalid amount {}",
                    pellet.amount
                )));
            }
            if !pellet.pos.x.is_finite() || !pellet.pos.y.is_finite() {
                return Err(Error::invalid_data("initial pellet position is not finite"));
            }
        }
        for tower in &self.rad_towers {
            if !tower.base.pos.x.is_finite() || !tower.base.pos.y.is_finite() {
                return Err(Error::invalid_data("rad tower position is not finite"));
            }
            if !tower.radius.is_finite() || tower.radius < 0.0 {
                return Err(Error::invalid_data("rad tower radius is invalid"));
            }
            if !tower.count_rate.is_finite()
                || !tower.intensity_rate.is_finite()
                || tower.count_rate < 0.0
                || tower.intensity_rate < 0.0
            {
                return Err(Error::invalid_data("rad tower dose rates are invalid"));
            }
            if !tower.taper.is_finite() || tower.taper < 0.0 {
                return Err(Error::invalid_data("rad tower taper is invalid"));
            }
        }
        for tower in &self.phero_towers {
            if !tower.base.pos.x.is_finite() || !tower.base.pos.y.is_finite() {
                return Err(Error::invalid_data("phero tower position is not finite"));
            }
            for strength in [tower.red, tower.green, tower.blue] {
                if !strength.is_finite() || strength < 0.0 {
                    return Err(Error::invalid_data(
                        "phero tower strength is not a finite non-negative number",
                    ));
                }
            }
            if !tower.heading.is_finite() {
                return Err(Error::invalid_data("phero tower heading is not finite"));
            }
        }
        for killer in &self.color_killers {
            if !killer.base.pos.x.is_finite() || !killer.base.pos.y.is_finite() {
                return Err(Error::invalid_data("colour killer position is not finite"));
            }
            if !killer.hue.is_finite() || !(0.0..=1.0).contains(&killer.hue) {
                return Err(Error::invalid_data("colour killer hue is outside 0..=1"));
            }
            if !killer.tolerance.is_finite() || !(0.0..=1.0).contains(&killer.tolerance) {
                return Err(Error::invalid_data(
                    "colour killer tolerance is outside 0..=1",
                ));
            }
            if !killer.radius.is_finite() || killer.radius < 0.0 {
                return Err(Error::invalid_data("colour killer radius is invalid"));
            }
            if !killer.period.is_finite() || killer.period <= 0.0 {
                return Err(Error::invalid_data("colour killer period is invalid"));
            }
        }
        Ok(())
    }
}

/// Converts a settings-façade material into the runtime pellet material.
pub(super) fn material_properties_from_settings(
    material: &settings::MaterialSetting,
) -> MaterialProperties {
    MaterialProperties {
        cohesiveness: material.cohesiveness,
        reactivity: material.reactivity,
        energy_density: material.energy_density,
        mass_density: material.mass_density,
        min_efficiency: material.min_efficiency,
        max_efficiency: material.max_efficiency,
        decay: material.decay,
        fresh_time: material.fresh_time,
        decay_rate: material.decay_rate,
    }
}

/// The material table of the pellets of a world with these settings.
pub(super) fn material_table_from_settings(settings: &SimSettings) -> MaterialTable {
    let mut materials = MaterialTable::default();
    for kind in settings::MaterialKind::ALL {
        *materials.get_mut(material_kind_from_settings(kind)) =
            material_properties_from_settings(settings.materials.get(kind));
    }
    materials
}

/// Converts settings material kinds into runtime pellet material kinds.
pub(super) fn material_kind_from_settings(
    kind: settings::MaterialKind,
) -> crate::pellet::MaterialKind {
    crate::zone::material_from_settings(kind)
}

/// The tag a template spawn gets (`BibiteGenes.StartGenesFromTemplate`, cs:272-278): the species name, `Bibite` and a random number below
/// `int.MaxValue` (`Random.Range(0, int.MaxValue)`), the custom text, or none.
pub(super) fn template_tag(
    tagging: settings::Tagging,
    custom: &str,
    species_name: Option<String>,
    rng: &mut Rng,
) -> Option<String> {
    match tagging {
        settings::Tagging::NoTagging => None,
        settings::Tagging::SpeciesTagging => species_name,
        settings::Tagging::RandomTagging => {
            Some(format!("Bibite{}", rng.next_u64() % i32::MAX as u64))
        }
        settings::Tagging::CustomTagging => Some(custom.to_owned()),
    }
}

/// Bounding radius registered for eggs in the spatial hash (eggs are small; the
/// exact collider lives in the physics bridge, the hash only serves queries).
pub(super) const EGG_HASH_RADIUS: f32 = 0.5;

#[inline]
pub(super) fn id_key(id: BibiteId) -> (u32, u32) {
    (id.handle().slot(), id.handle().generation())
}

#[inline]
pub(super) fn pellet_key(id: PelletId) -> (u32, u32) {
    (id.handle().slot(), id.handle().generation())
}

/// Sorted per-bibite Red Death accumulator (`TryAdd` + reset-on-entry).
pub(super) fn acc_entry(vec: &mut Vec<(BibiteId, f32)>, id: BibiteId, init: f32) -> &mut f32 {
    match vec.binary_search_by_key(&id_key(id), |(other, _)| id_key(*other)) {
        Ok(index) => &mut vec[index].1,
        Err(index) => {
            vec.insert(index, (id, init));
            &mut vec[index].1
        }
    }
}

pub(super) fn remove_acc(vec: &mut Vec<(BibiteId, f32)>, id: BibiteId) {
    if let Ok(index) = vec.binary_search_by_key(&id_key(id), |(other, _)| id_key(*other)) {
        vec.remove(index);
    }
}

pub(super) fn pellet_acc_entry(
    vec: &mut Vec<(PelletId, f32)>,
    id: PelletId,
    init: f32,
) -> &mut f32 {
    match vec.binary_search_by_key(&pellet_key(id), |(other, _)| pellet_key(*other)) {
        Ok(index) => &mut vec[index].1,
        Err(index) => {
            vec.insert(index, (id, init));
            &mut vec[index].1
        }
    }
}

pub(super) fn remove_pellet_acc(vec: &mut Vec<(PelletId, f32)>, id: PelletId) {
    if let Ok(index) = vec.binary_search_by_key(&pellet_key(id), |(other, _)| pellet_key(*other)) {
        vec.remove(index);
    }
}

pub(super) fn acc_entry_f32(vec: &mut Vec<(BibiteId, f32)>, id: BibiteId) -> &mut f32 {
    acc_entry(vec, id, 0.0)
}

/// Converts a runtime [`ZoneId`] to the save-file zone id shape
/// (`generation 0`, slot = zone list index) for [`WorldContents`] tools.
pub(super) fn raw_zone_id(zones: &ZoneStore, runtime: Option<ZoneId>) -> Option<ZoneId> {
    runtime
        .and_then(|zone| zones.index_of(zone))
        .and_then(|index| u32::try_from(index).ok())
        .map(|index| ZoneId::from_handle(Handle::new(index, 0)))
}

/// Remaps save-shape (`generation 0`) attached-zone ids in `tools` to runtime
/// zone ids. Real runtime ids (generation != 0) are left untouched.
pub(super) fn remap_tool_attachments(tools: &mut ToolStore, zones: &ZoneStore) {
    for index in 0..tools.len() {
        let Some(tool_id) = ToolStore::tool_id_at(index) else {
            continue;
        };
        let Some(tool) = tools.get_mut(tool_id) else {
            continue;
        };
        let base = tool.base_mut();
        if let Some(zone) = base.attached_zone {
            if zone.handle().generation() == 0 {
                base.attached_zone = zones.zones.get(zone.handle().slot() as usize).map(|z| z.id);
            }
        }
    }
}

/// Parses a `Zone(<id>).<field>` animator key.
pub(super) fn parse_zone_setting_key(key: &str) -> Option<(u32, &str)> {
    let rest = key.strip_prefix("Zone(")?;
    let (id, field) = rest.split_once(").")?;
    id.parse::<u32>().ok().map(|id| (id, field))
}

/// Applies one animated zone setting (C# field names) to the runtime config.
pub(super) fn apply_zone_setting(
    config: &mut crate::zone::ZoneConfig,
    field: &str,
    value: f32,
) -> bool {
    match field {
        "fertility" => config.fertility = value,
        "biomassDensity" => config.biomass_density = value,
        "pelletSize" => config.pellet_size = value,
        "speed" => config.speed = value,
        "posX" => config.pos_x = value,
        "posY" => config.pos_y = value,
        "radiusRelative" => config.radius_relative = value,
        "radiusAbsolute" => config.radius_absolute = value,
        "widthRelative" => config.width_relative = value,
        "widthAbsolute" => config.width_absolute = value,
        "heightRelative" => config.height_relative = value,
        "heightAbsolute" => config.height_absolute = value,
        "insideRadius" => config.inside_radius = value,
        _ => return false,
    }
    true
}

/// `SettingsChanger` evaluation (spec 04 §7.1): start gate, non-repeat end,
/// then the spline factor. Returns `None` while inactive/ended.
pub(super) fn animator_factor(
    changer: &SettingsChanger,
    time: f32,
    started: &mut bool,
    ended: &mut bool,
) -> Option<f32> {
    let t = time - changer.start;
    if !*started {
        if t < 0.0 {
            return None;
        }
        *started = true;
    } else if !changer.repeat {
        let last = changer.points.last()?.x;
        if t > last {
            *ended = true;
            return None;
        }
    }
    if t < 0.0 {
        *started = false;
        return None;
    }
    let factor = spline_factor(&changer.points, t, changer.repeat);
    if factor.is_nan() { None } else { Some(factor) }
}

/// `SplineHelper.FindValueAtX` (what the animator editor's graph draws): the curve's value at `x`; before the first point it is that point's
/// value, after the last one the last point's value (a repeating curve starts over).
#[must_use]
pub fn find_value_at_x(points: &[SplinePoint], x: f32, repeat: bool) -> f32 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return 1.0;
    };
    if x < first.x {
        return first.y;
    }
    let mut x = x;
    if x >= last.x {
        if !repeat || last.x <= first.x {
            return last.y;
        }
        x = (x - first.x) % (last.x - first.x) + first.x;
    }
    let mut index = 0usize;
    while index + 1 < points.len() - 1 && x > points[index + 1].x {
        index += 1;
    }
    let span = points[index + 1].x - points[index].x;
    if span <= 0.0 {
        return points[index].y;
    }
    interpolate_segment(
        &points[index],
        &points[index + 1],
        (x - points[index].x) / span,
    )
}

/// `SettingsChanger.FactorAtTime` + `SplineHelper.Interpolate` y component.
pub(super) fn spline_factor(points: &[SplinePoint], time: f32, repeat: bool) -> f32 {
    if points.is_empty() {
        return 1.0;
    }
    if points.len() < 2 {
        return points[0].y;
    }
    let first = points[0].x;
    let last = points[points.len() - 1].x;
    let mut t = time;
    if repeat && t > last {
        let span = last - first;
        t = if span > 0.0 {
            first + (t - first) % span
        } else {
            first
        };
    }
    let mut index = 0usize;
    while index + 1 < points.len() && t >= points[index + 1].x {
        index += 1;
    }
    if index + 1 >= points.len() {
        // The game would index out of range exactly at/after the last point;
        // clamp to the last segment instead (documented divergence).
        index = points.len() - 2;
    }
    let span = points[index + 1].x - points[index].x;
    if span <= 0.0 {
        return points[index].y;
    }
    let frac = (t - points[index].x) / span;
    interpolate_segment(&points[index], &points[index + 1], frac)
}

pub(super) fn segment_curve(p1: &SplinePoint, p2: &SplinePoint) -> InterpolationType {
    let flag = !settings::approximately(p1.ease_factor, 1.0)
        && matches!(
            p1.interpolation,
            InterpolationType::EaseOut | InterpolationType::EaseInOut
        );
    let flag2 = !settings::approximately(p2.ease_factor, 1.0)
        && matches!(
            p2.interpolation,
            InterpolationType::EaseIn | InterpolationType::EaseInOut
        );
    match (flag, flag2) {
        (true, true) => InterpolationType::EaseInOut,
        (true, false) => InterpolationType::EaseIn,
        (false, true) => InterpolationType::EaseOut,
        (false, false) => InterpolationType::Linear,
    }
}

/// `SplineHelper.Interpolate(SplinePoint, SplinePoint, t)` y component.
pub(super) fn interpolate_segment(p1: &SplinePoint, p2: &SplinePoint, t: f32) -> f32 {
    let curve = segment_curve(p1, p2);
    let eased = if curve == InterpolationType::EaseInOut
        && !settings::approximately(t, 0.0)
        && !settings::approximately(t, 1.0)
    {
        let num2 =
            (p1.ease_factor - 1.0).abs() * p2.ease_factor * (1.0 - t).powf(p2.ease_factor - 1.0);
        let num3 = (p2.ease_factor - 1.0).abs() * p1.ease_factor * t.powf(p1.ease_factor - 1.0);
        let denominator = num2 + num3;
        if denominator.abs() <= 1e-12 {
            t
        } else {
            t.powf(p1.ease_factor) * num2 / denominator
                + (1.0 - (1.0 - t).powf(p2.ease_factor)) * num3 / denominator
        }
    } else {
        match curve {
            InterpolationType::Linear => t,
            InterpolationType::EaseIn => t.powf(p1.ease_factor),
            InterpolationType::EaseOut => 1.0 - (1.0 - t).powf(p2.ease_factor),
            _ => t,
        }
    };
    p1.y * (1.0 - eased) + p2.y * eased
}

/// One per-bibite sensing result: id, optional senses/steering result and an
/// optional refreshed FOV seen-cache from a lookup tick.
pub(crate) type SensingOutcome = (
    BibiteId,
    Option<(SenseOutputs, Option<SteeringInputs>)>,
    Option<FovSeenCache>,
);

/// True when the body tick will perform a brain update that consumes world
/// senses for this bibite (sense refresh, FOV lookup, or pheromone sensing due).
#[inline]
#[cfg(test)]
pub(super) fn bibite_senses_due(
    record: &crate::body::BibiteRecord,
    throttle: &crate::body::SenseThrottle,
    settings: &SimSettings,
) -> bool {
    if record.body.dead || !record.is_ready {
        return false;
    }
    senses_due_from(throttle, record.brain.needs_pheromone_sensing(), settings)
}

/// The cadence part of [`bibite_senses_due`] for a bibite that is alive and ready: its throttle counters and whether its brain
/// asks for pheromone sensing.
pub(super) fn senses_due_from(
    throttle: &crate::body::SenseThrottle,
    needs_pheromones: bool,
    settings: &SimSettings,
) -> bool {
    let brain_tick = throttle.brain_counter + 1 >= settings.brain_tps.max(1);
    let cadence = FovCadence::from_counters(
        brain_tick,
        throttle.lookup_counter,
        throttle.sense_counter,
        settings.vision_lookup_updates,
        settings.vision_sense_updates,
    );
    // The pheromone sense is computed in every tick of a bibite that uses it (the game's `PherosenseAround` runs at the end of every fixed update); the vision only on brain ticks.
    (brain_tick && (cadence.lookup_due || cadence.sense_due)) || needs_pheromones
}

impl World {
    /// Load path for one saved egg: spawns it and registers its hash entry.
    pub fn spawn_loaded_egg(&mut self, save: crate::body::EggSave) -> EggId {
        let id = self.eggs.spawn_loaded(save);
        self.register_egg(id);
        id
    }

    /// Registers an egg in the spatial hash from its current store record.
    pub fn register_egg(&mut self, id: EggId) -> bool {
        let Some(egg) = self.eggs.get(id) else {
            return false;
        };
        self.hash
            .insert(id.handle(), SpatialClass::Egg, egg.pos, EGG_HASH_RADIUS);
        true
    }

    /// Registers a pellet in the spatial hash from its current store record.
    pub fn register_pellet(&mut self, id: PelletId) -> bool {
        let Some(view) = self.pellets.get(id) else {
            return false;
        };
        self.hash
            .insert(id.handle(), SpatialClass::Pellet, view.pos, view.radius);
        true
    }

    /// Registers a pheromone spot in the spatial hash from its current record.
    pub fn register_pheromone(&mut self, id: crate::ids::PheromoneId) -> bool {
        let Some(view) = self.pheromones.get(id) else {
            return false;
        };
        let radius = pheromone_spot_radius(self.pheromones.owner_tool(id).flatten().is_some());
        self.hash
            .insert(id.handle(), SpatialClass::Pheromone, view.pos, radius);
        true
    }

    /// Rebuilds every spatial-hash class from the stores (after a bulk load).
    pub fn rebuild_hashes(&mut self) {
        self.sync_bibite_hash();
        self.sync_pellet_hash_full();
        self.sync_egg_hash();
        self.sync_pheromone_hash();
    }

    /// Reads every serialized world section into plain core types (io I4 save
    /// path). No serde is involved; `bibites-io` maps these to the file JSON.
    #[must_use]
    pub fn to_contents(&self) -> WorldContents {
        // `ScenarioSettings.zones` (the explicit zones) and each group's own: a group keeps the zones it generated.
        let zones: Vec<settings::ZoneSettings> = self
            .zones
            .zones
            .iter()
            .filter(|zone| zone.group.is_none())
            .map(|zone| zone.config.0.clone())
            .collect();
        let zone_groups: Vec<settings::ZoneGroupSettings> = self
            .zone_groups
            .iter()
            .enumerate()
            .map(|(index, group)| {
                let mut group = group.clone();
                group.zones = self
                    .zones
                    .zones
                    .iter()
                    .filter(|zone| zone.group == Some(index as u32))
                    .map(|zone| zone.config.0.clone())
                    .collect();
                group
            })
            .collect();
        let mut rad_towers = Vec::new();
        let mut phero_towers = Vec::new();
        let mut color_killers = Vec::new();
        for tool in self.tools.tools() {
            match tool {
                crate::tools::Tool::Rad(tower) => {
                    let mut tower = *tower;
                    tower.base.attached_zone = raw_zone_id(&self.zones, tower.base.attached_zone);
                    tower.base.loaded = false; // a view state, not part of the save
                    rad_towers.push(tower);
                }
                crate::tools::Tool::Phero(tower) => {
                    let mut tower = *tower;
                    tower.spot = None; // runtime spot ids are not serialized
                    tower.base.attached_zone = raw_zone_id(&self.zones, tower.base.attached_zone);
                    tower.base.loaded = false;
                    phero_towers.push(tower);
                }
                crate::tools::Tool::Killer(killer) => {
                    let mut killer = *killer;
                    killer.base.attached_zone = raw_zone_id(&self.zones, killer.base.attached_zone);
                    killer.base.loaded = false;
                    color_killers.push(killer);
                }
            }
        }
        let mut pellets = Vec::new();
        for id in self.pellets.ids() {
            let Some(view) = self.pellets.get(id) else {
                continue;
            };
            let owner_zone = view
                .zone
                .and_then(|zone| self.zones.index_of(zone))
                .map(|index| index as u32);
            pellets.extend(pellet_record(&self.pellets, id, owner_zone));
        }
        let mut pheromones = Vec::new();
        for id in self.pheromones.ids() {
            if let Some(view) = self.pheromones.get(id) {
                pheromones.push(PheromoneRecord {
                    pos: view.pos,
                    heading: view.heading,
                    strength: view.strength,
                    dissipate: view.dissipate,
                    owner_tool: view.owner_tool,
                });
            }
        }
        let (bibite_ids, bibites): (Vec<BibiteId>, Vec<BibiteSave>) = self
            .bibites
            .ids()
            .filter_map(|id| self.bibites.to_save(id).map(|save| (id, save)))
            .unzip();
        let (egg_ids, eggs): (Vec<EggId>, Vec<EggSave>) = self
            .eggs
            .ids()
            .filter_map(|id| self.eggs.to_save(id).map(|save| (id, save)))
            .unzip();
        // The parent links as positions in the saved list (a parent that is gone leaves no link).
        let slot_of: std::collections::HashMap<BibiteId, u32> = bibite_ids
            .iter()
            .enumerate()
            .map(|(slot, id)| (*id, slot as u32))
            .collect();
        let links = |meta: &crate::genome::GenomeMeta| -> [Option<u32>; 2] {
            let first = meta.parent1.and_then(|id| slot_of.get(&id).copied());
            let second = first.and_then(|_| meta.parent2.and_then(|id| slot_of.get(&id).copied()));
            [first, second]
        };
        let bibite_parents: Vec<[Option<u32>; 2]> = bibite_ids
            .iter()
            .map(|id| {
                self.bibites
                    .get(*id)
                    .map_or([None, None], |record| links(&record.meta))
            })
            .collect();
        let egg_parents: Vec<[Option<u32>; 2]> = egg_ids
            .iter()
            .map(|id| {
                self.eggs
                    .get(*id)
                    .map_or([None, None], |record| links(&record.meta))
            })
            .collect();
        WorldContents {
            settings: self.settings.clone(),
            seed: self.seed,
            scene: self.scene(),
            zones,
            zone_groups,
            settings_changers: self.settings_changers.clone(),
            challenge: self.challenge.clone(),
            rad_towers,
            phero_towers,
            color_killers,
            pellets,
            pheromones,
            bibites,
            eggs,
            bibite_parents,
            egg_parents,
            species: Some(self.species.to_records()),
            data_bin: self.data_bin_for_save(),
            img_png: None,
        }
    }

    /// Builds a complete world from [`WorldContents`] (io I4 load path).
    ///
    /// Call order: validate every section → [`World::new`]-equivalent stores
    /// (zones/tools/settings, **no seeding**) → scene metadata → pellets (spawn +
    /// decay state) → pheromone spots → bibites → eggs → species registry →
    /// zone recount → spatial-hash rebuild.
    ///
    /// # Errors
    ///
    /// Returns [`Error::invalid_data`] for invalid settings/zones/spawn rows,
    /// pellets with non-world materials/bad amounts/out-of-range owner index,
    /// non-finite pheromone data, or body-save errors.
    pub fn from_contents(contents: WorldContents) -> Result<Self> {
        let WorldContents {
            settings,
            seed,
            scene,
            zones,
            zone_groups,
            settings_changers,
            challenge,
            rad_towers,
            phero_towers,
            color_killers,
            pellets,
            pheromones,
            bibites,
            eggs,
            bibite_parents,
            egg_parents,
            species,
            data_bin,
            img_png: _,
        } = contents;
        settings.validate()?;
        for zone in &zones {
            zone.validate()?;
        }
        for group in &zone_groups {
            group.validate()?;
        }
        for changer in &settings_changers {
            changer.validate()?;
        }
        // A group saved without its zones has them generated, after the others: a pellet can belong to those as well.
        let zone_total = zones.len()
            + zone_groups
                .iter()
                .map(|group| {
                    if group.zones.is_empty() {
                        group.count(settings.independents.simulation_size) as usize
                    } else {
                        group.zones.len()
                    }
                })
                .sum::<usize>();
        for pellet in &pellets {
            if !pellet.material.is_world_pellet() {
                return Err(Error::invalid_data("saved pellet has non-world material"));
            }
            if !pellet.amount.is_finite() || pellet.amount <= 0.0 {
                return Err(Error::invalid_data("saved pellet has invalid amount"));
            }
            if !pellet.pos.x.is_finite() || !pellet.pos.y.is_finite() {
                return Err(Error::invalid_data("saved pellet position is not finite"));
            }
            if pellet
                .owner_zone
                .is_some_and(|index| index as usize >= zone_total)
            {
                return Err(Error::invalid_data(
                    "saved pellet owner zone index is out of range",
                ));
            }
        }
        for spot in &pheromones {
            if !spot.pos.x.is_finite() || !spot.pos.y.is_finite() {
                return Err(Error::invalid_data(
                    "saved pheromone position is not finite",
                ));
            }
            if spot.strength.iter().any(|value| !value.is_finite()) {
                return Err(Error::invalid_data(
                    "saved pheromone strength is not finite",
                ));
            }
        }
        let scenario = ScenarioData {
            name: scene.name.clone(),
            version: scene.version.clone(),
            zones,
            zone_groups,
            bibite_spawns: scene.bibite_spawns.clone(),
            initial_pellets: Vec::new(),
            rad_towers,
            phero_towers,
            color_killers,
            settings_changers,
            challenge,
            tags: scene.tags.clone(),
        };
        let mut world = Self::new(settings, scenario, seed)?;
        {
            let (tools, zones) = (&mut world.tools, &world.zones);
            remap_tool_attachments(tools, zones);
        }
        world.restore_scene(scene);
        world.data_bin = data_bin;
        for pellet in pellets {
            let owner_zone = pellet
                .owner_zone
                .map(|index| world.zones.zones[index as usize].id);
            let spawn = PelletSpawn {
                material: pellet.material,
                amount: pellet.amount,
                pos: pellet.pos,
                velocity: pellet.velocity,
                rotation: pellet.rotation,
                angular_velocity: pellet.angular_velocity,
                owner_zone,
                held: pellet.held,
            };
            let id = world
                .spawn_pellet(spawn)
                .ok_or_else(|| Error::invalid_data("saved pellet could not be spawned"))?;
            if let Some(fresh) = pellet.fresh_time_remaining {
                world.pellets.set_decay_state(id, fresh, pellet.rot_amount);
            }
        }
        world.zones.recount_all(&world.pellets);
        for spot in pheromones {
            let emission = PheroEmission {
                pos: spot.pos,
                heading: spot.heading,
                strength: spot.strength,
                dissipate: spot.dissipate,
                owner_tool: spot.owner_tool,
            };
            if let Some(id) = world.pheromones.emit(emission) {
                world.register_pheromone(id);
            }
        }
        let mut bibite_ids: Vec<BibiteId> = Vec::with_capacity(bibites.len());
        for mut save in bibites {
            // `BibiteGenes.LoadState` ends with `CapGenes()`.
            save.genome.cap();
            bibite_ids.push(world.spawn_loaded_bibite(save)?);
        }
        let mut egg_ids: Vec<EggId> = Vec::with_capacity(eggs.len());
        for mut save in eggs {
            save.genome.cap();
            egg_ids.push(world.spawn_loaded_egg(save));
        }
        // The parent links: positions in the saved list become the ids the bibites were given.
        let resolve = |slots: &[Option<u32>; 2]| -> (Option<BibiteId>, Option<BibiteId>) {
            let first = slots[0].and_then(|slot| bibite_ids.get(slot as usize).copied());
            let second = first
                .and_then(|_| slots[1].and_then(|slot| bibite_ids.get(slot as usize).copied()));
            (first, second)
        };
        for (id, slots) in bibite_ids.iter().zip(&bibite_parents) {
            let (first, second) = resolve(slots);
            if let Some(record) = world.bibites.get_mut(*id) {
                record.meta.parent1 = first;
                record.meta.parent2 = second;
            }
        }
        for (id, slots) in egg_ids.iter().zip(&egg_parents) {
            let (first, second) = resolve(slots);
            if let Some(record) = world.eggs.get_mut(*id) {
                record.meta.parent1 = first;
                record.meta.parent2 = second;
            }
        }
        if let Some(record) = species {
            world.species = SpeciesRegistry::from_records(record, SPECIES_LOG_PERIOD_SECONDS)?;
            world.load_species_logs();
            // `EggHatching.ResumeHatch` -> `CheckSpeciesOfEgg`: a loaded egg takes the first active species within the span (else the nearest).
            for id in &egg_ids {
                let Some(egg) = world.eggs.get(*id) else {
                    continue;
                };
                let (genome, brain) = (egg.genome.clone(), egg.brain.clone());
                if let Some(species) =
                    world
                        .species
                        .check_species_of_egg(&genome, &brain, &world.settings)
                    && let Some(egg) = world.eggs.get_mut(*id)
                {
                    egg.meta.species = Some(species);
                }
            }
        }
        world.load_zone_logs();
        world.load_logger_blocks();
        // A loaded save starts with live pellet stock; seed the conservation
        // ledger with it so the identity `initial + produced = current + ...`
        // holds for Ring/save-loaded worlds (fresh scenarios get this from
        // `seed_scenario_world`).
        let counts = world.pellets.counts();
        world.accounting.seeded_plant_energy += counts.plant_biomass;
        world.accounting.seeded_meat_energy += counts.meat_biomass;
        world.rebuild_hashes();
        Ok(world)
    }

    // -----------------------------------------------------------------------
    // Bibite spawner / templates (spec §8.3)
    // -----------------------------------------------------------------------

    /// Registers decoded templates for the spawner (io path; `TemplateSource`
    /// is the core-neutral contract).
    pub fn set_templates(&mut self, templates: Vec<TemplateSource>) {
        self.templates = templates;
    }

    pub(super) fn template_for_path(&self, path: &str) -> Option<&TemplateSource> {
        self.templates
            .iter()
            .find(|template| Self::template_name_matches(path, &template.name))
    }

    /// Whether a template named `name` (a file name, with or without its extension) is what a spawn row with `path` resolves to: the first template for which
    /// this holds is the row's. The row's path is a bundled file name or an absolute path of the game's own machine, so it may carry either separator; an empty
    /// path names nothing. A caller that loads templates from a folder can leave out the ones that no row's path matches: they can never be found.
    #[must_use]
    pub fn template_name_matches(path: &str, name: &str) -> bool {
        if path.is_empty() {
            return false;
        }
        let stem = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .trim_end_matches(".bb8template")
            .trim_end_matches(".bb8");
        name == path
            || name == stem
            || name
                .trim_end_matches(".bb8template")
                .trim_end_matches(".bb8")
                == stem
    }
}
