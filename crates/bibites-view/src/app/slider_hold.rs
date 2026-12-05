//! Where a slider's handle stands when a press takes it (`Slider.OnPointerDown`): a press on the handle keeps the pointer's offset from it,
//! one on the track moves the handle there. Each function answers for one kind of in-game slider with the handle's place on its track
//! (`0..=1`, `None` when the slider is gone); [`App::press_slider`] turns it into the offset the held slider keeps.

use super::App;
use crate::dyn_panel::fraction_range;

impl App {
    /// The handle of slider `field` of the selected tower.
    #[must_use]
    pub fn tool_slider_fraction(&self, field: u8) -> Option<f32> {
        let tool = self.world.tools.get(self.selected_tool_id()?)?;
        let sim_size = self.world.bounds.sim_size();
        Some(crate::tower_panel::fraction_of_tool(tool, field, sim_size))
    }

    /// The handle of a pellet placer slider.
    #[must_use]
    pub fn pellet_slider_fraction(&self, field: u8) -> Option<f32> {
        use crate::dyn_panel::{SliderMode, log};
        match field {
            crate::placer_panel::PELLET_SIZE => Some(fraction_range(
                log(10.0, None),
                0.1,
                1000.0,
                1.0,
                self.tool_settings.pellet_energy,
            )),
            crate::placer_panel::PELLET_COUNT => Some(fraction_range(
                SliderMode::Int,
                1.0,
                10.0,
                1.0,
                self.tool_settings.pellet_count as f32,
            )),
            _ => None,
        }
    }

    /// The handle of slider `field` of zone-like item `index` (a zone, a group, a group's template, an animator or the creator).
    #[must_use]
    pub fn zone_slider_fraction(&self, index: u16, field: u8) -> Option<f32> {
        use crate::zone_editor as ze;
        let size = self.world.settings.independents.simulation_size;
        let (info, value) = match ze::zone_ref(index) {
            ze::ZoneRef::Animator(_) | ze::ZoneRef::Creator => {
                self.animator_slider(index, field)?
            }
            ze::ZoneRef::Group(group) => (
                ze::group_slider_info(field)?,
                ze::group_value_of(self.world.zone_groups.get(group)?, field),
            ),
            ze::ZoneRef::Zone(_) | ze::ZoneRef::Template(_) => {
                let zone = self.zone_like(index)?;
                (
                    ze::slider_info(&zone, field, size)?,
                    ze::value_of(&zone, field),
                )
            }
        };
        Some(fraction_range(
            info.mode,
            info.min,
            info.max,
            info.default,
            value,
        ))
    }

    /// The handle of slider `field` of material block `kind`.
    #[must_use]
    pub fn material_slider_fraction(&self, kind: u8, field: u8) -> Option<f32> {
        use crate::zone_editor as ze;
        let material = ze::material_kind(kind);
        let info = ze::material_slider_info(material, field)?;
        let value = ze::material_value(self.world.settings.materials.get(material), field);
        Some(fraction_range(
            info.mode,
            info.min,
            info.max,
            info.default,
            value,
        ))
    }

    /// The handle of slider `field` of default bibite `index`.
    #[must_use]
    pub fn bibite_slider_fraction(&self, index: usize, field: u8) -> Option<f32> {
        let row = self.world.bibite_spawns.get(index)?;
        let info = crate::bibite_editor::slider_info(field)?;
        Some(fraction_range(
            info.mode,
            info.min,
            info.max,
            info.default,
            crate::bibite_editor::value_of(row, field),
        ))
    }
}
