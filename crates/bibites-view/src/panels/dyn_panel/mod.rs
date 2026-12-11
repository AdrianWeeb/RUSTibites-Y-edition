//! The in-world dynamic settings panel (`DynamicSettingsPanel`, the pen button).
//!
//! The game builds this panel at runtime from `MenuDynamicSettingsManager`: tabs of setting
//! groups whose rows are toggles, linear/log/int sliders and master-toggle sub-groups, all
//! bound to `ScenarioSettings` / `ScenarioIndependentSettings`. The capture only has the first
//! tab with captured (frozen) values, so the panel is regenerated here: the captured chrome
//! (frame, tab buttons, scroll bar) and the captured row prefabs are cloned and repositioned
//! with live labels and values, so the look is the captured one and the contents are live.

use bibites_core::format::FloatValueFormat;
use bibites_core::settings::{MaterialKind, SettingValue};

use crate::setting_ui_data::{SETTING_UI, SettingScope, SettingUi, SettingUiKind};
use crate::ui::UiAction;
use crate::ui_runtime::Node;
use crate::value_edit::{self, Rules, ValueEdit};

mod animator_cards_ui;
mod zone_cards_ui;

/// Reference size the capture was made at.
const REFERENCE_HEIGHT: f32 = 1080.0;
/// Content viewport (`Viewport`): reference px, y down.
const VIEWPORT: [f32; 4] = [929.0, 143.0, 1886.0, 1071.0];
/// Rows span `x0..x1` inside the viewport (15 px padding).
const CONTENT_X: [f32; 2] = [944.0, 1871.0];
/// Scroll bar track (`Scrollbar Vertical`): x0, y0, x1, y1.
const SCROLLBAR: [f32; 4] = [1886.0, 163.0, 1906.0, 1051.0];
/// Row height of toggles and sliders; vertical spacing; group title height.
const ROW_H: f32 = 40.0;
const SPACING: f32 = 20.0;
const TITLE_H: f32 = 50.0;
/// Tab buttons: x of each tab, size, y.
const TAB_X: [f32; 5] = [935.0, 1000.0, 1065.0, 1130.0, 1195.0];
const TAB_Y: f32 = 80.0;
const TAB_SIZE: f32 = 60.0;
/// Panel rectangle (x0, y0, x1, y1).
pub const PANEL: [f32; 4] = [920.0, 80.0, 1920.0, 1080.0];

/// Where a scrolling list of setting groups sits on the screen (the in-world dynamic panel
/// and the scenario editor use the same row prefabs in different frames).
#[derive(Clone, Copy, Debug)]
pub struct ListGeometry {
    /// Visible area `x0, y0, x1, y1` (reference px, y down).
    pub viewport: [f32; 4],
    /// Rows span `x0..x1` (also the width of an expanded sub-panel).
    pub content_x: [f32; 2],
    /// Scroll bar track `x0, y0, x1, y1`.
    pub scrollbar: [f32; 4],
    /// Gap between the viewport top and the first group.
    pub top_pad: f32,
    /// Gap between the last group and the end of the content.
    pub bottom_pad: f32,
}

impl ListGeometry {
    /// The geometry in a canvas where the list's view is `dw` wider and `dh` taller than in the capture (the layout's solution for the view's
    /// `Scroll View`; a canvas that is smaller gives negative numbers). The view keeps at least [`MIN_VIEW_HEIGHT`] reference px.
    #[must_use]
    pub fn grown(mut self, dw: f32, dh: f32) -> Self {
        let dh = dh.max(MIN_VIEW_HEIGHT - (self.viewport[3] - self.viewport[1]));
        self.viewport[2] += dw;
        self.viewport[3] += dh;
        self.content_x[1] += dw;
        self.scrollbar[0] += dw;
        self.scrollbar[2] += dw;
        self.scrollbar[3] += dh;
        self
    }
}

/// The least height (reference px) a list's view keeps in a canvas too low for the captured one.
pub const MIN_VIEW_HEIGHT: f32 = 160.0;

/// How much wider and taller a canvas that is not the capture's makes a list's view (reference px; see [`ListGeometry::grown`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ListReflow {
    /// Width gained by the view.
    pub dw: f32,
    /// Height gained by the view.
    pub dh: f32,
}

/// Geometry of the in-world dynamic settings panel.
pub const DYN_GEOMETRY: ListGeometry = ListGeometry {
    viewport: VIEWPORT,
    content_x: CONTENT_X,
    scrollbar: SCROLLBAR,
    top_pad: 15.0,
    bottom_pad: 15.0,
};

/// Geometry of the in-game panel's Animation tab (`AnimationsPanel`: its scroll view is inset 16 from the panel, the content 15 more; read from the live game).
const ANIMATION_GEOMETRY: ListGeometry = ListGeometry {
    viewport: [936.0, 150.0, 1904.0, 1064.0],
    content_x: [951.0, 1889.0],
    scrollbar: SCROLLBAR,
    top_pad: 15.0,
    bottom_pad: 50.0,
};

/// Scene path of the Zones tab's `TogglePreview` button (its tooltip is found by it).
const TOGGLE_PREVIEW_PATH: &str = "UICanvas/MainUI/Layer1/Panels/Right Panels/DynamicSettingsPanel/ZoneEditorPanel/Scroll View/Viewport/Content/TogglePreview";

/// Whether `session` is one of the generated panels (flat sprite-less images, own toggle hits).
#[must_use]
pub fn is_generated(session: &str) -> bool {
    matches!(session, "dyn_panel" | "scenario_editor")
}

/// How a slider maps its position to the setting value.
#[derive(Clone, Copy, Debug)]
pub enum SliderMode {
    /// `FloatSettingSlider`.
    Linear,
    /// `IntSettingSlider` (whole numbers).
    Int,
    /// `LogFloatSettingSlider(base, span_if_zero)`.
    Log { base: f32, span: Option<f32> },
}

/// One row (or nested group) of a tab.
#[derive(Clone, Debug)]
pub enum Row {
    /// `SettingToggle`.
    Toggle(&'static str),
    /// A slider row.
    Slider(&'static str, SliderMode),
    /// `SubSettingsGroupHandle` with a master toggle and a collapsible sub-panel.
    Sub {
        title: &'static str,
        master: &'static str,
        rows: Vec<Row>,
    },
    /// A nested `SettingsGroupHandle`.
    Group { title: &'static str, rows: Vec<Row> },
    /// `FixedSumSettingsGroupHandle`: the member values always add up to `sum`.
    FixedSum {
        title: &'static str,
        sum: f32,
        rows: Vec<Row>,
    },
    /// Header of a list editor: a `+` button, the title and a "remove all" button (zones, zone
    /// groups, default bibites, animators). `template` is the captured node to clone.
    Header {
        template: &'static str,
        title: &'static str,
        add: UiAction,
        clear: UiAction,
    },
    /// Vertical space of `.0` px.
    Gap(f32),
    /// A captured panel cloned as it is, with click regions on its named buttons.
    Panel {
        template: &'static str,
        buttons: Vec<(&'static str, UiAction)>,
    },
    /// A big section title (`Title (1)`: "Bibite Settings").
    Heading(&'static str),
    /// An empty list: a box of `height` px holding the grey placeholder line.
    #[allow(dead_code)]
    EmptyList {
        template: &'static str,
        text: &'static str,
        height: f32,
    },
    /// A collapsible material block of the Energy tab (`MaterialParametersGroupHandle`):
    /// material index 0 Plant, 1 Meat, 2 Fat, 3 Armor.
    Material(u8),
    /// The items of list `.0` (0 zones, 1 zone groups) as collapsed boxes; while the list is
    /// empty it is the placeholder box instead.
    Items {
        list: u8,
        template: &'static str,
        height: f32,
    },
}

/// A top-level group of a tab (`SettingGroupPrefab`).
#[derive(Clone, Debug)]
pub struct TabGroup {
    /// Group title.
    pub title: &'static str,
    /// Rows.
    pub rows: Vec<Row>,
}

/// `FloatSettingSlider`.
pub const LINEAR: SliderMode = SliderMode::Linear;
/// `IntSettingSlider`.
pub const INT: SliderMode = SliderMode::Int;

/// `LogFloatSettingSlider(base, span)`.
#[must_use]
pub fn log(base: f32, span: Option<f32>) -> SliderMode {
    SliderMode::Log { base, span }
}

/// The groups of a tab, as `MenuDynamicSettingsManager` declares them.
#[must_use]
pub fn tab_groups(tab: u8) -> Vec<TabGroup> {
    use Row::{Group, Slider, Sub, Toggle};
    match tab {
        0 => vec![
            TabGroup {
                title: "Simulation Options",
                rows: vec![
                    Toggle("corpsesEnabled"),
                    Toggle("preventMutations"),
                    Sub {
                        title: "Pellet Options",
                        master: "pelletCollision",
                        rows: vec![Toggle("pelletRotation"), Toggle("pelletMerge")],
                    },
                    Toggle("disableHerding"),
                    Sub {
                        title: "Shade Effect",
                        master: "shadeOutsideOfBounds",
                        rows: vec![Toggle("shadeAvoidance"), Toggle("worldWrapping")],
                    },
                    Sub {
                        title: "Red Death Bloom Settings",
                        master: "enableRedDeath",
                        rows: vec![
                            Slider("redDeathFill", LINEAR),
                            Slider("redDeathBaseDamages", log(10.0, Some(3.0))),
                            Slider("redDeathDamageVelocity", log(10.0, Some(3.0))),
                        ],
                    },
                    Toggle("preventRedPheroProduction"),
                    Toggle("preventGreenPheroProduction"),
                    Toggle("preventBluePheroProduction"),
                ],
            },
            TabGroup {
                title: "Cheat Options",
                rows: vec![Sub {
                    title: "Void Avoidance Settings",
                    master: "voidAvoidance",
                    rows: vec![Slider("voidAvoidanceDistance", LINEAR)],
                }],
            },
            TabGroup {
                title: "Simulation Performance Parameters",
                rows: vec![
                    Slider("simTPS", SliderMode::Int),
                    Slider("brainTPS", SliderMode::Int),
                    Slider("decayTPS", SliderMode::Int),
                    Slider("visionLookupUpdateFactor", SliderMode::Int),
                    Slider("visionSenseUpdateFactor", SliderMode::Int),
                    Slider("minPelletSize", log(10.0, Some(3.5))),
                ],
            },
            TabGroup {
                title: "Physics Parameters",
                rows: vec![
                    Slider("dragCoefficient", LINEAR),
                    Toggle("disableDragOnHeldPellet"),
                ],
            },
        ],
        // `ZoneEditorPanel`: the "Zones Parameters" group (`MenuDynamicSettingsManager`), then the
        // same Zones and Zone Groups lists as the scenario editor's tab, now editing the live zones.
        1 => vec![
            TabGroup {
                title: "Zones Parameters",
                rows: vec![
                    Slider("biomassDensity", log(10.0, Some(3.5))),
                    Slider("pelletGrowth", log(10.0, Some(3.5))),
                    Slider("globalZoneSpeed", log(10.0, Some(6.0))),
                    Slider("pelletEnergy", log(10.0, None)),
                ],
            },
            // The wrapper of the parameters group is taller than the group (as in the editor).
            TabGroup {
                title: "",
                rows: vec![Row::Gap(40.0)],
            },
            TabGroup {
                title: "",
                rows: vec![Row::Header {
                    template: "Zones Header",
                    title: "Zones",
                    add: UiAction::Invoke(crate::ui::ControlCommand::AddZone),
                    clear: UiAction::Invoke(crate::ui::ControlCommand::RequestClearZones),
                }],
            },
            TabGroup {
                title: "",
                rows: vec![Row::Items {
                    list: 0,
                    template: "NoZones",
                    height: 100.0,
                }],
            },
            TabGroup {
                title: "",
                rows: vec![Row::Header {
                    template: "Group Header",
                    title: "Zone Groups",
                    add: UiAction::Invoke(crate::ui::ControlCommand::AddZoneGroup),
                    clear: UiAction::Invoke(crate::ui::ControlCommand::ClearZoneGroups),
                }],
            },
            TabGroup {
                title: "",
                rows: vec![Row::Items {
                    list: 1,
                    template: "NoGroups",
                    height: 99.0,
                }],
            },
        ],
        2 => vec![
            // `DefaultBibitesPanel`: the `+`, the title, "remove all", then the items.
            TabGroup {
                title: "",
                rows: vec![
                    // (The in-game panel's title is "Bibite Templates" and no "Bibite Settings" heading follows the list: both read from the
                    // live game; the scenario editor's own declaration has the other two.)
                    Row::Header {
                        template: "Top Header",
                        title: "Bibite Templates",
                        add: UiAction::Invoke(crate::ui::ControlCommand::AddDefaultBibite),
                        clear: UiAction::Invoke(
                            crate::ui::ControlCommand::RequestClearDefaultBibites,
                        ),
                    },
                    Row::Items {
                        list: 2,
                        template: "",
                        height: 0.0,
                    },
                ],
            },
            TabGroup {
                title: "Virgin Bibite Options",
                rows: vec![
                    Slider("virginSpawnRate", LINEAR),
                    Sub {
                        title: "Limit Bibite Birth",
                        master: "limitBibiteBirth",
                        rows: vec![Slider("bibiteLimit", SliderMode::Int)],
                    },
                    Slider("backgroundMutationChance", LINEAR),
                    Slider("backgroundMutationVariance", LINEAR),
                    Slider("relativeMutationShare", LINEAR),
                    Row::FixedSum {
                        title: "Brain Mutation Probabilities",
                        sum: 1.0,
                        rows: vec![
                            Slider("synapseMutationChance", LINEAR),
                            Slider("neuronMutationChance", LINEAR),
                        ],
                    },
                    Row::FixedSum {
                        title: "Synapse Mutation Probabilities",
                        sum: 1.0,
                        rows: vec![
                            Slider("synapseChangeChance", LINEAR),
                            Slider("synapseFlipChance", LINEAR),
                            Slider("synapseToggleChance", LINEAR),
                            Slider("synapseAddChance", LINEAR),
                            Slider("synapseRemoveChance", LINEAR),
                        ],
                    },
                    Row::FixedSum {
                        title: "Neuron Mutation Probabilities",
                        sum: 1.0,
                        rows: vec![
                            Slider("neuronDefaultChance", LINEAR),
                            Slider("neuronChangeChance", LINEAR),
                            Slider("neuronAddChance", LINEAR),
                            Slider("neuronRemoveChance", LINEAR),
                        ],
                    },
                ],
            },
        ],
        3 => vec![
            TabGroup {
                title: "Bibite Balance",
                rows: vec![
                    Slider("armMusclePressure", LINEAR),
                    Slider("forwardForceSizePower", LINEAR),
                    Slider("turnForceSizePower", LINEAR),
                    Slider("backwardFraction", LINEAR),
                    Slider("bitingPressure", LINEAR),
                    Slider("jawMusclesSizingPower", LINEAR),
                    Slider("bitePeriodFactor", LINEAR),
                    Slider("throwingForceFactor", LINEAR),
                    Slider("bitingThrowForceFactor", LINEAR),
                    Slider("bitingDamageFactor", LINEAR),
                    Slider("healRate", LINEAR),
                    Slider("healPowerFactor", LINEAR),
                    Slider("healEfficiency", LINEAR),
                    Slider("corpseDecayFactor", log(10.0, Some(4.0))),
                    Group {
                        title: "Energy Balance",
                        rows: vec![
                            Slider("energyUsageEfficiency", LINEAR),
                            Slider("pheromoneProductionCost", LINEAR),
                            Slider("fatSustain", LINEAR),
                            Slider("pheromoneProductionStrength", LINEAR),
                            Slider("baseMetabolismCost", LINEAR),
                            Slider("moveMusclesCost", LINEAR),
                            Slider("neuronBirthCost", LINEAR),
                            Slider("synapseBirthCost", LINEAR),
                            Slider("neuronUpkeepCost", LINEAR),
                            Slider("synapseUpkeepCost", LINEAR),
                        ],
                    },
                    Slider("storableEnergyPerArea", LINEAR),
                    Group {
                        title: "Bibite Aging",
                        rows: vec![
                            Slider("ageingThreshold", LINEAR),
                            Slider("ageStrengthPenalties", LINEAR),
                            Slider("ageMetabolismPenalties", LINEAR),
                        ],
                    },
                ],
            },
            // `MaterialParameters`: the four `MatterMaterialSettingsHandle` blocks (Plant, Meat, Fat,
            // Armor), then the two affinity sliders.
            TabGroup {
                title: "Materials Parameters",
                rows: {
                    let mut rows: Vec<Row> = (0..4).map(Row::Material).collect();
                    rows.push(Slider("plantAffinityPowerFactor", LINEAR));
                    rows.push(Slider("meatAffinityPowerFactor", LINEAR));
                    rows
                },
            },
        ],
        // `AnimationsPanel` (read from the live game): an empty `World Parameters` wrapper 60 high, the "Settings Animator" header and the list's
        // placeholder (the port keeps no settings animators, so the list is always empty and "remove all" greyed).
        4 => vec![
            TabGroup {
                title: "",
                rows: vec![Row::Gap(60.0)],
            },
            TabGroup {
                title: "",
                rows: vec![Row::Header {
                    template: "Animator Header",
                    title: "Settings Animator",
                    add: UiAction::Invoke(crate::ui::ControlCommand::OpenAnimatorCreator),
                    clear: UiAction::Invoke(crate::ui::ControlCommand::RequestClearAnimators),
                }],
            },
            TabGroup {
                title: "",
                rows: vec![Row::Items {
                    list: 3,
                    template: "NoAnimator",
                    height: 99.8,
                }],
            },
        ],
        _ => Vec::new(),
    }
}

/// Metadata of a core setting key (scenario settings first, then the independents).
#[must_use]
pub fn ui_of(key: &str) -> Option<(usize, &'static SettingUi)> {
    SETTING_UI
        .iter()
        .enumerate()
        .find(|(_, row)| row.field == key)
}

/// Current value of a setting as `f32` (`1.0` / `0.0` for booleans).
#[must_use]
pub fn read_value(settings: &bibites_core::settings::SimSettings, row: &SettingUi) -> f32 {
    let value = match row.scope {
        SettingScope::Scenario => settings.scenario.get_by_key(row.field),
        SettingScope::Independent => settings.independents.get_by_key(row.field),
    };
    match value {
        Some(SettingValue::Float(v)) => v,
        Some(SettingValue::Int(v)) => v as f32,
        Some(SettingValue::Bool(v)) => f32::from(u8::from(v)),
        None => row.default,
    }
}

/// `SettingValue` for writing `value` into `row` (rounded for integers).
#[must_use]
pub fn make_value(row: &SettingUi, value: f32) -> SettingValue {
    match row.kind {
        SettingUiKind::Float => SettingValue::Float(value),
        SettingUiKind::Int => SettingValue::Int(value.round() as i32),
        SettingUiKind::Bool => SettingValue::Bool(value >= 0.5),
    }
}

/// `FloatValueFormat` of a numeric setting (`NumericSetting.formatting`).
#[must_use]
pub fn format_of(row: &SettingUi) -> FloatValueFormat {
    FloatValueFormat {
        prefix: row.prefix,
        units: row.units,
        precision: row.precision,
        factor: row.factor,
        si: row.si,
        always_show_sign: row.always_show_sign,
        precision_is_si: false,
        is_int: row.kind == SettingUiKind::Int,
    }
}

/// Slider-space bounds `(min, max)` and the log reference value of a slider.
fn slider_space(mode: SliderMode, row: &SettingUi, default: f32) -> (f32, f32, f32) {
    match mode {
        SliderMode::Linear | SliderMode::Int => (row.min, row.max, 1.0),
        SliderMode::Log { base, span } => {
            let reference = if default.abs() < 1e-9 { 1.0 } else { default };
            let to_log = |v: f32| (v / reference).ln() / base.ln();
            let max = to_log(row.max);
            let min = if row.min <= 0.0 {
                max - span.unwrap_or(5.0)
            } else {
                to_log(row.min)
            };
            (min, max, reference)
        }
    }
}

/// Slider position `0..=1` of `value` for a slider over `min..=max` (`LogSettingSlider` when
/// `mode` is `Log`: the slider space is `log_base(value / default)`).
#[must_use]
pub fn fraction_range(mode: SliderMode, min: f32, max: f32, default: f32, value: f32) -> f32 {
    let row = SettingUi {
        min,
        max,
        ..crate::setting_ui_data::SETTING_UI[0]
    };
    fraction_of(mode, &row, default, value)
}

/// Value at slider position `fraction` for a slider over `min..=max`.
#[must_use]
pub fn value_range(mode: SliderMode, min: f32, max: f32, default: f32, fraction: f32) -> f32 {
    let row = SettingUi {
        min,
        max,
        ..crate::setting_ui_data::SETTING_UI[0]
    };
    value_at(mode, &row, default, fraction)
}

/// Slider position `0..=1` of `value`.
#[must_use]
pub fn fraction_of(mode: SliderMode, row: &SettingUi, default: f32, value: f32) -> f32 {
    let (min, max, _) = slider_space(mode, row, default);
    let position = match mode {
        SliderMode::Linear | SliderMode::Int => value,
        SliderMode::Log { base, .. } => {
            let (_, _, reference) = slider_space(mode, row, default);
            if value > 0.0 {
                (value / reference).ln() / base.ln()
            } else {
                min
            }
        }
    };
    if (max - min).abs() < 1e-9 {
        return 0.0;
    }
    ((position - min) / (max - min)).clamp(0.0, 1.0)
}

/// Setting value at slider position `fraction` (`SettingValueOfSlider`).
#[must_use]
pub fn value_at(mode: SliderMode, row: &SettingUi, default: f32, fraction: f32) -> f32 {
    let (min, max, reference) = slider_space(mode, row, default);
    let position = min + fraction.clamp(0.0, 1.0) * (max - min);
    match mode {
        SliderMode::Linear => position,
        SliderMode::Int => position.round(),
        SliderMode::Log { base, .. } => {
            if (position - min).abs() < 1e-6 {
                row.min
            } else {
                reference * base.powf(position)
            }
        }
    }
}

/// [`slider_info`] of a row, or the plain slider of its kind when no in-world tab lists it.
#[must_use]
pub fn slider_info_or_default(row: &SettingUi) -> (SliderMode, Option<(f32, Vec<&'static str>)>) {
    // A setting the in-world tabs do not list (the species settings of the Lineage panel's Settings panel) is a
    // plain slider: an int one for an int setting (`IntSettingSlider`), else a linear one (`FloatSettingSlider`).
    slider_info(row.field).unwrap_or(if row.kind == SettingUiKind::Int {
        (INT, None)
    } else {
        (LINEAR, None)
    })
}

type SliderInfo = (SliderMode, Option<(f32, Vec<&'static str>)>);

/// Slider mode of `key` and, when it belongs to a `FixedSum` group, `(sum, all member keys)`.
pub fn slider_info(key: &str) -> Option<SliderInfo> {
    fn walk(
        rows: &[Row],
        key: &str,
        fixed: Option<(f32, Vec<&'static str>)>,
    ) -> Option<SliderInfo> {
        for row in rows {
            match row {
                Row::Slider(name, mode) if *name == key => return Some((*mode, fixed)),
                Row::Sub { rows, .. } | Row::Group { rows, .. } => {
                    if let Some(found) = walk(rows, key, None) {
                        return Some(found);
                    }
                }
                Row::FixedSum { sum, rows, .. } => {
                    let members: Vec<&'static str> = rows
                        .iter()
                        .filter_map(|row| match row {
                            Row::Slider(name, _) => Some(*name),
                            _ => None,
                        })
                        .collect();
                    if let Some(found) = walk(rows, key, Some((*sum, members))) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }
    let search =
        |groups: Vec<TabGroup>| groups.iter().find_map(|group| walk(&group.rows, key, None));
    (0..5).find_map(|tab| search(tab_groups(tab))).or_else(|| {
        (0..crate::scenario_editor::TAB_COUNT as u8)
            .find_map(|tab| search(crate::scenario_editor::editor_groups(tab)))
    })
}

/// Keys of the settings under sub-group `group_id` of `tab` (for "reset sub-panel").
#[must_use]
pub fn sub_group_keys(tab: u8, group_id: u16) -> Vec<&'static str> {
    sub_group_keys_in(&tab_groups(tab), group_id)
}

/// Keys of the settings under sub-group `group_id` of a list of groups.
#[must_use]
pub fn sub_group_keys_in(groups: &[TabGroup], group_id: u16) -> Vec<&'static str> {
    fn count(rows: &[Row], next: &mut u16, target: u16, out: &mut Vec<&'static str>) {
        for row in rows {
            match row {
                Row::Sub { master, rows, .. } => {
                    let id = *next;
                    *next += 1;
                    if id == target {
                        out.push(master);
                        for inner in rows {
                            if let Row::Toggle(key) | Row::Slider(key, _) = inner {
                                out.push(key);
                            }
                        }
                    }
                    count(rows, next, target, out);
                }
                Row::Group { rows, .. } | Row::FixedSum { rows, .. } => {
                    count(rows, next, target, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    let mut next = 0;
    for group in groups {
        count(&group.rows, &mut next, group_id, &mut out);
    }
    out
}

/// A clickable region (reference px) and what it does.
#[derive(Clone, Copy, Debug)]
pub struct DynHit {
    /// `x, y, w, h` (reference px, y down).
    pub rect: [f32; 4],
    /// Action emitted on click.
    pub action: UiAction,
}

/// A hover region (reference px) that shows a tooltip: the name label of a settings row
/// (`SettingSlider` / `SettingToggle` set the trigger's text to the setting's name and help text).
#[derive(Clone, Copy, Debug)]
pub struct DynTip {
    /// `x, y, w, h` (reference px, y down).
    pub rect: [f32; 4],
    /// The trigger.
    pub tip: crate::tooltip::Tip,
}

/// Mutable state of the panel (kept in `App`).
#[derive(Clone, Debug, Default)]
pub struct DynState {
    /// Selected tab (0 simulation, 1 zones, 2 bibite, 3 energy, 4 animation).
    pub tab: u8,
    /// Scroll offset of the content (reference px).
    pub scroll: f32,
    /// Open sub-panels (`tab * 256 + group id`).
    pub open_subs: Vec<u32>,
    /// Slider being dragged: setting index and track x range (reference px).
    pub drag: Option<(u16, u16, u16)>,
    /// Slider of a default bibite being dragged: item, field and track x range.
    pub bibite_drag: Option<(u16, u8, u16, u16)>,
    /// Slider of a zone being dragged: item, field and track x range.
    pub zone_drag: Option<(u16, u8, u16, u16)>,
    /// Slider of a material block being dragged: material, field and track x range.
    pub material_drag: Option<(u8, u8, u16, u16)>,
    /// Items whose edit section is open: `(list, index)` (the Default Bibites list is list 2).
    pub open_items: Vec<(u8, u16)>,
    /// The order the cards of the zone, zone group and animator lists are shown in (`ReorderableItem` moves the cards, not the data): the
    /// item indices of each list, first card first. Indices that are missing or too big are repaired by [`DynState::order_of`].
    pub order: [Vec<u16>; 4],
    /// Largest useful scroll offset of the last built frame.
    pub max_scroll: std::cell::Cell<f32>,
}

/// The item indices of a list of `len` items in the order its cards are shown in: the kept order, and every index it lacks after it.
#[must_use]
pub fn card_order(order: &[Vec<u16>; 4], list: u8, len: usize) -> Vec<usize> {
    let mut seen = vec![false; len];
    let mut out = Vec::with_capacity(len);
    for index in order.get(usize::from(list)).map_or(&[][..], Vec::as_slice) {
        let index = usize::from(*index);
        if index < len && !seen[index] {
            seen[index] = true;
            out.push(index);
        }
    }
    out.extend((0..len).filter(|index| !seen[*index]));
    out
}

impl DynState {
    /// `ReorderableItem.MoveUp` / `MoveDown`: item `index` of `list` (which has `len` items) swaps places with the card before or after it
    /// (nothing at the ends).
    pub fn move_card(&mut self, list: u8, len: usize, index: usize, up: bool) {
        if usize::from(list) >= self.order.len() {
            return;
        }
        let mut order = card_order(&self.order, list, len);
        let Some(at) = order.iter().position(|item| *item == index) else {
            return;
        };
        let to = if up {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|to| *to < order.len())
        };
        if let Some(to) = to {
            order.swap(at, to);
            self.order[usize::from(list)] = order.into_iter().map(|item| item as u16).collect();
        }
    }

    /// Item `index` of `list` was removed: the later ones are one place nearer the front and the cards keep their order.
    pub fn card_removed(&mut self, list: u8, index: usize) {
        if let Some(order) = self.order.get_mut(usize::from(list)) {
            order.retain(|item| usize::from(*item) != index);
            for item in order.iter_mut() {
                if usize::from(*item) > index {
                    *item -= 1;
                }
            }
        }
    }

    /// Every item of `list` was removed.
    pub fn cards_cleared(&mut self, list: u8) {
        if let Some(order) = self.order.get_mut(usize::from(list)) {
            order.clear();
        }
    }

    /// Whether the sub-panel with this id is open.
    #[must_use]
    pub fn is_open(&self, group: u16) -> bool {
        self.open_subs
            .contains(&(u32::from(self.tab) * 256 + u32::from(group)))
    }

    /// Opens or closes a sub-panel.
    pub fn toggle_sub(&mut self, group: u16) {
        let key = u32::from(self.tab) * 256 + u32::from(group);
        if let Some(position) = self.open_subs.iter().position(|open| *open == key) {
            self.open_subs.remove(position);
        } else {
            self.open_subs.push(key);
        }
    }
}

/// The scenario's zone lists (the scenario editor's zones tab).
#[derive(Clone, Copy)]
pub struct ListsInput<'a> {
    /// Explicit zones.
    pub zones: &'a [bibites_core::settings::ZoneSettings],
    /// Every zone, the groups' too (`ScenarioSettings.allZones`: the zones a target or a spawn row can name).
    pub all_zones: &'a [bibites_core::settings::ZoneSettings],
    /// The settings animators (`ScenarioSettings.settingsChangers`) and the settings they could take over (names, ranges).
    pub changers: &'a [bibites_core::settings::SettingsChanger],
    /// See `changers`.
    pub catalog: &'a [crate::animators::Animatable],
    /// The graphs' frames of the animators (the corners the curves are drawn in; `None`: framed on the curve).
    pub graph_views: &'a [Option<crate::animators::GraphView>],
    /// The simulated time, in a simulation (the graph's progress marker).
    pub sim_time: Option<f32>,
    /// The selected point of an animator's curve: `(animator, point)`.
    pub selected_point: Option<(usize, usize)>,
    /// The animator creator panel, when it is open.
    pub creator: Option<&'a crate::animators::Creator>,
    /// Zone groups.
    pub groups: &'a [bibites_core::settings::ZoneGroupSettings],
    /// Items whose edit section is open: `(list, index)`.
    pub open: &'a [(u8, u16)],
    /// The order the cards are shown in (`DynState.order`).
    pub order: &'a [Vec<u16>; 4],
    /// The default bibites (`DefaultBibitesPanel`): their spawn rows ...
    pub bibites: &'a [bibites_core::settings::BibiteSpawn],
    /// ... and the name each item shows.
    pub bibite_names: &'a [String],
    /// Whether a simulation is running (a "One Time" row then shows how many it spawned).
    pub in_sim: bool,
    /// What the delete button of item `.1` of list `.0` does (the editor deletes at once, the
    /// world asks the app).
    pub delete_item: fn(u8, u16) -> UiAction,
    /// Simulation size (the absolute-size sliders' upper bound).
    pub sim_size: f32,
    /// The zone whose name is being typed and the text so far (the world's Zones list).
    pub name_edit: Option<(u16, &'a str)>,
    /// The default-bibite row whose custom tag field has the focus.
    pub tag_edit: Option<u16>,
}

/// Everything the builder needs to read from the app.
pub struct DynInput<'a> {
    /// Live settings.
    pub settings: &'a bibites_core::settings::SimSettings,
    /// Panel state.
    pub state: &'a DynState,
    /// Defaults of the five TPS settings (sim, brain, decay, vision lookup, vision senses).
    pub tps_defaults: [i32; 5],
    /// The open edit field of a slider row (`SettingSlider.OpenEditPanel`).
    pub edit: Option<&'a ValueEdit>,
    /// Zone lists, when the panel edits a scenario.
    pub lists: Option<ListsInput<'a>>,
    /// What the canvas does to the list's view (nothing at the capture's 1920 x 1080).
    pub reflow: ListReflow,
}

/// Result of [`build`].
pub struct DynBuild {
    /// The panel root with generated content.
    pub root: Node,
    /// Click regions.
    pub hits: Vec<DynHit>,
    /// Hover regions with a tooltip.
    pub tips: Vec<DynTip>,
}

/// A hash of everything the panel shows (values, tab, scroll, open sub-panels), so an unchanged
/// panel can reuse its last frame.
#[must_use]
pub fn state_key(input: &DynInput<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    input.state.tab.hash(&mut hasher);
    input.state.scroll.to_bits().hash(&mut hasher);
    input.state.open_subs.hash(&mut hasher);
    input.tps_defaults.hash(&mut hasher);
    input.reflow.dw.to_bits().hash(&mut hasher);
    input.reflow.dh.to_bits().hash(&mut hasher);
    // The open edit field: its row, its text, whether it is selected and which blink the caret is in.
    input
        .edit
        .map(|edit| {
            (
                edit.field,
                edit.text.as_str(),
                edit.caret,
                edit.caret_visible(),
            )
        })
        .hash(&mut hasher);
    for row in SETTING_UI {
        read_value(input.settings, row).to_bits().hash(&mut hasher);
    }
    // The Energy tab's material blocks show the whole material table.
    if input.state.tab == 3 {
        format!("{:?}", input.settings.materials).hash(&mut hasher);
    }
    if let Some(lists) = &input.lists {
        format!("{:?}", lists.bibites).hash(&mut hasher);
        lists.bibite_names.hash(&mut hasher);
        lists.open.hash(&mut hasher);
        lists.order.hash(&mut hasher);
        lists.in_sim.hash(&mut hasher);
        lists.name_edit.hash(&mut hasher);
        // The focused tag field: its row and where its caret is (the text is in `bibites`).
        lists
            .tag_edit
            .map(|row| (row, crate::text_field::display_caret()))
            .hash(&mut hasher);
        // The Animation tab: the animators, the creator, the picked point, and the progress marker (ten times a second).
        if input.state.tab == 4 {
            format!("{:?}", lists.changers).hash(&mut hasher);
            format!("{:?}", lists.creator).hash(&mut hasher);
            lists.selected_point.hash(&mut hasher);
            lists
                .sim_time
                .map(|time| (time * 10.0) as i64)
                .hash(&mut hasher);
            format!("{:?}", lists.graph_views).hash(&mut hasher);
        }
        // The Zones tab shows every zone's settings (they also move by themselves).
        if input.state.tab == 1 {
            format!("{:?}", lists.zones).hash(&mut hasher);
            format!("{:?}", lists.groups).hash(&mut hasher);
            lists.sim_size.to_bits().hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// Default value of a setting: the game's `DefaultValue`, except the TPS rows, whose defaults
/// are the player's `UserSettings.*TPSDefault` (`ScenarioSelectorPanel.InitPanel`).
#[must_use]
pub fn default_of(row: &SettingUi, tps_defaults: [i32; 5]) -> f32 {
    match row.field {
        "simTPS" => tps_defaults[0] as f32,
        "brainTPS" => tps_defaults[1] as f32,
        "decayTPS" => tps_defaults[2] as f32,
        "visionLookupUpdateFactor" => tps_defaults[3] as f32,
        "visionSenseUpdateFactor" => tps_defaults[4] as f32,
        _ => row.default,
    }
}

// ---------------------------------------------------------------------------
// Editing the settings (shared by the in-world panel and the scenario editor)
// ---------------------------------------------------------------------------

/// Writes `value` into `SETTING_UI[index]`; `false` when the setting does not exist.
pub fn write_value(
    settings: &mut bibites_core::settings::SimSettings,
    index: usize,
    value: f32,
) -> bool {
    let Some(row) = SETTING_UI.get(index) else {
        return false;
    };
    let value = make_value(row, value);
    match row.scope {
        SettingScope::Scenario => settings.scenario.set_by_key(row.field, value).is_some(),
        SettingScope::Independent => settings.independents.set_by_key(row.field, value).is_some(),
    }
}

/// Flips the toggle `SETTING_UI[index]`.
pub fn toggle_value(settings: &mut bibites_core::settings::SimSettings, index: usize) -> bool {
    let Some(row) = SETTING_UI.get(index) else {
        return false;
    };
    let current = read_value(settings, row) >= 0.5;
    write_value(settings, index, if current { 0.0 } else { 1.0 })
}

/// Resets settings to their defaults (the members of a fixed-sum group rebalance the others,
/// as `FixedSumSettingsGroupHandle.OnAMemberChange` does for every member change).
pub fn reset_values(
    settings: &mut bibites_core::settings::SimSettings,
    indices: &[usize],
    tps_defaults: [i32; 5],
) -> bool {
    let mut any = false;
    for index in indices {
        let Some(row) = SETTING_UI.get(*index) else {
            continue;
        };
        let default = default_of(row, tps_defaults);
        if write_value(settings, *index, default) {
            any = true;
            if let Some((_, Some((sum, members)))) = slider_info(row.field) {
                rebalance(settings, row.field, sum, &members);
            }
        }
    }
    any
}

/// Moves the slider of `SETTING_UI[index]` to reference-px position `x` of its `track`.
pub fn slide_value(
    settings: &mut bibites_core::settings::SimSettings,
    index: usize,
    track: (f32, f32),
    x: f32,
    tps_defaults: [i32; 5],
) -> bool {
    let Some(row) = SETTING_UI.get(index) else {
        return false;
    };
    let (mode, fixed) = slider_info_or_default(row);
    let span = track.1 - track.0;
    if span <= 0.0 {
        return false;
    }
    let default = default_of(row, tps_defaults);
    let value = value_at(mode, row, default, (x - track.0) / span);
    if !write_value(settings, index, value) {
        return false;
    }
    // `FixedSumSettingsGroupHandle.OnAMemberChange`: the others absorb the difference.
    if let Some((sum, members)) = fixed {
        rebalance(settings, row.field, sum, &members);
    }
    true
}

/// Writes a typed value into `SETTING_UI[index]`; the members of a fixed-sum group rebalance the
/// others as for any member change (`FixedSumSettingsGroupHandle.OnAMemberChange`).
pub fn set_value_balanced(
    settings: &mut bibites_core::settings::SimSettings,
    index: usize,
    value: f32,
) -> bool {
    let Some(row) = SETTING_UI.get(index) else {
        return false;
    };
    if !write_value(settings, index, value) {
        return false;
    }
    if let (_, Some((sum, members))) = slider_info_or_default(row) {
        rebalance(settings, row.field, sum, &members);
    }
    true
}

/// Keeps the members of a fixed-sum group adding up to `sum` after `changed` moved.
pub fn rebalance(
    settings: &mut bibites_core::settings::SimSettings,
    changed: &str,
    sum: f32,
    members: &[&'static str],
) {
    let rows: Vec<(usize, &SettingUi)> = members.iter().filter_map(|key| ui_of(key)).collect();
    let mut values: Vec<f32> = rows
        .iter()
        .map(|(_, row)| read_value(settings, row).clamp(row.min, row.max))
        .collect();
    let total: f32 = values.iter().sum();
    let in_bounds: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(position, (_, row))| {
            row.field != changed && values[*position] >= row.min && values[*position] <= row.max
        })
        .map(|(position, _)| position)
        .collect();
    if in_bounds.is_empty() {
        return;
    }
    let correction = (total - sum) / in_bounds.len() as f32;
    for position in in_bounds {
        values[position] -= correction;
    }
    for ((index, _), value) in rows.iter().zip(values) {
        write_value(settings, *index, value);
    }
}

// ---------------------------------------------------------------------------
// Node helpers
// ---------------------------------------------------------------------------

pub(crate) fn find<'a>(node: &'a Node, predicate: &dyn Fn(&Node) -> bool) -> Option<&'a Node> {
    if predicate(node) {
        return Some(node);
    }
    node.children
        .iter()
        .find_map(|child| find(child, predicate))
}

pub(crate) fn find_mut<'a>(
    node: &'a mut Node,
    predicate: &dyn Fn(&Node) -> bool,
) -> Option<&'a mut Node> {
    if predicate(node) {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| find_mut(child, predicate))
}

/// Top (y down) of a node's captured rectangle.
pub(crate) fn top_of(node: &Node) -> f32 {
    node.native_rect
        .map_or(0.0, |[_, _, _, y1]| REFERENCE_HEIGHT - y1)
}

/// Moves a subtree `dy` reference px down (the capture's y axis points up).
pub(crate) fn shift(node: &mut Node, dy: f32) {
    if let Some(rect) = node.native_rect.as_mut() {
        rect[1] -= dy;
        rect[3] -= dy;
    }
    for child in &mut node.children {
        shift(child, dy);
    }
}

/// Sets the x range / y range of a node's rectangle (reference px, y down).
pub(crate) fn set_rect(node: &mut Node, x0: f32, y0: f32, x1: f32, y1: f32) {
    node.native_rect = Some([x0, REFERENCE_HEIGHT - y1, x1, REFERENCE_HEIGHT - y0]);
}

/// Rectangle `(x0, y0, x1, y1)` in reference px (y down).
pub(crate) fn rect_of(node: &Node) -> Option<[f32; 4]> {
    node.native_rect
        .map(|[x0, y0, x1, y1]| [x0, REFERENCE_HEIGHT - y1, x1, REFERENCE_HEIGHT - y0])
}

pub(crate) fn set_active(node: &mut Node, active: bool) {
    node.active = active;
    node.active_in_hierarchy = active;
    for child in &mut node.children {
        set_active(child, active);
    }
}

pub(crate) fn set_text(node: &mut Node, text: &str) {
    if let Some(component) = node.texts.first_mut() {
        component.text = text.to_owned();
    }
}

/// Sets a row label and shrinks it to fit its box on one line: the game's TMP labels auto-size (`text_sdf::fit_size`, with the font's real advances
/// when the fonts are loaded; Roboto-Bold averages about 0.49 em per character otherwise).
pub(crate) fn set_label(node: &mut Node, text: &str) {
    let available = rect_of(node).map_or(f32::MAX, |[x0, _, x1, _]| (x1 - x0 - 10.0).max(10.0));
    if let Some(component) = node.texts.first_mut() {
        component.text = text.to_owned();
        let max = component.font_size;
        if let Some(fonts) = crate::text_sdf::shared() {
            let name = component.font.as_ref().map(|font| font.name.clone());
            component.font_size =
                crate::text_sdf::fit_size(10.0_f32.min(max), max, available, |size| {
                    fonts.measure_named(name.as_deref(), crate::ui::FontRole::Bold, text, size)
                });
        } else {
            let full = text.chars().count() as f32 * 0.49 * max;
            if full > available {
                component.font_size = (max * available / full).max(12.0);
            }
        }
    }
}

/// A copy of `node` without its children.
#[must_use]
pub fn shallow(node: &Node) -> Node {
    Node {
        name: node.name.clone(),
        path: node.path.clone(),
        active: node.active,
        active_in_hierarchy: node.active_in_hierarchy,
        sibling_index: node.sibling_index,
        rect: node.rect,
        native_rect: node.native_rect,
        images: node.images.clone(),
        texts: node.texts.clone(),
        canvas_scalers: node.canvas_scalers.clone(),
        layouts: node.layouts.clone(),
        layout: node.layout.clone(),
        controls: node.controls.clone(),
        children: Vec::new(),
    }
}

/// Deep clone that leaves out the captured rows (`Content` children).
pub(crate) fn clone_chrome(node: &Node) -> Node {
    let mut copy = shallow(node);
    if node.name != "Content" {
        copy.children = node.children.iter().map(clone_chrome).collect();
    }
    copy
}

/// Prefab templates cloned from a captured settings list.
#[derive(Clone)]
pub struct Templates {
    title: Node,
    toggle: Node,
    slider: Node,
    sub: Node,
    sub_panel: Option<Node>,
    /// List headers and placeholder lines by GameObject name (the list editors of the scenario
    /// editor: `Zones Header`, `NoZones`, `Top Header`, `Title (1)`, ...).
    extras: Vec<Node>,
}

/// The captured list headers, placeholder lines and blocks cloned as extras.
const EXTRAS: [&str; 11] = [
    "Zones Header",
    "Group Header",
    "Top Header",
    "Animator Header",
    "NoZones",
    "NoGroups",
    "NoAnimator",
    "Title (1)",
    "NotAChallengeSection",
    "TitleHolder",
    "MaterialParametersGroupHandle(Clone)",
];

/// Finds the row prefabs (group title, toggle, slider, sub-group) in a captured settings panel.
#[must_use]
pub fn templates_of(root: &Node) -> Option<Templates> {
    let holder = |n: &Node| n.path.ends_with("/SettingGroupPrefab(Clone)") && n.active_in_hierarchy;
    let group = find(root, &holder)?;
    let title = group
        .children
        .iter()
        .find(|child| child.name == "Text (TMP)")?
        .clone();
    let settings_holder = group
        .children
        .iter()
        .find(|child| child.name == "SettingsHolder")?;
    let toggle = settings_holder
        .children
        .iter()
        .find(|child| child.name.starts_with("SettingToggle") && child.active_in_hierarchy)?
        .clone();
    let sub = settings_holder
        .children
        .iter()
        .find(|child| {
            child.name.starts_with("SubSettingsGroupPrefab") && child.active_in_hierarchy
        })?
        .clone();
    let sub_panel = sub
        .children
        .iter()
        .find(|child| child.name == "SubPanel")
        .cloned();
    // The slider prefab lives in the performance group.
    let slider = find(root, &|n: &Node| {
        n.name.starts_with("SettingSlider") && n.active_in_hierarchy
    })?
    .clone();
    let extras = EXTRAS
        .iter()
        .filter_map(|name| {
            find(root, &|n: &Node| {
                n.name == *name && n.active_in_hierarchy && n.native_rect.is_some()
            })
            .cloned()
        })
        .collect();
    Some(Templates {
        title,
        toggle,
        slider,
        sub,
        sub_panel,
        extras,
    })
}

impl Templates {
    /// Adds the list headers and placeholder lines this capture lacks from another one (the
    /// in-world panel was captured on the Simulation tab, the editor on every tab).
    #[must_use]
    pub fn with_extras_of(mut self, root: &Node) -> Self {
        for name in EXTRAS {
            if self.extras.iter().any(|extra| extra.name == name) {
                continue;
            }
            if let Some(found) = find(root, &|n: &Node| {
                n.name == name && n.active_in_hierarchy && n.native_rect.is_some()
            }) {
                self.extras.push(found.clone());
            }
        }
        self
    }

    /// The same prefabs with the group title and slider row of another captured list (the
    /// scenario editor's tabs without a scroll bar are 12 px wider than those with one).
    #[must_use]
    pub fn with_rows_of(mut self, root: &Node) -> Self {
        let group = find(root, &|n: &Node| {
            n.path.ends_with("/SettingGroupPrefab(Clone)") && n.active_in_hierarchy
        });
        if let Some(title) = group.and_then(|group| {
            group
                .children
                .iter()
                .find(|child| child.name == "Text (TMP)")
        }) {
            self.title = title.clone();
        }
        if let Some(slider) = find(root, &|n: &Node| {
            n.name.starts_with("SettingSlider") && n.active_in_hierarchy
        }) {
            self.slider = slider.clone();
        }
        self
    }

    fn extra(&self, name: &str) -> Option<&Node> {
        self.extras.iter().find(|node| node.name == name)
    }
}

mod layout;
pub use layout::*;
