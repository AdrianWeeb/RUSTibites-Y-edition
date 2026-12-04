//! The in-world Species panel: the lineage graph's chrome (`AncestralLineagePanel`: the top bar,
//! the graph view), the species tabs (`SpeciesTabManager`) and the Info tab (`SpeciesInfoPanel`)
//! with its actions - rename, notes, favourite, save, place, select, prune, parent and root.
//!
//! Prefab values (level2): the panel is the whole screen on (0.184) grey with a 50-high top bar
//! (the title centred: "Ancestral Lineage Graph -" in Liberation Sans 24, "N Recorded Species" and
//! " (M displayed)" in Roboto-Bold 24, all white; the 40 x 40 buttons Mesh, Tree, Settings and Exit
//! from x 1745 to 1895); the graph view is a navy (0, 0, 0.106) rectangle from (15, 50), 1895 x 1020;
//! the species panels hang from the overlay's top-left corner (15, 50). A selected species shows
//! the tab row (40 x 40 icon tabs at x 45, 95, 145, 195 and a close tab at 1161.69, a selected or
//! hovered tab rises 16 over the others, which sit half behind the panel) and one panel at a time;
//! the Info panel is 332 x 489.71, `base_icon` at 0.84 grey: the name row with its rename icon, the
//! species ID, the preview frame, the root and parent buttons, the six 35 x 35 buttons (favourite
//! toggle, save, place, select, prune, edit), the creation time, the generation, the member and
//! descendant counts and the notes field.
//!
//! The Genes tab (`SpeciesGenesPanel`, `GeneLineInfo`) is 379.52 wide: the species' name (Roboto-Bold
//! 20), the "Parent species:" row (its button and the distance to it as a percentage of the species
//! span, green Roboto-Bold 16), the "Compared species:" row (a dropdown of the species of the graph and
//! the gene distance to it) and the 35 genes in `geneSettings` order, 16.41 high at a 21.41 pitch: the
//! gene's name (LiberationSans 14, flexible), its value in the template (90 wide, right-aligned, 3
//! decimals) and the difference from the compared species (100 wide, centred, signed, in black whose
//! alpha follows the gene's contribution to speciation), with the gene's help and the difference's
//! breakdown as tooltips.
//!
//! The graph itself is still the simple depth / sibling plot (the game's tree and mesh views are
//! not drawn): the species are the nodes you click.

pub(crate) mod brain;
mod layout;
pub(crate) mod position;

use bibites_core::format::FloatValueFormat;
use bibites_core::genome::Gene;
use bibites_core::ids::SpeciesId;
use bibites_core::math::Vec2;
use bibites_core::species::{SpeciesListEntry, SpeciesRegistry};

use crate::app::{App, ConfirmKind, FrameInput};
use crate::tooltip::{self, Tip, TipRect};
use crate::ui::{
    ControlCommand, DropdownTarget, FontRole, Rgba, UiAction, UiAssets, UiDraw, UiFrame,
};

const WHITE: Rgba = [255, 255, 255, 255];
/// `AncestralLineagePanel`'s `Image`: (0.184).
const PANEL_GREY: Rgba = [47, 47, 47, 255];
/// The Info panel's labels and names: (0.149).
const INK: Rgba = [38, 38, 38, 255];
/// The Info panel's body lines.
const BLACK: Rgba = [0, 0, 0, 255];
/// The input fields' text: (50, 50, 50).
const FIELD_INK: Rgba = [50, 50, 50, 255];
/// The frames' tint: (0.84).
const FRAME_GREY: Rgba = [214, 214, 214, 255];
/// A disabled `Selectable`: `disabledColor` (0.784, 0.784, 0.784, 0.502).
const DISABLED: Rgba = [200, 200, 200, 128];

/// The overlay's top-left corner, where the species panels hang.
const OVERLAY: Vec2 = Vec2::new(15.0, 50.0);
/// A selected (or hovered) tab rises by this much (`TabsButton.verticalTravelOnSelection`).
const TAB_RISE: f32 = 11.0;
/// A tab's image at rest: 40 high, its middle 45 from the top of the screen (the `Tab Element`'s middle is 10 above the panel, the image
/// sits at `TabsButton.initialY` = -5 from it).
const TAB_REST: f32 = 45.0;
/// The Info tab's index.
pub const TAB_INFO: u8 = 0;
/// The Genes tab's index.
pub const TAB_GENES: u8 = 1;
/// The Brain tab's index.
const TAB_BRAIN: u8 = 2;
/// The Position tab's index (the last).
const TAB_POSITION: u8 = 3;

/// Hit ids (8950 - 8999).
const HIT_BACKDROP: u32 = 8950;
const HIT_BAR: u32 = 8951;
const HIT_TAB: u32 = 8960;
const HIT_CLOSE_TAB: u32 = 8965;
const HIT_PANEL: u32 = 8970;
const HIT_NAME: u32 = 8971;
const HIT_ROOT: u32 = 8972;
const HIT_PARENT: u32 = 8973;
const HIT_BUTTON: u32 = 8974;
const HIT_NOTES: u32 = 8981;
const HIT_BAR_BUTTON: u32 = 8985;
const HIT_GENES_PARENT: u32 = 8990;
const HIT_COMPARED: u32 = 8991;

/// The path every species-panel control's tooltip is keyed by.
const SCENE: &str = "UICanvas/MainUI/Layer2/AncestralLineagePanel/";

/// The species panel's text fields and Prune button state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The species name being typed (`speciesNameEditor`).
    pub name: Option<String>,
    /// The notes field has the keyboard; the text it started with (Escape restores it).
    pub notes: Option<String>,
    /// The Prune button after a favourite toggle (`SetFavorite` recomputes it with its own formula).
    pub prune_override: Option<bool>,
}

impl State {
    /// Whether a text field of the panel has the keyboard.
    #[must_use]
    pub fn typing(&self) -> bool {
        self.name.is_some() || self.notes.is_some()
    }
}

/// The Info panel's rectangles (reference px, `x, y, w, h`).
#[derive(Clone, Debug, PartialEq)]
pub struct InfoLayout {
    /// The panel.
    pub panel: [f32; 4],
    /// The name row (`Name Row` button; the whole row while the name is edited).
    pub name_row: [f32; 4],
    /// The name's text field (while it is edited).
    pub name_field: [f32; 4],
    /// The rename icon at the end of the row.
    pub rename_icon: [f32; 4],
    /// The format warning icon (shown while the typed name is wrong).
    pub warning_icon: [f32; 4],
    /// The "Species ID:" row.
    pub id_row: [f32; 4],
    /// The ID's text (after the label).
    pub id_value: [f32; 4],
    /// The preview frame.
    pub preview: [f32; 4],
    /// "Root species:" row.
    pub root_title: [f32; 4],
    /// "Parent species:" row.
    pub parent_title: [f32; 4],
    /// The root species button.
    pub root_button: [f32; 4],
    /// The parent species button (the "None" text takes its place without a parent).
    pub parent_button: [f32; 4],
    /// Favourite, save, place, select, prune, edit.
    pub buttons: [[f32; 4]; 6],
    /// Time of creation, generation, alive members, alive descendants.
    pub lines: [[f32; 4]; 4],
    /// "Notes:".
    pub notes_label: [f32; 4],
    /// The notes field.
    pub notes: [f32; 4],
}

/// A tab's icon rectangle: `0..=3` the Info, Genes, Brain and Position tabs. `raised` for the selected or hovered one (`TabsButton`: the
/// image goes from `initialY` to `initialY + verticalTravelOnSelection`, 11 higher).
#[must_use]
pub fn tab_rect(index: u8, raised: bool) -> [f32; 4] {
    let centre_y = if raised {
        TAB_REST - TAB_RISE
    } else {
        TAB_REST
    };
    [
        OVERLAY.x + 30.0 + f32::from(index) * 50.0 - 20.0,
        centre_y - 20.0,
        40.0,
        40.0,
    ]
}

/// The close tab's icon rectangle over a panel `panel_width` wide: `Species Tabs` stretches over the panel (a `HorizontalLayoutGroup` with 10 of
/// padding on each side and a flexible spacer before the last tab), so the tab ends 10 before the panel's right edge. It always sits raised
/// (its image's `localPosition` is (0, 6)).
#[must_use]
pub fn close_tab_rect(panel_width: f32) -> [f32; 4] {
    [
        OVERLAY.x + panel_width - 30.0 - 20.0,
        TAB_REST - TAB_RISE - 20.0,
        40.0,
        40.0,
    ]
}

/// A top bar button: `0` Mesh, `1` Tree, `2` Settings, `3` Exit.
#[allow(dead_code)]
#[must_use]
pub fn bar_button(index: usize) -> [f32; 4] {
    bar_button_in(index, 1920.0)
}

/// A top bar button on a canvas `canvas_width` reference px wide: `TopRight` is anchored to the bar's right edge, so the buttons keep to it.
#[must_use]
pub fn bar_button_in(index: usize, canvas_width: f32) -> [f32; 4] {
    [
        canvas_width - 175.0 + index as f32 * 50.0 - 20.0,
        5.0,
        40.0,
        40.0,
    ]
}

/// The top bar's title: `LiberationSans SDF - Fallback`, 24, bold style (TMP widens the regular atlas), white.
const TITLE_FONT: &str = "LiberationSans SDF - Fallback +bold";

/// `Roboto-Regular SDF` in TMP's bold style (the labels called `Title`, the gene values): synthetic bold on the regular face.
const SEMIBOLD: &str = "Roboto-Regular SDF +bold";

/// A text run in [`SEMIBOLD`].
fn semibold(frame: &mut UiFrame, text: impl Into<String>, pos: Vec2, px: f32, color: Rgba) {
    frame.draws.push(UiDraw::Text {
        font: Some(SEMIBOLD.to_owned()),
        text: text.into(),
        pos,
        px,
        color,
        role: FontRole::Body,
    });
}

fn contains(rect: [f32; 4], point: Vec2) -> bool {
    point.x >= rect[0]
        && point.x < rect[0] + rect[2]
        && point.y >= rect[1]
        && point.y < rect[1] + rect[3]
}

// ------------------------------------------------------------------------------ app side

impl App {
    /// The species whose panels show (`SpeciesTabManager.targetSpecies`).
    #[must_use]
    pub fn species_info_entry(&self) -> Option<&SpeciesListEntry> {
        let id = self.species_info?;
        self.lineage_species.iter().find(|entry| entry.id == id)
    }

    /// The picture of species `id`'s procedural bibite (`BibiteGenePreviewer` of the template's genes), `size`
    /// canvas units across, rendered at `pixels_per_unit` screen pixels per unit; `None` without the game's
    /// sprites or the species.
    #[must_use]
    pub fn species_picture(
        &self,
        id: SpeciesId,
        style: crate::preview::PreviewStyle,
        size: [f32; 2],
        pixels_per_unit: f32,
    ) -> Option<std::sync::Arc<crate::ui::UiTexture>> {
        let assets = self.assets.as_ref()?;
        let record = self.world.species.get(id)?;
        let request = crate::preview::PreviewRequest {
            genome: &record.template.genome,
            size: None,
            style,
            procedural: self.procedural_size,
            picture: size,
            pixels_per_unit,
        };
        self.previews.get(assets, &request)
    }

    /// Makes the pictures of these species ([`App::species_picture`]'s arguments) in parallel, ahead of the frame that draws them.
    pub fn warm_species_pictures(
        &self,
        wanted: &[(SpeciesId, crate::preview::PreviewStyle, [f32; 2], f32)],
    ) {
        let Some(assets) = self.assets.as_ref() else {
            return;
        };
        let requests: Vec<crate::preview::PreviewRequest<'_>> = wanted
            .iter()
            .filter_map(|(id, style, size, pixels_per_unit)| {
                let record = self.world.species.get(*id)?;
                Some(crate::preview::PreviewRequest {
                    genome: &record.template.genome,
                    size: None,
                    style: *style,
                    procedural: self.procedural_size,
                    picture: *size,
                    pixels_per_unit: *pixels_per_unit,
                })
            })
            .collect();
        self.previews.warm(assets, &requests);
    }

    /// `SpeciesPanel.SelectAndFocusSpecies`: the panels show `id` (`None` hides them, with the
    /// text fields), and the graph highlights its node.
    pub fn select_species_info(&mut self, id: Option<SpeciesId>) {
        self.species_commit_edit();
        self.species_ui = State::default();
        self.species_info = id;
        let Some(id) = id else {
            self.species_compared = None;
            self.position = None;
            self.brain = None;
            return;
        };
        // `SpeciesTabManager.SelectSpecies` fills every panel, the Position tab's slider keeping its value.
        self.position_fill(id);
        self.brain_fill(id);
        // `SelectSpecies`: the shown species is compared with its parent, or with itself.
        self.species_compared = Some(
            self.lineage_species
                .iter()
                .find(|entry| entry.id == id)
                .and_then(|entry| entry.parent)
                .unwrap_or(id),
        );
        // `SelectToCompareSpecies` -> `brainPanel.UpdateCompared`: the differences with it are marked.
        self.brain_update_marks();
        if let Some(index) = self.lineage_species.iter().position(|entry| entry.id == id) {
            self.species_selected = index;
        }
        if let Some(tree) = &self.lineage {
            self.lineage_selected = tree.nodes.iter().position(|node| node.id == id);
        }
    }

    /// Ends the text field that has the keyboard (`TMP_InputField.onEndEdit`): a typed name is
    /// applied when it has the game's format and dropped otherwise; the notes were saved as typed.
    pub fn species_commit_edit(&mut self) {
        self.species_ui.notes = None;
        let Some(text) = self.species_ui.name.take() else {
            return;
        };
        if let Some(id) = self.species_info
            && self.world.species.rename(id, &text)
        {
            self.refresh_species_list();
            self.last_action = format!("species renamed to {text}");
        }
    }

    /// Escape in a text field: the name is dropped, the notes go back to what they were
    /// (`TMP_InputField.restoreOriginalTextOnEscape`). `false` when no field had the keyboard.
    pub fn species_cancel_edit(&mut self) -> bool {
        if self.species_ui.name.take().is_some() {
            return true;
        }
        if let Some(original) = self.species_ui.notes.take() {
            if let Some(id) = self.species_info {
                self.world.species.set_description(id, &original);
                self.refresh_species_list();
            }
            return true;
        }
        false
    }

    /// Typing into the name or notes field: characters, Backspace, Enter (submits the name, a new
    /// line in the notes) and Ctrl + V; consumes what it takes.
    pub fn species_edit_typing(&mut self, input: &FrameInput) {
        if !self.species_ui.typing() {
            return;
        }
        let typed = std::mem::take(&mut self.typed);
        let pasted = if input.paste_tag {
            self.clipboard_in.take().unwrap_or_default()
        } else {
            String::new()
        };
        if self.species_ui.name.is_some() {
            let keys = self.edit_keys(input);
            if self.edit_caret_owner != 3 {
                self.edit_caret_owner = 3;
                self.edit_caret =
                    crate::text_field::Caret::at_end(self.species_ui.name.as_deref().unwrap_or(""));
            }
            let typed = format!("{typed}{pasted}");
            if let Some(name) = self.species_ui.name.as_mut() {
                crate::text_field::edit(name, &mut self.edit_caret, &typed, usize::MAX, keys);
            }
            if input.enter {
                self.species_commit_edit();
            }
            return;
        }
        let Some(id) = self.species_info else {
            return;
        };
        let Some(entry) = self.species_info_entry() else {
            return;
        };
        let mut text = entry.description.clone();
        let before = text.clone();
        let keys = self.edit_keys(input);
        if self.edit_caret_owner != 8 {
            self.edit_caret_owner = 8;
            self.edit_caret = crate::text_field::Caret::at_end(&text);
        }
        let typed = format!("{typed}{pasted}");
        crate::text_field::edit(&mut text, &mut self.edit_caret, &typed, usize::MAX, keys);
        if input.enter {
            self.edit_caret.clamp(&text);
            self.edit_caret.insert_newline(&mut text);
        }
        if text != before {
            self.world.species.set_description(id, &text);
            self.refresh_species_list();
        }
    }

    /// The species of the graph by name (`SpeciesPanel.displayedSpecies`), what the compared
    /// dropdown lists.
    #[must_use]
    pub fn species_displayed(&self) -> Vec<(SpeciesId, String)> {
        self.lineage_view
            .displayed()
            .into_iter()
            .map(|id| {
                let name = self
                    .lineage_species
                    .iter()
                    .find(|entry| entry.id == id)
                    .map_or_else(String::new, |entry| entry.name.clone());
                (id, name)
            })
            .collect()
    }

    /// The canvas the panels are drawn on, in reference px: the window over the UI scale (what `emit` is given as `width / scale`).
    #[must_use]
    pub fn lineage_canvas(&self) -> [f32; 2] {
        let scale = UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        [self.camera.screen.x / scale, self.camera.screen.y / scale]
    }

    /// The lineage window stretches with the canvas (`LineageView` is anchored to all four sides): when the window changes shape the view follows,
    /// the tree is placed again for it and the mesh is made again (`RectTransformChangeHandler`).
    pub fn sync_lineage_canvas(&mut self) {
        let canvas = self.lineage_canvas();
        if self.lineage_view.set_canvas(canvas)
            && self.lineage_view.mesh_mode
            && self.lineage_view.mesh.built
        {
            self.rebuild_lineage_view();
        }
    }

    /// The recorded species as the lineage tree needs them (`LineageTreePanel.BuildTree`'s input).
    #[must_use]
    pub fn lineage_infos(&self) -> Vec<crate::lineage_tree::SpeciesInfo> {
        self.lineage_species
            .iter()
            .map(|entry| crate::lineage_tree::SpeciesInfo {
                id: entry.id,
                parent: entry.parent,
                root: entry.root,
                name: entry.name.clone(),
                favorite: entry.favorite,
                apparition: entry.total_index_of_apparition,
                disappearance: entry.total_index_of_disappearance,
                points_present: entry.n_points_present,
            })
            .collect()
    }

    /// The view that shows is laid out afresh with the current options (`LineageTreePanel.BuildTree` for the tree,
    /// `LineageMeshPanel.ResetState` + `GenerateMesh` for the mesh).
    pub fn rebuild_lineage_view(&mut self) {
        self.sync_lineage_canvas();
        let settings = self.lineage_tree_settings();
        if self.lineage_view.mesh_mode {
            // The shapes start from what the species have now: the members are counted again first (the registry keeps
            // its counts at the tick boundary, and a world that was just loaded or is paused has not had one).
            self.world.reconcile_species_counts();
            let now = self.world.species_points_now();
            self.lineage_view
                .rebuild_mesh(&self.world.species, &now, settings);
        } else {
            let infos = self.lineage_infos();
            self.lineage_view.rebuild(&infos, settings);
        }
    }

    /// `SpeciesPanel.SelectPanel(tree)`: the Mesh and Tree buttons. The view goes back to its first place (`ResetView`),
    /// the Settings panel shows the options of the view, and the species that was selected stays selected.
    pub fn lineage_select_panel(&mut self, tree: bool) {
        // `ResetView` runs before the panels switch: with the view that is leaving (its zoom, its limits and its content).
        self.lineage_view.reset_view();
        self.lineage_view.mesh_mode = !tree;
        self.lineage_settings_scroll = 0.0;
        self.rebuild_lineage_view();
        self.last_action = format!("lineage {}", if tree { "tree" } else { "mesh" });
    }

    /// "Effective Species Span" (`GlobalLineageManager.usedSpeciesSpan`).
    #[must_use]
    pub fn lineage_effective_span(&self) -> f32 {
        self.world.species.current_used_span(&self.world.settings)
    }

    /// A toggle of the Settings panel: the user setting flips and the tree is built again
    /// (`UpdateHideExtinctLineages`, `UpdateShowFavorites`, `UpdateScaleImportantSpecies`); a species that is not
    /// drawn any more leaves the species panels.
    pub fn lineage_toggle_option(&mut self, option: crate::lineage_settings::LineageOption) {
        use crate::lineage_settings::LineageOption;
        // Without a settings file the options are kept for this run.
        if self.user_settings_path.is_none() && self.lineage_options.is_none() {
            self.lineage_options = Some(self.lineage_tree_settings());
        }
        if let Some(options) = self.lineage_options.as_mut() {
            match option {
                LineageOption::HideExtinct => options.hide_extinct = !options.hide_extinct,
                LineageOption::ShowFavorites => options.show_favorites = !options.show_favorites,
                LineageOption::ScaleSpecies => options.scale_species = !options.scale_species,
            }
        } else {
            let mut settings =
                crate::user_settings::UserSettings::load(self.user_settings_path.clone());
            if let Some(index) = crate::user_settings::index_of(option.label()) {
                settings.toggle(index);
            }
        }
        let shown = self.species_info;
        self.rebuild_lineage_view();
        if option != LineageOption::ScaleSpecies
            && let Some(id) = shown
            && !self.lineage_view.shows(id)
        {
            self.select_species_info(None);
        }
        self.last_action = format!("{} toggled", option.label());
    }

    /// The tree's three options (`LineagePanelSettingsManager`'s user settings).
    #[must_use]
    pub fn lineage_tree_settings(&self) -> crate::lineage_tree::TreeSettings {
        if let Some(options) = self.lineage_options {
            return options;
        }
        let settings = crate::user_settings::UserSettings::load(self.user_settings_path.clone());
        crate::lineage_tree::TreeSettings {
            hide_extinct: settings.flag("Hide Extinct Lineages"),
            show_favorites: settings.flag("Show Favorited Lineages"),
            scale_species: settings.flag("Scale Important Species"),
        }
    }

    /// The tree's window takes the wheel (Ctrl zooms, Shift scrolls sideways), the right button (a drag
    /// pans) and the scroll bars (`LineageWindow.Update`, `AncestralLineageScroll`).
    pub fn lineage_input(&mut self, input: &FrameInput) {
        use crate::lineage_view::{
            Drag, WHEEL_ZOOM, handle_rect, horizontal_track, vertical_track,
        };
        // The window loop hands the panel what the pointer really did (see `App::lineage_raw`).
        let raw = self.lineage_raw.take();
        let merged;
        let input = match raw {
            Some(raw) => {
                merged = FrameInput {
                    wheel: raw.wheel,
                    primary_down: raw.primary_down,
                    primary_pressed: raw.primary_pressed,
                    primary_released: raw.primary_released,
                    secondary_down: raw.secondary_down,
                    ctrl_down: raw.ctrl_down,
                    right_ctrl_down: raw.right_ctrl_down,
                    shift_down: raw.shift_down,
                    cursor: raw.cursor,
                    ..*input
                };
                &merged
            }
            None => input,
        };
        // `LineageWindow.Update` / `AncestralLineageScroll.OnScroll` test both Control keys (`KeyCode` 305 and 306).
        let ctrl = input.ctrl_down || input.right_ctrl_down;
        // A dialog's screen blocker keeps the wheel and the drags from the view under it (the Save dialog opens over this panel).
        let live = self.panels.is_open(crate::ui::PanelKind::Lineage)
            && self.lineage_view.built()
            && self.confirm_dialog.is_none()
            && self.save_dialog.is_none();
        if !live {
            self.lineage_view.drag = Drag::None;
            return;
        }
        let s = UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        self.sync_lineage_canvas();
        let cursor = [input.cursor.x / s, input.cursor.y / s];
        let inside = |rect: [f32; 4]| {
            cursor[0] >= rect[0]
                && cursor[1] >= rect[1]
                && cursor[0] < rect[0] + rect[2]
                && cursor[1] < rect[1] + rect[3]
        };
        let g = self.lineage_view.geometry();
        let view = g.view;
        let settings_panel = crate::lineage_settings::panel(self.lineage_canvas()[0]);
        let over_settings = self.lineage_settings_open && inside(settings_panel);
        self.lineage_settings_input(input, cursor, over_settings);
        // The wheel: with Ctrl and no Shift it zooms (anywhere), else it scrolls the content under the pointer.
        if input.wheel != 0.0 && !over_settings {
            if ctrl && !input.shift_down {
                self.lineage_view.zoom_by(input.wheel * WHEEL_ZOOM);
            } else if !ctrl && inside(view) {
                self.lineage_view.scroll(input.wheel, input.shift_down);
            }
        }
        // The right button drags the content (`AncestralLineageScroll` hands it to the ScrollRect as a left one).
        let right = input.secondary_down;
        match self.lineage_view.drag {
            Drag::Pan(last) if right => {
                self.lineage_view
                    .pan(cursor[0] - last[0], cursor[1] - last[1]);
                self.lineage_view.drag = Drag::Pan(cursor);
            }
            Drag::Pan(_) => self.lineage_view.drag = Drag::None,
            Drag::None if right && !self.lineage_right_was_down && inside(view) => {
                self.lineage_view.drag = Drag::Pan(cursor);
            }
            _ => {}
        }
        self.lineage_right_was_down = right;
        // The scroll bars: a press on the handle grabs it, a press on the track pages towards the pointer.
        let (horizontal, vertical) = self.lineage_view.bars();
        let tracks = [
            (false, horizontal_track(g), g.horizontal, horizontal),
            (true, vertical_track(g), g.vertical, vertical),
        ];
        if input.primary_pressed {
            for (is_vertical, track, shown, bar) in tracks {
                if !shown || !inside(track) {
                    continue;
                }
                let handle = handle_rect(track, bar, is_vertical);
                if inside(handle) {
                    let grab = if is_vertical {
                        (cursor[1] - handle[1]) / handle[3].max(1.0)
                    } else {
                        (cursor[0] - handle[0]) / handle[2].max(1.0)
                    };
                    self.lineage_view.drag = if is_vertical {
                        Drag::VerticalBar(grab)
                    } else {
                        Drag::HorizontalBar(grab)
                    };
                } else {
                    // `Scrollbar.ClickRepeat`: a page of the handle's size towards the pointer.
                    let before = if is_vertical {
                        cursor[1] < handle[1]
                    } else {
                        cursor[0] < handle[0]
                    };
                    let towards = if is_vertical == before { 1.0 } else { -1.0 };
                    self.lineage_view
                        .set_bar(is_vertical, bar.value + towards * bar.size);
                }
            }
        }
        let drag = self.lineage_view.drag;
        if let Drag::VerticalBar(grab) | Drag::HorizontalBar(grab) = drag {
            if input.primary_down {
                let is_vertical = matches!(drag, Drag::VerticalBar(_));
                let (track, bar) = if is_vertical {
                    (vertical_track(g), vertical)
                } else {
                    (horizontal_track(g), horizontal)
                };
                let sliding = crate::lineage_view::sliding_area(track);
                let along = if is_vertical { sliding[3] } else { sliding[2] };
                let room = along * (1.0 - bar.size);
                // The handle is 10 longer than the part of the sliding area it covers, at both ends.
                let length = along * bar.size;
                if room > 0.0 {
                    let value = if is_vertical {
                        // The handle's top follows the cursor; the vertical bar's 0 is at the bottom.
                        let top = cursor[1] - grab * (length + 20.0) + 10.0;
                        (sliding[1] + sliding[3] - length - top) / room
                    } else {
                        let left = cursor[0] - grab * (length + 20.0) + 10.0;
                        (left - sliding[0]) / room
                    };
                    self.lineage_view.set_bar(is_vertical, value);
                }
            } else {
                self.lineage_view.drag = Drag::None;
            }
        }
    }

    /// The Settings panel's scroll view: the wheel over it and its bar (`ScrollRect`, vertical, clamped, 35 a notch).
    fn lineage_settings_input(&mut self, input: &FrameInput, cursor: [f32; 2], over: bool) {
        use crate::lineage_settings::{PANEL, bar_track, layout, panel};
        use crate::lineage_view::{BarState, SCROLL_SENSITIVITY, handle_rect};
        if !self.lineage_settings_open {
            self.lineage_settings_grab = None;
            return;
        }
        // The mesh view has no "Lineage Tree" group (`ShowSettingsOfType`).
        let column = layout(!self.lineage_view.mesh_mode);
        let max = column.max_scroll();
        let bar_track = bar_track(panel(self.lineage_canvas()[0]));
        if over && input.wheel != 0.0 && !input.ctrl_down {
            self.lineage_settings_scroll =
                (self.lineage_settings_scroll - input.wheel * SCROLL_SENSITIVITY).clamp(0.0, max);
        }
        self.lineage_settings_scroll = self.lineage_settings_scroll.clamp(0.0, max);
        if max <= 0.0 {
            self.lineage_settings_grab = None;
            return;
        }
        // The bar counts from its top; the shared handle helper from the bottom.
        let size = (PANEL[3] / column.height).clamp(0.0, 1.0);
        let value = (self.lineage_settings_scroll / max).clamp(0.0, 1.0);
        let handle = handle_rect(
            bar_track,
            BarState {
                value: 1.0 - value,
                size,
            },
            true,
        );
        let inside = |rect: [f32; 4]| {
            cursor[0] >= rect[0]
                && cursor[1] >= rect[1]
                && cursor[0] < rect[0] + rect[2]
                && cursor[1] < rect[1] + rect[3]
        };
        if input.primary_pressed && inside(bar_track) {
            if inside(handle) {
                self.lineage_settings_grab = Some((cursor[1] - handle[1]) / handle[3].max(1.0));
            } else {
                // A page towards the pointer.
                let towards = if cursor[1] < handle[1] { -1.0 } else { 1.0 };
                self.lineage_settings_scroll =
                    (self.lineage_settings_scroll + towards * size * column.height).clamp(0.0, max);
            }
        }
        if let Some(grab) = self.lineage_settings_grab {
            if input.primary_down {
                let sliding_top = bar_track[1] + 10.0;
                let sliding_h = bar_track[3] - 20.0;
                let room = sliding_h * (1.0 - size);
                if room > 0.0 {
                    let top = cursor[1] - grab * (sliding_h * size + 20.0) + 10.0;
                    let value = ((top - sliding_top) / room).clamp(0.0, 1.0);
                    self.lineage_settings_scroll = value * max;
                }
            } else {
                self.lineage_settings_grab = None;
            }
        }
    }

    /// Rebuilds the cached species list after a change of the registry.
    fn refresh_species_list(&mut self) {
        self.lineage_species = self.world.species.species_list();
    }

    /// `SpeciesInfoPanel.SetFavorite`.
    pub fn species_set_favorite(&mut self) {
        let Some(entry) = self.species_info_entry() else {
            return;
        };
        let (id, favorite) = (entry.id, !entry.favorite);
        self.world.species.set_favorite(id, favorite);
        self.refresh_species_list();
        // The handler recomputes the Prune button with its own formula: `!absoluteKeep && there are
        // members && it disappeared once` (`FillPanel` asks for no member instead). The registry
        // keeps no disappearance index and a species that disappeared has no member, so the button
        // ends up disabled until the panel is filled again.
        self.species_ui.prune_override = Some(false);
        self.last_action = format!("species favorite: {favorite}");
    }

    /// Whether the Prune button can be pressed (`SpeciesInfoPanel.FillPanel`).
    #[must_use]
    pub fn species_can_prune(&self) -> bool {
        match (self.species_ui.prune_override, self.species_info) {
            (Some(enabled), _) => enabled,
            (None, Some(id)) => self.world.species.can_prune(id),
            (None, None) => false,
        }
    }

    /// `SpeciesInfoPanel.PruneSpecies`: the warning first (unless it was switched off).
    pub fn species_prune(&mut self) {
        let Some(id) = self.species_info else {
            return;
        };
        if !self.species_can_prune() {
            return;
        }
        if self.warning_off(crate::warnings::ActionWarning::PruneSpecies) {
            self.species_actually_prune(id);
            return;
        }
        self.confirm_do_not_show = false;
        self.confirm_dialog = Some(ConfirmKind::PruneSpecies(id));
        self.last_action = "confirm: prune species?".to_owned();
    }

    /// `SpeciesInfoPanel.ActuallyPruneSpecies`: the species leaves the tree, its data merge into
    /// its parent's, and that one is selected.
    pub fn species_actually_prune(&mut self, id: SpeciesId) {
        // `PruneSpeciesFromTree`: a species with more points than the prune limit stays, and the panel
        // selects whichever species the call returns.
        let merged = self.world.prune_species(id);
        self.lineage = Some(self.world.species.lineage_tree());
        self.refresh_species_list();
        // `SpeciesPanel.OnSpeciesPruned`: the tree is built again (and fits the view again), or the mesh is made again.
        self.rebuild_lineage_view();
        self.lineage_selected = None;
        self.species_selected = self
            .species_selected
            .min(self.lineage_species.len().saturating_sub(1));
        self.select_species_info(merged);
        self.last_action = "species pruned".to_owned();
    }

    /// `SpeciesTabManager.SelectParent`.
    pub fn species_select_parent(&mut self) {
        if let Some(parent) = self.species_info_entry().and_then(|entry| entry.parent) {
            self.select_species_info(Some(parent));
        }
    }

    /// `SpeciesTabManager.SelectRoot`.
    pub fn species_select_root(&mut self) {
        if let Some(root) = self.species_info_entry().map(|entry| entry.root) {
            self.select_species_info(Some(root));
        }
    }

    /// `SpeciesInfoPanel.PlaceSpecies`: the panel closes and the bibite placer starts with the
    /// species' template.
    pub fn species_place(&mut self) {
        let Some(id) = self.species_info else {
            return;
        };
        let Some(source) = self.species_template_source(id) else {
            return;
        };
        self.panels.close(crate::ui::PanelKind::Lineage);
        self.lineage_settings_open = false;
        self.start_bibite_placer_with(source);
    }

    /// `SpeciesInfoPanel.SaveSpecies`: the species' template goes through the Save Bibite dialog (`SaveController.SaveTemplateOfBibite`): it opens on the
    /// species' name and notes with "Save as template" on and locked, and its Save writes `Bibites/Templates/<name>.bb8template` (the folder the Library
    /// lists) with the typed description and the generation of the species' first specimen.
    pub fn species_save(&mut self) {
        let Some(id) = self.species_info else {
            return;
        };
        // A click on a button ends the edit of a text field (`onEndEdit`): the dialog starts from the name and the notes as they stand.
        self.species_commit_edit();
        let Some(record) = self.world.species.get(id) else {
            return;
        };
        // `template.description = species.description`: the dialog's defaults are the template's name (the species') and that description.
        let (name, description) = (record.name(), record.description.clone());
        self.begin_save_dialog(
            crate::save_dialog::Target::Species(id),
            name,
            description,
            false,
        );
    }

    /// The template the Save dialog writes for species `id`: the species' template with the generation of its first specimen
    /// (`template.generation = generationOfFirstSpecimen`); the dialog's Save gives it the typed name and description.
    pub(crate) fn species_save_source(
        &self,
        id: SpeciesId,
    ) -> Option<bibites_core::world::TemplateSource> {
        let mut source = self.species_template_source(id)?;
        source.meta.generation = self.world.species.get(id)?.generation_of_first_specimen;
        Some(source)
    }

    /// The template of species `id` as a spawnable source (`Species.template`).
    fn species_template_source(
        &self,
        id: SpeciesId,
    ) -> Option<bibites_core::world::TemplateSource> {
        let record = self.world.species.get(id)?;
        let name = format!("{}.bb8template", record.name());
        let meta = bibites_core::genome::GenomeMeta::default();
        Some(bibites_core::world::TemplateSource::new(
            name,
            record.template.genome.clone(),
            meta,
            record.template.brain.clone(),
        ))
    }
}

// ------------------------------------------------------------------------------ the Genes tab

/// One line of the Genes tab (`GeneLineInfo`).
#[derive(Clone, Debug, PartialEq)]
pub struct GeneRow {
    /// `GeneSetting.Name`.
    pub name: &'static str,
    /// `GeneSetting.HelperText`.
    pub help: &'static str,
    /// The template's value (3 decimals).
    pub value: String,
    /// The signed difference from the compared species, `(+0.123)`; empty when they are equal.
    pub difference: String,
    /// `|difference| / maxValue / span` (0 when equal): the gene's contribution to speciation.
    pub contribution: f32,
    /// The black of the difference text, as an alpha (`UpdateDifferenceColor`); `None` keeps the
    /// prefab's (42, 42, 42).
    pub alpha: Option<f32>,
    /// The difference's tooltip text (empty when they are equal).
    pub breakdown: String,
}

/// `Mathf.Approximately`.
fn approximately(a: f32, b: f32) -> bool {
    (b - a).abs() < (1e-6 * a.abs().max(b.abs())).max(f32::MIN_POSITIVE * 8.0)
}

/// .NET's `{x:F<decimals>}` (the infinities and NaN spelt as the game prints them).
fn fixed(value: f32, decimals: usize) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else if value.is_infinite() {
        if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned()
    } else {
        format!("{value:.decimals$}")
    }
}

/// The value text of a gene line.
fn value_format() -> FloatValueFormat {
    FloatValueFormat {
        precision: 3,
        si: false,
        ..FloatValueFormat::default()
    }
}

/// The difference text of a gene line: `(+0.123)`.
fn difference_format() -> FloatValueFormat {
    FloatValueFormat {
        prefix: "(",
        units: ")",
        precision: 3,
        si: false,
        always_show_sign: true,
        ..FloatValueFormat::default()
    }
}

/// The distance to the parent as a share of the species span: `(+58.1%)`.
#[must_use]
pub fn parent_distance_text(distance: f32, span: f32) -> String {
    FloatValueFormat {
        prefix: "(",
        units: "%)",
        precision: 1,
        factor: 100.0,
        si: false,
        always_show_sign: true,
        ..FloatValueFormat::default()
    }
    .format(distance / span)
}

/// The gene distance to the compared species: `(0.581)`.
#[must_use]
pub fn compared_distance_text(distance: f32) -> String {
    FloatValueFormat {
        prefix: "(",
        units: ")",
        precision: 3,
        si: false,
        ..FloatValueFormat::default()
    }
    .format(distance)
}

/// The 35 lines for a template's `target` genes against the `compared` ones (both in the core's gene
/// order), given the species span (`GeneLineInfo.SetGene` and `UpdateDifferenceColor`).
#[must_use]
pub fn gene_rows(target: &[f32], compared: &[f32], span: f32) -> Vec<GeneRow> {
    let mut rows: Vec<GeneRow> = crate::gene_info_data::GENES
        .iter()
        .map(|info| {
            let index = Gene::from_name(info.gene).map(Gene::index);
            let value = index.and_then(|i| target.get(i)).copied().unwrap_or(0.0);
            let other = index.and_then(|i| compared.get(i)).copied().unwrap_or(value);
            let mut row = GeneRow {
                name: info.name,
                help: info.help,
                value: value_format().format(value).trim().to_owned(),
                difference: String::new(),
                contribution: 0.0,
                alpha: None,
                breakdown: String::new(),
            };
            if !approximately(value, other) {
                let difference = value - other;
                row.contribution = difference.abs() / info.max / span;
                row.difference = difference_format().format(difference).trim().to_owned();
                row.breakdown = format!(
                    "Flat difference : {}\nRelative difference : {}%\nSpan difference : {}\nContribution to speciation : {}%",
                    fixed(difference, 3),
                    fixed(100.0 * difference / other, 1),
                    fixed(difference / info.max, 3),
                    fixed(100.0 * row.contribution, 1),
                );
            }
            row
        })
        .collect();
    let largest = rows
        .iter()
        .map(|row| row.contribution)
        .fold(0.0_f32, f32::max);
    if largest > 0.0 {
        for row in &mut rows {
            let share = (row.contribution / largest).sqrt();
            row.alpha = Some(0.15 + (1.0 - 0.15) * share);
        }
    }
    rows
}

/// The Genes panel's rectangles (reference px, `x, y, w, h`).
#[derive(Clone, Debug, PartialEq)]
pub struct GenesLayout {
    /// The panel.
    pub panel: [f32; 4],
    /// The species' name.
    pub name: [f32; 4],
    /// "Parent species:".
    pub parent_title: [f32; 4],
    /// The parent button (or "None").
    pub parent_button: [f32; 4],
    /// The distance to the parent.
    pub parent_distance: [f32; 4],
    /// "Compared species:".
    pub compared_title: [f32; 4],
    /// The compared species dropdown.
    pub compared_dropdown: [f32; 4],
    /// The gene distance to the compared species.
    pub compared_distance: [f32; 4],
    /// The top of the first gene line.
    pub rows_top: f32,
}

/// The rows the Genes and the Brain tab put over their content (`header`): the species' name, the parent row and
/// the compared row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeaderRects {
    /// The species' name.
    pub name: [f32; 4],
    /// "Parent species:".
    pub parent_title: [f32; 4],
    /// The parent button (or "None").
    pub parent_button: [f32; 4],
    /// The distance to the parent.
    pub parent_distance: [f32; 4],
    /// "Compared species:".
    pub compared_title: [f32; 4],
    /// The compared species dropdown.
    pub compared_dropdown: [f32; 4],
    /// The distance to the compared species.
    pub compared_distance: [f32; 4],
}

impl GenesLayout {
    /// The rows of the header.
    pub(crate) fn header(&self) -> HeaderRects {
        HeaderRects {
            name: self.name,
            parent_title: self.parent_title,
            parent_button: self.parent_button,
            parent_distance: self.parent_distance,
            compared_title: self.compared_title,
            compared_dropdown: self.compared_dropdown,
            compared_distance: self.compared_distance,
        }
    }
}

/// How many genes the tab lists.
pub const GENE_COUNT: usize = 35;
/// A gene line's height: one 14-point line.
const GENE_ROW: f32 = 16.41;
/// The distance between two lines: the height and the layout's spacing (5).
const GENE_PITCH: f32 = 21.41;
/// The Genes panel's layout over `inner` (its width less the padding of 10 and 5, [`layout::genes_inner_width`]), for a species with or
/// without a parent (the parent row is 4 shorter without the button): the prefab's, from the overlay's top-left corner.
#[must_use]
pub fn genes_layout(inner: f32, has_parent: bool) -> GenesLayout {
    let (px, py) = (OVERLAY.x, OVERLAY.y);
    // The header: 10 in from the left, 5 down; its rows are 3 apart.
    let (hx, hy) = (px + 10.0, py + 5.0);
    let lines = GENE_COUNT as f32 * GENE_ROW + (GENE_COUNT as f32 - 1.0) * (GENE_PITCH - GENE_ROW);
    let parent_row = if has_parent { 20.41 } else { 16.41 };
    let compared_at = 26.44 + parent_row + 3.0;
    let header = compared_at + 20.41;
    // The buttons share what the title (150), the distance (80) and the padding (5) leave.
    let button = inner - 5.0 - 150.0 - 80.0;
    GenesLayout {
        // 5 + header 70.26 (66.26 without a parent) + 5 + the holder's 5 padding + the lines + 10.
        panel: [
            px,
            py,
            inner + 15.0,
            5.0 + header + 5.0 + 5.0 + lines + 10.0,
        ],
        parent_title: [hx, hy + 26.44, 150.0, parent_row],
        parent_button: [
            hx + 150.0,
            hy + 26.44,
            if has_parent {
                button
            } else {
                inner - 5.0 - 150.0
            },
            parent_row,
        ],
        parent_distance: [hx + inner - 5.0 - 80.0, hy + 26.44, 80.0, 20.41],
        compared_title: [hx, hy + compared_at, 150.0, 20.41],
        compared_dropdown: [hx + 150.0, hy + compared_at, button, 20.41],
        compared_distance: [hx + inner - 5.0 - 80.0, hy + compared_at, 80.0, 20.41],
        name: [hx, hy, inner, 23.44],
        rows_top: hy + header + 5.0 + 5.0,
    }
}

// ----------------------------------------------------------------------------- drawing

/// The text of the Info panel's lines for `entry`: time of creation `{days}d {hours}:{minutes}`,
/// the generation, the members and the descendants.
#[must_use]
pub fn info_values(app: &App, entry: &SpeciesListEntry) -> [String; 4] {
    let seconds = entry.time_creation.max(0.0) as u64;
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    let int = |value: f32| {
        bibites_core::format::FloatValueFormat {
            is_int: true,
            ..bibites_core::format::FloatValueFormat::default()
        }
        .format(value)
    };
    [
        format!("{days}d {hours}:{minutes}"),
        int(entry.generation_of_first_specimen as f32),
        int(entry.count as f32),
        int(app.world.species.alive_descendant_count(entry.id) as f32),
    ]
}

/// Draws the panel when it is open.
pub fn emit(
    frame: &mut UiFrame,
    app: &App,
    ui: &UiAssets,
    metrics: Option<&crate::text_sdf::SdfFonts>,
    width: f32,
    height: f32,
) {
    if !app.panels.is_open(crate::ui::PanelKind::Lineage) {
        return;
    }
    let s = UiFrame::scaler(width, height);
    let draw = Drawer {
        canvas: [width / s, height / s],
        s,
        ui,
        metrics,
        cursor: app.cursor,
    };
    // The panel covers the screen: nothing behind it gets a click.
    frame.hit(
        HIT_BACKDROP,
        Vec2::ZERO,
        Vec2::new(width, height),
        UiAction::Consume,
    );
    frame.rect(Vec2::ZERO, Vec2::new(width, height), PANEL_GREY);
    draw.top_bar(frame, app);
    draw.graph(frame, app);
    draw.lineage_settings(frame, app);
    let Some(entry) = app.species_info_entry() else {
        return;
    };
    // The tabs sit behind the panel; the selected and the hovered one rise.
    let tab = app.lineage_tab.min(TAB_POSITION);
    for index in (0..4).filter(|index| *index != tab) {
        draw.tab(frame, index, false);
    }
    draw.tab(frame, tab, true);
    let panel_width = draw.panel_width(app, entry, tab);
    draw.close_tab(frame, panel_width);
    match tab {
        TAB_INFO => draw.info(frame, app, entry),
        TAB_GENES => draw.genes(frame, app, entry),
        TAB_BRAIN => draw.brain(frame, app, entry),
        _ => draw.position(frame, app, entry),
    }
}

/// The name of species `id` in the panel's list (empty when it is gone).
fn name_of(app: &App, id: SpeciesId) -> String {
    app.lineage_species
        .iter()
        .find(|entry| entry.id == id)
        .map_or_else(String::new, |entry| entry.name.clone())
}

/// What the drawing needs: the scale, the sprites, the text metrics and the pointer.
pub struct Drawer<'a> {
    /// The canvas the panel is drawn on, in reference px (`window / scale`; 1920 x 1080 unless the window has another shape).
    pub(crate) canvas: [f32; 2],
    pub(crate) s: f32,
    pub(crate) ui: &'a UiAssets,
    metrics: Option<&'a crate::text_sdf::SdfFonts>,
    pub(crate) cursor: Vec2,
}

impl<'a> Drawer<'a> {
    /// A drawer for `scale` (`UiFrame::scaler`), with the UI sprites, the text metrics (estimated without them) and the pointer.
    pub(crate) fn new(
        s: f32,
        ui: &'a UiAssets,
        metrics: Option<&'a crate::text_sdf::SdfFonts>,
        cursor: Vec2,
    ) -> Self {
        Self {
            canvas: [1920.0, 1080.0],
            s,
            ui,
            metrics,
            cursor,
        }
    }
}

impl Drawer<'_> {
    pub(crate) fn at(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new(x * self.s, y * self.s)
    }

    fn rect_pos(&self, rect: [f32; 4]) -> Vec2 {
        self.at(rect[0], rect[1])
    }

    fn rect_size(&self, rect: [f32; 4]) -> Vec2 {
        self.at(rect[2], rect[3])
    }

    fn hovered(&self, rect: [f32; 4]) -> bool {
        contains(
            [
                rect[0] * self.s,
                rect[1] * self.s,
                rect[2] * self.s,
                rect[3] * self.s,
            ],
            self.cursor,
        )
    }

    /// The width of `text` in the captured font `name` (a ` +bold` suffix asks for TMP's synthetic bold) at `px`.
    pub(crate) fn measure_named(&self, name: &str, text: &str, px: f32) -> f32 {
        self.metrics
            .map_or(text.chars().count() as f32 * px * 0.55, |fonts| {
                fonts.measure_named(Some(name), FontRole::Body, text, px)
            })
    }

    pub(crate) fn measure(&self, text: &str, px: f32, bold: bool) -> f32 {
        self.metrics
            .map_or(text.chars().count() as f32 * px * 0.56, |fonts| {
                fonts.measure_named(
                    None,
                    if bold { FontRole::Bold } else { FontRole::Body },
                    text,
                    px,
                )
            })
    }

    /// A 9-sliced sprite, or a flat rectangle when the sprite is missing.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn slice(
        &self,
        frame: &mut UiFrame,
        sprite: &str,
        border: f32,
        dest_scale: f32,
        rect: [f32; 4],
        tint: Rgba,
    ) {
        match self.ui.texture_of_alias(sprite) {
            Some(texture) => frame.draws.push(UiDraw::NineSlice {
                texture,
                border: [border; 4],
                dest_scale: dest_scale * self.s,
                pos: self.rect_pos(rect),
                size: self.rect_size(rect),
                tint,
            }),
            None => frame.rect(self.rect_pos(rect), self.rect_size(rect), tint),
        }
    }

    /// A sprite stretched over `rect`.
    pub(crate) fn icon(&self, frame: &mut UiFrame, sprite: &str, rect: [f32; 4], tint: Rgba) {
        if let Some(texture) = self.ui.texture_of_alias(sprite) {
            frame.draws.push(UiDraw::Image {
                texture,
                pos: self.rect_pos(rect),
                size: self.rect_size(rect),
                tint,
            });
        }
    }

    /// The size `text` is drawn at: `px`, or smaller so it fits `room` px (a name longer than its
    /// button shrinks instead of spilling over its neighbours).
    pub(crate) fn fitted(&self, text: &str, px: f32, bold: bool, room: f32) -> f32 {
        let width = self.measure(text, px, bold);
        if width > room && room > 0.0 {
            px * room / width
        } else {
            px
        }
    }

    /// A tooltip over `rect` (when the scene has one for `path`).
    fn tip(&self, frame: &mut UiFrame, rect: [f32; 4], path: &str) {
        if let Some(tip) = tooltip::find(&format!("{SCENE}{path}")) {
            self.push_tip(frame, rect, tip);
        }
    }

    fn push_tip(&self, frame: &mut UiFrame, rect: [f32; 4], tip: Tip) {
        frame.tips.push(TipRect {
            pos: self.rect_pos(rect),
            size: self.rect_size(rect),
            tip,
        });
    }

    /// The title, the counts and the four buttons of the top bar.
    fn top_bar(&self, frame: &mut UiFrame, app: &App) {
        let px = 24.0 * self.s;
        let recorded = format!("{} Recorded Species", app.lineage_species.len());
        let displayed = format!(" ({} displayed)", app.lineage_view.displayed().len());
        let title = "Ancestral Lineage Graph -";
        let widths = [
            self.measure_named(TITLE_FONT, title, px),
            self.measure(&recorded, px, true),
            self.measure(&displayed, px, true),
        ];
        let gap = 10.0 * self.s;
        let total = widths.iter().sum::<f32>() + 2.0 * gap;
        let top = 25.0 * self.s - px * 0.6;
        // `Middle` is anchored to the middle of the bar.
        let mut x = self.canvas[0] * 0.5 * self.s - total * 0.5;
        frame.draws.push(UiDraw::Text {
            font: Some(TITLE_FONT.to_owned()),
            text: title.to_owned(),
            pos: Vec2::new(x, top),
            px,
            color: WHITE,
            role: FontRole::Body,
        });
        x += widths[0] + gap;
        frame.bold(recorded, Vec2::new(x, top), px, WHITE);
        x += widths[1] + gap;
        let displayed_rect = [x / self.s, 12.0, widths[2] / self.s, 26.0];
        frame.bold(displayed, Vec2::new(x, top), px, WHITE);
        self.tip(frame, displayed_rect, "Top Bar/Middle/displayed");
        // Only the switch to the other view shows (`SpeciesPanel.treeOrMesh`: the Mesh button while the tree is
        // up, the Tree button while the mesh is), and the buttons keep to the right edge, so it takes the
        // second place.
        let sprites = ["mesh_icon", "tree_icon", "settings_icon", "exit_icon"];
        let paths = [
            "Top Bar/TopRight/MeshButton",
            "Top Bar/TopRight/TreeButton",
            "Top Bar/TopRight/SettingsButton",
            "Top Bar/TopRight/ExitButton",
        ];
        let mesh = app.lineage_view.mesh_mode;
        for (index, sprite) in sprites.iter().enumerate() {
            if index == 0 {
                continue;
            }
            // The second place holds the button of the view that is not showing.
            let (sprite, path) = match (index, mesh) {
                (1, false) => (&sprites[0], paths[0]),
                _ => (sprite, paths[index]),
            };
            let rect = bar_button_in(index, self.canvas[0]);
            self.slice(frame, "base_icon", 5.0, 1.0 / 0.75, rect, WHITE);
            self.icon(frame, sprite, rect, WHITE);
            let action = match index {
                3 => UiAction::ClosePanel,
                2 => UiAction::ToggleLineageSettings,
                // `SelectPanel(tree)`: the Mesh button asks for the mesh, the Tree button for the tree.
                _ => UiAction::SelectLineagePanel(mesh),
            };
            frame.hit(
                HIT_BAR_BUTTON + index as u32,
                self.rect_pos(rect),
                self.rect_size(rect),
                action,
            );
            self.tip(frame, rect, path);
        }
        let _ = HIT_BAR;
    }

    /// The graph view: the lineage tree in its viewport with the time axis and the scroll bars
    /// (`lineage_graph.rs`).
    fn graph(&self, frame: &mut UiFrame, app: &App) {
        self.lineage_graph(frame, app);
    }

    /// One tab: its frame, its icon, its hit and its tooltip.
    fn tab(&self, frame: &mut UiFrame, index: u8, selected: bool) {
        let natural = tab_rect(index, false);
        let raised = selected || self.hovered(natural);
        let rect = tab_rect(index, raised);
        if index == TAB_GENES {
            // The Genes tab's image is a finished button (`Genes_button_selected`).
            self.icon(frame, "Genes_button_selected", rect, WHITE);
        } else {
            self.slice(frame, "base_icon", 5.0, 1.0, rect, WHITE);
            let icons = ["stats_icon", "", "brain_icon", "compass"];
            self.icon(frame, icons[usize::from(index)], rect, WHITE);
        }
        // The element (40 x 50) takes the click and the tooltip, at its resting place.
        let element = [natural[0], natural[1] - 10.0, 40.0, 50.0];
        frame.hit(
            HIT_TAB + u32::from(index),
            self.rect_pos(element),
            self.rect_size(element),
            UiAction::SetLineageTab(u32::from(index)),
        );
        let element_paths = [
            "Overlay/SpeciesPanels/Species Tabs/Tab Element",
            "Overlay/SpeciesPanels/Species Tabs/Tab Element (1)",
            "Overlay/SpeciesPanels/Species Tabs/Tab Element (3)",
            "Overlay/SpeciesPanels/Species Tabs/Tab Element (4)",
        ];
        self.tip(frame, element, element_paths[usize::from(index)]);
    }

    /// The close tab (`CloseSpeciesPanels`) at the right end of a panel `panel_width` wide.
    fn close_tab(&self, frame: &mut UiFrame, panel_width: f32) {
        let rect = close_tab_rect(panel_width);
        self.slice(frame, "base_icon", 5.0, 1.0, rect, WHITE);
        self.icon(frame, "exit_icon", rect, WHITE);
        // The element (40 x 50) is centred 10 above the panel, like the other tabs'.
        let element = [rect[0], tab_rect(0, false)[1] - 10.0, 40.0, 50.0];
        frame.hit(
            HIT_CLOSE_TAB,
            self.rect_pos(element),
            self.rect_size(element),
            UiAction::SpeciesClose,
        );
        self.tip(
            frame,
            element,
            "Overlay/SpeciesPanels/Species Tabs/Tab Element (2)",
        );
    }

    /// The width of the panel a tab shows: the close tab sits at its right end.
    fn panel_width(&self, app: &App, entry: &SpeciesListEntry, tab: u8) -> f32 {
        match tab {
            TAB_INFO => self.info_layout(app, entry).panel[2],
            TAB_GENES => self.genes_layout_for(app, entry).panel[2],
            TAB_BRAIN => brain::geometry(app.brain_holder_width, 300.0, 0.0, 0.0).panel[2],
            _ => position::layout(1, 0.0).panel[2],
        }
    }

    /// The Info panel's layout for `entry` (the panel is as wide as its texts ask).
    fn info_layout(&self, app: &App, entry: &SpeciesListEntry) -> InfoLayout {
        let root = name_of(app, entry.root);
        let parent = entry.parent.map(|parent| name_of(app, parent));
        let editing = app
            .species_ui
            .name
            .as_deref()
            .map(|text| !SpeciesRegistry::is_valid_species_name(text));
        let texts = layout::InfoTexts {
            name: &entry.name,
            id: entry.id.value().to_string(),
            root: &root,
            parent: parent.as_deref(),
            values: info_values(app, entry),
            editing,
        };
        layout::info_layout(&texts, &crate::stats_states::text_measure(self.metrics))
    }

    /// The Genes panel's layout for `entry` (the panel is as wide as its widest row asks).
    fn genes_layout_for(&self, app: &App, entry: &SpeciesListEntry) -> GenesLayout {
        let span = app.world.species.current_used_span(&app.world.settings);
        let record = app.world.species.get(entry.id);
        let distance = |other: &bibites_core::species::SpeciesRecord| {
            record.map_or(0.0, |record| {
                record.template.gene_distance(&other.template.genome)
            })
        };
        let parent_distance = entry
            .parent
            .and_then(|parent| app.world.species.get(parent))
            .map(|parent| parent_distance_text(distance(parent), span))
            .unwrap_or_default();
        let compared = app.species_compared.unwrap_or(entry.id);
        let compared_distance = app
            .world
            .species
            .get(compared)
            .map(|other| compared_distance_text(distance(other)))
            .unwrap_or_default();
        let parent = entry.parent.map(|parent| name_of(app, parent));
        let compared_name = name_of(app, compared);
        let texts = layout::GenesTexts {
            name: &entry.name,
            parent: parent.as_deref(),
            parent_distance: &parent_distance,
            compared: &compared_name,
            compared_distance: &compared_distance,
        };
        let inner =
            layout::genes_inner_width(&texts, &crate::stats_states::text_measure(self.metrics));
        genes_layout(inner, entry.parent.is_some())
    }

    /// The name, the parent row and the compared row of a tab's `header`: the species' name, its parent as a
    /// button with how far it is as a percentage of the species span, and a dropdown of the species of the graph
    /// with the distance to the one picked. `distance` is the genetic distance between two templates (the genes'
    /// in the Genes tab, the brains' in the Brain tab) and `scene` the header's path for the distances' tooltips.
    pub(crate) fn species_header(
        &self,
        frame: &mut UiFrame,
        app: &App,
        entry: &SpeciesListEntry,
        layout: &HeaderRects,
        distance: &dyn Fn(
            &bibites_core::species::SpeciesRecord,
            &bibites_core::species::SpeciesRecord,
        ) -> f32,
        scene: &str,
    ) {
        let s = self.s;
        let ink_at = |rect: [f32; 4], dx: f32| self.at(rect[0] + dx, rect[1] + 1.0);
        // The species' name.
        frame.bold(
            entry.name.clone(),
            self.at(layout.name[0], layout.name[1] + 1.0),
            20.0 * s,
            INK,
        );
        let green: Rgba = [2, 147, 2, 255];
        let span = app.world.species.current_used_span(&app.world.settings);
        let record = app.world.species.get(entry.id);
        // The parent row.
        semibold(
            frame,
            "Parent species:",
            ink_at(layout.parent_title, 0.0),
            14.0 * s,
            INK,
        );
        match entry.parent {
            Some(parent) => {
                self.reference_button(
                    frame,
                    layout.parent_button,
                    &name_of(app, parent),
                    HIT_GENES_PARENT,
                    UiAction::SpeciesParent,
                );
                if let (Some(record), Some(parent_record)) = (record, app.world.species.get(parent))
                {
                    self.right_text(
                        frame,
                        layout.parent_distance,
                        &parent_distance_text(distance(record, parent_record), span),
                        16.0,
                        green,
                    );
                    self.tip(
                        frame,
                        layout.parent_distance,
                        &format!("{scene}/parentRow/distToParent"),
                    );
                }
            }
            None => frame.bold("None", ink_at(layout.parent_button, 0.0), 14.0 * s, INK),
        }
        // The compared row: a dropdown of the species of the graph and the distance to the one picked.
        semibold(
            frame,
            "Compared species:",
            ink_at(layout.compared_title, 0.0),
            14.0 * s,
            INK,
        );
        let box_rect = layout.compared_dropdown;
        self.slice(frame, "base_icon", 5.0, 0.5, box_rect, WHITE);
        let compared = app.species_compared.unwrap_or(entry.id);
        let label = name_of(app, compared);
        let label_room = (box_rect[2] - 30.0) * s;
        let label_px = self.fitted(&label, 14.0 * s, true, label_room);
        let label_w = self.measure(&label, label_px, true);
        frame.bold(
            label,
            Vec2::new(
                // The label sits between the dropdown's padding (10 and 20): its middle is half the width less 5.
                (box_rect[0] + box_rect[2] * 0.5 - 5.0) * s - label_w * 0.5,
                (box_rect[1] + 1.5) * s,
            ),
            label_px,
            INK,
        );
        self.icon(
            frame,
            "DropdownArrow",
            [
                box_rect[0] + box_rect[2] - 20.0,
                box_rect[1] + 0.2,
                20.0,
                20.0,
            ],
            WHITE,
        );
        frame.hit(
            HIT_COMPARED,
            self.rect_pos(box_rect),
            self.rect_size(box_rect),
            UiAction::DropdownOpen(DropdownTarget::SpeciesCompared),
        );
        if let (Some(record), Some(other)) = (record, app.world.species.get(compared)) {
            self.right_text(
                frame,
                layout.compared_distance,
                &compared_distance_text(distance(record, other)),
                16.0,
                green,
            );
            self.tip(
                frame,
                layout.compared_distance,
                &format!("{scene}/comparedRow/distToCompared"),
            );
        }
    }

    /// The Genes tab: the header with the parent and the compared species, then the 35 genes.
    fn genes(&self, frame: &mut UiFrame, app: &App, entry: &SpeciesListEntry) {
        let layout = self.genes_layout_for(app, entry);
        let s = self.s;
        self.slice(frame, "base_icon", 5.0, 1.0, layout.panel, FRAME_GREY);
        frame.hit(
            HIT_PANEL,
            self.rect_pos(layout.panel),
            self.rect_size(layout.panel),
            UiAction::Consume,
        );
        let span = app.world.species.current_used_span(&app.world.settings);
        let record = app.world.species.get(entry.id);
        let compared = app.species_compared.unwrap_or(entry.id);
        let compared_record = app.world.species.get(compared);
        self.species_header(
            frame,
            app,
            entry,
            &layout.header(),
            &|target, other| target.template.gene_distance(&other.template.genome),
            "Overlay/SpeciesPanels/Species Genes Panel/header",
        );
        // The genes.
        let Some(record) = record else {
            return;
        };
        let target = record.template.genome.values();
        let other = compared_record.map_or(target, |other| other.template.genome.values());
        let rows = gene_rows(target.as_slice(), other.as_slice(), span);
        // The gene line: the name takes what the 90 value and the 100 difference leave.
        let (hx, value_w, diff_w) = (layout.name[0], 90.0, 100.0);
        let name_w = layout.name[2] - value_w - diff_w;
        for (index, row) in rows.iter().enumerate() {
            let top = layout.rows_top + index as f32 * GENE_PITCH;
            // The name (LiberationSans, which draws its white dark and heavy in the game).
            frame.draws.push(UiDraw::Text {
                font: Some("LiberationSans SDF".to_owned()),
                text: format!("{}: ", row.name),
                pos: self.at(hx, top),
                px: 14.0 * s,
                color: BLACK,
                role: FontRole::Body,
            });
            self.push_tip(
                frame,
                [hx, top, name_w, GENE_ROW],
                Tip {
                    path: "",
                    title: row.name,
                    content: row.help,
                    ui: true,
                    instant: false,
                },
            );
            // The value, flush right in its 90 (`Roboto-Regular SDF`, bold style).
            self.right_semibold(
                frame,
                [hx + name_w, top, value_w, GENE_ROW],
                &row.value,
                14.0,
                BLACK,
            );
            // The difference, centred in its 100, black with the alpha of its weight.
            if !row.difference.is_empty() {
                let color = row.alpha.map_or([42, 42, 42, 255], |alpha| {
                    [0, 0, 0, (alpha * 255.0).round() as u8]
                });
                let width = self.measure(&row.difference, 14.0 * s, false);
                frame.text(
                    row.difference.clone(),
                    Vec2::new(
                        (hx + name_w + value_w + diff_w * 0.5) * s - width * 0.5,
                        top * s,
                    ),
                    14.0 * s,
                    color,
                );
                self.push_tip(
                    frame,
                    [hx + name_w + value_w, top, diff_w, GENE_ROW],
                    Tip {
                        path: "",
                        title: "Difference from target",
                        content: tooltip::intern(row.breakdown.clone()),
                        ui: true,
                        instant: false,
                    },
                );
            }
        }
    }

    /// `text` flush right in `rect`, vertically centred (`px` reference px, Roboto-Bold when it is
    /// 16, Roboto-Regular otherwise).
    fn right_text(&self, frame: &mut UiFrame, rect: [f32; 4], text: &str, px: f32, color: Rgba) {
        let bold = px >= 16.0;
        let size = px * self.s;
        let width = self.measure(text, size, bold);
        let line = size * 1.1719;
        let at = Vec2::new(
            (rect[0] + rect[2]) * self.s - width,
            (rect[1] + rect[3] * 0.5) * self.s - line * 0.5,
        );
        if bold {
            frame.bold(text.to_owned(), at, size, color);
        } else {
            frame.text(text.to_owned(), at, size, color);
        }
    }

    /// `text` flush right in `rect`, vertically centred, in `Roboto-Regular SDF` bold without the extra advance (the gene values: a live capture
    /// gives a "0.816" the regular width, ink 320 to 355 in its 90 wide cell, with the bold weight's strokes).
    fn right_semibold(
        &self,
        frame: &mut UiFrame,
        rect: [f32; 4],
        text: &str,
        px: f32,
        color: Rgba,
    ) {
        let size = px * self.s;
        let font = format!("Roboto-Regular SDF{}", crate::text_sdf::BOLD_FLAT_SUFFIX);
        let width = self.measure_named(&font, text, size);
        let line = size * 1.1719;
        let at = Vec2::new(
            (rect[0] + rect[2]) * self.s - width,
            (rect[1] + rect[3] * 0.5) * self.s - line * 0.5,
        );
        frame.draws.push(UiDraw::Text {
            font: Some(font),
            text: text.to_owned(),
            pos: at,
            px: size,
            color,
            role: FontRole::Body,
        });
    }

    /// The Info panel.
    fn info(&self, frame: &mut UiFrame, app: &App, entry: &SpeciesListEntry) {
        let layout = self.info_layout(app, entry);
        self.slice(frame, "base_icon", 5.0, 1.0, layout.panel, FRAME_GREY);
        frame.hit(
            HIT_PANEL,
            self.rect_pos(layout.panel),
            self.rect_size(layout.panel),
            UiAction::Consume,
        );
        let s = self.s;
        // The name: a button with the rename icon, or the text field while it is edited.
        let editing = app.species_ui.name.as_deref();
        let name_px = 18.0 * s;
        match editing {
            Some(text) => {
                let field = layout.name_field;
                self.slice(frame, "InputFieldBackground", 10.0, 0.5, field, WHITE);
                let line_top = field[1] + (field[3] - 14.0 * 1.17) * 0.5;
                frame.text(
                    text.to_owned(),
                    self.at(field[0] + 5.0, line_top),
                    14.0 * s,
                    FIELD_INK,
                );
                let before: String = text
                    .chars()
                    .take(app.edit_caret.pos.min(text.chars().count()))
                    .collect();
                let caret_x = field[0] + 5.0 + self.measure(&before, 14.0 * s, false) / s;
                frame.rect(
                    self.at(caret_x, field[1] + 4.0),
                    self.at(1.0, 14.0),
                    FIELD_INK,
                );
                if !SpeciesRegistry::is_valid_species_name(text) {
                    self.icon(frame, "bug_icon", layout.warning_icon, [204, 0, 0, 255]);
                    self.tip(
                        frame,
                        layout.warning_icon,
                        "Overlay/SpeciesPanels/Species Info Panel/Top Section/Preview Section/SpeciesNameAndID/NameRow/WarningIcon",
                    );
                }
                frame.hit(
                    HIT_NAME,
                    self.rect_pos(field),
                    self.rect_size(field),
                    UiAction::Consume,
                );
            }
            None => {
                let name_px =
                    self.fitted(&entry.name, name_px, true, (layout.name_row[2] - 32.0) * s);
                frame.bold(
                    entry.name.clone(),
                    self.at(layout.name_row[0], layout.name_row[1]),
                    name_px,
                    INK,
                );
                self.icon(frame, "rename_icon", layout.rename_icon, WHITE);
                frame.hit(
                    HIT_NAME,
                    self.rect_pos(layout.name_row),
                    self.rect_size(layout.name_row),
                    UiAction::SpeciesNameEdit,
                );
            }
        }
        // "Species ID:" and the id.
        let id_px = 14.0 * s;
        semibold(
            frame,
            "Species ID:",
            self.at(layout.id_row[0], layout.id_row[1]),
            id_px,
            INK,
        );
        semibold(
            frame,
            entry.id.value().to_string(),
            self.at(layout.id_value[0], layout.id_value[1]),
            id_px,
            INK,
        );
        // The preview frame, with the template's procedural bibite in it.
        self.slice(frame, "Long_UI", 70.0, 0.1, layout.preview, WHITE);
        if let Some(texture) = app.species_picture(
            entry.id,
            crate::preview::INFO_PANEL,
            [layout.preview[2], layout.preview[3]],
            self.s,
        ) {
            frame.draws.push(UiDraw::Pixels {
                texture,
                pos: self.rect_pos(layout.preview),
                size: self.rect_size(layout.preview),
            });
        }
        // Root and parent.
        semibold(
            frame,
            "Root species:",
            self.at(layout.root_title[0], layout.root_title[1]),
            id_px,
            INK,
        );
        semibold(
            frame,
            "Parent species:",
            self.at(layout.parent_title[0], layout.parent_title[1]),
            id_px,
            INK,
        );
        let name_of = |id: SpeciesId| {
            app.lineage_species
                .iter()
                .find(|entry| entry.id == id)
                .map_or_else(String::new, |entry| entry.name.clone())
        };
        self.reference_button(
            frame,
            layout.root_button,
            &name_of(entry.root),
            HIT_ROOT,
            UiAction::SpeciesRoot,
        );
        match entry.parent {
            Some(parent) => self.reference_button(
                frame,
                layout.parent_button,
                &name_of(parent),
                HIT_PARENT,
                UiAction::SpeciesParent,
            ),
            None => {
                let width = self.measure("None", id_px, true);
                frame.bold(
                    "None",
                    Vec2::new(
                        (layout.parent_button[0] + layout.parent_button[2] * 0.5) * s - width * 0.5,
                        (layout.parent_button[1] + 1.0) * s,
                    ),
                    id_px,
                    INK,
                );
            }
        }
        // The six buttons.
        self.buttons(frame, app, entry, &layout);
        // The body.
        let labels = [
            "Time of creation: ",
            "Gen at creation: ",
            "Number of alive members:",
            "Number of alive descendants:",
        ];
        let line_paths = [
            None,
            None,
            Some("Overlay/SpeciesPanels/Species Info Panel/Body/TextBody/Line (3)/Text (TMP)"),
            Some("Overlay/SpeciesPanels/Species Info Panel/Body/TextBody/Line (2)/Text (TMP)"),
        ];
        let values = info_values(app, entry);
        for (index, rect) in layout.lines.iter().enumerate() {
            let top = rect[1] + 1.0;
            frame.bold(labels[index], self.at(rect[0], top), 13.0 * s, BLACK);
            let width = self.measure(&values[index], 14.0 * s, true);
            frame.bold(
                values[index].clone(),
                Vec2::new((rect[0] + rect[2]) * s - width, top * s),
                14.0 * s,
                BLACK,
            );
            if let Some(path) = line_paths[index] {
                let label_w = self.measure(labels[index], 13.0 * s, true) / s;
                self.tip(frame, [rect[0], rect[1], label_w, rect[3]], path);
            }
        }
        // The notes.
        frame.bold(
            "Notes:",
            self.at(layout.notes_label[0], layout.notes_label[1]),
            12.0 * s,
            BLACK,
        );
        self.notes(frame, app, entry, &layout);
    }

    /// The root or parent species button: `base_icon` (ppu multiplier 2) with the name.
    fn reference_button(
        &self,
        frame: &mut UiFrame,
        rect: [f32; 4],
        name: &str,
        id: u32,
        action: UiAction,
    ) {
        self.slice(frame, "base_icon", 5.0, 0.5, rect, WHITE);
        let px = self.fitted(name, 14.0 * self.s, true, (rect[2] - 20.0) * self.s);
        // `Center` / `Middle` in the button.
        let width = self.measure(name, px, true);
        frame.bold(
            name.to_owned(),
            Vec2::new(
                (rect[0] + rect[2] * 0.5) * self.s - width * 0.5,
                (rect[1] + 1.5) * self.s,
            ),
            px,
            INK,
        );
        frame.hit(id, self.rect_pos(rect), self.rect_size(rect), action);
    }

    /// Favourite toggle, save, place, select, prune and edit.
    fn buttons(
        &self,
        frame: &mut UiFrame,
        app: &App,
        entry: &SpeciesListEntry,
        layout: &InfoLayout,
    ) {
        let has_members = entry.count > 0;
        let enabled = [true, true, true, has_members, app.species_can_prune(), true];
        let icons = [
            "output_want2heal",
            "save_icon",
            "clone_tool",
            "feedback_icon",
            "kill_bibite_tool",
            "credits_icon",
        ];
        let actions = [
            UiAction::Invoke(ControlCommand::SpeciesToggleFavorite),
            UiAction::SpeciesSave,
            UiAction::SpeciesPlace,
            UiAction::Invoke(ControlCommand::SpeciesSelectRandomMember),
            UiAction::SpeciesPrune,
            UiAction::SpeciesEdit,
        ];
        let paths = [
            "Overlay/SpeciesPanels/Species Info Panel/Top Section/Buttons Holder/Favorite Toggle",
            "Overlay/SpeciesPanels/Species Info Panel/Top Section/Buttons Holder/SaveSpeciesButton/Text",
            "Overlay/SpeciesPanels/Species Info Panel/Top Section/Buttons Holder/PlaceSpeciesButton/Text",
            "Overlay/SpeciesPanels/Species Info Panel/Top Section/Buttons Holder/SelectButton",
            "Overlay/SpeciesPanels/Species Info Panel/Top Section/Buttons Holder/PruneButton",
            "Overlay/SpeciesPanels/Species Info Panel/Top Section/Buttons Holder/Edit",
        ];
        for (index, rect) in layout.buttons.iter().enumerate() {
            let tint = if enabled[index] { WHITE } else { DISABLED };
            if index == 0 {
                // The toggle has no frame: its `Background` is a grey heart (scaled 1.5) and its `Checkmark`, a child of it (so as
                // big), an orange one while it is on. `flatMat` paints the sprite's shape in the `Image`'s colour.
                let grow = rect[2] * 0.25;
                let big = [
                    rect[0] - grow,
                    rect[1] - grow,
                    rect[2] + 2.0 * grow,
                    rect[3] + 2.0 * grow,
                ];
                self.icon(frame, "output_want2heal#flat", big, [125, 125, 125, 255]);
                if entry.favorite {
                    self.icon(frame, "output_want2heal#flat", big, [255, 53, 0, 255]);
                }
            } else {
                // `ColorTint` only reaches the button's own frame: the icon (a child `Image`) keeps its colour while the button is disabled.
                self.slice(frame, "base_icon", 5.0, 1.0, *rect, tint);
                self.icon(frame, icons[index], *rect, WHITE);
            }
            if enabled[index] {
                frame.hit(
                    HIT_BUTTON + index as u32,
                    self.rect_pos(*rect),
                    self.rect_size(*rect),
                    actions[index],
                );
            }
            // The select button's tooltip depends on the members (`selectTooltip.UpdateText`).
            if index == 3 {
                self.push_tip(
                    frame,
                    *rect,
                    Tip {
                        path: "",
                        title: "Select Bibite of Species",
                        content: if entry.count > 1 {
                            ""
                        } else {
                            "There are no bibites of this species"
                        },
                        ui: true,
                        instant: false,
                    },
                );
            } else {
                self.tip(frame, *rect, paths[index]);
            }
        }
    }

    /// The notes field: the text wrapped to the field, the last lines that fit.
    fn notes(&self, frame: &mut UiFrame, app: &App, entry: &SpeciesListEntry, layout: &InfoLayout) {
        let field = layout.notes;
        self.slice(frame, "InputFieldBackground", 10.0, 0.5, field, WHITE);
        let px = 12.0 * self.s;
        let line_h = 12.0 * 1.1719;
        let room = (field[2] - 20.0) * self.s;
        let mut lines: Vec<String> = Vec::new();
        // The character where each line starts (the caret is a character index of the whole text).
        let mut starts: Vec<usize> = Vec::new();
        let mut paragraph_start = 0_usize;
        for paragraph in entry.description.split('\n') {
            let mut line = String::new();
            let mut line_start = paragraph_start;
            let mut word_start = paragraph_start;
            for word in paragraph.split(' ') {
                let candidate = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if !line.is_empty() && self.measure(&candidate, px, false) > room {
                    lines.push(std::mem::take(&mut line));
                    starts.push(line_start);
                    line_start = word_start;
                    line = word.to_owned();
                } else {
                    line = candidate;
                }
                word_start += word.chars().count() + 1;
            }
            lines.push(line);
            starts.push(line_start);
            paragraph_start += paragraph.chars().count() + 1;
        }
        // The line and column the caret is on: the last line that starts at or before it.
        let caret_at = app.edit_caret.pos.min(entry.description.chars().count());
        let caret_line = starts
            .iter()
            .rposition(|start| *start <= caret_at)
            .unwrap_or(0);
        let caret_column = caret_at - starts.get(caret_line).copied().unwrap_or(0);
        let capacity = ((field[3] - 13.0) / line_h).floor().max(1.0) as usize;
        let skip = lines.len().saturating_sub(capacity);
        let focused = app.species_ui.notes.is_some();
        if lines.iter().all(String::is_empty) && !focused {
            // The placeholder is italic (`Roboto-Regular SDF`, `FontStyles.Italic`) at half the text's alpha.
            frame.draws.push(UiDraw::Text {
                font: Some(format!(
                    "Roboto-Regular SDF{}",
                    crate::text_sdf::ITALIC_SUFFIX
                )),
                text: "Enter text...".to_owned(),
                pos: self.at(field[0] + 10.0, field[1] + 6.5),
                px,
                color: [50, 50, 50, 128],
                role: FontRole::Body,
            });
        }
        for (row, line) in lines.iter().skip(skip).enumerate() {
            let y = field[1] + 6.5 + row as f32 * line_h;
            frame.text(line.clone(), self.at(field[0] + 10.0, y), px, FIELD_INK);
            if focused && skip + row == caret_line {
                let before: String = line.chars().take(caret_column).collect();
                let caret = field[0] + 10.0 + self.measure(&before, px, false) / self.s;
                frame.rect(self.at(caret, y), self.at(1.0, 12.0), FIELD_INK);
            }
        }
        frame.hit(
            HIT_NOTES,
            self.rect_pos(field),
            self.rect_size(field),
            UiAction::SpeciesNotes,
        );
    }
}

#[cfg(test)]
mod tests;

/// Probe (ignored): how long the Lineage panel's frames take while the wheel scrolls and zooms it, on a real save
/// (`RUSTIBITES_PROBE_SAVE=<zip> cargo test -p bibites-view --release --bins lineage_scroll_probe -- --ignored --nocapture`).
#[cfg(test)]
mod scroll_probe;
