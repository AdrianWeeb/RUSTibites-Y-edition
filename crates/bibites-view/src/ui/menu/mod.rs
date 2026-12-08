//! Game-style title/main menu for the interactive viewer.
//!
//! The game's captured `main_menu` runtime session is still being prepared by
//! parity; until it lands this module builds a curated menu from the extracted
//! game fonts and the same UI draw list used by the HUD. It is deliberately
//! backend-agnostic: the window uploads the software-rendered frame as a
//! full-screen texture, while `--menu --screenshot` writes the same frame
//! deterministically for tests.

use std::path::{Path, PathBuf};

use bibites_core::math::Vec2;

use crate::ui::{FontRole, FontSet, UiAssets, UiFrame};
use crate::ui_runtime::RuntimeUi;

mod editor;
mod tagline;

/// Menu screen currently shown (mirrors the game's `MenuInitializer` views).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuView {
    /// Title + main buttons (Continue/New/Load/Library/Settings/...).
    Main,
    /// Scenario picker for a new world.
    NewGame,
    /// Save picker (`*.zip` under the saves directory).
    LoadGame,
    /// Options bound to scene visibility + simulation TPS.
    Settings,
    /// Bibite template library (local `*.bb8template` files).
    Library,
    /// Local achievement gallery (informational for now).
    Achievements,
    /// Additional tools / community links.
    Tools,
    /// Credits.
    Credits,
    /// The scenario editor (opened from the New Game screen).
    ScenarioEditor,
    /// Loading transition while a world opens.
    Loading,
}

/// What the Library screen is being used for besides browsing
/// (`BibiteTemplateSelectorPanel.OpenWithCallBacks`: the submit button hands the template to a
/// caller instead of starting something).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplatePick {
    /// A template for a new default bibite (`DefaultBibitesPanel.AddBibiteButtonPressed`).
    DefaultBibite,
    /// The template to place bibites from (`BibitePlacer.ButtonFromTemplatePressed`).
    PlaceBibite,
    /// The champion of a challenge (`ScenarioSelectorPanel.SelectChampion`).
    Champion,
}

/// Result of activating the selected menu item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// Nothing to do (view changed, selection updated, ...).
    None,
    /// The template file picked in the Library for the world's default bibites.
    PickedTemplate(PathBuf),
    /// The Library opens the Bibite Editor (`EditSelectedBibite`: on the selected template, `OpenEditorForNewBibite`: on a new one,
    /// `path` is `None`). `submit` is whether the editor has a "Save and submit" button (`EditTemplate(template, AfterEditorSubmit)`).
    EditTemplate {
        /// The template or saved bibite to edit.
        path: Option<PathBuf>,
        /// The editor offers "Save and submit".
        submit: bool,
    },
    /// Load this save/scenario and enter the world.
    Start(PathBuf),
    /// Close the viewer.
    Quit,
}

/// Options edited in the Settings view and applied when a world opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuSettings {
    /// Background grid.
    pub grid: bool,
    /// Zone fills.
    pub zones: bool,
    /// Pellets.
    pub pellets: bool,
    /// Pheromone markers.
    pub pheromones: bool,
    /// HUD overlay.
    pub hud: bool,
    /// Simulation ticks per second (new worlds).
    pub sim_tps: u32,
}

impl Default for MenuSettings {
    fn default() -> Self {
        Self {
            grid: true,
            zones: true,
            pellets: true,
            pheromones: false,
            hud: true,
            sim_tps: 30,
        }
    }
}

/// UI panel/modal state machine shared by the menu and in-game UI.
#[derive(Clone, Debug, Default)]
pub struct PanelState {
    /// Open panels, bottom to top.
    open: Vec<crate::ui::PanelKind>,
    /// Current modal (blocks input to lower layers).
    modal: Option<crate::ui::PanelKind>,
    /// Scroll offset of the top panel.
    scroll: Vec2,
}

impl PanelState {
    /// Opens (or focuses) a panel. The three right-hand panels (statistics, dynamic settings,
    /// ancestral lineage) replace each other, as in `RightmostPanelsManager.OpenPanel`.
    pub fn open(&mut self, panel: crate::ui::PanelKind) {
        use crate::ui::PanelKind;
        const RIGHTMOST: [PanelKind; 3] = [
            PanelKind::Graphs,
            PanelKind::WorldDynamics,
            PanelKind::Lineage,
        ];
        if RIGHTMOST.contains(&panel) {
            self.open
                .retain(|kind| *kind == panel || !RIGHTMOST.contains(kind));
        }
        self.open.retain(|kind| *kind != panel);
        self.open.push(panel);
        self.scroll = Vec2::ZERO;
    }

    /// Closes a specific panel if open.
    pub fn close(&mut self, panel: crate::ui::PanelKind) {
        self.open.retain(|kind| *kind != panel);
        if self.modal == Some(panel) {
            self.modal = None;
        }
    }

    /// Toggles a panel.
    pub fn toggle(&mut self, panel: crate::ui::PanelKind) {
        if self.is_open(panel) {
            self.close(panel);
        } else {
            self.open(panel);
        }
    }

    /// The place of a panel's entry in the Escape stack (0 is the oldest).
    #[must_use]
    pub fn position(&self, panel: crate::ui::PanelKind) -> Option<usize> {
        self.open.iter().position(|kind| *kind == panel)
    }

    /// Whether a panel is open.
    #[must_use]
    pub fn is_open(&self, panel: crate::ui::PanelKind) -> bool {
        self.open.contains(&panel)
    }

    /// Topmost open panel (the Escape-stack markers are not panels).
    #[must_use]
    pub fn top(&self) -> Option<crate::ui::PanelKind> {
        self.modal.or_else(|| {
            self.open
                .iter()
                .rev()
                .find(|kind| !kind.is_escape_marker())
                .copied()
        })
    }

    /// Closes the topmost panel/modal; returns `false` when no panel was open. The Escape-stack
    /// markers stay (a panel's close button never deselects the target), and so do the entries of the placers and towers' panels: the
    /// settings panel's X closes the settings panel even when the pellet placer was opened after it (the entry would only come back, `sync_escape_stack`).
    pub fn close_top(&mut self) -> bool {
        if self.modal.take().is_some() {
            return true;
        }
        match self
            .open
            .iter()
            .rposition(|kind| !kind.is_escape_marker() && !kind.is_tool_entry())
        {
            Some(index) => {
                self.open.remove(index);
                true
            }
            None => false,
        }
    }

    /// `UINavigationManager.emptyEscapeStack`: nothing is open (the markers count).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.modal.is_none() && self.open.is_empty()
    }

    /// Adds `panel` on top unless it is already on the stack (`UIPanel.OpenPanel` does nothing for
    /// an open panel, so it keeps its place).
    pub fn open_once(&mut self, panel: crate::ui::PanelKind) {
        if !self.open.contains(&panel) {
            self.open.push(panel);
        }
    }

    /// `UINavigationManager.Update` on Escape: pops the newest entry (the modal first) and returns
    /// it, so the caller can run what leaving it means; `None` when the stack is empty.
    pub fn pop_escape(&mut self) -> Option<crate::ui::PanelKind> {
        if let Some(modal) = self.modal.take() {
            return Some(modal);
        }
        self.open.pop()
    }

    /// Escape handling: closes modal/top entry; `false` if the stack was empty.
    #[cfg(test)] // The window needs the popped panel kind, so it dispatches through pop_escape.
    pub fn escape(&mut self) -> bool {
        self.pop_escape().is_some()
    }

    /// Sets/clears a modal.
    #[allow(dead_code)] // Stack-level API; live dialogs use their own layer state.
    pub fn set_modal(&mut self, modal: Option<crate::ui::PanelKind>) {
        self.modal = modal;
    }

    /// Current modal.
    #[allow(dead_code)] // Stack-level API; live dialogs use their own layer state.
    #[must_use]
    pub fn modal(&self) -> Option<crate::ui::PanelKind> {
        self.modal
    }

    /// Scroll offset of the top panel.
    #[must_use]
    #[allow(dead_code)] // Menu lists keep their live offsets in MenuState.
    pub fn scroll(&self) -> Vec2 {
        self.scroll
    }

    /// Sets the scroll offset of the top panel.
    #[allow(dead_code)] // Menu lists keep their live offsets in MenuState.
    pub fn set_scroll(&mut self, scroll: Vec2) {
        self.scroll = scroll;
    }
}

/// A slider of the title menu (or of the pause menu's Settings) that the button is holding: the pointer moves it until the button is
/// let go, wherever the pointer goes (`Slider.OnDrag`; a Settings page's `ScrollRect` does not take the drag from it).
#[derive(Clone, Copy, Debug, PartialEq)]
enum HeldSlider {
    /// Row `.0` of the Settings pages (`DEFS`); its track spans x `.1..=.2` (menu pixels), the pointer took the handle `.3` px off its
    /// middle (0 when the press was on the track, which moved the handle under the pointer).
    Setting(u16, u16, u16, f32),
    /// TPS slider `.0` of the New Game panel; its track spans x `.1..=.2` (menu pixels), grabbed `.3` px off the handle's middle.
    Tps(u8, u16, u16, f32),
    /// 2D Saturation/Value square of the open colour picker (`x0, y0, x1, y1` in menu pixels).
    ColorSv(u16, u16, u16, u16),
    /// Vertical Hue bar of the open colour picker (`y0, y1` in menu pixels).
    ColorHue(u16, u16),
    /// Horizontal Alpha bar of the open colour picker (`x0, x1` in menu pixels).
    ColorAlpha(u16, u16),
}

/// Interactive `SettingsColorPicker` modal state (`SettingsColorPicker.cs` + `HSVPicker`).
#[derive(Clone, Debug, PartialEq)]
pub struct ColorPickerState {
    /// Index in `user_settings::DEFS`.
    pub setting_index: usize,
    /// Whether the alpha channel is editable (`ColorSetting.allowAlphaChange`).
    pub allow_alpha: bool,
    /// Value when the modal opened (restored on Cancel / Escape).
    pub original: [u8; 4],
    /// Hue in degrees (`0.0..=360.0`).
    pub hue: f32,
    /// Saturation (`0.0..=1.0`).
    pub sat: f32,
    /// Value / brightness (`0.0..=1.0`).
    pub val: f32,
    /// Alpha byte (`0..=255`; locked to `255` when `!allow_alpha`).
    pub alpha: u8,
    /// Editable hex string (`#RRGGBB` or `#RRGGBBAA`).
    pub hex_input: String,
    /// Whether the hex text box is focused for typing.
    pub hex_focused: bool,
}

impl ColorPickerState {
    /// Opens a picker initialized from `color`.
    #[must_use]
    pub fn open(setting_index: usize, color: [u8; 4], allow_alpha: bool) -> Self {
        let (hue, sat, val) = rgb_to_hsv(color[0], color[1], color[2]);
        let alpha = if allow_alpha { color[3] } else { 255 };
        let mut picker = Self {
            setting_index,
            allow_alpha,
            original: color,
            hue,
            sat,
            val,
            alpha,
            hex_input: String::new(),
            hex_focused: false,
        };
        picker.sync_hex_from_hsv();
        picker
    }

    /// Current RGBA colour selected in the modal.
    #[must_use]
    pub fn current_rgba(&self) -> [u8; 4] {
        let [r, g, b] = hsv_to_rgb(self.hue, self.sat, self.val);
        [r, g, b, if self.allow_alpha { self.alpha } else { 255 }]
    }

    /// Formats `hex_input` from the current HSV + alpha state.
    pub fn sync_hex_from_hsv(&mut self) {
        let [r, g, b, a] = self.current_rgba();
        self.hex_input = if self.allow_alpha {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}")
        };
    }

    /// Updates saturation and value from normalised `[0, 1]` coordinates (`v = 1 - y`).
    pub fn set_sv(&mut self, sat: f32, val: f32) -> bool {
        let new_s = sat.clamp(0.0, 1.0);
        let new_v = val.clamp(0.0, 1.0);
        let changed = (self.sat - new_s).abs() > 1.0e-5 || (self.val - new_v).abs() > 1.0e-5;
        self.sat = new_s;
        self.val = new_v;
        self.hex_focused = false;
        self.sync_hex_from_hsv();
        changed
    }

    /// Updates hue from normalised `[0, 1]` fraction (`0..=360` deg).
    pub fn set_hue_fraction(&mut self, fraction: f32) -> bool {
        let new_h = fraction.clamp(0.0, 1.0) * 360.0;
        let changed = (self.hue - new_h).abs() > 1.0e-4;
        self.hue = new_h;
        self.hex_focused = false;
        self.sync_hex_from_hsv();
        changed
    }

    /// Updates alpha from normalised `[0, 1]` fraction (no-op when `!allow_alpha`).
    pub fn set_alpha_fraction(&mut self, fraction: f32) -> bool {
        if !self.allow_alpha {
            return false;
        }
        let new_a = (fraction.clamp(0.0, 1.0) * 255.0).round() as u8;
        let changed = self.alpha != new_a;
        self.alpha = new_a;
        self.hex_focused = false;
        self.sync_hex_from_hsv();
        changed
    }

    /// Appends one hex character (or `#`) into `hex_input` and applies it when valid.
    pub fn push_hex_char(&mut self, ch: char) -> bool {
        if !self.hex_focused {
            return false;
        }
        let max_len = if self.allow_alpha { 9 } else { 7 };
        if ch == '#' && self.hex_input.is_empty() {
            self.hex_input.push('#');
            return true;
        }
        if !ch.is_ascii_hexdigit() || self.hex_input.len() >= max_len {
            return false;
        }
        if self.hex_input.is_empty() {
            self.hex_input.push('#');
        }
        if self.hex_input.len() < max_len {
            self.hex_input.push(ch.to_ascii_uppercase());
            self.apply_hex_if_valid();
            return true;
        }
        false
    }

    /// Removes the last character from `hex_input`.
    pub fn pop_hex_char(&mut self) -> bool {
        if !self.hex_focused || self.hex_input.is_empty() {
            return false;
        }
        self.hex_input.pop();
        self.apply_hex_if_valid();
        true
    }

    fn apply_hex_if_valid(&mut self) {
        let Some([r, g, b, a]) = crate::user_settings::parse_color(&self.hex_input) else {
            return;
        };
        let (h, s, v) = rgb_to_hsv(r, g, b);
        self.hue = h;
        self.sat = s;
        self.val = v;
        if self.allow_alpha {
            self.alpha = a;
        } else {
            self.alpha = 255;
        }
    }
}

/// Converts 8-bit RGB to `(hue_deg 0..360, sat 0..1, val 0..1)`.
#[must_use]
pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let hue = if delta <= 1.0e-6 {
        0.0
    } else if (max - rf).abs() <= 1.0e-6 {
        60.0 * (((gf - bf) / delta).rem_euclid(6.0))
    } else if (max - gf).abs() <= 1.0e-6 {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    let sat = if max <= 1.0e-6 { 0.0 } else { delta / max };
    (hue, sat, max)
}

/// Converts `(hue_deg 0..=360, sat 0..=1, val 0..=1)` to 8-bit RGB.
#[must_use]
pub fn hsv_to_rgb(hue: f32, sat: f32, val: f32) -> [u8; 3] {
    let h = hue.rem_euclid(360.0);
    let s = sat.clamp(0.0, 1.0);
    let v = val.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (rf, gf, bf) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [
        ((rf + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((gf + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((bf + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Half the width of a slider's handle (`base_circle_icon`, 30 x 30 reference px): a press this close to the handle's middle is on it.
const SLIDER_HANDLE_HALF: f32 = 15.0;

/// How far off the handle's middle (`handle`, menu pixels) a press at `x` took a slider: on the handle the handle stays where the pointer found
/// it (`Slider.OnPointerDown` keeps the offset), anywhere else on the track it is 0 and the handle jumps under the pointer. `scale` is the
/// menu's pixels per reference pixel.
pub(crate) fn slider_grab(handle: f32, x: f32, scale: f32) -> f32 {
    slider_grab_on(handle, x, scale).unwrap_or(0.0)
}

/// [`slider_grab`], or `None` when the press is not on the handle at all (it is on the track).
pub(crate) fn slider_grab_on(handle: f32, x: f32, scale: f32) -> Option<f32> {
    let off = x - handle;
    (off.abs() <= SLIDER_HANDLE_HALF * scale).then_some(off)
}

/// [`slider_grab_on`] for a slider whose handle sits at `fraction` (`0..=1`) of the track `track` (reference px): how far from the handle's middle a
/// press at `x` (reference px) is, `None` when it is on the track (`Slider.OnPointerDown`).
pub(crate) fn slider_grab_at(fraction: f32, track: (f32, f32), x: f32) -> Option<f32> {
    let handle = track.0 + fraction.clamp(0.0, 1.0) * (track.1 - track.0);
    slider_grab_on(handle, x, 1.0)
}

/// Whether a held slider follows the pointer at `x`: not while a press on its handle (`press_x`, where it was) has not moved yet. The first
/// movement frees it for good (`press_x` goes), so the value then follows the pointer's travel from the offset the press took.
pub(crate) fn slider_follow(press_x: &mut Option<f32>, x: f32) -> bool {
    match *press_x {
        Some(at) if (x - at).abs() < 0.5 => false,
        Some(_) => {
            *press_x = None;
            true
        }
        None => true,
    }
}

/// Interactive menu state (also used by the deterministic screenshot path).
#[derive(Clone, Debug)]
pub struct MenuState {
    view: MenuView,
    selected: usize,
    saves: Vec<PathBuf>,
    saves_dir: PathBuf,
    scenarios: Vec<PathBuf>,
    status: String,
    pending: Option<PathBuf>,
    /// Whether `pending` is a saved game (Continue, Load Game) and not a new scenario: only a loaded game honours *Pause After Load*.
    pending_save: bool,
    /// The champion picked for the challenge list (`ScenarioSelectorPanel.selectedChampion`).
    champion: Option<crate::challenge_run::Champion>,
    /// What the pending world is, when it is a challenge scenario (`StartChallenge`).
    pending_challenge: Option<crate::challenge_run::ChallengeStart>,
    /// The champion's bibite in its 110 x 110 box (`ChampionPreview/BibitePreview`) and what it was made for (file, scale).
    champion_picture: Option<std::sync::Arc<crate::ui::UiTexture>>,
    champion_picture_for: Option<(PathBuf, i64)>,
    settings: MenuSettings,
    settings_path: Option<PathBuf>,
    templates: Vec<bibites_io::storage::LibraryEntry>,
    library_selected: Option<usize>,
    /// The genes of the templates read for the Library's preview, by file (a file that does not read is `None`).
    library_genomes: std::collections::HashMap<PathBuf, Option<bibites_core::genome::Genome>>,
    /// The picture of the selected template's bibite (the Library's `BibitePreview`), made by the window loop
    /// (it has the game's sprites).
    library_picture: Option<std::sync::Arc<crate::ui::UiTexture>>,

    /// The data folder the Library lists (`Bibites/Templates`, `Bibites`) and "Open folder" shows: the one this port saves to ([`library_roots`]).
    library_root: Option<PathBuf>,
    /// The other data folders the Library lists after it (the installed game's, when the port saves to a folder of its own: the alpha's `Play.bat`).
    library_extra: Vec<PathBuf>,
    /// The Library's tab: 0 Templates, 1 Saved (`BibiteTemplateSelectorPanel.OpenTab`).
    library_tab: u8,
    /// The Library's delete warning (`fileDeletionWarning`) is up.
    confirm_library_delete: bool,
    /// The Library is open to pick a template for something else.
    pick: Option<TemplatePick>,
    /// The screen to go back to when the pick ends (the scenario editor).
    pick_return: MenuView,
    pending_template: Option<PathBuf>,
    newgame_scenario: Option<usize>,
    newgame_options: [usize; 5],
    scenario_entries: Vec<ScenarioEntry>,
    showing_challenges: bool,
    selected_entry: Option<usize>,
    /// The open colour picker modal (`SettingsColorPicker`), when editing a colour setting.
    color_picker: Option<ColorPickerState>,
    /// The open dropdown list (`TMP_Dropdown.Show`): a New Game modifier, a Settings row, or a
    /// zone / default bibite field of the scenario editor.
    dropdown: Option<crate::dropdown::Open>,
    /// The control the last click landed on (reference px: `x, y, w, h`).
    click_rect: [f32; 4],
    /// Ctrl is held (the scenario editor's curve graph adds and removes points with it).
    pub ctrl_down: bool,
    /// Shift is held (a press in a text field of the scenario editor extends the selection).
    pub shift_down: bool,
    /// The pointer (screen px), for the open list's hover row.
    cursor: Vec2,
    data_roots: Vec<PathBuf>,
    challenge_best: Option<(f32, u8, String)>,
    include_autosaves: bool,
    selected_save: Option<usize>,
    selected_preview: Option<std::sync::Arc<crate::ui::UiTexture>>,
    /// How far each list and tab is scrolled (reference px, by [`scroll_index`]): a `ScrollRect` keeps its place while the title scene lives, and one
    /// list's place is not another's.
    scrolls: [f32; SCROLL_VIEWS],
    /// The elastic pull-back's speed (`SmoothDamp`'s velocity).
    scroll_speed: f32,
    /// The Load Game list's scrollbar handle is held: where the pointer took it (reference px under the handle's top).
    bar_grab: Option<f32>,
    /// How the current screen's scroll view differs from the capture's (1080p) in the canvas the screen is drawn in: its left and top edge moved,
    /// its width and height changed (`[dx, dy, dw, dh]`, reference px; set when the screen's frame is built, zero in a canvas of the capture's size).
    list_delta: std::cell::Cell<[f32; 4]>,
    /// The same for the New Game screen's parameters panel, which the TPS settings popup covers (`[dx, dy, dw, dh]`).
    tps_delta: std::cell::Cell<[f32; 4]>,
    /// A press on a scrolling screen waits for its release: where it began, the scroll then, whether it became a drag of the content.
    content_drag: Option<(Vec2, f32, bool)>,
    /// A slider of a Settings page or of the New Game TPS panel is held: the pointer moves it until the button is let go.
    slider_drag: Option<HeldSlider>,
    /// The speed the list keeps after a drag (`ScrollRect.inertia`, `decelerationRate` 0.135 a second).
    inertia: f32,
    /// Modifiers the user changed (only those override the scenario's own values).
    newgame_dirty: [bool; 5],
    save_dates: Vec<String>,
    save_card: Option<bibites_io::storage::SaveCard>,
    save_preview: Option<std::sync::Arc<crate::ui::UiTexture>>,
    confirm_delete: bool,
    /// The error popups waiting (`PopupManager.DisplayError`: source, text), the first one showing.
    errors: Vec<(String, String)>,
    /// The check of the Load list's saves that runs beside the window ([`MenuState::report_corrupted_saves`]).
    save_check: SaveCheckSlot,
    /// The "do not show again" checkbox of the warning popup that is up is ticked
    /// (`WarningHandle.doNotShowAgain.isOn`; every popup starts unticked).
    confirm_checked: bool,
    settings_tab: u8,
    /// The Graphics page's sub-panels that are open (`SubSettingsGroupHandle.ToggleSubSettingsPanel`), by the index of their master check box.
    sub_open: Vec<u16>,
    user_settings: crate::user_settings::UserSettings,
    /// The "TPS settings" popup of the New Game screen is showing.
    tps_open: bool,
    /// Drawn over a running world (in-game Settings/Library/Achievements/Tools/Credits
    /// panels reuse the title-menu screens): dim backdrop, no world-starting actions.
    overlay: bool,
    /// Simulation TPS, brain / decay update factors, vision lookup / sensing factors.
    tps_values: [i32; 5],
    /// The scenario draft while the scenario editor is open.
    editor: Option<Box<crate::scenario_editor::EditorState>>,
    /// The animated title video is playing behind the screens that show the background
    /// (`menu_video`): their frames then leave the background out.
    video_background: bool,
}

/// `ScenarioIndependentSettings` keys behind the five TPS sliders.
pub const TPS_SETTING_KEYS: [&str; 5] = [
    "simTPS",
    "brainTPS",
    "decayTPS",
    "visionLookupUpdateFactor",
    "visionSenseUpdateFactor",
];
/// Slider labels, units and ranges (`ScenarioIndependentSettings`).
pub const TPS_SLIDERS: [(&str, &str, i32, i32); 5] = [
    ("Ticks Per Second", " tps", 5, 100),
    ("Brain Update Factor", " X", 1, 100),
    ("Decay Update Factor", " X", 1, 100),
    ("Vision Lookup Factor", " X", 1, 100),
    ("Vision Sensing Factor", " X", 1, 50),
];

impl MenuState {
    /// Builds the initial menu for a saves directory and canonical scenario.
    #[must_use]
    pub fn new(default_scenario: Option<PathBuf>, saves_dir: &Path) -> Self {
        let saves = scan_saves(saves_dir);
        let default_scenario = default_scenario.filter(|path| path.is_file());
        let status = match (&default_scenario, saves.first()) {
            (Some(_), _) => String::new(),
            (None, Some(_)) => "Default scenario not found; choose a save".to_owned(),
            (None, None) => "No Default.zip or saves found".to_owned(),
        };
        let scenarios = default_scenario
            .as_deref()
            .and_then(Path::parent)
            .map_or_else(Vec::new, scan_scenarios);
        let user_settings = crate::user_settings::UserSettings::load(Some(
            bibites_io::storage::StoragePaths::default_local()
                .root
                .join("game_user_settings.json"),
        ));
        let mut library_folders = library_roots().into_iter();
        let library_root = library_folders.next();
        let library_extra: Vec<PathBuf> = library_folders.collect();
        let templates = list_library_roots(library_root.as_deref(), &library_extra);
        // `FillLists` selects the first item.
        let library_selected = (!templates.is_empty()).then_some(0);
        Self {
            view: MenuView::Main,
            selected: 0,
            saves,
            saves_dir: saves_dir.to_path_buf(),
            scenarios,
            status,
            pending: None,
            pending_save: false,
            champion: None,
            pending_challenge: None,
            champion_picture: None,
            champion_picture_for: None,
            settings: MenuSettings::default(),
            settings_path: None,
            templates,
            library_selected,
            library_genomes: std::collections::HashMap::new(),
            library_picture: None,
            library_root,
            library_extra,
            library_tab: 0,
            confirm_library_delete: false,
            pick: None,
            pick_return: MenuView::Main,
            pending_template: None,
            newgame_scenario: None,
            newgame_options: [2, 4, 3, 3, 4],
            scenario_entries: Vec::new(),
            showing_challenges: false,
            selected_entry: None,
            color_picker: None,
            dropdown: None,
            click_rect: [0.0; 4],
            ctrl_down: false,
            shift_down: false,
            cursor: Vec2::ZERO,
            data_roots: Vec::new(),
            challenge_best: None,
            include_autosaves: user_settings.flag("Include autosaves"),
            selected_save: None,
            selected_preview: None,
            scroll_speed: 0.0,
            scrolls: {
                let mut scrolls = [0.0; SCROLL_VIEWS];
                scrolls[scroll_index(MenuView::Credits)] = CREDITS_START_SCROLL;
                scrolls
            },
            bar_grab: None,
            list_delta: std::cell::Cell::new([0.0; 4]),
            tps_delta: std::cell::Cell::new([0.0; 4]),
            content_drag: None,
            slider_drag: None,
            inertia: 0.0,
            newgame_dirty: [true; 5],
            save_dates: Vec::new(),
            save_card: None,
            save_preview: None,
            confirm_delete: false,
            errors: Vec::new(),
            save_check: SaveCheckSlot::default(),
            confirm_checked: false,
            settings_tab: 0,
            sub_open: Vec::new(),
            tps_open: false,
            overlay: false,
            tps_values: user_settings.tps_defaults(),
            editor: None,
            video_background: false,
            user_settings,
        }
    }

    /// Builds a menu that persists settings to `settings_path`.
    #[must_use]
    pub fn new_with_settings(
        default_scenario: Option<PathBuf>,
        saves_dir: &Path,
        settings_path: &Path,
    ) -> Self {
        let mut menu = Self::new(default_scenario, saves_dir);
        if let Some(settings) = load_settings(settings_path) {
            menu.settings = settings;
        }
        menu.settings_path = Some(settings_path.to_path_buf());
        menu
    }

    /// Current options (applied to a newly opened world).
    #[must_use]
    pub fn settings(&self) -> MenuSettings {
        self.settings
    }

    /// Scene visibility implied by the current options.
    #[must_use]
    pub fn scene_options(&self) -> crate::render::SceneOptions {
        crate::render::SceneOptions {
            grid: self.settings.grid,
            zones: self.settings.zones,
            pellets: self.settings.pellets,
            pheromones: self.settings.pheromones,
            ..crate::render::SceneOptions::default()
        }
    }

    /// HUD visibility implied by the current options.
    #[must_use]
    pub fn show_hud(&self) -> bool {
        self.settings.hud
    }

    /// Scenarios offered by the New view.
    #[must_use]
    #[allow(dead_code)] // The runtime renders scenario entries with their metadata; tests inspect paths.
    pub fn scenarios(&self) -> &[PathBuf] {
        &self.scenarios
    }

    /// Local bibite templates listed by the Library view.
    #[must_use]
    pub fn templates(&self) -> &[bibites_io::storage::LibraryEntry] {
        &self.templates
    }

    /// Selected library template path (when a template row is selected).
    #[must_use]
    pub fn pending_template(&self) -> Option<&Path> {
        self.pending_template.as_deref()
    }

    /// Scenario used by Create New/Accept (default scenario or first scenario).
    fn library_scenario(&self) -> Option<PathBuf> {
        self.scenarios.first().cloned()
    }

    /// Current view.
    #[must_use]
    pub fn view(&self) -> MenuView {
        self.view
    }

    /// Current selected row.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Status line (e.g. missing Default.zip).
    #[must_use]
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Records a load/status error and returns to the main menu.
    pub fn fail(&mut self, message: impl Into<String>) {
        self.view = MenuView::Main;
        self.selected = 0;
        self.pending = None;
        self.pending_save = false;
        self.pending_challenge = None;
        self.status = message.into();
    }

    /// Saves directory currently scanned.
    #[must_use]
    pub fn saves_dir(&self) -> &Path {
        &self.saves_dir
    }

    /// Paths offered in the Load Game view.
    #[must_use]
    #[allow(dead_code)] // used by the window/load-game integration in follow-ups
    pub fn saves(&self) -> &[PathBuf] {
        &self.saves
    }

    /// Pending world path while the Loading view is shown.
    #[must_use]
    pub fn pending(&self) -> Option<&Path> {
        self.pending.as_deref()
    }

    /// Whether the pending world is a saved game (`SimulationManager.Start`: `loadedGame`) and not a new scenario.
    #[must_use]
    pub fn pending_is_save(&self) -> bool {
        self.pending_save
    }

    /// The challenge the pending world is, when `StartChallenge` started it (the champion row goes into the world).
    #[must_use]
    pub fn pending_challenge(&self) -> Option<&crate::challenge_run::ChallengeStart> {
        self.pending_challenge.as_ref()
    }

    /// The champion picked in the New Game screen's challenge list.
    #[must_use]
    pub fn champion(&self) -> Option<&crate::challenge_run::Champion> {
        self.champion.as_ref()
    }

    /// A menu on the New Game screen with one challenge entry and one Library row of its own (the player's folders are not used).
    #[cfg(test)]
    pub(crate) fn for_challenge_tests(tag: &str) -> (MenuState, PathBuf, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("rustibites-chal-menu-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let mut menu = Self::new(None, &dir);
        menu.user_settings =
            crate::user_settings::UserSettings::load(Some(dir.join("settings.json")));
        let scenario = dir.join("Little Rabbits.zip");
        let champion = dir.join("Basic.bb8template");
        menu.scenario_entries = vec![
            ScenarioEntry {
                path: dir.join("Plain.zip"),
                name: "Plain".to_owned(),
                description: String::new(),
                version: "0.6.3".to_owned(),
                is_official: false,
                is_challenge: false,
                rank: 1,
                stars: Default::default(),
                preview_png: None,
            },
            ScenarioEntry {
                path: scenario.clone(),
                name: "Little Rabbits".to_owned(),
                description: "Grow.".to_owned(),
                version: "0.6.3".to_owned(),
                is_official: false,
                is_challenge: true,
                rank: 2,
                stars: ["a".to_owned(), "b".to_owned(), "c".to_owned()],
                preview_png: None,
            },
        ];
        menu.templates = vec![bibites_io::storage::LibraryEntry {
            name: "Basic bibite".to_owned(),
            description: String::new(),
            version: "0.6.3".to_owned(),
            is_official: true,
            n_hidden_nodes: 0,
            n_synapses: 0,
            path: champion.clone(),
            kind: bibites_io::storage::TemplateKind::Template,
        }];
        menu.view = MenuView::NewGame;
        (menu, scenario, champion)
    }

    /// Picks `path` as the champion without the Library (headless captures and tests); its name is the file's.
    pub fn set_champion(&mut self, path: PathBuf) {
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.champion = Some(crate::challenge_run::Champion { path, name });
    }

    /// Sets the highlighted row (mouse hover/click).
    pub fn select(&mut self, index: usize) {
        if index < self.row_count() {
            self.selected = index;
        }
    }

    /// Maps a window-space click to a menu row using the same layout as
    /// [`MenuState::build_frame`]: `x`, `y`, `width` and `height` are in the menu picture's own pixels (the picture is painted at its size
    /// and stretched to the window; [`picture_point`] brings the pointer there).
    #[must_use]
    pub fn hit_row(
        &self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        runtime: Option<&RuntimeUi>,
    ) -> Option<usize> {
        if self.view == MenuView::Loading {
            return None;
        }
        if self.view == MenuView::Main
            && let Some(runtime) = runtime
        {
            for (index, (pos, size)) in runtime.menu_button_rects(width, height).iter().enumerate()
            {
                if x >= pos.x && x <= pos.x + size.x && y >= pos.y && y <= pos.y + size.y {
                    return Some(index);
                }
            }
            return None;
        }
        let panel_width = (width * 0.52).clamp(420.0, 760.0);
        let panel_x = (width - panel_width) * 0.5;
        let panel_y = (height * 0.14).max(48.0);
        let row_width = panel_width - 72.0;
        let mut row_y = panel_y + 138.0;
        for index in 0..self.row_count() {
            if x >= panel_x + 36.0
                && x <= panel_x + 36.0 + row_width
                && y >= row_y
                && y <= row_y + 52.0
            {
                return Some(index);
            }
            row_y += 52.0 + 10.0;
        }
        None
    }

    /// Rows of the current view (game-style main menu order).
    #[must_use]
    pub fn rows(&self) -> Vec<String> {
        match self.view {
            MenuView::Main => vec![
                "Continue".to_owned(),
                "New".to_owned(),
                "Load".to_owned(),
                "Bibite Library".to_owned(),
                "Settings".to_owned(),
                "Achievements".to_owned(),
                "Additional Tools".to_owned(),
                "Credits".to_owned(),
                "Quit".to_owned(),
            ],
            MenuView::NewGame => {
                let mut rows: Vec<String> = self
                    .scenarios
                    .iter()
                    .take(8)
                    .map(|path| {
                        let selected = self.newgame_scenario.is_some_and(|index| {
                            self.scenarios
                                .get(index)
                                .is_some_and(|chosen| chosen == path)
                        });
                        format!("{}{}", if selected { "> " } else { "" }, file_label(path))
                    })
                    .collect();
                if rows.is_empty() {
                    rows.push("(no scenarios found)".to_owned());
                }
                rows.push(format!(
                    "Size: {}",
                    NEWGAME_SIZE_OPTIONS[self.newgame_options[0]]
                ));
                rows.push(format!(
                    "Biomass Density: {}",
                    NEWGAME_BIOMASS_OPTIONS[self.newgame_options[1]]
                ));
                rows.push(format!(
                    "Fertility: {}",
                    NEWGAME_FERTILITY_OPTIONS[self.newgame_options[2]]
                ));
                rows.push(format!(
                    "Radioactivity: {}",
                    NEWGAME_RADIO_OPTIONS[self.newgame_options[3]]
                ));
                rows.push(format!(
                    "Limit Bibites: {}",
                    NEWGAME_LIMIT_OPTIONS[self.newgame_options[4]]
                ));
                rows.push("Create Scenario & Start".to_owned());
                rows.push("Back".to_owned());
                rows
            }
            MenuView::LoadGame => {
                let mut rows: Vec<String> = self
                    .saves
                    .iter()
                    .take(8)
                    .map(|path| file_label(path))
                    .collect();
                if rows.is_empty() {
                    rows.push("(no saves found)".to_owned());
                }
                rows.push("Back".to_owned());
                rows
            }
            MenuView::Settings => vec![
                format!("Grid: {}", on_off(self.settings.grid)),
                format!("Zones: {}", on_off(self.settings.zones)),
                format!("Pellets: {}", on_off(self.settings.pellets)),
                format!("Pheromones: {}", on_off(self.settings.pheromones)),
                format!("HUD: {}", on_off(self.settings.hud)),
                format!("Simulation TPS: {}", self.settings.sim_tps),
                "Apply & Back".to_owned(),
                "Reset Defaults".to_owned(),
                "Back".to_owned(),
            ],
            MenuView::Library => {
                let mut rows: Vec<String> = self
                    .templates()
                    .iter()
                    .take(8)
                    .map(|entry| {
                        let selected = self
                            .library_selected
                            .and_then(|index| self.templates.get(index))
                            .is_some_and(|selected| selected.path == entry.path);
                        format!(
                            "{}{}  [{}]  {}",
                            if selected { "> " } else { "" },
                            entry.name,
                            entry.kind.as_str(),
                            entry.description.chars().take(48).collect::<String>(),
                        )
                    })
                    .collect();
                if rows.is_empty() {
                    rows.push("(no local templates found)".to_owned());
                }
                rows.push("Create New (starter)".to_owned());
                rows.push("Accept".to_owned());
                rows.push("Edit".to_owned());
                rows.push("Back".to_owned());
                rows
            }
            MenuView::Achievements => {
                let mut rows: Vec<String> = ACHIEVEMENTS
                    .iter()
                    .take(7)
                    .map(|name| format!("{name}  [locked]"))
                    .collect();
                rows.push("Back".to_owned());
                rows
            }
            MenuView::Tools => {
                let mut rows: Vec<String> = TOOLS.iter().map(|tool| (*tool).to_owned()).collect();
                rows.push("Back".to_owned());
                rows
            }
            MenuView::Credits => {
                let mut rows: Vec<String> = CREDITS.iter().map(|line| (*line).to_owned()).collect();
                rows.push("Back".to_owned());
                rows
            }
            MenuView::Loading | MenuView::ScenarioEditor => Vec::new(),
        }
    }

    /// Number of selectable rows in the current view.
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.rows().len()
    }

    /// Moves the highlight by `delta` rows, wrapping.
    pub fn move_selection(&mut self, delta: isize) {
        let count = self.row_count();
        if count == 0 {
            self.selected = 0;
            return;
        }
        let current = self.selected.min(count - 1) as isize;
        self.selected = (current + delta).rem_euclid(count as isize) as usize;
    }

    /// Activates the highlighted row. View changes mutate `self`; starting a
    /// world or quitting returns an action.
    #[must_use]
    pub fn activate(&mut self) -> MenuAction {
        match self.view {
            MenuView::Main => match self.selected {
                0 => self.continue_latest(),
                1 => {
                    self.view = MenuView::NewGame;
                    self.selected = 0;
                    self.status.clear();
                    MenuAction::None
                }
                2 => {
                    self.open_load_game();
                    MenuAction::None
                }
                3 => {
                    self.open_view(MenuView::Library);
                    MenuAction::None
                }
                4 => {
                    self.open_view(MenuView::Settings);
                    MenuAction::None
                }
                5 => {
                    self.open_view(MenuView::Achievements);
                    MenuAction::None
                }
                6 => {
                    self.open_view(MenuView::Tools);
                    MenuAction::None
                }
                7 => {
                    self.open_view(MenuView::Credits);
                    MenuAction::None
                }
                _ => MenuAction::Quit,
            },
            MenuView::NewGame => self.activate_newgame(),
            MenuView::LoadGame => {
                if self.selected < self.saves.len() {
                    self.start_save(self.selected)
                } else {
                    self.back_to_main();
                    MenuAction::None
                }
            }
            MenuView::Settings => self.activate_setting(self.selected),
            MenuView::Library => self.activate_library(),
            MenuView::Achievements | MenuView::Tools | MenuView::Credits => {
                let rows = self.rows();
                if self.selected + 1 >= rows.len() {
                    self.back_to_main();
                } else {
                    self.status = format!("{} - informational entry", rows[self.selected]);
                }
                MenuAction::None
            }
            MenuView::Loading | MenuView::ScenarioEditor => MenuAction::None,
        }
    }

    fn activate_newgame(&mut self) -> MenuAction {
        let scenario_count = self.scenarios.len().min(8);
        if self.selected < scenario_count {
            self.newgame_scenario = Some(self.selected);
            self.status = format!("scenario: {}", file_label(&self.scenarios[self.selected]));
            return MenuAction::None;
        }
        let option_row = self.selected - scenario_count;
        if option_row < 5 {
            self.newgame_options[option_row] =
                (self.newgame_options[option_row] + 1) % NEWGAME_OPTION_COUNTS[option_row];
            return MenuAction::None;
        }
        if option_row == 5 {
            return self.generate_newgame();
        }
        self.back_to_main();
        MenuAction::None
    }

    /// Applies the New Game panel's modifiers (size, biomass density, fertility, radioactivity,
    /// bibite limit) and its TPS sliders to `settings`: in the game these are the same settings
    /// the scenario editor edits.
    fn apply_newgame_modifiers(&self, settings: &mut bibites_core::settings::SimSettings) {
        use bibites_core::settings::SettingValue;
        let size = NEWGAME_SIZE_VALUES[self.newgame_options[0]];
        let density = NEWGAME_BIOMASS_VALUES[self.newgame_options[1]];
        let fertility = NEWGAME_FERTILITY_VALUES[self.newgame_options[2]];
        let dirty = self.newgame_dirty;
        if dirty[0] {
            settings
                .independents
                .set_raw("SimulationSize", SettingValue::Float(size));
        }
        if dirty[1] {
            settings
                .independents
                .set_raw("biomassDensity", SettingValue::Float(density));
        }
        if dirty[2] {
            settings
                .independents
                .set_raw("pelletGrowth", SettingValue::Float(fertility));
        }
        let (chance, variance) = NEWGAME_RADIO_LEVELS[self.newgame_options[3]];
        if dirty[3] {
            settings
                .scenario
                .set_raw("backgroundMutationChance", SettingValue::Float(chance));
            settings
                .scenario
                .set_raw("backgroundMutationVariance", SettingValue::Float(variance));
        }
        // The panel's TPS values are the live settings when the game starts.
        for (key, value) in TPS_SETTING_KEYS.into_iter().zip(self.tps_values) {
            settings.independents.set_raw(key, SettingValue::Int(value));
        }
        match self.newgame_options[4] {
            _ if !dirty[4] => {}
            4 => {
                settings
                    .independents
                    .set_raw("limitBibiteBirth", SettingValue::Bool(false));
                settings
                    .independents
                    .set_raw("bibiteLimit", SettingValue::Int(50));
            }
            index => {
                settings
                    .independents
                    .set_raw("limitBibiteBirth", SettingValue::Bool(true));
                settings.independents.set_raw(
                    "bibiteLimit",
                    SettingValue::Int([50, 100, 200, 500][index.min(3)]),
                );
            }
        }
    }

    /// Generates a fresh scenario/save from the selected scenario + options.
    fn generate_newgame(&mut self) -> MenuAction {
        let scenario = self
            .newgame_scenario
            .and_then(|index| self.scenarios.get(index))
            .cloned()
            .or_else(|| self.scenarios.first().cloned());
        let Some(scenario) = scenario else {
            self.status = "No scenario selected".to_owned();
            return MenuAction::None;
        };
        let generated: Result<PathBuf, String> = (|| {
            let bundle =
                bibites_io::load_scenario_bundle(&scenario).map_err(|error| error.to_string())?;
            let mut settings = bibites_io::world::scenario_effective_settings(&bundle, None);
            self.apply_newgame_modifiers(&mut settings);
            let templates = bundle
                .templates
                .iter()
                .map(|(name, loaded)| {
                    bibites_core::world::TemplateSource::new(
                        name.clone(),
                        loaded.genome.clone(),
                        loaded.meta.clone(),
                        loaded.brain.clone(),
                    )
                })
                .collect::<Vec<_>>();
            let _world = bibites_core::world::World::new_fresh_scenario(
                settings.clone(),
                bundle.scenario.clone(),
                12_345,
                templates,
            )
            .map_err(|error| error.to_string())?;
            let mut out = bundle;
            out.settings = settings.clone();
            out.settings_file.scenario = settings.scenario.clone();
            out.settings_file.recommended = Some(settings.independents.clone());
            out.settings_file.materials = settings.materials;
            let path = std::env::temp_dir().join("rustibites-newgame-scenario.zip");
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            bibites_io::write_scenario_bundle(&out, &path).map_err(|error| error.to_string())?;
            Ok::<PathBuf, String>(path)
        })();
        match generated {
            Ok(path) => {
                self.begin_loading(path.clone(), false);
                MenuAction::Start(path)
            }
            Err(error) => {
                self.status = format!("Could not generate scenario: {error}");
                MenuAction::None
            }
        }
    }

    fn activate_library(&mut self) -> MenuAction {
        let templates = self.templates.len().min(8);
        if self.selected < templates {
            self.library_selected = Some(self.selected);
            self.status = format!("selected {}", self.templates[self.selected].name);
            return MenuAction::None;
        }
        match self.selected - templates {
            0 => self.start_library_world(None),
            1 => {
                let template = self
                    .library_selected
                    .and_then(|index| self.templates.get(index))
                    .map(|entry| entry.path.clone());
                self.start_library_world(template)
            }
            2 => {
                self.status = "Bibite editor screens are not available yet".to_owned();
                MenuAction::None
            }
            _ => {
                self.back_to_main();
                MenuAction::None
            }
        }
    }

    fn start_library_world(&mut self, template: Option<PathBuf>) -> MenuAction {
        let Some(scenario) = self.library_scenario() else {
            self.status = "No scenario available for a new world".to_owned();
            return MenuAction::None;
        };
        self.pending_template = template;
        self.begin_loading(scenario.clone(), false);
        MenuAction::Start(scenario)
    }

    /// `GameManager.Continue`: the newest save, autosaves included
    /// (`SaveController.GetLastSave`).
    fn continue_latest(&mut self) -> MenuAction {
        let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
        let mut dirs: Vec<PathBuf> = Vec::new();
        for root in &self.data_roots {
            dirs.push(root.join("Savefiles"));
            dirs.push(root.join("Savefiles").join("Autosaves"));
        }
        // The committed test saves / `--saves-dir` are a fallback for machines without
        // the game's own folder (otherwise they would list copies the game never shows).
        if !self
            .data_roots
            .iter()
            .any(|root| root.join("Savefiles").is_dir())
        {
            dirs.push(self.saves_dir.clone());
        }
        let mut seen = std::collections::HashSet::new();
        for dir in dirs {
            for path in scan_saves(&dir) {
                if !seen.insert(std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone())) {
                    continue;
                }
                let modified = std::fs::metadata(&path)
                    .and_then(|metadata| metadata.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                if newest.as_ref().is_none_or(|(best, _)| modified > *best) {
                    newest = Some((modified, path));
                }
            }
        }
        match newest {
            Some((_, path)) => {
                self.begin_loading(path.clone(), true);
                MenuAction::Start(path)
            }
            None => {
                self.status = "No saves found".to_owned();
                MenuAction::None
            }
        }
    }

    /// `ScenarioSelectorPanel.StartChallenge(asChallenge)`: the selected challenge scenario with the champion's row added; as a
    /// challenge it needs a champion (the "Start Challenge" button is not interactable without one).
    fn start_challenge(&mut self, as_challenge: bool) -> MenuAction {
        let Some(entry) = self.selected_scenario() else {
            self.status = "No scenario selected".to_owned();
            return MenuAction::None;
        };
        if !self.showing_challenges || (as_challenge && self.champion.is_none()) {
            return MenuAction::None;
        }
        let path = entry.path.clone();
        let start = crate::challenge_run::ChallengeStart {
            scenario: path.clone(),
            champion: self.champion.clone(),
            as_challenge,
        };
        self.begin_loading(path.clone(), false);
        self.pending_challenge = Some(start);
        MenuAction::Start(path)
    }

    fn start_save(&mut self, index: usize) -> MenuAction {
        if let Some(path) = self.saves.get(index).cloned() {
            self.begin_loading(path.clone(), true);
            MenuAction::Start(path)
        } else {
            self.status = "No saves found".to_owned();
            MenuAction::None
        }
    }

    fn open_view(&mut self, view: MenuView) {
        self.view = view;
        self.selected = 0;
        self.status.clear();
        // A list opens at its top (`FillLists` builds it again); a tab is only shown again, where it was left.
        if !matches!(view, MenuView::Credits | MenuView::Tools) {
            *self.scroll_slot() = 0.0;
        }
    }

    fn activate_setting(&mut self, index: usize) -> MenuAction {
        match index {
            0 => self.settings.grid = !self.settings.grid,
            1 => self.settings.zones = !self.settings.zones,
            2 => self.settings.pellets = !self.settings.pellets,
            3 => self.settings.pheromones = !self.settings.pheromones,
            4 => self.settings.hud = !self.settings.hud,
            5 => {
                self.settings.sim_tps = match self.settings.sim_tps {
                    15 => 30,
                    30 => 60,
                    60 => 120,
                    _ => 15,
                };
            }
            6 => {
                if let Some(path) = self.settings_path.as_deref()
                    && let Err(error) = save_settings(path, self.settings)
                {
                    self.status = format!("Could not save settings: {error}");
                } else {
                    self.status = "Settings applied".to_owned();
                }
                self.back_to_main();
            }
            7 => {
                self.settings = MenuSettings::default();
                self.status = "Settings reset to defaults".to_owned();
            }
            _ => self.back_to_main(),
        }
        MenuAction::None
    }

    /// Esc: go back one screen (main menu remains).
    pub fn back(&mut self) {
        if self.color_picker.take().is_some() {
            // `SettingsColorPicker.Cancel`: Escape restores the previous value and closes the modal.
            self.slider_drag = None;
            return;
        }
        if self.tps_open {
            // Esc closes the topmost panel first.
            self.tps_open = false;
            return;
        }
        // An open dropdown list closes first (`DropdownItem.OnCancel`).
        if self.dropdown.take().is_some() {
            return;
        }
        // A warning popup is on top of everything: Esc is its Cancel (nothing is deleted or
        // remembered).
        if self.confirm_delete || self.confirm_library_delete {
            self.confirm_delete = false;
            self.confirm_library_delete = false;
            self.confirm_checked = false;
            return;
        }
        match self.view {
            MenuView::Main | MenuView::Loading => {}
            MenuView::ScenarioEditor => self.editor_escape(),
            MenuView::Library if self.pick.is_some() => self.cancel_pick(),
            _ => self.back_to_main(),
        }
    }

    fn back_to_main(&mut self) {
        self.view = MenuView::Main;
        self.selected = 0;
        self.pending_template = None;
    }

    fn begin_loading(&mut self, path: PathBuf, save: bool) {
        self.pending = Some(path);
        self.pending_save = save;
        self.pending_challenge = None;
        self.view = MenuView::Loading;
        self.selected = 0;
    }

    /// What the Library is picking a template for, if anything.
    #[must_use]
    pub fn pick(&self) -> Option<TemplatePick> {
        self.pick
    }

    /// Opens the Library to pick a template (`OpenWithCallBacks(..., submitText: "Select Bibite")`).
    pub fn begin_pick(&mut self, pick: TemplatePick) {
        self.pick = Some(pick);
        self.pick_return = self.view;
        self.library_selected = None;
        self.open_view(MenuView::Library);
    }

    /// Leaves the Library without a pick: back to where it was opened from.
    fn cancel_pick(&mut self) {
        // The champion's Library opens over the New Game screen, which stays where it was (`CancelSelection` closes the Library only).
        let champion = self.pick == Some(TemplatePick::Champion);
        self.pick = None;
        if self.editor.is_some() || champion {
            self.view = self.pick_return;
            self.selected = 0;
        } else {
            self.back_to_main();
        }
    }

    /// The submit button of a Library opened to pick: hands over the selected template.
    fn finish_pick(&mut self) -> MenuAction {
        let Some(entry) = self
            .library_selected
            .and_then(|index| self.templates.get(index))
            .cloned()
        else {
            self.status = "Select a template first".to_owned();
            return MenuAction::None;
        };
        let pick = self.pick.take();
        match pick {
            Some(TemplatePick::DefaultBibite) => {
                let file_name = entry
                    .path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
                    .to_owned();
                if let Some(editor) = self.editor.as_deref_mut() {
                    // The scenario editor adds a default bibite to its draft (the file travels
                    // with the scenario).
                    match std::fs::read(&entry.path) {
                        Ok(bytes) => editor.add_default_bibite(&file_name, bytes),
                        Err(error) => {
                            self.status = format!("Could not read {file_name}: {error}");
                        }
                    }
                    self.view = self.pick_return;
                    self.selected = 0;
                    MenuAction::None
                } else {
                    // Over a running world the caller owns the rows.
                    self.back_to_main();
                    MenuAction::PickedTemplate(entry.path)
                }
            }
            // The placer is a world feature: the caller takes the file.
            Some(TemplatePick::PlaceBibite) => {
                self.back_to_main();
                MenuAction::PickedTemplate(entry.path)
            }
            // `ScenarioSelectorPanel.OnChampionSelected`: the champion is kept and the New Game screen is where it was.
            Some(TemplatePick::Champion) => {
                self.champion = Some(crate::challenge_run::Champion {
                    path: entry.path,
                    name: entry.name,
                });
                self.view = self.pick_return;
                self.selected = 0;
                MenuAction::None
            }
            None => MenuAction::None,
        }
    }

    /// Human-readable title for the current view.
    #[must_use]
    pub fn view_title(&self) -> &'static str {
        match self.view {
            MenuView::Main => "RUSTIBITES",
            MenuView::NewGame => "NEW SIMULATION",
            MenuView::LoadGame => "LOAD GAME",
            MenuView::Settings => "SETTINGS",
            MenuView::Library => "BIBITE LIBRARY",
            MenuView::Achievements => "ACHIEVEMENTS",
            MenuView::Tools => "ADDITIONAL TOOLS",
            MenuView::Credits => "CREDITS",
            MenuView::ScenarioEditor => "SCENARIO EDITOR",
            MenuView::Loading => "LOADING",
        }
    }

    /// Builds the current menu screen as a UI draw list. The title uses the
    /// extracted game fonts; panel geometry is curated because the game menu
    /// session is not extracted yet.
    #[must_use]
    pub fn build_frame(
        &self,
        ui: &UiAssets,
        fonts: &mut FontSet,
        width: f32,
        height: f32,
        runtime: Option<&RuntimeUi>,
    ) -> UiFrame {
        if self.view == MenuView::Main
            && let Some(runtime) = runtime
            && let Some(mut frame) = runtime.build_menu_frame(false, ui, width, height, fonts.sdf())
        {
            tagline::add(&mut frame, width, height);
            if self.video_background {
                // The animated video is drawn behind this frame.
            } else if let Some(texture) = ui.texture_of_alias("menu_background") {
                frame.draws.insert(
                    0,
                    crate::ui::UiDraw::Image {
                        texture,
                        pos: Vec2::ZERO,
                        size: Vec2::new(width, height),
                        tint: [255, 255, 255, 255],
                    },
                );
            } else {
                frame.draws.insert(
                    0,
                    crate::ui::UiDraw::Rect {
                        pos: Vec2::ZERO,
                        size: Vec2::new(width, height),
                        color: [18, 20, 22, 255],
                    },
                );
            }
            return frame;
        }
        if self.view == MenuView::Loading
            && let Some(runtime) = runtime
            && let Some(frame) =
                runtime.build_menu_loading_frame(self, ui, width, height, fonts.sdf())
        {
            return frame;
        }
        if !matches!(self.view, MenuView::Main | MenuView::Loading)
            && let Some(runtime) = runtime
            && let Some(mut frame) =
                runtime.build_menu_view_frame(self, ui, width, height, fonts.sdf())
        {
            // An open dropdown list hangs over the screen, its blocker covering it.
            if let Some(open) = self.dropdown.as_ref() {
                crate::dropdown::emit(
                    &mut frame,
                    ui,
                    fonts.sdf(),
                    open,
                    Vec2::new(width, height),
                    self.cursor,
                );
            }
            return frame;
        }
        let mut frame = UiFrame::new(1.0);
        frame.rect(Vec2::ZERO, Vec2::new(width, height), [24, 26, 30, 255]);
        // A faint horizon/grid band keeps the menu readable over black.
        frame.rect(
            Vec2::new(0.0, height * 0.52),
            Vec2::new(width, height * 0.48),
            [38, 42, 42, 255],
        );
        let panel_width = (width * 0.52).clamp(420.0, 760.0);
        let panel_x = (width - panel_width) * 0.5;
        let panel_y = (height * 0.14).max(48.0);
        frame.rect(
            Vec2::new(panel_x, panel_y),
            Vec2::new(panel_width, height - panel_y - 48.0),
            [18, 20, 22, 245],
        );
        frame.rect(
            Vec2::new(panel_x, panel_y),
            Vec2::new(panel_width, 4.0),
            [206, 164, 72, 255],
        );
        let title = self.view_title();
        let title_px = 42.0;
        let title_width = fonts.measure(FontRole::Bold, title, title_px);
        frame.bold(
            title,
            Vec2::new((width - title_width) * 0.5, panel_y + 34.0),
            title_px,
            [236, 226, 198, 255],
        );
        let subtitle = "The Bibites-compatible simulation";
        let subtitle_px = 17.0;
        let subtitle_width = fonts.measure(FontRole::Body, subtitle, subtitle_px);
        frame.text(
            subtitle,
            Vec2::new((width - subtitle_width) * 0.5, panel_y + 88.0),
            subtitle_px,
            [172, 176, 178, 255],
        );
        let rows = self.rows();
        if self.view == MenuView::Loading {
            let text = self
                .pending
                .as_ref()
                .map(|path| {
                    format!(
                        "Loading {}",
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("world")
                    )
                })
                .unwrap_or_else(|| "Loading world".to_owned());
            frame.bold(
                &text,
                Vec2::new(panel_x + 36.0, panel_y + 170.0),
                24.0,
                [236, 226, 198, 255],
            );
            frame.text(
                "Preparing simulation...",
                Vec2::new(panel_x + 36.0, panel_y + 208.0),
                17.0,
                [172, 176, 178, 255],
            );
            return frame;
        }
        let row_height = 52.0;
        let row_gap = 10.0;
        let row_width = panel_width - 72.0;
        let mut y = panel_y + 138.0;
        for (index, row) in rows.iter().enumerate() {
            let rect = Vec2::new(panel_x + 36.0, y);
            let size = Vec2::new(row_width, row_height);
            let selected = index == self.selected;
            frame.rect(
                rect,
                size,
                if selected {
                    [92, 78, 42, 255]
                } else {
                    [30, 33, 36, 255]
                },
            );
            if selected {
                frame.rect(rect, Vec2::new(4.0, row_height), [236, 196, 96, 255]);
            }
            let px = 20.0;
            let text_width = fonts.measure(FontRole::Body, row, px);
            frame.text(
                row,
                Vec2::new(
                    rect.x + (row_width - text_width) * 0.5,
                    rect.y + (row_height - px) * 0.5,
                ),
                px,
                if selected {
                    [250, 238, 206, 255]
                } else {
                    [214, 216, 216, 255]
                },
            );
            y += row_height + row_gap;
        }
        let footer = if self.status().is_empty() {
            format!(
                "saves: {}   |   arrow keys / Enter / Esc   |   game runtime UI pending",
                self.saves_dir().display()
            )
        } else {
            self.status().to_owned()
        };
        frame.text(
            &footer,
            Vec2::new(panel_x + 28.0, panel_y + (height - panel_y - 48.0) - 34.0),
            14.0,
            [150, 154, 156, 255],
        );
        frame
    }
}

/// One row of the scenario/challenge list (`ScenarioItemReference`) together with
/// what `ScenarioSelectorPanel.SelectScenarioItem` shows when it is selected.
#[derive(Clone, Debug)]
pub struct ScenarioEntry {
    /// Archive path.
    pub path: PathBuf,
    /// `scenario.info` name.
    pub name: String,
    /// `scenario.info` description.
    pub description: String,
    /// Scenario version text.
    pub version: String,
    /// Shipped scenario flag.
    pub is_official: bool,
    /// Challenge flag.
    pub is_challenge: bool,
    /// Official sort rank (`1073741823` when unranked).
    pub rank: i32,
    /// Star objectives (challenges).
    pub stars: [String; 3],
    /// Preview image (first `.png` of the archive).
    pub preview_png: Option<std::sync::Arc<Vec<u8>>>,
}

/// Reads the scenario cards of every `*.zip` in `dirs` (first directory wins on
/// duplicate file names), hiding scenarios older than 0.5.1 like the game does.
#[must_use]
pub fn load_scenario_entries(paths: &[PathBuf]) -> Vec<ScenarioEntry> {
    let mut entries: Vec<ScenarioEntry> = Vec::new();
    let mut seen: Vec<std::ffi::OsString> = Vec::new();
    for path in paths {
        let Some(file_name) = path.file_name().map(std::ffi::OsString::from) else {
            continue;
        };
        if seen.contains(&file_name) {
            continue;
        }
        let Ok(Some(card)) = bibites_io::read_scenario_card(path) else {
            continue;
        };
        seen.push(file_name);
        entries.push(ScenarioEntry {
            path: path.clone(),
            name: card.info.name.clone(),
            description: card.info.description.clone(),
            version: card.info.version_text.clone(),
            is_official: card.info.is_official,
            is_challenge: card.info.is_challenge,
            rank: card.info.rank.unwrap_or(1_073_741_823),
            stars: [
                card.info.stars[0].clone().unwrap_or_default(),
                card.info.stars[1].clone().unwrap_or_default(),
                card.info.stars[2].clone().unwrap_or_default(),
            ],
            preview_png: card.preview_png.map(std::sync::Arc::new),
        });
    }
    // `ScenarioSelectorPanel.ReloadList`: ascending rank (official first), then name.
    entries.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries
}

/// Local UTC offset in seconds (queried once from the OS; 0 when unavailable,
/// the standard library has no local-time zone lookup and unsafe is forbidden).
fn local_utc_offset_secs() -> i64 {
    // The game-preferences reader (one PowerShell run, started in the background at launch) already asked the machine for its offset.
    // A PowerShell of its own here made the first Load Game / Save Game screen of a session freeze for seconds (it was 4.8 s in the
    // real window with the first run still cold). UTC when it is unknown, as the autosaves' names do.
    bibites_io::prefs::GamePrefs::global()
        .utc_offset_minutes()
        .map_or(0, |minutes| minutes * 60)
}

/// `FileInfo.LastWriteTime.ToString("dd/MM/yyyy HH:mm")` in local time.
/// `DateTime.Now.ToString("yyyyMMddHHmmss")` for the sprite generator's file names.
pub(crate) fn file_stamp(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs()) as i64
        + local_utc_offset_secs();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}{:02}{:02}{:02}",
        rem / 3_600,
        (rem % 3_600) / 60,
        rem % 60
    )
}

pub(crate) fn format_save_date(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs()) as i64
        + local_utc_offset_secs();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{day:02}/{month:02}/{year:04} {:02}:{:02}",
        rem / 3_600,
        (rem % 3_600) / 60
    )
}

fn nearest_index(values: &[f32], value: f32) -> usize {
    values
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - value).abs().total_cmp(&(b.1 - value).abs()))
        .map_or(0, |(index, _)| index)
}

mod actions;
pub use actions::*;

#[cfg(test)]
mod tests;
