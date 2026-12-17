use super::*;

impl App {
    pub(super) fn next_ui_random(&mut self) -> u64 {
        let mut x = self.ui_rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.ui_rng = x;
        x
    }

    /// `UserControl.SelectRandomBibite`.
    pub(super) fn select_random_bibite(&mut self) {
        let ids = self.world.live_bibite_ids();
        if ids.is_empty() {
            return;
        }
        let pick = ids[(self.next_ui_random() % ids.len() as u64) as usize];
        self.select_bibite_target(pick);
    }

    /// `UserControl.SelectRandomBibiteOfSpecies`: a random living member of the species, an egg of it when
    /// it has none.
    pub(super) fn select_random_of_species(&mut self, species: SpeciesId) {
        let members: Vec<BibiteId> = self
            .world
            .bibites
            .iter()
            .filter(|(_, record)| !record.body.dead && record.meta.species == Some(species))
            .map(|(id, _)| id)
            .collect();
        if !members.is_empty() {
            let pick = members[(self.next_ui_random() % members.len() as u64) as usize];
            self.select_bibite_target(pick);
            return;
        }
        let eggs: Vec<bibites_core::ids::EggId> = self
            .world
            .eggs
            .ids()
            .filter(|id| {
                self.world
                    .eggs
                    .get(*id)
                    .is_some_and(|egg| egg.meta.species == Some(species))
            })
            .collect();
        if !eggs.is_empty() {
            let pick = eggs[(self.next_ui_random() % eggs.len() as u64) as usize];
            self.select_egg(pick);
        }
    }

    /// `UserControl.SelectRandomBibiteOfTag`: a random living bibite or egg carrying the tag (`"Untagged"`
    /// meaning none).
    pub(super) fn select_random_of_tag(&mut self, tag: &str) {
        let wanted = if tag == crate::information_panel::UNTAGGED {
            ""
        } else {
            tag
        };
        let bibites: Vec<BibiteId> = self
            .world
            .bibites
            .iter()
            .filter(|(_, record)| {
                !record.body.dead && record.meta.species_tag.as_deref().unwrap_or("") == wanted
            })
            .map(|(id, _)| id)
            .collect();
        let eggs: Vec<bibites_core::ids::EggId> = self
            .world
            .eggs
            .ids()
            .filter(|id| {
                self.world
                    .eggs
                    .get(*id)
                    .is_some_and(|egg| egg.meta.species_tag.as_deref().unwrap_or("") == wanted)
            })
            .collect();
        let total = bibites.len() + eggs.len();
        if total == 0 {
            return;
        }
        let pick = (self.next_ui_random() % total as u64) as usize;
        if let Some(id) = bibites.get(pick) {
            self.select_bibite_target(*id);
        } else {
            self.select_egg(eggs[pick - bibites.len()]);
        }
    }

    /// `UserControl.SelectHighGenBibite` (needs a living bibite).
    pub(super) fn select_highest_generation(&mut self) {
        if !self.world.live_bibite_ids().is_empty() {
            self.select_by_key(|record| record.meta.generation as f32);
        }
    }

    /// `UserControl.SelectOldestBibite`.
    pub(super) fn select_oldest(&mut self) {
        self.select_by_key(|record| record.clock.time_alive);
    }

    /// Selects the live bibite with the largest `key` (`SelectHighGenBibite`,
    /// `SelectOldestBibite`).
    pub(super) fn select_by_key(&mut self, key: impl Fn(&bibites_core::body::BibiteRecord) -> f32) {
        let mut best: Option<(f32, BibiteId)> = None;
        for (id, record) in self.world.bibites.iter() {
            if record.body.dead {
                continue;
            }
            let value = key(record);
            if best.is_none_or(|(top, _)| value > top) {
                best = Some((value, id));
            }
        }
        if let Some((_, id)) = best {
            self.select_bibite_target(id);
        }
    }

    /// `UserControl.SelectRandomEgg`.
    pub(super) fn select_random_egg(&mut self) {
        let ids: Vec<_> = self
            .world
            .eggs
            .ids()
            .filter(|id| {
                self.world
                    .eggs
                    .get(*id)
                    .is_some_and(|egg| !egg.hatch.aborting)
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        let pick = ids[(self.next_ui_random() % ids.len() as u64) as usize];
        self.select_egg(pick);
    }

    /// `UserControl.Update` (K): `SelectTarget(autoPanner)`: the camera follows the auto-panner (and
    /// Escape deselects it). Selecting it again does nothing.
    pub(super) fn select_autopanner(&mut self) {
        if self.selected_autopan {
            return;
        }
        self.clear_target();
        self.selected_autopan = true;
        self.follow_selected = true;
        self.last_action = "auto-panner selected".to_owned();
    }

    /// A number of the auto-panner's own random stream in `[0, 1)` (`UnityEngine.Random.value`).
    pub(super) fn autopan_roll(&mut self) -> f32 {
        let mut x = self.autopan_rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.autopan_rng = x;
        ((x >> 40) as f32) / ((1_u64 << 24) as f32)
    }

    /// `ZoneManager.GetRandomPositionInZone`: a random zone's spawn location (the origin without
    /// zones). The location is drawn on a copy of the zone with a stream of its own, so the
    /// simulation's random numbers are not touched.
    pub(super) fn random_zone_position(&mut self) -> Vec2 {
        let count = self.world.zones.zones().len();
        if count == 0 {
            return Vec2::ZERO;
        }
        let index = ((self.autopan_roll() * count as f32) as usize).min(count - 1);
        let seed = (u64::from((self.autopan_roll() * 16_777_216.0) as u32) << 32)
            | u64::from((self.autopan_roll() * 16_777_216.0) as u32);
        let zone = &self.world.zones.zones()[index];
        let mut probe = bibites_core::zone::ZoneData::new(
            zone.config.clone(),
            index,
            0,
            &self.world.bounds,
            &self.world.zones.globals,
            seed,
        );
        probe.pos = zone.pos;
        probe.spawn_location()
    }

    /// One physics step of the auto-panner (`AutoPanner.FixedUpdate` and its coroutine): it only
    /// moves while the simulation runs.
    pub(super) fn step_autopan(&mut self, dt: f32) {
        let needs = self.autopan.step(dt);
        if needs.destination {
            self.autopan.dest = self.random_zone_position();
        }
        if needs.wait {
            let span = crate::autopanner::MAX_WAIT - crate::autopanner::MIN_WAIT;
            self.autopan.wait = crate::autopanner::MIN_WAIT + span * self.autopan_roll();
        }
    }

    /// `UserControl.Update` (Z): `SelectTarget(ZoneManager.instance.zones.RandomElement())`.
    pub(super) fn select_random_zone(&mut self) {
        let count = self.world.zones.zones.len();
        if count == 0 {
            return;
        }
        let pick = (self.next_ui_random() % count as u64) as usize;
        self.select_zone(pick);
    }

    /// `UserControl.SelectTarget(zone)` and `GUIManager.OnTargetChanged`: the zone becomes the
    /// target (the previous one goes; Escape deselects it) and, with `OpenZoneEditorOnSelect`, the
    /// panels close and the right-hand Dynamic panel opens on its Zones tab with this zone's item
    /// open (`ZonesEditorPanel.SelectItemOfZone`, which opens the item and leaves the others).
    /// Selecting the zone that already is the target does nothing.
    pub fn select_zone(&mut self, index: usize) {
        if self.selected_zone == Some(index) || index >= self.world.zones.zones.len() {
            return;
        }
        self.clear_target();
        self.selected_zone = Some(index);
        self.follow_selected = true;
        // The target's Escape entry goes under the panel's (`SelectTarget` pushes its action before
        // `onTargetChange` opens the panel).
        self.sync_escape_stack();
        if self.open_zone_editor_on_select {
            self.inspector_open = false;
            // (The Zones list holds the explicit zones: a zone a group generated has no item to open.)
            let item = (0, index as u16);
            if index < self.world.zones.explicit_count()
                && !self.dyn_panel.open_items.contains(&item)
            {
                self.dyn_panel.open_items.push(item);
            }
            if self.dyn_panel.tab != 1 {
                self.dyn_panel.tab = 1;
                self.dyn_panel.scroll = 0.0;
            }
            self.panels.open(crate::ui::PanelKind::WorldDynamics);
        }
        self.last_action = format!("zone {index} selected");
    }

    /// A different world replaced the old one: the Zones tab starts again (the game refills the
    /// panel with every item closed) and no zone is the target.
    pub(super) fn forget_zone_editor(&mut self) {
        self.selected_zone = None;
        self.selected_autopan = false;
        self.dyn_panel.open_items.clear();
        self.dyn_panel.zone_drag = None;
        self.dyn_panel.bibite_drag = None;
        self.dyn_panel.material_drag = None;
        self.zone_name_edit = None;
        self.animator.creator.open = false;
        self.animator.point = None;
        self.animator.drag = None;
        self.value_edit = None;
    }

    /// The live zones' settings, in list order (what the Zones tab lists and edits).
    pub(super) fn zone_settings_list(&self) -> Vec<bibites_core::settings::ZoneSettings> {
        self.world
            .zones
            .zones
            .iter()
            .map(|zone| zone.config.0.clone())
            .collect()
    }

    /// A control of zone `index` in the Zones tab changed a setting: `edit` changes a copy of the
    /// zone's settings (it also gets every zone's settings, for the target names) and the zone
    /// takes the result at once, as the game's `ZoneSettings` do through their change events.
    pub(super) fn edit_zone(
        &mut self,
        index: usize,
        edit: impl FnOnce(
            &mut bibites_core::settings::ZoneSettings,
            &[bibites_core::settings::ZoneSettings],
        ),
    ) {
        // The template of a zone group edits the group (its zones follow, `ApplyChangesToAllZones`).
        if let Ok(reference) = u16::try_from(index) {
            match crate::zone_editor::zone_ref(reference) {
                crate::zone_editor::ZoneRef::Template(group) => {
                    let zones = self.zone_settings_list();
                    self.edit_group(group, |group| edit(&mut group.template, &zones));
                    return;
                }
                crate::zone_editor::ZoneRef::Group(_)
                | crate::zone_editor::ZoneRef::Animator(_)
                | crate::zone_editor::ZoneRef::Creator => return,
                crate::zone_editor::ZoneRef::Zone(_) => {}
            }
        }
        let Some(id) = self.world.zones.zone_id_at(index) else {
            return;
        };
        let zones = self.zone_settings_list();
        let before = zones[index].clone();
        let mut item = before.clone();
        edit(&mut item, &zones);
        match self.world.apply_zone_settings(id, item) {
            Ok(()) => {
                self.refresh_overlay(0.0);
                // What the world kept (a position or a target it capped) is what the history holds.
                if let Some(after) = self.zone_settings_list().get(index).cloned() {
                    self.record_zone_edit(before, after);
                }
            }
            Err(error) => self.last_action = format!("zone setting rejected: {error}"),
        }
    }

    /// The settings a zone index of an action addresses: a zone of the world, or a zone group's template.
    pub(super) fn zone_like(&self, index: u16) -> Option<bibites_core::settings::ZoneSettings> {
        match crate::zone_editor::zone_ref(index) {
            crate::zone_editor::ZoneRef::Zone(zone) => self
                .world
                .zones
                .zones
                .get(zone)
                .map(|zone| zone.config.0.clone()),
            crate::zone_editor::ZoneRef::Template(group) => self
                .world
                .zone_groups
                .get(group)
                .map(|group| group.template.clone()),
            crate::zone_editor::ZoneRef::Group(_)
            | crate::zone_editor::ZoneRef::Animator(_)
            | crate::zone_editor::ZoneRef::Creator => None,
        }
    }

    /// Something about zone group `group` changed: the world follows as the game's group handle makes it (the zones are renamed, generated
    /// again when their number changed, or take the template's new settings).
    pub(super) fn edit_group(
        &mut self,
        group: usize,
        edit: impl FnOnce(&mut bibites_core::settings::ZoneGroupSettings),
    ) {
        match self.world.edit_zone_group(group, edit) {
            Ok(Some(mapping)) => self.remap_zone_state(&mapping),
            Ok(None) => {}
            Err(error) => self.last_action = format!("zone group setting rejected: {error}"),
        }
        self.refresh_overlay(0.0);
    }

    /// The list of zones changed: `mapping` says where each zone of the old list is now. The selected zone follows (the target ends when its zone
    /// went) and what was typed or recorded about zones by their place is dropped.
    pub(super) fn remap_zone_state(&mut self, mapping: &[Option<usize>]) {
        self.drop_zone_history();
        if self
            .zone_name_edit
            .as_ref()
            .is_some_and(|(index, _)| *index < usize::from(crate::zone_editor::TEMPLATE_BASE))
        {
            self.zone_name_edit = None;
        }
        if let Some(selected) = self.selected_zone {
            match mapping.get(selected).copied().flatten() {
                Some(now) => self.selected_zone = Some(now),
                None => self.clear_target(),
            }
        }
    }

    /// `ZonesEditorPanel.AddZoneGroup`: a group "Pockets<n>" (n: the groups there are) with the game's defaults generates its zones and its card
    /// opens.
    pub(super) fn add_zone_group(&mut self) {
        let mut group = bibites_core::settings::ZoneGroupSettings::game_defaults();
        group.name = format!("Pockets{}", self.world.zone_groups.len());
        match self.world.add_zone_group(group) {
            Ok(index) => {
                self.dyn_panel.open_items.push((1, index as u16));
                self.last_action = format!("added zone group {index}");
                self.refresh_overlay(0.0);
            }
            Err(error) => self.last_action = format!("zone group not added: {error}"),
        }
    }

    /// `ZonesEditorPanel.GroupDeleted`: the group and its zones go at once (no question is asked).
    pub(super) fn delete_zone_group(&mut self, index: usize) {
        match self.world.remove_zone_group(index) {
            Ok(mapping) => {
                let at = index as u16;
                self.dyn_panel.open_items.retain(|item| *item != (1, at));
                for item in &mut self.dyn_panel.open_items {
                    if item.0 == 1 && item.1 > at {
                        item.1 -= 1;
                    }
                }
                self.dyn_panel.card_removed(1, index);
                self.remap_zone_state(&mapping);
                self.last_action = format!("deleted zone group {index}");
                self.refresh_overlay(0.0);
            }
            Err(error) => self.last_action = format!("zone group not deleted: {error}"),
        }
    }

    /// `ZoneGroupHandle.GenerateZones` (the reroll button): the group's zones are generated again.
    pub(super) fn reroll_zone_group(&mut self, index: usize) {
        match self.world.generate_zone_group(index) {
            Ok(mapping) => {
                self.remap_zone_state(&mapping);
                self.last_action = format!("rolled zone group {index} again");
                self.refresh_overlay(0.0);
            }
            Err(error) => self.last_action = format!("zone group not rolled: {error}"),
        }
    }

    /// A control of material block `kind` (0 Plant, 1 Meat, 2 Fat, 3 Armor) of the Energy tab
    /// changed a parameter: the world takes the new table at once (`MatterMaterialManager`).
    pub(super) fn edit_material(
        &mut self,
        kind: u8,
        edit: impl FnOnce(
            &mut bibites_core::settings::MaterialSetting,
            bibites_core::settings::MaterialKind,
        ),
    ) {
        let material = crate::zone_editor::material_kind(kind);
        // The material table is part of the settings: the edit joins the Ctrl + Z history.
        self.dyn_edit("material", |settings| {
            edit(settings.materials.get_mut(material), material);
            true
        });
        self.refresh_overlay(0.0);
    }

    /// A material slider of the Energy tab follows the cursor.
    pub fn material_slide(&mut self, kind: u8, field: u8, track: (f32, f32), cursor_x: f32) {
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        let Some(x) = self.slider_x(cursor_x) else {
            return;
        };
        let fraction = (x - track.0) / span;
        self.edit_material(kind, |slot, material| {
            if let Some(info) = crate::zone_editor::material_slider_info(material, field) {
                let value = crate::dyn_panel::value_range(
                    info.mode,
                    info.min,
                    info.max,
                    info.default,
                    fraction,
                );
                crate::zone_editor::set_material_value(slot, material, field, value);
            }
        });
    }

    /// Feeds the pointer to the bar rows of the Biology panel (`OnHoverShow`, 0.3 s each way).
    pub fn update_bar_hover(&mut self, screen: Vec2, dt: f32) {
        let s = crate::ui::UiFrame::scaler(screen.x, screen.y);
        let reference = Vec2::new(self.cursor.x / s, self.cursor.y / s);
        let active = self.inspector_open
            && self.inspector_tab == InspectorTab::Biology
            && self
                .selection
                .as_ref()
                .is_some_and(|panel| panel.organs.is_some())
            && self.confirm_dialog.is_none();
        let dead = self.selection.as_ref().is_some_and(|panel| panel.dead);
        self.bar_hover.update(reference, dead, active, dt);
    }

    /// Feeds the pointer to the tooltips: a captured control with a `TooltipTrigger` under it, or
    /// else (with no UI under it) a pellet that no body covers (`PelletTooltipTrigger.OnMouseEnter`:
    /// the mouse-over goes to the topmost collider). A dialog's screen blocker hides both.
    pub fn update_tooltip(
        &mut self,
        frame: &crate::ui::UiFrame,
        cursor: Vec2,
        over_ui: bool,
        dt: f32,
    ) {
        use crate::tooltip::Target;
        let blocked = self.confirm_dialog.is_some()
            || self.save_dialog.is_some()
            || self.scenario_saver.is_some();
        let control = frame.tips.iter().rev().find(|rect| rect.contains(cursor));
        // A live tooltip (the lineage mesh's: its path starts with '@') belongs to the rectangle its shape registered as
        // a hit: with a panel drawn over it, the pointer is not on the shape and the tooltip does not show.
        let control = control.filter(|rect| {
            !rect.tip.path.starts_with('@')
                || frame.widget_at(cursor).is_some_and(|id| {
                    (crate::lineage_graph::HIT_PART..crate::lineage_graph::HIT_PART + 9_999)
                        .contains(&id)
                })
        });
        let target = match control {
            // `isUITooltip` false: `TooltipTrigger.Update` hides the box while the pointer is over
            // the UI, so it never shows on a UI element.
            Some(rect) if !blocked => rect.tip.ui.then_some(Target::Control(rect.tip)),
            Some(_) => None,
            None if !over_ui && !blocked && self.scene_options.pellets => self
                .pellet_target_at(self.camera.screen_to_world(cursor))
                .map(Target::Pellet),
            None => None,
        };
        self.tooltip.update(target, dt);
    }

    /// The pellet the pointer rests on at `point` (`PelletTooltipTrigger`). With the world on the simulation thread the
    /// thread answers, for the point the window asked about last: an answer for another point (the pointer or the camera
    /// has moved since) says nothing.
    pub(super) fn pellet_target_at(&self, point: Vec2) -> Option<bibites_core::ids::PelletId> {
        if !self.world_away {
            return crate::tooltip::pellet_tooltip_target(&self.world, point);
        }
        let hover = self.snapshot.as_ref()?.hover.as_ref()?;
        if (hover.point - point).length_sq() > 1e-6 {
            return None;
        }
        hover.pellet.as_ref().map(|(id, _)| *id)
    }

    /// The text of the box of the pellet `id` (from the thread's answer while the world is away).
    #[must_use]
    pub fn pellet_tooltip_body(
        &self,
        id: bibites_core::ids::PelletId,
    ) -> Option<crate::tooltip::Body> {
        if !self.world_away {
            return crate::tooltip::pellet_body(&self.world, id);
        }
        let hover = self.snapshot.as_ref()?.hover.as_ref()?;
        hover
            .pellet
            .as_ref()
            .filter(|(shown, _)| *shown == id)
            .map(|(_, body)| body.clone())
    }

    /// The caret keys of this frame (the arrows extend the selection while Shift is held).
    pub(crate) fn edit_keys(&self, input: &FrameInput) -> crate::text_field::EditKeys {
        crate::text_field::EditKeys {
            backspace: input.backspace,
            delete: input.key_delete,
            left: input.key_left,
            right: input.key_right,
            home: input.key_home,
            end: input.key_end,
            select_all: input.select_all_key,
            shift: self.shift_held,
        }
    }

    /// Typing into a default bibite's custom tag field (`StringFieldHandle`: `onValueChanged`
    /// writes the setting at each keystroke); Enter only takes the focus off it.
    pub(super) fn edit_spawn_tag(&mut self, input: &FrameInput) {
        let Some(index) = self.spawn_tag_edit else {
            return;
        };
        let Some(row) = self.world.bibite_spawns.get(usize::from(index)) else {
            self.spawn_tag_edit = None;
            return;
        };
        if row.tagging != bibites_core::settings::Tagging::CustomTagging {
            self.spawn_tag_edit = None;
            return;
        }
        let mut typed = std::mem::take(&mut self.typed);
        if input.paste_tag {
            typed.push_str(&self.clipboard_in.take().unwrap_or_default());
        }
        let keys = self.edit_keys(input);
        if self.edit_caret_owner != 3 {
            self.edit_caret_owner = 3;
            self.edit_caret = crate::text_field::Caret::at_end(&row.tag);
        }
        if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(index)) {
            crate::text_field::edit(
                &mut row.tag,
                &mut self.edit_caret,
                &typed,
                TAG_MAX_CHARS,
                keys,
            );
        }
        if input.enter {
            self.spawn_tag_edit = None;
        }
    }

    /// Typing into a zone's name field: characters and Backspace edit it, Ctrl + V pastes, Enter
    /// submits (`TextLineHandle.FieldSubmit`: the zone is renamed at once).
    pub(super) fn edit_zone_name(&mut self, input: &FrameInput) {
        if self.zone_name_edit.is_none() {
            return;
        }
        let mut typed = std::mem::take(&mut self.typed);
        if input.paste_tag {
            typed.push_str(&self.clipboard_in.take().unwrap_or_default());
        }
        let keys = self.edit_keys(input);
        if self.edit_caret_owner != 1 {
            self.edit_caret_owner = 1;
            self.edit_caret = crate::text_field::Caret::at_end(
                self.zone_name_edit.as_ref().map_or("", |(_, text)| text),
            );
        }
        let Some((_, text)) = self.zone_name_edit.as_mut() else {
            return;
        };
        crate::text_field::edit(text, &mut self.edit_caret, &typed, TAG_MAX_CHARS, keys);
        if input.enter {
            let Some((index, name)) = self.zone_name_edit.take() else {
                return;
            };
            if let Ok(reference) = u16::try_from(index)
                && let crate::zone_editor::ZoneRef::Animator(changer) =
                    crate::zone_editor::zone_ref(reference)
            {
                let _ = self
                    .world
                    .edit_settings_changer(changer, |changer| changer.name = name.clone());
            } else if let Ok(reference) = u16::try_from(index)
                && let crate::zone_editor::ZoneRef::Group(group) =
                    crate::zone_editor::zone_ref(reference)
            {
                self.edit_group(group, |group| group.name = name.clone());
            } else {
                self.edit_zone(index, |zone, _| zone.name = name.clone());
            }
        }
    }

    /// What typing a value into slider row `field` follows (the setting's `factor`, ends and kind) and
    /// the value it holds now; `None` when the row has no slider any more.
    pub(crate) fn typed_rules(
        &self,
        field: crate::dyn_panel::FieldRef,
    ) -> Option<(crate::value_edit::Rules, f32)> {
        use crate::dyn_panel::{FieldRef, info_rules, setting_rules};
        match field {
            FieldRef::Setting(index) => {
                let row = crate::setting_ui_data::SETTING_UI.get(usize::from(index))?;
                let (mode, _) = crate::dyn_panel::slider_info_or_default(row);
                Some((
                    setting_rules(row, mode),
                    crate::dyn_panel::read_value(&self.world.settings, row),
                ))
            }
            FieldRef::Zone(index, field) => {
                let size = self.world.settings.independents.simulation_size;
                if matches!(
                    crate::zone_editor::zone_ref(index),
                    crate::zone_editor::ZoneRef::Animator(_) | crate::zone_editor::ZoneRef::Creator
                ) {
                    let (info, value) = self.animator_slider(index, field)?;
                    return Some((info_rules(&info, false), value));
                }
                if let crate::zone_editor::ZoneRef::Group(group) =
                    crate::zone_editor::zone_ref(index)
                {
                    let group = self.world.zone_groups.get(group)?;
                    let info = crate::zone_editor::group_slider_info(field)?;
                    return Some((
                        info_rules(&info, field == crate::zone_editor::GROUP_COUNT),
                        crate::zone_editor::group_value_of(group, field),
                    ));
                }
                let zone = self.zone_like(index)?;
                let info = crate::zone_editor::slider_info(&zone, field, size)?;
                let mut rules = info_rules(&info, false);
                // `canGoOutOfBounds == false` for the position, the radius, the inside radius, the width and the height; the fertility, the
                // biomass density, the pellet size and the speed factor keep what is typed past their slider's ends.
                rules.out_of_bounds = matches!(
                    field,
                    crate::zone_editor::FERTILITY
                        | crate::zone_editor::BIOMASS
                        | crate::zone_editor::PELLET_SIZE
                        | crate::zone_editor::SPEED
                );
                Some((rules, crate::zone_editor::value_of(&zone, field)))
            }
            FieldRef::Material(kind, field) => {
                let material = crate::zone_editor::material_kind(kind);
                let info = crate::zone_editor::material_slider_info(material, field)?;
                let current = *self.world.settings.materials.get(material);
                Some((
                    info_rules(&info, false),
                    crate::zone_editor::material_value(&current, field),
                ))
            }
            FieldRef::Bibite(index, field) => {
                let row = self.world.bibite_spawns.get(usize::from(index))?;
                let info = crate::bibite_editor::slider_info(field)?;
                Some((
                    info_rules(&info, field == crate::bibite_editor::MINIMUM),
                    crate::bibite_editor::value_of(row, field),
                ))
            }
            // A gene slider never goes out of its range (`canGoOutOfBounds` is off for the gene settings).
            FieldRef::Gene(gene) => {
                let session = self.bibite_editor.as_ref()?;
                let gene = usize::from(gene).min(bibites_core::genome::N_GENES - 1);
                let def = &bibites_core::genome::GENE_DEFS[gene];
                let info = crate::gene_analysis::gene_info(gene);
                Some((
                    crate::value_edit::Rules {
                        factor: info.factor,
                        min: def.min,
                        max: def.max,
                        out_of_bounds: false,
                        integer: false,
                        log: false,
                    },
                    session.model.genes()[gene],
                ))
            }
            // The Brain tab's sliders: the open node's bias or value, the open connection's weight.
            FieldRef::BrainBias | FieldRef::BrainAct | FieldRef::BrainWeight => {
                self.editor_brain_typed_rules(field)
            }
            // A parameter of the Expanded Brain View.
            FieldRef::Expanded(_) => self.expanded_typed_rules(field),
            // `TimeController.targetTimeScale`: 0.1 to 100, `canGoOutOfBounds`, on a log slider (base 5) that has its own `SubmitEditValue`.
            FieldRef::TimeSpeed => Some((
                crate::value_edit::Rules {
                    factor: 1.0,
                    min: MIN_SPEED,
                    max: MAX_SPEED,
                    out_of_bounds: true,
                    integer: false,
                    log: true,
                },
                self.speed,
            )),
        }
    }

    /// `SettingSlider.OpenEditPanel`: the value text of a slider row becomes an edit field holding
    /// the value times the factor, all selected.
    pub(super) fn open_value_edit(&mut self, field: crate::dyn_panel::FieldRef) {
        use crate::value_edit::{Content, ValueEdit};
        let Some((rules, current)) = self.typed_rules(field) else {
            return;
        };
        // The press took the focus off the other text fields.
        self.zone_name_edit = None;
        let content = if rules.integer {
            Content::Integer
        } else {
            Content::Decimal
        };
        self.value_edit = Some(ValueEdit::open(field, current * rules.factor, content));
    }

    /// Typing into the edit field: characters, Backspace and Ctrl + V edit it, Enter applies the
    /// number (`SubmitEditValue`); Escape and a press elsewhere close it without applying.
    pub(super) fn edit_value(&mut self, input: &FrameInput) {
        let Some(edit) = self.value_edit.as_mut() else {
            return;
        };
        edit.idle += input.dt;
        let typed = std::mem::take(&mut self.typed);
        for character in typed.chars() {
            edit.type_char(character);
        }
        if input.paste_tag
            && let Some(text) = self.clipboard_in.take()
        {
            edit.paste(&text);
        }
        if input.backspace {
            edit.backspace();
        }
        {
            use crate::value_edit::CaretKey;
            if input.key_delete {
                edit.delete_forward();
            }
            for (pressed, key) in [
                (input.key_left, CaretKey::Left),
                (input.key_right, CaretKey::Right),
                (input.key_home, CaretKey::Home),
                (input.key_end, CaretKey::End),
            ] {
                if pressed {
                    edit.move_caret(key, self.shift_held);
                }
            }
            if input.select_all_key {
                edit.move_caret(CaretKey::SelectAll, false);
            }
        }
        if input.enter {
            self.submit_value_edit();
        }
    }

    /// Enter in the edit field: the setting takes the typed number and the field closes. A text
    /// that does not parse changes nothing (the C# logs it). Only a `LogSettingSlider` puts the
    /// change on the Ctrl + Z history.
    pub(super) fn submit_value_edit(&mut self) {
        let Some(edit) = self.value_edit.take() else {
            return;
        };
        let Some((rules, _)) = self.typed_rules(edit.field) else {
            return;
        };
        let Some(value) = rules.submitted(&edit.text) else {
            return;
        };
        self.suppress_history = !rules.log;
        self.apply_typed_value(edit.field, value);
        self.suppress_history = false;
    }

    /// Writes a typed value (already divided by the factor) into the row's setting as it is.
    pub(super) fn apply_typed_value(&mut self, field: crate::dyn_panel::FieldRef, value: f32) {
        use crate::dyn_panel::FieldRef;
        match field {
            FieldRef::Setting(index) => {
                let index = usize::from(index);
                if self.setting_is_animated(index) {
                    return;
                }
                let label = crate::setting_ui_data::SETTING_UI
                    .get(index)
                    .map_or("setting", |row| row.name);
                self.dyn_edit(label, |settings| {
                    crate::dyn_panel::set_value_balanced(settings, index, value)
                });
            }
            FieldRef::Zone(index, field) => {
                let size = self.world.settings.independents.simulation_size;
                if matches!(
                    crate::zone_editor::zone_ref(index),
                    crate::zone_editor::ZoneRef::Animator(_) | crate::zone_editor::ZoneRef::Creator
                ) {
                    self.animator_set_value(index, field, value, false);
                    return;
                }
                if let crate::zone_editor::ZoneRef::Group(group) =
                    crate::zone_editor::zone_ref(index)
                {
                    self.edit_group(group, |group| {
                        crate::zone_editor::set_group_value_unclamped(group, field, value);
                    });
                    return;
                }
                self.edit_zone(usize::from(index), |zone, _| {
                    crate::zone_editor::set_value_unclamped(zone, field, value, size);
                });
            }
            FieldRef::Material(kind, field) => {
                self.edit_material(kind, |slot, _| {
                    crate::zone_editor::set_material_value_unclamped(slot, field, value);
                });
            }
            FieldRef::Bibite(index, field) => {
                if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(index)) {
                    crate::bibite_editor::set_value_unclamped(row, field, value);
                }
            }
            FieldRef::Gene(gene) => {
                if let Some(session) = self.bibite_editor.as_mut() {
                    session.model.set_gene(
                        usize::from(gene).min(bibites_core::genome::N_GENES - 1),
                        value,
                    );
                }
            }
            FieldRef::BrainBias | FieldRef::BrainAct | FieldRef::BrainWeight => {
                self.editor_brain_apply_value(field, value);
            }
            FieldRef::Expanded(_) => self.expanded_apply_value(field, value),
            // `LogSettingSlider.SubmitEditValue` sets the target time scale: any positive value forces play (`TimeController.SetTarget`), and a zero is a pause
            // (`engineTimeScale` 0: `Time.timeScale = 0`). The game keeps what is typed past the slider's ends; Unity itself holds the time scale to 100.
            FieldRef::TimeSpeed => {
                if value > 0.0 {
                    self.set_target_speed(value);
                    self.paused = false;
                    self.accumulator = 0.0;
                } else {
                    self.paused = true;
                }
            }
        }
    }

    /// A zone slider of the Zones tab follows the cursor (`SettingSlider.SetValueFromSlider`).
    pub fn zone_slide(&mut self, index: usize, field: u8, track: (f32, f32), cursor_x: f32) {
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        if let Ok(reference) = u16::try_from(index)
            && matches!(
                crate::zone_editor::zone_ref(reference),
                crate::zone_editor::ZoneRef::Animator(_) | crate::zone_editor::ZoneRef::Creator
            )
        {
            self.animator_slide(reference, field, track, cursor_x);
            return;
        }
        let Some(x) = self.slider_x(cursor_x) else {
            return;
        };
        let fraction = (x - track.0) / span;
        let size = self.world.settings.independents.simulation_size;
        if let Ok(reference) = u16::try_from(index)
            && let crate::zone_editor::ZoneRef::Group(group) =
                crate::zone_editor::zone_ref(reference)
        {
            if let Some(info) = crate::zone_editor::group_slider_info(field) {
                let value = crate::dyn_panel::value_range(
                    info.mode,
                    info.min,
                    info.max,
                    info.default,
                    fraction,
                );
                self.edit_group(group, |group| {
                    crate::zone_editor::set_group_value(group, field, value)
                });
            }
            return;
        }
        self.edit_zone(index, |zone, _| {
            if let Some(info) = crate::zone_editor::slider_info(zone, field, size) {
                let value = crate::dyn_panel::value_range(
                    info.mode,
                    info.min,
                    info.max,
                    info.default,
                    fraction,
                );
                crate::zone_editor::set_value(zone, field, value, size);
            }
        });
    }

    /// `ZonesEditorPanel.AddZone`: a Plant zone with the game's defaults named "Zone n" (n = the
    /// number of zones before) joins the world and its item opens.
    pub(super) fn add_zone(&mut self) {
        use bibites_core::settings::{MaterialKind, ZoneSettings};
        let mut zone = ZoneSettings::game_defaults();
        zone.material = Some(MaterialKind::Plant);
        // (`Zone {zoneHandles.activeCount}`: the zones of the list, not the groups' ones.)
        zone.name = format!("Zone {}", self.world.zones.explicit_count());
        match self.world.add_zone(zone) {
            Ok(_) => {
                let index = self.world.zones.explicit_count() - 1;
                self.dyn_panel.open_items.push((0, index as u16));
                self.last_action = format!("added zone {index}");
                self.refresh_overlay(0.0);
            }
            Err(error) => self.last_action = format!("zone not added: {error}"),
        }
    }

    /// `ZonesEditorPanel.ZoneDeleted`: zone `index` leaves the world (its pellets go with it).
    /// Zones after it move up one place; when it was the target the target ends
    /// (`TargetableObject.OnDestroy`).
    pub(super) fn delete_zone(&mut self, index: usize) {
        let Some(id) = self.world.zones.zone_id_at(index) else {
            return;
        };
        if self.world.remove_zone(id).is_err() {
            return;
        }
        self.drop_zone_history();
        self.zone_name_edit = None;
        let at = index as u16;
        self.dyn_panel.open_items.retain(|item| *item != (0, at));
        for item in &mut self.dyn_panel.open_items {
            if item.0 == 0 && item.1 > at {
                item.1 -= 1;
            }
        }
        self.dyn_panel.card_removed(0, index);
        match self.selected_zone {
            Some(selected) if selected == index => self.clear_target(),
            Some(selected) if selected > index => self.selected_zone = Some(selected - 1),
            _ => {}
        }
        self.last_action = format!("deleted zone {index}");
        self.refresh_overlay(0.0);
    }

    /// `ZonesEditorPanel.ActuallyDeleteAllZones`: every zone leaves the world.
    pub(super) fn clear_zones(&mut self) {
        // From the last one, so the others are not renumbered over and over. The zones of the groups stay (`ScenarioSettings.RemoveAllZones`
        // clears `zones` only).
        while let Some(last) = self.world.zones.explicit_count().checked_sub(1) {
            let Some(id) = self.world.zones.zone_id_at(last) else {
                break;
            };
            if self.world.remove_zone(id).is_err() {
                break;
            }
        }
        self.dyn_panel.open_items.retain(|item| item.0 != 0);
        self.dyn_panel.cards_cleared(0);
        self.drop_zone_history();
        self.zone_name_edit = None;
        if self.selected_zone.is_some() {
            self.clear_target();
        }
        self.last_action = "removed all zones".to_owned();
        self.refresh_overlay(0.0);
    }

    /// Feeds the pointer to the toolbar buttons' `OnHoverShow` (`zones` are the screen rectangles of
    /// each button together with its open panel).
    pub fn update_toolbar_hover(
        &mut self,
        zones: &[Option<(Vec2, Vec2)>; 3],
        cursor: Vec2,
        dt: f32,
    ) {
        for (panel, zone) in self.toolbar.iter_mut().zip(zones) {
            let over = zone.is_some_and(|(pos, size)| {
                cursor.x >= pos.x
                    && cursor.y >= pos.y
                    && cursor.x < pos.x + size.x
                    && cursor.y < pos.y + size.y
            });
            panel.update(over, dt);
        }
    }

    /// The species tag of the selected bibite or egg.
    pub(super) fn target_tag(&self) -> Option<String> {
        if let Some(id) = self.selected {
            return self.world.bibites.get(id)?.meta.species_tag.clone();
        }
        let id = self.selected_egg?;
        self.world.eggs.get(id)?.meta.species_tag.clone()
    }

    /// Typing into the Stats panel's tag field: characters and Backspace edit it, Enter confirms
    /// (`BibiteStatsPanel.UpdateSpeciesTag`), Ctrl + V pastes the clipboard.
    pub(super) fn edit_species_tag(&mut self, input: &FrameInput) {
        let mut typed = std::mem::take(&mut self.typed);
        if self.tag_edit.is_none() {
            // Only its own caret: the other fields typed this frame keep theirs.
            if self.edit_caret_owner == 2 {
                self.edit_caret_owner = 0;
            }
            return;
        }
        if input.paste_tag {
            typed.push_str(&self.clipboard_in.take().unwrap_or_default());
        }
        let keys = self.edit_keys(input);
        if self.edit_caret_owner != 2 {
            self.edit_caret_owner = 2;
            self.edit_caret =
                crate::text_field::Caret::at_end(self.tag_edit.as_deref().unwrap_or(""));
        }
        let Some(text) = self.tag_edit.as_mut() else {
            return;
        };
        crate::text_field::edit(text, &mut self.edit_caret, &typed, TAG_MAX_CHARS, keys);
        if input.enter {
            self.commit_species_tag();
        }
    }

    /// `BibiteStatsPanel.UpdateSpeciesTag`: a typed tag is added to (an empty one removed from) the
    /// selected living bibite or egg; corpses keep theirs.
    pub(super) fn commit_species_tag(&mut self) {
        let Some(text) = self.tag_edit.take() else {
            return;
        };
        // The placer's custom tag field (`StringFieldHandle`): the text becomes the tag.
        if std::mem::take(&mut self.tag_edit_is_placer) {
            self.placer_options.tag = text;
            return;
        }
        if self.challenge_is_running() {
            return;
        }
        let alive = match (self.selected, self.selected_egg) {
            (Some(id), _) => self
                .world
                .bibites
                .get(id)
                .is_some_and(|record| !record.body.dead),
            (None, Some(_)) => true,
            (None, None) => false,
        };
        if alive {
            self.set_selected_tag(&text);
        }
    }

    /// Ctrl + V: the clipboard (at most 100 characters) becomes the species tag of the multi
    /// selection (`SelectionPanel.TagTargets`) or of the target (`GUIManager.TagTarget`).
    pub(super) fn paste_tag(&mut self) {
        let text: String = self
            .clipboard_in
            .take()
            .unwrap_or_default()
            .chars()
            .take(TAG_MAX_CHARS)
            .collect();
        let tag = Some(text.as_str());
        if let Some(multi) = &self.multi {
            for id in multi.bibites.clone() {
                self.world.set_bibite_species_tag(id, tag);
            }
            for id in multi.eggs.clone() {
                self.world.set_egg_species_tag(id, tag);
            }
        } else if let Some(id) = self.selected {
            self.world.set_bibite_species_tag(id, tag);
            self.tag_draft = text;
        } else if let Some(id) = self.selected_egg {
            self.world.set_egg_species_tag(id, tag);
            self.egg_tag_draft = text;
        } else {
            return;
        }
        self.refresh_overlay(0.0);
    }

    /// `BibiteStatsPanel.SelectRandomChild`: selects one of the selected bibite's living children
    /// (bibites and eggs whose first parent it is); nothing happens without any.
    pub(super) fn select_random_child(&mut self) {
        use crate::selection::Entity;
        let Some(parent) = self.selected else {
            return;
        };
        let mut children: Vec<Entity> = self
            .world
            .bibites
            .iter()
            .filter(|(_, record)| !record.body.dead && record.meta.parent1 == Some(parent))
            .map(|(id, _)| Entity::Bibite(id))
            .collect();
        children.extend(
            self.world
                .eggs
                .ids()
                .filter(|egg| {
                    self.world
                        .eggs
                        .get(*egg)
                        .is_some_and(|record| record.meta.parent1 == Some(parent))
                })
                .map(Entity::Egg),
        );
        if children.is_empty() {
            return;
        }
        match children[(self.next_ui_random() % children.len() as u64) as usize] {
            Entity::Bibite(id) => self.select_bibite(id),
            Entity::Egg(id) => {
                self.select_egg(id);
            }
        }
    }

    /// What the default bibites list shows for each spawn row of the world.
    #[must_use]
    pub fn default_bibite_names(&self) -> Vec<String> {
        let library = self.template_names.get_or_init(|| {
            crate::menu::list_template_entries()
                .into_iter()
                .filter_map(|entry| {
                    let file = entry.path.file_name()?.to_str()?.to_owned();
                    Some((file, entry.name))
                })
                .collect()
        });
        self.world
            .bibite_spawns
            .iter()
            .map(|row| crate::bibite_editor::display_name(&row.path, library))
            .collect()
    }

    /// `DefaultBibitesPanel.AddBibite`: a new default bibite from the template file `path`; the
    /// world's spawner then keeps its lineage at the row's target count.
    pub fn add_default_bibite(&mut self, path: &std::path::Path) {
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        // The spawner finds templates by name: make sure this one is known to the world.
        let stem = |name: &str| {
            name.trim_end_matches(".bb8template")
                .trim_end_matches(".bb8")
                .to_owned()
        };
        if !self
            .world
            .templates
            .iter()
            .any(|template| stem(&template.name) == stem(file_name))
        {
            match bibites_io::load_template(path) {
                Ok(loaded) => {
                    let species_name = loaded.game_species_name(file_name);
                    self.world.templates.push(
                        TemplateSource::new(
                            file_name.to_owned(),
                            loaded.genome,
                            loaded.meta,
                            loaded.brain,
                        )
                        .with_species_name(Some(species_name)),
                    );
                }
                Err(error) => {
                    self.last_action = format!("could not read {file_name}: {error}");
                    return;
                }
            }
        }
        let mut rows = self.world.bibite_spawns.clone();
        rows.push(crate::bibite_editor::new_row(file_name));
        match self.world.set_bibite_spawns(rows) {
            Ok(()) => {
                // `ItemClicked`: the new item opens, the others close.
                self.dyn_panel.open_items.retain(|item| item.0 != 2);
                let last = self.world.bibite_spawns.len() - 1;
                self.dyn_panel.open_items.push((2, last as u16));
                self.last_action = format!("added default bibite {file_name}");
            }
            Err(error) => self.last_action = format!("could not add {file_name}: {error}"),
        }
    }

    /// `DefaultBibitesPanel.BibiteDeleted`: removes default bibite `index` at once.
    pub(super) fn delete_default_bibite(&mut self, index: usize) {
        let mut rows = self.world.bibite_spawns.clone();
        if index >= rows.len() {
            return;
        }
        rows.remove(index);
        if self.world.set_bibite_spawns(rows).is_ok() {
            self.dyn_panel
                .open_items
                .retain(|item| *item != (2, index as u16));
            for item in &mut self.dyn_panel.open_items {
                if item.0 == 2 && usize::from(item.1) > index {
                    item.1 -= 1;
                }
            }
        }
    }

    /// Moves slider `field` of default bibite `index` to the cursor (`x` in screen px).
    pub fn bibite_slide(&mut self, index: usize, field: u8, track: (f32, f32), cursor_x: f32) {
        let span = track.1 - track.0;
        let Some(info) = crate::bibite_editor::slider_info(field) else {
            return;
        };
        if span <= 0.0 || self.world.bibite_spawns.get(index).is_none() {
            return;
        }
        let Some(x) = self.slider_x(cursor_x) else {
            return;
        };
        let Some(row) = self.world.bibite_spawns.get_mut(index) else {
            return;
        };
        let value = crate::dyn_panel::value_range(
            info.mode,
            info.min,
            info.max,
            info.default,
            (x - track.0) / span,
        );
        crate::bibite_editor::set_value(row, field, value);
    }

    /// `ChallengeManager.isChallenge`: a challenge is running.
    pub(crate) fn challenge_is_running(&self) -> bool {
        self.challenge.is_some() || self.challenge_params.is_some()
    }

    /// `GUIManager.targetIsBibiteOrEgg`.
    pub(super) fn target_is_bibite_or_egg(&self) -> bool {
        self.selected.is_some() || self.selected_egg.is_some()
    }

    /// Whether an inspector panel shows: a bibite is selected and a panel is chosen
    /// (`GUIManager.curMenu`).
    #[must_use]
    pub fn inspector_visible(&self) -> bool {
        self.inspector_open && self.selection.is_some()
    }

    /// Whether `Right Panels/QuickStatsHolder` is inactive: `DynamicSettingsPanel.onOpen` deactivates it and `onClose` activates it again (the
    /// wiring of the world scene). With it go the Information panel (whether it was open or not: it shows again when the settings panel closes),
    /// the challenge's tracker, and the `OpenButtons` (the "Info +" button and the Challenge tab). Nothing of it is drawn or clicked meanwhile; the
    /// settings panel's creator and its OK button used to lie under the Information panel.
    #[must_use]
    pub fn quick_stats_hidden(&self) -> bool {
        self.panels.is_open(crate::ui::PanelKind::WorldDynamics)
    }

    /// `GUIManager.OpenBibitePanel(panel, toggle)`: shows `tab` and hides the other panels, or hides
    /// it again when it is the open one and `toggle` is set (the tab buttons and the digit keys).
    pub fn open_bibite_panel(&mut self, tab: InspectorTab, toggle: bool) {
        // An egg has no Biology panel (`OpenBiologyPanelButton` is inactive for it, key 3 is its Brain).
        if tab == InspectorTab::Biology && self.selected_egg.is_some() {
            return;
        }
        let open_now = self.inspector_open && self.inspector_tab == tab;
        if !open_now {
            self.inspector_tab = tab;
            self.inspector_open = true;
            self.genes_scroll = 0;
            // The panel that closes leaves the Escape stack and the new one joins on top.
            self.panels.close(crate::ui::PanelKind::Inspector);
            if self.target_is_bibite_or_egg() {
                self.panels.open_once(crate::ui::PanelKind::Inspector);
            }
        } else if toggle {
            self.inspector_open = false;
            self.panels.close(crate::ui::PanelKind::Inspector);
        }
    }

    /// Keeps the Escape stack in step with the state (`UINavigationManager`): a selected target,
    /// an open inspector panel and a multi-selection panel each hold one entry, in the order they
    /// appeared, so Escape peels them off newest first.
    pub(crate) fn sync_escape_stack(&mut self) {
        use crate::ui::PanelKind;
        let wanted = [
            (PanelKind::Target, self.has_target()),
            (PanelKind::Inspector, self.inspector_visible()),
            (
                PanelKind::ToolPanel,
                self.selected_tool.is_some() && self.tool_panel_open,
            ),
            (PanelKind::Multi, self.multi.is_some()),
            (PanelKind::BibitePlacer, self.placer.is_some()),
            (
                PanelKind::PelletPlacer,
                self.tool == crate::ui::ToolKind::Pellet,
            ),
        ];
        for (kind, want) in wanted {
            match (want, self.panels.is_open(kind)) {
                (true, false) => self.panels.open_once(kind),
                (false, true) => self.panels.close(kind),
                _ => {}
            }
        }
    }

    /// Escape: `UINavigationManager` pops the newest entry; with an empty stack the pause menu
    /// (`EscapePanel`) opens (`GUIManager.Update`).
    pub(super) fn escape_pressed(&mut self) {
        use crate::ui::PanelKind;
        // An open dropdown list closes first (`DropdownItem.OnCancel`).
        if self.dropdown_open.take().is_some() {
            self.dropdown = None;
            return;
        }
        // The dialog's `EscapableAction` is the newest entry of the stack.
        if self.save_dialog.is_some() {
            self.close_save_dialog();
            return;
        }
        // The overwrite question over the scenario saver closes first, then the saver itself (its exit button).
        if self.scenario_saver.is_some() {
            if matches!(self.confirm_dialog, Some(ConfirmKind::OverwriteScenario(_))) {
                self.confirm_dialog = None;
            } else {
                self.close_scenario_saver();
            }
            return;
        }
        // Escape leaves the editor's text field first, then the editor closes (`UIPanel.Escape`).
        if let Some(session) = self.bibite_editor.as_mut()
            && session.view.focus.take().is_some()
        {
            return;
        }
        // A slider row's edit field closes before anything of the Brain tab does (it has the keyboard).
        if self.bibite_editor.is_some() && self.value_edit.take().is_some() {
            return;
        }
        // The Brain tab's own entries (the help, a field, the selection, a new connection, the add-node panel) are newer than the
        // editor's: the newest is undone first.
        if self.editor_brain_escape() {
            return;
        }
        // Escape takes the focus off a default bibite's tag field (what was typed stays).
        if self.spawn_tag_edit.take().is_some() {
            return;
        }
        // Escape closes a zone's name field without renaming it (`TextLineHandle.editField`).
        if self.zone_name_edit.take().is_some() {
            return;
        }
        // ... and a slider row's edit field without applying it (`closeEditPanel`).
        if self.value_edit.take().is_some() {
            return;
        }
        // The Expanded Brain View: its settings panel is the newest entry of the stack, then the view itself.
        if self.expanded_brain_escape() {
            return;
        }
        // A species text field gives up its edit, then the species panels close
        // (`CloseSpeciesPanels` is the newest entry of the stack), then the lineage panel.
        if self.panels.is_open(PanelKind::Lineage) {
            // The settings panel is a `UIPanel` of its own: Escape closes it.
            if self.lineage_settings_open {
                self.lineage_settings_open = false;
                return;
            }
            if self.species_cancel_edit() {
                return;
            }
            if self.species_info.is_some() {
                self.select_species_info(None);
                return;
            }
        }
        // Escape leaves the tag field without changing the tag.
        if self.tag_edit.take().is_some() {
            self.tag_edit_is_placer = false;
            return;
        }
        self.sync_escape_stack();
        match self.panels.pop_escape() {
            // `UserControl.bibiteSelectedAction`: `SelectTarget(null)`.
            Some(PanelKind::Target) => self.clear_target(),
            // `BibitePanel.OnPanelEscape`: `ResetPanelToNone`, then the panel closes.
            Some(PanelKind::Inspector) => self.inspector_open = false,
            Some(PanelKind::Multi) => self.multi = None,
            Some(PanelKind::BibiteEditor) => self.close_template_editor(),
            Some(PanelKind::BibitePlacer) => self.close_placer(),
            // `PelletPlacer.ClosePanel`.
            Some(PanelKind::PelletPlacer) => self.tool = crate::ui::ToolKind::Inspect,
            // `UIPanel.Escape` closes a tower's panel and keeps it selected; the colour killer's
            // panel deselects it instead (`ColorKillerPanel.Escape`).
            Some(PanelKind::ToolPanel) => {
                let killer = self.selected_tool_id().is_some_and(|id| {
                    matches!(
                        self.world.tools.get(id),
                        Some(bibites_core::tools::Tool::Killer(_))
                    )
                });
                if killer {
                    self.clear_target();
                } else {
                    self.tool_panel_open = false;
                }
            }
            // A panel closed; nothing else leaves with it.
            Some(_) => {}
            // The keyboard is blocked by the challenge's end (`GUIManager.Update` needs `AllowKeyboardControl`): no pause menu.
            None if self.challenge_end_shown => {}
            None => self.open_escape_menu(),
        }
    }

    /// `UserControl.SelectBibiteTarget`: like [`Self::select_bibite`], and with
    /// `ReselectOnCorpses` the target's death ends the selection.
    pub(super) fn select_bibite_target(&mut self, id: BibiteId) {
        self.select_bibite(id);
        self.corpse_listener = true;
    }

    /// `UserControl.TargetDied`: without a repeat the selection ends (an egg's newborn takes over,
    /// see [`Self::update_target`]); with one the next pick comes after `ReselectionDelay`.
    pub(super) fn target_died(&mut self) {
        if self.reselect.is_none() {
            self.clear_target();
        } else {
            self.reselect_timer = Some(self.reselection_delay.max(0.0));
        }
    }

    /// The target's life cycle (`TargetableObject.onDestroy` / `onDeathStatusChange`), checked
    /// after the world advanced by `game_dt` seconds of game time.
    pub(super) fn update_target(&mut self, game_dt: f32) {
        // An egg that hatched hands the selection to its newborn; an aborted one just goes.
        if let Some(egg) = self.selected_egg
            && self.world.eggs.get(egg).is_none()
        {
            let child = self
                .world
                .take_hatched_children()
                .into_iter()
                .find(|(hatched, _)| *hatched == egg)
                .map(|(_, child)| child);
            match (child, self.reselect) {
                (Some(child), None) => self.select_bibite(child),
                _ => {
                    self.selected_egg = None;
                    self.selection = None;
                    self.target_died();
                }
            }
        }
        if let Some(id) = self.selected {
            match self.world.bibites.get(id) {
                // The corpse turned to meat: the object is destroyed.
                None => {
                    self.selected = None;
                    self.selection = None;
                    self.target_died();
                }
                // `OnSelectedBibiteCorpse`: a bibite picked with R / G / O ends the selection when it dies.
                Some(record) if record.body.dead && self.corpse_listener => {
                    self.corpse_listener = false;
                    if self.reselect_on_corpses {
                        self.target_died();
                    }
                }
                Some(_) => {}
            }
        }
        // `SelectNewTarget`: the delay ran out, so the repeat fires.
        if let Some(left) = self.reselect_timer {
            let left = left - game_dt;
            if left > 0.0 {
                self.reselect_timer = Some(left);
            } else {
                self.reselect_timer = None;
                match self.reselect {
                    Some(Reselect::Random) => self.select_random_bibite(),
                    Some(Reselect::HighestGeneration) => self.select_highest_generation(),
                    Some(Reselect::Oldest) => self.select_oldest(),
                    Some(Reselect::Species(species)) => self.select_random_of_species(species),
                    Some(Reselect::Tag) => {
                        if let Some(tag) = self.reselect_tag.clone() {
                            self.select_random_of_tag(&tag);
                        }
                    }
                    None => {}
                }
            }
        }
        // The data of an egg that hatched while nothing watched it must not pile up.
        if self.selected_egg.is_none() {
            let _ = self.world.take_hatched_children();
        }
    }

    /// Selects `id`, refreshes the inspector snapshot and follows it.
    pub(crate) fn select_bibite(&mut self, id: BibiteId) {
        self.corpse_listener = false;
        self.multi = None;
        self.selected_tool = None;
        self.selected_zone = None;
        self.selected_autopan = false;
        self.tool_panel_open = false;
        self.selected = Some(id);
        self.selected_egg = None;
        self.selection = SelectionPanel::collect(&self.world, id);
        self.status_bar_scale = self.selection.as_ref().map_or(1.0, |panel| panel.size);
        self.follow_selected = true;
    }

    /// `SaveController` autosave: every `AutoSavePeriod` minutes of wall-clock
    /// (`AutoSaveRealTime`) or simulated time, write
    /// `Autosaves/autosave_<yyyyMMddHHmmss>.zip` and keep `AutoSaveMaxFiles`.
    pub fn update_autosave(&mut self, wall_dt: f32, sim_seconds: f32) {
        // The write of the last autosave reports when it is done.
        if let Some(receiver) = &self.autosave_result {
            match receiver.try_recv() {
                Ok(message) => {
                    self.last_action = message;
                    self.autosave_result = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.autosave_result = None,
            }
        }
        // `AutoSave()` skips challenges (`!ScenarioSettings.Instance.isChallenge`).
        if !self.prefs.autosave || self.challenge_params.is_some() || self.challenge.is_some() {
            self.autosave_progress = 0.0;
            return;
        }
        let schedule = bibites_io::storage::AutosaveSchedule::from_preferences(&self.prefs);
        self.autosave_progress += if schedule.real_time {
            wall_dt
        } else {
            sim_seconds
        };
        if self.autosave_progress < schedule.interval().as_secs_f32() {
            return;
        }
        // The previous autosave is still being written: this one starts as soon as it is done.
        if self.autosave_result.is_some() {
            return;
        }
        // The world is on the simulation thread: the next frame gets it back and writes the save.
        if self.world_away {
            self.world_wanted = true;
            return;
        }
        self.autosave_progress = 0.0;
        if self.storage.ensure_layout().is_err() {
            return;
        }
        let started = std::time::Instant::now();
        let mut contents = self.world.to_contents();
        let to_contents_secs = started.elapsed().as_secs_f64();
        contents.scene.version = GAME_VERSION.to_owned();
        if contents.scene.name.trim().is_empty() {
            contents.scene.name = "RUSTibites viewer".to_owned();
        }
        // An autosave carries the picture too (`SaveSystem` makes it for every save). The open Save panel's picture is taken as it is;
        // otherwise only the scene is built here (it reads the world) and the drawing and the PNG go to the autosave's thread.
        let started = std::time::Instant::now();
        let ready_picture = self
            .save_panel
            .as_ref()
            .and_then(|panel| panel.preview_png.clone());
        let picture_job = if ready_picture.is_some() {
            None
        } else {
            self.world_screenshot_job()
        };
        contents.img_png = ready_picture;
        // What runs on the window thread: what a frame loses to it is what `RUSTIBITES_LOG_FRAMES` reports (SPEC-036).
        self.autosave_timing = Some((to_contents_secs, started.elapsed().as_secs_f64()));
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        let stamp = autosave_timestamp();
        // Serialising and compressing a world with tens of thousands of pellets takes seconds: it happens on a thread of its
        // own, from a copy of the world's contents, so that the window does not freeze.
        let (sender, receiver) = std::sync::mpsc::channel();
        let write = move || {
            if let Some(job) = picture_job {
                contents.img_png = job().to_png_bytes().ok();
            }
            let message = match browser.autosave_file(&stamp, &contents, schedule) {
                Ok(path) => format!("autosaved {}", path.display()),
                Err(error) => format!("autosave failed: {error}"),
            };
            let _ = sender.send(message);
        };
        match std::thread::Builder::new()
            .name("autosave".to_owned())
            .spawn(write)
        {
            Ok(_) => self.autosave_result = Some(receiver),
            Err(error) => self.last_action = format!("autosave failed: {error}"),
        }
    }

    /// SPEC-036: the seconds the autosave that just started spent in `to_contents` and in `save_picture` on the window thread (taken once).
    pub fn take_autosave_timing(&mut self) -> Option<(f64, f64)> {
        self.autosave_timing.take()
    }

    /// Whether the write of an autosave is still running (the tests wait for it).
    #[cfg(test)]
    #[must_use]
    pub fn autosave_in_progress(&self) -> bool {
        self.autosave_result.is_some()
    }

    /// Closes the pause menu without giving the pause back: the scene it belonged to is left ("Back to Menu") or rebuilt (a
    /// load: `UINavigationManager.OnSceneChange` empties the Escape stack), so its pause source is not released into the old state.
    pub(super) fn close_pause_menu_for_good(&mut self) {
        if self.panels.is_open(crate::ui::PanelKind::Escape) {
            self.panels.close(crate::ui::PanelKind::Escape);
            self.escape_pause = None;
            self.paused = true;
        }
    }

    /// Opens the pause menu, pausing the simulation until it closes.
    pub(super) fn open_escape_menu(&mut self) {
        if self.escape_pause.is_none() {
            self.escape_pause = Some(self.paused);
        }
        self.paused = true;
        self.accumulator = 0.0;
        self.panels.open(crate::ui::PanelKind::Escape);
    }

    /// Opens the KILL confirmation dialog.
    pub(super) fn request_kill(&mut self, kind: ConfirmKind) {
        if self.world.live_bibite_ids().is_empty() {
            self.last_action = "kill: no living bibites".to_owned();
            return;
        }
        self.confirm_dialog = Some(kind);
        self.last_action = "confirm: kill?".to_owned();
    }

    /// The options, the current choice and the look of the list of the world's dropdown `target`.
    #[must_use]
    pub fn dropdown_choices(
        &self,
        target: crate::ui::DropdownTarget,
    ) -> Option<(Vec<crate::dropdown::Choice>, usize, crate::dropdown::Style)> {
        use crate::dropdown::{COMPARED, Choice, GRAPHS, LIBERATION, ROBOTO};
        use crate::ui::DropdownTarget;
        let zone_configs = || -> Vec<_> {
            self.world
                .zones
                .zones
                .iter()
                .map(|zone| zone.config.0.clone())
                .collect()
        };
        if let Some((choices, current)) = self.animator_dropdown_choices(target) {
            return Some((choices, current, ROBOTO));
        }
        match target {
            DropdownTarget::AnimatorPreset
            | DropdownTarget::AnimatorBase(_)
            | DropdownTarget::AnimatorInterpolation(_) => None,
            DropdownTarget::Zone(index, field) => {
                let zones = zone_configs();
                let zone = self.zone_like(index)?;
                Some((
                    crate::zone_editor::choices(field, &zones),
                    crate::zone_editor::current_choice(&zone, field, &zones),
                    ROBOTO,
                ))
            }
            DropdownTarget::Bibite(index, field) => {
                let zones = zone_configs();
                let row = self.world.bibite_spawns.get(usize::from(index))?;
                Some((
                    crate::bibite_editor::choices(field, &zones),
                    crate::bibite_editor::current_choice(row, field, &zones),
                    ROBOTO,
                ))
            }
            DropdownTarget::Placer(field) => Some((
                crate::bibite_editor::choices(field, &[]),
                crate::bibite_editor::current_choice(&self.placer_options, field, &[]),
                ROBOTO,
            )),
            // `PelletPlacer.InitPanel`: the physical materials, plant then meat.
            DropdownTarget::PelletMaterial => Some((
                vec![Choice::plain("Plant"), Choice::plain("Meat")],
                usize::from(matches!(
                    self.tool_settings.material,
                    bibites_core::pellet::MaterialKind::Meat
                )),
                ROBOTO,
            )),
            DropdownTarget::ToolZone => {
                let id = self.selected_tool_id()?;
                let tool = *self.world.tools.get(id)?;
                let zones = crate::tower_panel::zone_choices(&self.world, &tool);
                Some((
                    zones
                        .labels
                        .iter()
                        .map(|label| Choice::plain(label.clone()))
                        .collect(),
                    zones.current,
                    LIBERATION,
                ))
            }
            // `GraphsPanel.Start`: one option per stream group, with its description.
            DropdownTarget::GraphsData => Some((
                self.world
                    .data_logger
                    .groups
                    .iter()
                    .map(|group| Choice::described(group.title, group.description))
                    .collect(),
                self.graphs_stream_index(),
                GRAPHS,
            )),
            // `GraphsPanel.Start`: one option per gene (`geneSettingsOrdered`), with its help text.
            DropdownTarget::GraphsGene => Some((
                (0..bibites_core::genome::N_GENES)
                    .map(|gene| {
                        let info = crate::gene_analysis::gene_info(gene);
                        Choice::described(info.name, info.help)
                    })
                    .collect(),
                self.graphs_gene.min(bibites_core::genome::N_GENES - 1),
                crate::dropdown::GENES,
            )),
            // `GraphsPanel.ChangeSelectedHistoricalData`: one option per curve of the group.
            DropdownTarget::GraphsCurves => Some((
                self.world.data_logger.groups[self.graphs_stream_index()]
                    .streams
                    .iter()
                    .map(|stream| Choice::described(stream.label, stream.description))
                    .collect(),
                0,
                GRAPHS,
            )),
            // `SpeciesTabManager.RefillComparableSpecies`: the species of the graph, by name.
            DropdownTarget::SpeciesCompared => {
                let displayed = self.species_displayed();
                let selected = displayed
                    .iter()
                    .position(|(id, _)| Some(*id) == self.species_compared)
                    .unwrap_or(0);
                Some((
                    displayed
                        .into_iter()
                        .map(|(_, name)| Choice::plain(name))
                        .collect(),
                    selected,
                    COMPARED,
                ))
            }
            // `NodeEditPanel.functionDropdown`: the 13 functions a hidden node can have, with their tooltips.
            DropdownTarget::NodeFunction => {
                let (choices, current) = self.editor_brain_function_choices()?;
                Some((choices, current, ROBOTO))
            }
            DropdownTarget::Setting(_) | DropdownTarget::Modifier(_) | DropdownTarget::Captured => {
                None
            }
        }
    }

    /// The group the Graphs panel plots (`graphs_stream`, kept inside the groups).
    #[must_use]
    pub fn graphs_stream_index(&self) -> usize {
        self.graphs_stream
            .min(self.world.data_logger.groups.len().saturating_sub(1))
    }

    /// Whether each curve of the plotted group shows (`DataStreamDescription.state`).
    #[must_use]
    pub fn graphs_curve_marks(&self) -> Vec<bool> {
        let group = self.graphs_stream_index();
        let count = self.world.data_logger.groups[group].streams.len();
        let mut marks = self.graphs_curves.get(group).cloned().unwrap_or_default();
        marks.resize(count, true);
        marks
    }

    /// The Curves dropdown's caption (`TogglesDropdown.UpdateHandles`).
    #[must_use]
    pub fn graphs_curves_label(&self) -> String {
        let marks = self.graphs_curve_marks();
        let on = marks.iter().filter(|mark| **mark).count();
        if on == 0 {
            "None Selected".to_owned()
        } else if on == marks.len() {
            "All".to_owned()
        } else {
            format!("{on} Selected")
        }
    }

    /// `GraphsPanel.ChangeSelectedHistoricalData`: plots group `index`. A scale it has no data for
    /// falls back to the deepest one it has (`DataStreamLinesGraph.SetDataStream`).
    pub fn set_graphs_stream(&mut self, index: usize) {
        self.graphs_stream = index.min(self.world.data_logger.groups.len().saturating_sub(1));
        self.graphs_scale = self.graphs_scale.min(self.deepest_graphs_scale());
    }

    /// The deepest history scale of the plotted group that has data (0 when only the finest has).
    #[must_use]
    pub fn deepest_graphs_scale(&self) -> usize {
        let history = &self.world.data_logger.groups[self.graphs_stream_index()].history;
        (1..history.n_scales())
            .rev()
            .find(|depth| history.scale_has_data(*depth))
            .unwrap_or(0)
    }

    /// `scaleButtons[depth].interactable`: the finest scale always is, the others once the plotted
    /// group has data at that depth.
    #[must_use]
    pub fn graphs_depth_has_data(&self, depth: usize) -> bool {
        let history = &self.world.data_logger.groups[self.graphs_stream_index()].history;
        depth < history.n_scales() && (depth == 0 || history.scale_has_data(depth))
    }

    /// `TogglesDropdown.OnChange`: curve `index` of the plotted group switches on or off.
    pub fn toggle_graphs_curve(&mut self, index: usize) {
        let group = self.graphs_stream_index();
        let mut marks = self.graphs_curve_marks();
        let Some(mark) = marks.get_mut(index) else {
            return;
        };
        *mark = !*mark;
        if self.graphs_curves.len() <= group {
            self.graphs_curves.resize(group + 1, Vec::new());
        }
        self.graphs_curves[group] = marks;
    }

    /// `MyDropdown.OnPointerExit`: the list of a custom dropdown closes when the pointer is over
    /// neither the dropdown nor its list (`cursor` and `screen` in px at UI scale `scale`).
    pub fn close_dropdown_on_leave(&mut self, cursor: Vec2, screen: Vec2, scale: f32) {
        if self
            .dropdown_open
            .as_ref()
            .is_some_and(|open| open.leave_closes && !open.contains(cursor, screen, scale))
        {
            self.dropdown_open = None;
        }
    }

    /// `TMP_Dropdown.Show`: the list of `target` hangs under the dropdown at `anchor` (reference px).
    pub fn open_dropdown_list(&mut self, target: crate::ui::DropdownTarget, anchor: [f32; 4]) {
        // A second click on the dropdown closes its list (`Show` while shown is `Hide`); a custom
        // dropdown only keeps its template open (`MyDropdown.OnPointerClick`).
        if let Some(open) = self.dropdown_open.as_ref()
            && open.target == target
        {
            if !open.leave_closes {
                self.dropdown_open = None;
            }
            return;
        }
        self.dropdown_open = self
            .dropdown_choices(target)
            .map(|(choices, selected, style)| {
                let open = crate::dropdown::Open::new(target, anchor, choices, selected, style);
                match target {
                    crate::ui::DropdownTarget::GraphsData
                    | crate::ui::DropdownTarget::GraphsGene => open.leaving(),
                    crate::ui::DropdownTarget::GraphsCurves => {
                        open.with_checks(self.graphs_curve_marks())
                    }
                    _ => open,
                }
            });
    }

    /// A pick in the open list: the control takes the option and the list closes
    /// (`DropdownItem.OnPointerClick` -> `OnSelectItem`).
    pub fn pick_dropdown_list(&mut self, index: usize) {
        use crate::ui::DropdownTarget;
        // `TogglesDropdown`: an item switches its curve and the list stays open (the item stays
        // the selected one until the pointer leaves).
        if let Some(open) = self.dropdown_open.as_ref()
            && open.target == DropdownTarget::GraphsCurves
            && index < open.choices.len()
        {
            self.toggle_graphs_curve(index);
            let marks = self.graphs_curve_marks();
            if let Some(open) = self.dropdown_open.as_mut() {
                open.checked = Some(marks);
                open.tint = Some(index);
            }
            return;
        }
        let Some(open) = self.dropdown_open.take() else {
            return;
        };
        if index >= open.choices.len() {
            return;
        }
        if self.animator_dropdown_pick(open.target, index) {
            return;
        }
        match open.target {
            DropdownTarget::AnimatorPreset
            | DropdownTarget::AnimatorBase(_)
            | DropdownTarget::AnimatorInterpolation(_) => {}
            DropdownTarget::Zone(zone_index, field) => {
                let size = self.world.settings.independents.simulation_size;
                self.edit_zone(usize::from(zone_index), |zone, zones| {
                    crate::zone_editor::set_choice(zone, field, index, zones);
                    crate::zone_editor::cap_position(zone, size);
                });
            }
            DropdownTarget::Bibite(row_index, field) => {
                let zones: Vec<_> = self
                    .world
                    .zones
                    .zones
                    .iter()
                    .map(|zone| zone.config.0.clone())
                    .collect();
                if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(row_index)) {
                    crate::bibite_editor::set_choice(row, field, index, &zones);
                }
            }
            DropdownTarget::Placer(field) => {
                crate::bibite_editor::set_choice(&mut self.placer_options, field, index, &[]);
            }
            DropdownTarget::PelletMaterial => {
                self.tool_settings.material = if index == 1 {
                    bibites_core::pellet::MaterialKind::Meat
                } else {
                    bibites_core::pellet::MaterialKind::Plant
                };
            }
            DropdownTarget::ToolZone => {
                if let Some(id) = self.selected_tool_id() {
                    crate::tower_panel::set_zone(&mut self.world, id, index);
                    self.refresh_overlay(1.0);
                }
            }
            DropdownTarget::GraphsData => self.set_graphs_stream(index),
            // `BarGraph.UpdateSelectedData`.
            DropdownTarget::GraphsGene => {
                self.graphs_gene = index.min(bibites_core::genome::N_GENES - 1);
            }
            // `SpeciesTabManager.SelectComparedSpeciesFromDropdown`.
            DropdownTarget::SpeciesCompared => {
                if let Some((id, _)) = self.species_displayed().get(index) {
                    self.species_compared = Some(*id);
                    // `UpdateCompared`: the Brain tab marks the differences with it again.
                    self.brain_update_marks();
                }
            }
            DropdownTarget::Captured => self.pick_dropdown_choice(index as u32),
            // `NodeEditPanel.EditFunction`.
            DropdownTarget::NodeFunction => self.editor_brain_pick_function(index),
            DropdownTarget::Setting(_)
            | DropdownTarget::Modifier(_)
            | DropdownTarget::GraphsCurves => {}
        }
    }

    /// Whether the player switched the action warning off with its "do not show again" checkbox
    /// (`ActionWarning.doNotShowAgain`): kept in the user settings file, else for this run only.
    #[must_use]
    pub fn warning_off(&self, warning: crate::warnings::ActionWarning) -> bool {
        match &self.user_settings_path {
            Some(path) => {
                crate::user_settings::UserSettings::load(Some(path.clone())).warning_off(warning)
            }
            None => self.warnings_off.contains(&warning),
        }
    }

    /// `WarningHandle.Dismiss` with the box ticked: the warning is not shown again.
    pub(super) fn switch_warning_off(&mut self, warning: crate::warnings::ActionWarning) {
        match self.user_settings_path.clone() {
            Some(path) => {
                crate::user_settings::UserSettings::load(Some(path)).set_warning_off(warning, true);
            }
            None => {
                self.warnings_off.insert(warning);
            }
        }
    }

    /// "Reset Warnings" (`UserSettingsManager.ResetAllWarnings`): the warnings of
    /// `ActionWarnings.allInfoShown` are shown again.
    pub(super) fn reset_warnings(&mut self) {
        match self.user_settings_path.clone() {
            Some(path) => crate::user_settings::UserSettings::load(Some(path)).reset_warnings(),
            None => {
                for warning in crate::warnings::ALL_INFO_SHOWN {
                    self.warnings_off.remove(&warning);
                }
            }
        }
        self.last_action = "warnings reset".to_owned();
    }

    /// Executes the pending KILL confirmation.
    pub(super) fn confirm_pending(&mut self) {
        let Some(kind) = self.confirm_dialog.take() else {
            return;
        };
        // `WarningHandle.Dismiss`: a ticked box switches the warning off before its action runs.
        let ticked = std::mem::take(&mut self.confirm_do_not_show);
        if ticked && let Some(warning) = kind.warning() {
            self.switch_warning_off(warning);
        }
        match kind {
            ConfirmKind::KillSelected => self.kill_selected(),
            // `ChallengeTrackerPanel.RetryChallenge`: the same scenario and champion again.
            ConfirmKind::RestartChallenge if self.challenge_setup.is_some() => {
                self.restart_challenge();
            }
            ConfirmKind::RestartChallenge => self.start_local_challenge(),
            ConfirmKind::OverwriteSave(name) => self.save_as_to(&name),
            ConfirmKind::OverwriteScenario(name) => self.scenario_saver_write(&name),
            ConfirmKind::DeleteSave(path) => {
                self.delete_save_path(&path);
            }
            ConfirmKind::PruneSpecies(id) => self.species_actually_prune(id),
            ConfirmKind::KillHalf => {
                // The selection is left alone: a selected bibite that dies stays as a corpse, an
                // aborted egg ends it (`update_target`).
                let (killed, aborted) = self.world.kill_random_half();
                self.last_action =
                    format!("killed {killed} bibites, aborted {aborted} eggs (half)");
                self.refresh_overlay(1.0);
                // `UserActions.KillHalfBibites`: once a session (`triggeredThanos`).
                if !self.achievements.triggered_snap {
                    self.achievements.triggered_snap = true;
                    self.trigger_achievement("ACH_USER_SNAP");
                }
            }
            ConfirmKind::ClearDefaultBibites => {
                // `ActuallyDeleteAllBibites`: the rows go; bibites already spawned stay.
                if self.world.set_bibite_spawns(Vec::new()).is_ok() {
                    self.dyn_panel.open_items.retain(|item| item.0 != 2);
                    self.last_action = "removed all default bibites".to_owned();
                }
            }
            ConfirmKind::DeleteZone(index) => self.delete_zone(index),
            ConfirmKind::ClearZones => self.clear_zones(),
            ConfirmKind::DeleteAnimator(index) => self.delete_animator(index),
            ConfirmKind::ClearAnimators => self.clear_animators(),
            ConfirmKind::RemoveHalfPellets => {
                let removed = self.world.remove_random_half_pellets();
                self.last_action = format!("removed {removed} pellets (half)");
                self.refresh_overlay(1.0);
            }
        }
    }

    /// Sets the selected bibite's or egg's species tag (TAG editor control).
    pub fn set_selected_tag(&mut self, tag: &str) -> bool {
        if let Some(id) = self.selected_egg {
            let value = Some(tag).filter(|tag| !tag.is_empty());
            let applied = self.world.set_egg_species_tag(id, value);
            self.egg_tag_draft = tag.to_owned();
            self.last_action = format!("egg tag: {tag}");
            self.refresh_overlay(1.0);
            return applied;
        }
        let Some(id) = self.selected else {
            return false;
        };
        let applied = self.world.set_bibite_species_tag(id, Some(tag));
        self.tag_draft = tag.to_owned();
        self.last_action = format!("tag: {tag}");
        self.refresh_overlay(1.0);
        applied
    }

    /// Selects an egg (inspector/TAG target).
    pub fn select_egg(&mut self, id: bibites_core::ids::EggId) {
        if let Some(record) = self.world.eggs.get(id) {
            self.corpse_listener = false;
            self.multi = None;
            self.selected_tool = None;
            self.selected_zone = None;
            self.selected_autopan = false;
            self.tool_panel_open = false;
            self.selected_egg = Some(id);
            self.selected = None;
            self.selection = SelectionPanel::collect_egg(&self.world, id);
            self.status_bar_scale = self.selection.as_ref().map_or(1.0, |panel| panel.size);
            self.follow_selected = true;
            self.egg_tag_draft = record.meta.species_tag.clone().unwrap_or_default();
            self.last_action = format!("egg {id} selected");
            // `BiologyPanel.FillPanel`: an egg has no Biology panel; when that one is open it hands over to the Stats
            // panel (`OpenBibitePanel(StatsPanel)`).
            if self.inspector_open && self.inspector_tab == InspectorTab::Biology {
                self.open_bibite_panel(InspectorTab::Stats, false);
            }
        }
    }

    /// SAVE inspector button for eggs: writes the first egg entity.
    #[allow(dead_code)] // the dialog replaced the direct save
    pub(super) fn save_eggs(&mut self) {
        let egg = self
            .world
            .eggs
            .ids()
            .find_map(|id| self.world.egg_save(id).map(|save| (id, save)));
        let Some((id, save)) = egg else {
            self.last_action = "save egg: no eggs".to_owned();
            return;
        };
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("save egg failed: {error}");
            return;
        }
        // `SaveSystem.savedBibitePath`: single bibites and eggs go to `Bibites/`, not `Savefiles/`.
        let path = self.storage.bibites_dir().join(format!("egg-{id}.bb8"));
        match bibites_io::save_egg_entity(&path, &save) {
            Ok(()) => self.last_action = format!("saved egg to {}", path.display()),
            Err(error) => self.last_action = format!("save egg failed: {error}"),
        }
    }

    /// `SaveController.SaveBibiteOrEgg`: the Save Bibite dialog opens for the selected bibite or
    /// egg, named after its species; the game pauses and every control is blocked.
    pub(super) fn open_save_dialog(&mut self) {
        use crate::save_dialog::{DEFAULT_NAME, Target};
        let (target, species) = match (self.selected, self.selected_egg) {
            (Some(id), _) => (
                Target::Bibite(id),
                self.world.bibites.get(id).and_then(|r| r.meta.species),
            ),
            (None, Some(egg)) => (
                Target::Egg(egg),
                self.world.eggs.get(egg).and_then(|e| e.meta.species),
            ),
            (None, None) => {
                self.last_action = "save: no selection".to_owned();
                return;
            }
        };
        let (name, description) = species
            .and_then(|species| self.world.species.get(species))
            .map_or((DEFAULT_NAME.to_owned(), String::new()), |record| {
                (record.name(), record.description.clone())
            });
        self.begin_save_dialog(target, name, description, true);
    }

    /// `SaveBibiteDialogHandle.OpenDialog(defaultText, defaultDescription, allowSaved)`: the dialog opens, the game pauses and every control is blocked. Without
    /// `allowSaved` (a species' template, `SaveController.SaveTemplateOfBibite`) "Save as template" is switched on and cannot be changed; switching it on
    /// stores the player's choice like a click on it does (`saveAsTemplate.onValueChanged`).
    pub(crate) fn begin_save_dialog(
        &mut self,
        target: crate::save_dialog::Target,
        name: String,
        description: String,
        allow_saved: bool,
    ) {
        use crate::save_dialog::{Field, SaveDialog};
        if !allow_saved && !self.save_as_template {
            self.save_as_template = true;
            self.store_save_option("Save as template", true);
        }
        self.save_dialog = Some(SaveDialog {
            target,
            name,
            description,
            as_template: self.save_as_template,
            allow_saved,
            format_json: self.format_bibite_json,
            focus: Field::Name,
            previous_pause: self.paused,
            caret: crate::text_field::Caret {
                pos: usize::MAX,
                anchor: None,
            },
        });
        self.paused = true;
        self.accumulator = 0.0;
    }

    /// `SaveBibiteDialogHandle.CloseDialog`: the pause the dialog held ends.
    pub(super) fn close_save_dialog(&mut self) {
        if let Some(dialog) = self.save_dialog.take() {
            self.paused = dialog.previous_pause;
            self.accumulator = 0.0;
        }
    }

    /// The dialog's checkboxes keep the player's choice (`UserSettings.SaveBibiteAsTemplate`,
    /// `FormatBibiteJSON`): it persists to the viewer's user settings.
    pub(super) fn toggle_save_dialog_option(&mut self, which: u8) {
        let Some(dialog) = self.save_dialog.as_mut() else {
            return;
        };
        // A species' template is always saved as a template: its box is not interactable (`OpenDialog(allowSaved: false)`).
        if which == 0 && !dialog.allow_saved {
            return;
        }
        let (label, value) = if which == 0 {
            dialog.as_template = !dialog.as_template;
            self.save_as_template = dialog.as_template;
            ("Save as template", dialog.as_template)
        } else {
            dialog.format_json = !dialog.format_json;
            self.format_bibite_json = dialog.format_json;
            ("Format JSON", dialog.format_json)
        };
        self.store_save_option(label, value);
    }

    /// The player's choice of one of the dialog's checkboxes goes to the user settings file (`UserSettings.SaveBibiteAsTemplate`, `FormatBibiteJSON`).
    pub(super) fn store_save_option(&self, label: &str, value: bool) {
        if let Some(path) = self.user_settings_path.clone() {
            let mut settings = crate::user_settings::UserSettings::load(Some(path));
            if settings.flag(label) != value
                && let Some(index) = crate::user_settings::index_of(label)
            {
                settings.toggle(index);
            }
        }
    }

    /// Typing into the dialog: characters and Backspace edit the focused field, Enter breaks a line
    /// of the description, Ctrl + V pastes.
    pub(super) fn edit_save_dialog(&mut self, input: &FrameInput) {
        // Only an open dialog takes the typed characters and the clipboard.
        if self.save_dialog.is_none() {
            return;
        }
        let typed = std::mem::take(&mut self.typed);
        let pasted = if input.paste_tag {
            self.clipboard_in.take().unwrap_or_default()
        } else {
            String::new()
        };
        let keys = self.edit_keys(input);
        let Some(dialog) = self.save_dialog.as_mut() else {
            return;
        };
        dialog.type_text(&typed);
        dialog.type_text(&pasted);
        if input.backspace {
            dialog.backspace();
        }
        dialog.keys(crate::text_field::EditKeys {
            backspace: false,
            ..keys
        });
        if input.enter {
            dialog.enter();
        }
    }

    /// `SaveController.SaveDialogConfirmed`: a template goes to the templates folder (named and
    /// described by the dialog), a plain bibite or egg to the saved bibites folder with the version
    /// and description; the JSON is indented with "Format JSON".
    pub(super) fn confirm_save_dialog(&mut self) {
        use crate::save_dialog::Target;
        let Some(dialog) = self.save_dialog.clone() else {
            return;
        };
        if !dialog.can_save() {
            return;
        }
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("save failed: {error}");
            return;
        }
        let path = dialog.path(&self.storage.bibites_dir(), &self.storage.templates_dir());
        let result = if dialog.as_template {
            let source = match dialog.target {
                Target::Bibite(id) => self.world.bibite_template_source(id),
                Target::Species(id) => self.species_save_source(id),
                Target::Egg(id) => self.world.eggs.get(id).map(|egg| {
                    TemplateSource::new(
                        dialog.name.clone(),
                        egg.genome.clone(),
                        egg.meta.clone(),
                        egg.brain.clone(),
                    )
                }),
            };
            match source {
                Some(mut source) => {
                    source.name = dialog.name.clone();
                    bibites_io::save_template_source_described(
                        &path,
                        &source,
                        &dialog.description,
                        dialog.format_json,
                    )
                }
                None => Err(bibites_core::Error::invalid_data("nothing to save")),
            }
        } else {
            match dialog.target {
                Target::Bibite(id) => match self.world.bibite_save(id) {
                    Some(save) => bibites_io::save_bibite_entity_described(
                        &path,
                        &save,
                        GAME_VERSION,
                        &dialog.description,
                        dialog.format_json,
                    ),
                    None => Err(bibites_core::Error::invalid_data("nothing to save")),
                },
                // A species' template is only ever saved as a template (its box is locked on).
                Target::Species(_) => Err(bibites_core::Error::invalid_data("nothing to save")),
                Target::Egg(id) => match self.world.egg_save(id) {
                    Some(save) => bibites_io::save_egg_entity_described(
                        &path,
                        &save,
                        GAME_VERSION,
                        &dialog.description,
                        dialog.format_json,
                    ),
                    None => Err(bibites_core::Error::invalid_data("nothing to save")),
                },
            }
        };
        match result {
            Ok(()) => {
                self.last_action = format!("saved {}", path.display());
                if dialog.as_template {
                    // The Library and the template selector list it from now on.
                    self.template_names = std::cell::OnceCell::new();
                }
            }
            Err(error) => self.last_action = format!("save failed: {error}"),
        }
        self.close_save_dialog();
    }

    /// SAVE inspector button: entity save of the selected bibite.
    #[allow(dead_code)] // the dialog replaced the direct save
    pub(super) fn save_selected_entity(&mut self) {
        let Some(id) = self.selected else {
            self.last_action = "save: no selection".to_owned();
            return;
        };
        let Some(save) = self.world.bibite_save(id) else {
            self.last_action = "save: no entity".to_owned();
            return;
        };
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("save failed: {error}");
            return;
        }
        let path = self.storage.bibites_dir().join(format!("bibite-{id}.bb8"));
        match bibites_io::save_bibite_entity(&path, &save) {
            Ok(()) => self.last_action = format!("saved bibite to {}", path.display()),
            Err(error) => self.last_action = format!("save failed: {error}"),
        }
    }

    /// EDIT inspector button: export the selected bibite as a template.
    #[allow(dead_code)] // kept for the template-export path
    pub(super) fn save_selected_template(&mut self) {
        let Some(id) = self.selected else {
            self.last_action = "edit: no selection".to_owned();
            return;
        };
        let Some(template) = self.world.bibite_template_source(id) else {
            self.last_action = "edit: no template".to_owned();
            return;
        };
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("edit failed: {error}");
            return;
        }
        let path = self
            .storage
            .templates_dir()
            .join(format!("viewer-bibite-{id}.bb8template"));
        match bibites_io::save_template_source(&path, &template) {
            Ok(()) => self.last_action = format!("exported template {}", path.display()),
            Err(error) => self.last_action = format!("edit failed: {error}"),
        }
    }

    /// Saves the current world into the local storage saves directory.
    pub(super) fn save_world(&mut self, quick: bool) {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("save failed: {error}");
            return;
        }
        let mut contents = self.world.to_contents();
        // `SaveSystem` writes `Application.version` into every scene.
        contents.scene.version = GAME_VERSION.to_owned();
        if contents.scene.name.trim().is_empty() {
            contents.scene.name = "RUSTibites viewer".to_owned();
        }
        // `SceneScreenShotHandler.SaveScreenshotToZip`: every save carries a picture of the world as it is.
        contents.img_png = self.save_picture();
        if quick {
            match browser.quick_save(&contents) {
                Ok(path) => self.last_action = format!("quick saved {}", path.display()),
                Err(error) => self.last_action = format!("save failed: {error}"),
            }
            self.refresh_save_entries();
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs());
        let name = format!("viewer-{stamp}");
        match browser.save_world_with_list(&name, &contents, true, false) {
            Ok((path, rows)) => {
                self.save_entries = rows;
                self.last_action = format!("saved {}", path.display());
            }
            Err(error) => self.last_action = format!("save failed: {error}"),
        }
    }

    /// `SaveGamePanel.Save` (also the overwrite dialog's OK): the world and its picture go to `Savefiles/<name>.zip`.
    pub(crate) fn save_as_to(&mut self, name: &str) {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        let mut contents = self.world.to_contents();
        contents.scene.version = GAME_VERSION.to_owned();
        // `SceneScreenShotHandler.SaveScreenshotToZip`: every save carries a picture of the world as it is.
        contents.img_png = self.save_picture();
        match browser.save_world_with_list(name, &contents, true, false) {
            Ok((path, rows)) => {
                self.save_entries = rows;
                self.last_action = format!("saved as {}", path.display());
                // `SaveGamePanel.Save` (also the overwrite dialog's OK): `SaveWorld`, then `ClosePanel` - back to what was under it.
                self.panels.close(crate::ui::PanelKind::SaveGame);
            }
            Err(error) => self.last_action = format!("save-as failed: {error}"),
        }
    }

    pub(super) fn load_selected_save(&mut self) {
        let Some(entry) = self.save_entries.get(self.save_selected).cloned() else {
            self.last_action = "load: no rows".to_owned();
            return;
        };
        let path = entry.path.clone();
        self.load_save_path(&path);
    }

    pub(super) fn delete_selected_save(&mut self) {
        let Some(entry) = self.save_entries.get(self.save_selected).cloned() else {
            self.last_action = "delete: no rows".to_owned();
            return;
        };
        // `PopupManager.DisplayActionWarning`: once "do not show again" was ticked the action
        // runs at once.
        if self.warning_off(crate::warnings::ActionWarning::DeleteSaveFile) {
            self.delete_save_path(&entry.path);
            return;
        }
        self.confirm_do_not_show = false;
        self.confirm_dialog = Some(ConfirmKind::DeleteSave(entry.path));
        self.last_action = "confirm: delete save?".to_owned();
    }

    /// A pellet placer slider follows the cursor: "Pellet Size Factor" is a logarithmic slider from
    /// 0.1 to 1000 (default 1) and "Pellet Number" a whole-number one from 1 to 10
    /// (`PelletPlacer.pelletSize`, `pelletCount`).
    pub fn pellet_slide(&mut self, field: u8, track: (f32, f32), cursor_x: f32) {
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        let Some(x) = self.slider_x(cursor_x) else {
            return;
        };
        let fraction = ((x - track.0) / span).clamp(0.0, 1.0);
        match field {
            crate::placer_panel::PELLET_SIZE => {
                self.tool_settings.pellet_energy = crate::dyn_panel::value_range(
                    crate::dyn_panel::log(10.0, None),
                    0.1,
                    1000.0,
                    1.0,
                    fraction,
                )
                .clamp(0.1, 1000.0);
            }
            crate::placer_panel::PELLET_COUNT => {
                let count = crate::dyn_panel::value_range(
                    crate::dyn_panel::SliderMode::Int,
                    1.0,
                    10.0,
                    1.0,
                    fraction,
                );
                self.tool_settings.pellet_count = (count.round() as usize).clamp(1, 10);
            }
            _ => {}
        }
    }

    /// Applies a captured in-world Dynamics/Settings control to safe world
    /// settings (structural fields are staged with a status message).
    pub fn apply_world_captured_setting(
        &mut self,
        _key: &str,
        label: &str,
        value: crate::ui::ControlValue,
    ) {
        use crate::ui::ControlValue;
        use bibites_core::settings::{IndependentSettings, ScenarioSettings, SettingValue};
        let number = match value {
            ControlValue::Float(float) => Some(float),
            ControlValue::Integer(int) => Some(int as f32),
            ControlValue::Choice(choice) => Some(choice as f32),
            _ => None,
        };
        let flag = match value {
            ControlValue::Flag(flag) => Some(flag),
            ControlValue::Choice(choice) => Some(choice != 0),
            _ => None,
        };
        let label_lower = label.to_ascii_lowercase();
        let mut candidates: Vec<String> = Vec::new();
        for meta in ScenarioSettings::SETTINGS
            .iter()
            .chain(IndependentSettings::SETTINGS.iter())
        {
            let name = meta.label.to_ascii_lowercase();
            if label_lower.contains(&name) || name.contains(&label_lower) {
                candidates.push(meta.key.to_owned());
            }
        }
        if candidates.is_empty() {
            for (needle, key) in [
                ("biomass", "biomassDensity"),
                ("fertility", "pelletGrowth"),
                ("limit bibite", "limitBibiteBirth"),
                ("bibite limit", "bibiteLimit"),
                ("mutation", "backgroundMutationChance"),
            ] {
                if label_lower.contains(needle) {
                    candidates.push(key.to_owned());
                }
            }
        }
        if candidates.is_empty() {
            self.last_action = format!("no world setting matched: {label}");
            return;
        }
        let mut settings = self.world.settings.clone();
        let mut applied = false;
        for key in candidates {
            let attempts: Vec<SettingValue> = flag
                .map(SettingValue::Bool)
                .into_iter()
                .chain(number.map(SettingValue::Float))
                .chain(number.map(|value| SettingValue::Int(value as i32)))
                .collect();
            for attempt in attempts {
                if settings.independents.set_by_key(&key, attempt).is_some()
                    || settings.scenario.set_by_key(&key, attempt).is_some()
                {
                    applied = true;
                    break;
                }
            }
            if applied {
                break;
            }
        }
        if !applied {
            self.last_action = format!("setting rejected: {label}");
            return;
        }
        match self.world.apply_settings(settings) {
            Ok(()) => {
                self.last_action = format!("world setting applied: {label}");
                self.refresh_overlay(1.0);
            }
            Err(error) => self.last_action = format!("structural setting staged: {error}"),
        }
    }
}
