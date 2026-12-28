use super::*;

/// Removes the gameplay/backdrop and loading-screen canvases from a menu session.
pub(super) fn filter_menu_session(session: &RuntimeSession) -> RuntimeSession {
    fn prune(node: &mut Node) {
        node.children.retain(|child| {
            let path = child.path.as_str();
            !(path == "Title Screen/Title" || path == "Title Screen/Title (1)")
        });
        for child in &mut node.children {
            prune(child);
        }
    }
    let mut filtered = session.clone();
    filtered.canvases.retain(|canvas| {
        let path = canvas.path.as_str();
        !(path.eq_ignore_ascii_case("BackGround")
            || path.eq_ignore_ascii_case("LoadingPanel")
            || path.to_ascii_lowercase().contains("loadingpanel"))
    });
    for canvas in &mut filtered.canvases {
        prune(canvas);
    }
    filtered
}

pub(super) fn active_canvas_roots(session: &RuntimeSession) -> Vec<&Node> {
    let active: Vec<&Node> = session
        .canvases
        .iter()
        .filter(|node| node.active_in_hierarchy && is_canvas(node))
        .collect();
    // Skip a canvas root that is physically contained in another active canvas
    // root (avoid duplicate drawing); keep separate root objects even when their
    // paths share a prefix (functional panels are captured as separate canvases).
    let descendant_paths: Vec<std::collections::HashSet<&str>> = active
        .iter()
        .map(|node| {
            let mut paths = std::collections::HashSet::new();
            collect_active_path_set(node, &mut paths);
            paths
        })
        .collect();
    active
        .iter()
        .enumerate()
        .filter(|(index, node)| {
            !descendant_paths
                .iter()
                .enumerate()
                .any(|(other, paths)| other != *index && paths.contains(node.path.as_str()))
        })
        .map(|(_, node)| *node)
        .collect()
}

#[allow(dead_code)] // used by hotkey_blocks
pub(super) fn collect_hotkey_blocks(node: &Node, out: &mut Vec<HotkeyBlock>) {
    if !node.active_in_hierarchy {
        return;
    }
    if node.path.contains("/SettingsPanel/PagesPanels/Hotkeys/") && !node.texts.is_empty() {
        let lines: Vec<String> = node
            .texts
            .iter()
            .flat_map(|text| text.text.lines())
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        if !lines.is_empty() {
            out.push(HotkeyBlock {
                path: node.path.clone(),
                lines,
            });
        }
        return;
    }
    for child in &node.children {
        collect_hotkey_blocks(child, out);
    }
}

pub(super) fn collect_active_path_set<'a>(
    node: &'a Node,
    paths: &mut std::collections::HashSet<&'a str>,
) {
    if !node.active_in_hierarchy {
        return;
    }
    paths.insert(node.path.as_str());
    for child in &node.children {
        collect_active_path_set(child, paths);
    }
}

pub(super) struct FrameContext<'a> {
    pub(super) ui: &'a UiAssets,
    pub(super) app: Option<&'a App>,
    /// Game SDF advances for center/right/line layout when available.
    pub(super) metrics: Option<&'a crate::text_sdf::SdfFonts>,
    pub(super) session: String,
    pub(super) frame: &'a mut UiFrame,
    pub(super) scale: f32,
    pub(super) reference: Vec2,
    pub(super) emitted: usize,
    pub(super) next_hit: UiId,
    /// Gene index of the most recent `GeneLine/geneName` text (the following
    /// `value` / `difference` nodes belong to it).
    pub(super) last_gene: Option<usize>,
    /// Overlay mode: only nodes whose path is listed are drawn (the rest of the
    /// tree is still walked for layout).
    pub(super) only: Option<&'a HashSet<String>>,
    /// Live state of the settings toggle row being emitted (hides its checkmark).
    pub(super) toggle_on: Option<bool>,
    /// Index of the scenario setting behind the toggle row being emitted.
    pub(super) toggle_meta: Option<usize>,
    /// Live title-menu state (native menu panels only).
    pub(super) menu: Option<&'a crate::menu::MenuState>,
    /// Settings row (index into `user_settings::DEFS`) being emitted.
    pub(super) setting_row: Option<usize>,
    /// The track of the settings slider row being emitted (its `Slider` node in this canvas: left edge and width, canvas units): the fill and the handle are
    /// laid along it, whatever the window's shape moved or stretched it to.
    pub(super) slider_track: Option<(f32, f32)>,
    /// Accumulated `localScale` of the popup holder (its TMP text scales with it: the
    /// `Popuholder` is scaled 1.35 in the game, the captured font sizes are unscaled).
    pub(super) local_scale: f32,
    /// The Stats panel in the state of the selected bibite or egg (`default_world_inspector` only).
    pub(super) stats: Option<crate::stats_states::StatsLayout>,
    /// The Brain panel laid out for the target's diagram and species (`default_world_brain` only).
    pub(super) brain: Option<crate::panel_layout::PanelLayout>,
    /// How far the scenario's description (wrapped for the text it shows now) pushes the stars and the high score under it, in
    /// reference px (the New Game screen's `Details` is a vertical layout group; the capture has the lines of its own text).
    pub(super) details_shift: f32,
    /// The rows (reference px, y down: top and bottom) of the view of the scrolling panel whose text is being emitted: its lines are drawn when they lie
    /// inside (a text cannot be cut by a mask, so a line half out of the view is left out).
    pub(super) scroll_clip: Option<[f32; 2]>,
    /// How far the canvas is bigger than the capture's 1920 x 1080 and where the node being emitted sits in that: the first anchored (non-stretched) ancestor
    /// of each axis decides (`anchor * extra` across, `(1 - anchor) * extra` down), because the captured boxes were laid out for 1920 x 1080 only.
    pub(super) shift: [Option<f32>; 2],
    /// How deep in its canvas root the node being emitted is (0 for the root).
    pub(super) depth: u32,
    /// The rectangles the captured nodes have in a canvas that is not the capture's (`ui_layout`); none in the capture's own.
    pub(super) relaid: Option<&'a crate::ui_layout::Relaid>,
    /// What the boxes that follow their live text differ from the captured ones by, by the address of the node (`live_boxes`).
    pub(super) live_boxes: std::collections::HashMap<usize, super::live_boxes::LiveBox>,
}

pub(super) fn count_nodes(node: &Node, stats: &mut RuntimeStats) {
    stats.nodes += 1;
    if node.active_in_hierarchy {
        stats.active_nodes += 1;
        stats.active_images += node.images.len();
        stats.active_texts += node.texts.len();
    }
    for child in &node.children {
        count_nodes(child, stats);
    }
}

pub(super) fn collect_sprite_files(node: &Node, files: &mut Vec<String>) {
    if node.active_in_hierarchy {
        for image in &node.images {
            let Some(sprite) = &image.sprite else {
                continue;
            };
            if let Some(manifest) = &sprite.manifest {
                if !manifest.file.is_empty() {
                    files.push(manifest.file.clone());
                    continue;
                }
            }
            if let Some(file) = &sprite.file {
                files.push(file.clone());
            }
        }
        for child in &node.children {
            collect_sprite_files(child, files);
        }
    }
}

pub(super) fn collect_active_paths(node: &Node, paths: &mut Vec<String>) {
    if node.active_in_hierarchy {
        paths.push(node.path.clone());
    }
    for child in &node.children {
        collect_active_paths(child, paths);
    }
}

/// Derives a stable panel key/prefix from one core-panel path.
pub(super) fn panel_key(path: &str) -> (String, String) {
    for marker in ["Layer1/Panels/", "Layer0/"] {
        if let Some(index) = path.find(marker) {
            let rest = &path[index + marker.len()..];
            let segments: Vec<&str> = rest.split('/').collect();
            let name = match marker {
                "Layer1/Panels/" => {
                    if segments.first() == Some(&"Right Panels") {
                        format!(
                            "Right Panels/{}",
                            segments.get(1).copied().unwrap_or("Panels")
                        )
                    } else if segments.first() == Some(&"BibitePanels") {
                        format!(
                            "BibitePanels/{}",
                            segments.get(1).copied().unwrap_or("Panels")
                        )
                    } else {
                        segments.first().copied().unwrap_or("Panels").to_owned()
                    }
                }
                _ => {
                    if segments.first() == Some(&"UI Buttons") {
                        format!(
                            "HUD/UI Buttons/{}",
                            segments.get(1).copied().unwrap_or("Buttons")
                        )
                    } else if segments.first() == Some(&"Controls") {
                        format!(
                            "HUD/Controls/{}",
                            segments.get(1).copied().unwrap_or("TopCenter")
                        )
                    } else {
                        format!("HUD/{}", segments.first().copied().unwrap_or("Other"))
                    }
                }
            };
            let prefix_len = path.len() - rest.len() + panel_rest_len(rest, &name);
            let prefix = path[..prefix_len.min(path.len())].to_owned();
            return (name, prefix);
        }
    }
    ("Other".to_owned(), path.to_owned())
}

pub(super) fn panel_rest_len(rest: &str, name: &str) -> usize {
    let depth = if name.starts_with("Right Panels/")
        || name.starts_with("BibitePanels/")
        || name.starts_with("HUD/UI Buttons/")
        || name.starts_with("HUD/Controls/")
    {
        2
    } else if name.starts_with("HUD/") {
        1
    } else if rest.starts_with("Right Panels/") {
        2
    } else {
        1
    };
    rest.split('/').take(depth).map(|part| part.len() + 1).sum()
}

pub(super) fn is_canvas(node: &Node) -> bool {
    node.controls
        .iter()
        .any(|control| control.r#type == "UnityEngine.Canvas")
}

/// The canvas a session is laid out in: the window's (over the UI scale) once the UI has been scaled for one, else the capture's own screen.
pub(super) fn canvas_reference(session: &RuntimeSession) -> Vec2 {
    crate::ui::canvas_size()
        .unwrap_or_else(|| Vec2::new(session.screen.width, session.screen.height))
}

/// Composes a top-level canvas root (camera-centred ScreenSpaceCamera canvas).
#[must_use]
pub fn compose_root(node: &Node, reference: Vec2, semantics: RectSemantics) -> ComposedRect {
    let rect = node.rect;
    // Native ScreenSpaceCamera roots often store sizeDelta 0 with stretched
    // anchors (0..1); the effective root size is then the full reference screen.
    let mut size = Vec2::new(
        rect.size_delta.x + (rect.anchor_max.x - rect.anchor_min.x) * reference.x,
        rect.size_delta.y + (rect.anchor_max.y - rect.anchor_min.y) * reference.y,
    );
    // A canvas the capture stored as 1920 x 1080 is the whole screen: in another window (or at another UI scale) it is the window over the scale.
    if (size.x - REFERENCE_WIDTH).abs() < 0.5 && (size.y - REFERENCE_HEIGHT).abs() < 0.5 {
        size = reference;
    }
    // Root RectTransforms are positioned relative to the camera centre
    // (ScreenSpaceCamera canvases); `local_position` is the camera-space offset.
    // Full-screen ScreenSpaceOverlay menu roots, however, store their anchor
    // position (reference centre) in `local_position`; treat those as centred.
    let mut local_x = rect.local_position.x;
    let mut local_y = rect.local_position.y;
    // The stored centre is the capture's own (960, 540), whatever the canvas is laid out for now: a root compared with the current canvas's
    // centre only was "centred" at a canvas of 1920 x 1080 and shifted by (960, 540) in any other (a UI scale other than 1, a window that is
    // not 16:9): the whole title menu was drawn, and clicked, off the screen.
    let centred_root = size.x >= reference.x * 0.9
        && size.y >= reference.y * 0.9
        && [reference, Vec2::new(REFERENCE_WIDTH, REFERENCE_HEIGHT)]
            .into_iter()
            .any(|centre_of| {
                (local_x - centre_of.x * 0.5).abs() < 1.0
                    && (local_y - centre_of.y * 0.5).abs() < 1.0
            });
    if centred_root {
        local_x = 0.0;
        local_y = 0.0;
    }
    let bottom_left = Vec2::new(
        reference.x * 0.5 + local_x - rect.pivot.x * size.x,
        reference.y * 0.5 + local_y - rect.pivot.y * size.y,
    );
    let pos = match semantics {
        RectSemantics::Local | RectSemantics::Canvas => {
            Vec2::new(bottom_left.x, reference.y - (bottom_left.y + size.y))
        }
    };
    ComposedRect {
        pos,
        size,
        scale: Vec2::new(rect.local_scale.x, rect.local_scale.y),
    }
}

/// Composes a child rect inside a parent (`top-down` coordinates).
///
/// `Local`: `anchor_min/max`-based anchored positions (Unity RectTransform
/// math). `Canvas`: `local_position` offsets in canvas space (parity
/// experiment), composed with the same pivot offset.
#[must_use]
pub fn compose_child(
    rect: &RectTransform,
    parent_size: Vec2,
    parent_pivot: Vec2,
    semantics: RectSemantics,
) -> (Vec2, Vec2) {
    let size = Vec2::new(
        (rect.anchor_max.x - rect.anchor_min.x) * parent_size.x + rect.size_delta.x,
        (rect.anchor_max.y - rect.anchor_min.y) * parent_size.y + rect.size_delta.y,
    );
    let local_min = match semantics {
        RectSemantics::Local => {
            // Unity anchor reference point: the pivot's position inside the
            // anchor rectangle (`anchor_min + (anchor_max - anchor_min)*pivot`),
            // NOT the anchor rectangle's centre. For stretched anchors this is
            // what keeps a pivot-(0,1) panel filling its parent instead of
            // drifting off-screen by half the parent size.
            let anchor_ref = Vec2::new(
                (rect.anchor_min.x + (rect.anchor_max.x - rect.anchor_min.x) * rect.pivot.x)
                    * parent_size.x,
                (rect.anchor_min.y + (rect.anchor_max.y - rect.anchor_min.y) * rect.pivot.y)
                    * parent_size.y,
            );
            Vec2::new(
                -parent_pivot.x * parent_size.x + anchor_ref.x + rect.anchored_position.x
                    - rect.pivot.x * size.x,
                -parent_pivot.y * parent_size.y + anchor_ref.y + rect.anchored_position.y
                    - rect.pivot.y * size.y,
            )
        }
        RectSemantics::Canvas => Vec2::new(
            -parent_pivot.x * parent_size.x
                + parent_pivot.x * parent_size.x
                + rect.local_position.x
                - rect.pivot.x * size.x,
            -parent_pivot.y * parent_size.y
                + parent_pivot.y * parent_size.y
                + rect.local_position.y
                - rect.pivot.y * size.y,
        ),
    };
    let topdown = Vec2::new(
        local_min.x + parent_pivot.x * parent_size.x,
        parent_size.y - (local_min.y + parent_pivot.y * parent_size.y) - size.y,
    );
    (size, topdown)
}

/// How many reference px to the right of its place in the 1920 x 1080 capture the in-world settings panel is on a canvas of `reference` px (it is
/// flush with the right edge: a wider canvas moves it right, a narrower one - a UI scale above 1 - left).
#[must_use]
pub(crate) fn dyn_panel_offset(reference: Vec2) -> f32 {
    reference.x - REFERENCE_WIDTH
}

pub(super) fn emit_node(
    context: &mut FrameContext<'_>,
    node: &Node,
    composed: ComposedRect,
    semantics: RectSemantics,
) {
    let saved = context.local_scale;
    if node.path.ends_with("/Popuholder") || node.path.contains("/Popuholder/") {
        context.local_scale *= node.rect.local_scale.y;
    }
    if node.path.ends_with("/Layer0/statusbars")
        && let Some(placement) = status_bar_placement(context, node)
    {
        // The bars' texts are scaled with them (relative to the captured scale the text sizes are for).
        context.local_scale *= placement.k;
    }
    let (saved_shift, saved_depth) = (context.shift, context.depth);
    if context.depth > 0 {
        let rect = &node.rect;
        let extra = context.reference - Vec2::new(REFERENCE_WIDTH, REFERENCE_HEIGHT);
        if context.shift[0].is_none() && rect.anchor_min.x == rect.anchor_max.x {
            context.shift[0] = Some(rect.anchor_min.x * extra.x);
        }
        if context.shift[1].is_none() && rect.anchor_min.y == rect.anchor_max.y {
            context.shift[1] = Some((1.0 - rect.anchor_min.y) * extra.y);
        }
    }
    // The in-world settings panel (`Right Panels/DynamicSettingsPanel`) is flush with the right edge of the canvas and starts at the same height
    // whatever its shape: all of it (the captured chrome, the generated rows, the animator creator) moves right by what the canvas has beyond
    // 1920 reference px and nothing moves down. Its click areas (`dyn_panel::DynHit`, laid out for 1920 x 1080) get the same offset in
    // `build_dyn_panel_frame` (`dyn_panel_offset`); a node that took a vertical shift of its own (the creator's synthetic nodes did) was drawn
    // below the place it answers clicks.
    if node.path.ends_with("/Right Panels/DynamicSettingsPanel") {
        context.shift = [Some(dyn_panel_offset(context.reference)), Some(0.0)];
    }
    // The scenario editor's rows (and the animator creator) are placed by the editor's own geometry for the canvas: nothing of the editor is moved by the
    // anchors of the nodes it is made of (its chrome has the rectangles the layout solved, see `reflowed_chrome`).
    if context.session == "scenario_editor" && node.path == "UI/ScenarioEditor" {
        context.shift = [Some(0.0), Some(0.0)];
    }
    context.depth += 1;
    emit_node_inner(context, node, composed, semantics);
    context.local_scale = saved;
    context.shift = saved_shift;
    context.depth = saved_depth;
}

/// Whether a node is drawn: the captured state, except where the Stats panel's state decides (see `stats_states`).
pub(super) fn node_shows(context: &FrameContext<'_>, node: &Node) -> bool {
    // A scrollbar the layout of this canvas leaves out (its list fits the view; `ui_layout`).
    if context.relaid.is_some_and(|relaid| relaid.hides(node)) {
        return false;
    }
    if let Some(stats) = &context.stats
        && let Some(rel) = crate::stats_states::StatsLayout::rel_of(&node.path)
        && let Some(shows) = stats.shows(rel)
    {
        return shows;
    }
    // The Biology panel's Flow bar shows the side the flow is on (`RateSliderHandle.OnSignChange`).
    if let Some(part) = crate::biology_view::flow_part(&node.path)
        && let Some(panel) = context.app.and_then(|app| app.selection.as_ref())
        && panel.internals.is_some()
    {
        use crate::biology_view::FlowPart;
        return match part {
            FlowPart::Divider => true,
            FlowPart::PositiveFill | FlowPart::PositiveText => panel.energy_flow > 0.0,
            FlowPart::NegativeFill | FlowPart::NegativeText => panel.energy_flow < 0.0,
        };
    }
    // A dead bibite (`BiologyPanel.CheckAndSetAliveOrDead`): "Integrity:" for "Health:", no Energy row, and the "This bibite is DEAD" line.
    if let Some(panel) = context.app.and_then(|app| app.selection.as_ref())
        && panel.internals.is_some()
        && panel.dead
    {
        if node.path.ends_with("/HealthSliderHolder/Title (Dead)") {
            return true;
        }
        if node.path.ends_with("/HealthSliderHolder/Health Title")
            || node.path.contains("/BodyInfoHolder/EnergySliderHolder")
        {
            return false;
        }
        if node.path.ends_with("/BiologyPanel/MainSection/Dead Line")
            || node.path.contains("/BiologyPanel/MainSection/Dead Line/")
        {
            return true;
        }
    }
    // The check mark of the Brain tab's "Highlight differences" toggle follows the setting.
    if node
        .path
        .ends_with("/BrainPanel/BottomLine/BrainDiffToggle/Background/Checkmark")
        && context.app.is_some_and(|app| !app.show_brain_differences)
    {
        return false;
    }
    // `GUIManager.OnTargetChanged`: `OpenBiologyPanelButton` is inactive while the target is an egg.
    if node.path.contains("/BibiteButtons/BiologyButton")
        && context.app.is_some_and(|app| app.selected_egg.is_some())
    {
        return false;
    }
    // `ChallengeManager.objectsToHide`: a challenge hides the pen (dynamic parameters), the placers and the user actions.
    if context.app.is_some_and(App::challenge_is_running)
        && CHALLENGE_HIDDEN
            .iter()
            .any(|tail| node.path.ends_with(tail) || node.path.contains(&format!("{tail}/")))
    {
        return false;
    }
    node.active_in_hierarchy
}

/// The HUD buttons `ChallengeManager.objectsToHide` lists (the Stats panel's Kill and Lay and the pause menu's Save and Load are
/// handled where those are laid out).
pub(super) const CHALLENGE_HIDDEN: [&str; 3] = [
    "/Layer0/UI Buttons/TopRight/DynamicParametersButton",
    "/Layer0/UI Buttons/BottomLeft/PlacerButton",
    "/Layer0/UI Buttons/BottomLeft/UserActions",
];

/// How far the layout groups the hidden buttons were in move the others (reference px): the 60-wide buttons of the top-right row are
/// 5 apart and right aligned, so the pen's neighbours to its left move right by 65; the bottom-left row is 50 wide, 10 apart and left
/// aligned, so the view button moves left over the two hidden ones.
pub(super) fn challenge_group_shift(context: &FrameContext<'_>, node: &Node) -> Option<f32> {
    if node.native_rect.is_none() || !context.app.is_some_and(App::challenge_is_running) {
        return None;
    }
    let path = node.path.as_str();
    if path.contains("/Layer0/UI Buttons/BottomLeft/ViewButton") {
        Some(-120.0)
    } else if path.contains("/Layer0/UI Buttons/TopRight/timePanel")
        || path.contains("/Layer0/UI Buttons/TopRight/InformationPanelButton")
    {
        Some(65.0)
    } else {
        None
    }
}

/// The tab buttons are a `HorizontalLayoutGroup` of 60 x 60 buttons 10 apart: when the Biology button is gone the Brain button
/// takes its place.
pub(super) const BIBITE_BUTTON_STEP: f32 = 70.0;

/// The time-speed slider while its number is typed: `OpenEditPanel` hides `NormalSecton` (the slider) and shows `EditSection`, whose `InputField (TMP)` takes the
/// slider's place; its background is the sliced `InputFieldBackground`, its text `LiberationSans SDF` 20 in dark grey, with the selection highlight or the blinking caret
/// and the `Enter value...` placeholder while empty.
pub(super) fn emit_time_speed_edit_field(
    context: &mut FrameContext<'_>,
    composed: ComposedRect,
    edit: &crate::value_edit::ValueEdit,
) {
    let s = context.scale;
    let rect = [
        composed.pos.x * s,
        composed.pos.y * s,
        composed.size.x * s,
        composed.size.y * s,
    ];
    match context.ui.texture_of_alias("InputFieldBackground") {
        Some(texture) => crate::lineage_graph::clip_nine_slice(
            context.frame,
            context.ui,
            texture,
            8.0,
            8.0 * s,
            rect,
            [255, 255, 255, 255],
            [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 2.0, rect[3] + 2.0],
        ),
        None => context.frame.rect(
            Vec2::new(rect[0], rect[1]),
            Vec2::new(rect[2], rect[3]),
            [255, 255, 255, 255],
        ),
    }
    let size = 20.0 * s;
    let text_x = rect[0] + 12.0 * s;
    let middle = rect[1] + rect[3] / 2.0 + 0.5 * s;
    let line = 23.0 * s;
    let before = |chars: usize| {
        crate::value_edit::text_width(&edit.text.chars().take(chars).collect::<String>(), 20.0) * s
    };
    if let Some((from, to)) = edit.caret.selection() {
        context.frame.rect(
            Vec2::new(text_x + before(from), middle - line / 2.0),
            Vec2::new(before(to) - before(from), line),
            [168, 206, 255, 192],
        );
    }
    let (shown, ink) = if edit.text.is_empty() {
        ("Enter value...", [50, 50, 50, 128])
    } else {
        (edit.text.as_str(), [50, 50, 50, 255])
    };
    let height = size * 1.149;
    context.frame.draws.push(UiDraw::Text {
        text: shown.to_owned(),
        pos: Vec2::new(text_x, middle - height / 2.0),
        px: size,
        color: ink,
        role: FontRole::Body,
        font: Some("LiberationSans SDF".to_owned()),
    });
    if edit.caret_visible() {
        context.frame.rect(
            Vec2::new(text_x + before(edit.caret.pos), middle - line / 2.0),
            Vec2::new(s.max(1.0), line),
            [50, 50, 50, 255],
        );
    }
    // A press on the field keeps it open.
    let id = context.next_hit;
    context.next_hit += 1;
    context.frame.hit(
        id,
        Vec2::new(rect[0], rect[1]),
        Vec2::new(rect[2], rect[3]),
        UiAction::ValueEditInside,
    );
    context.emitted += 1;
}

pub(super) fn emit_node_inner(
    context: &mut FrameContext<'_>,
    node: &Node,
    composed: ComposedRect,
    semantics: RectSemantics,
) {
    if !node_shows(context, node) {
        return;
    }
    // `UserSettings.ShowStatusBars`: the health / energy bars over the selected bibite.
    if context.app.is_some_and(|app| !app.show_status_bars)
        && node.path.contains("/Layer0/statusbars")
    {
        return;
    }
    // `DynamicSettingsPanel.onOpen` / `onClose`: `Right Panels/QuickStatsHolder` (the "Info +" button, the Challenge tab, the panels) is inactive while
    // the dynamic settings panel is open.
    if context.app.is_some_and(App::quick_stats_hidden)
        && node.path.contains("/Right Panels/QuickStatsHolder")
    {
        return;
    }
    // `InformationPanel.onOpen` / `onClose`: the `OpenButtons` (the Info and challenge tabs) are inactive while the
    // panel is open.
    if context.app.is_some_and(|app| {
        app.panels.is_open(crate::ui::PanelKind::Information)
            || app.panels.is_open(crate::ui::PanelKind::ChallengeTracker)
    }) && node.path.contains("/QuickStatsHolder/OpenButtons")
    {
        return;
    }
    // Native v2 sessions carry final composed 1920-screen bboxes; use them
    // directly so Unity layout groups/canvas scalers are bypassed.
    let composed =
        if let Some([x0, y0, x1, y1]) = context.relaid.and_then(|relaid| relaid.rect_of(node)) {
            // The rectangle the node has in this canvas (`ui_layout`), in canvas units from the bottom left.
            ComposedRect {
                pos: Vec2::new(x0, context.reference.y - y1),
                size: Vec2::new((x1 - x0).max(0.0), (y1 - y0).max(0.0)),
                scale: Vec2::new(1.0, 1.0),
            }
        } else if let Some([x0, y0, x1, y1]) = node.native_rect {
            // v2 screen_bbox is in Unity screen space (bottom-left origin).
            ComposedRect {
                pos: Vec2::new(
                    x0 + context.shift[0].unwrap_or(0.0),
                    REFERENCE_HEIGHT - y1 + context.shift[1].unwrap_or(0.0),
                ),
                size: Vec2::new((x1 - x0).max(0.0), (y1 - y0).max(0.0)),
                scale: Vec2::new(1.0, 1.0),
            }
        } else {
            composed
        };
    // The boxes that follow the text they show (the time panel, the lines of the Load card).
    super::live_boxes::follow_texts(context, node);
    let composed = match super::live_boxes::of(context, node) {
        Some(live) => ComposedRect {
            pos: Vec2::new(composed.pos.x + live.dx, composed.pos.y),
            size: Vec2::new(composed.size.x + live.dw, composed.size.y),
            ..composed
        },
        None => composed,
    };
    // The fills of the Biology panel's Flow bar grow from the centre of its track (the centre is 245, the track 24 high at 211.5 from the top).
    let composed = match (
        crate::biology_view::flow_part(&node.path),
        context.app.and_then(|app| app.selection.as_ref()),
        context.app,
    ) {
        (Some(part), Some(panel), Some(app)) if panel.internals.is_some() => {
            use crate::biology_view::FlowPart;
            let scale = crate::biology_view::flow_scale(
                crate::biology_view::selection_seed(app),
                panel.energy_flow,
            );
            let reach = crate::biology_view::flow_reach(panel.energy_flow, scale);
            let (x, w) = match part {
                FlowPart::PositiveFill => (245.0, reach),
                FlowPart::NegativeFill => (245.0 - reach, reach),
                FlowPart::PositiveText => (245.0 - 65.0, 65.0),
                FlowPart::NegativeText => (245.0, 97.6),
                FlowPart::Divider => (245.0 - 2.0, 4.0),
            };
            ComposedRect {
                pos: Vec2::new(x, 211.5),
                size: Vec2::new(w, 24.0),
                scale: Vec2::new(1.0, 1.0),
            }
        }
        _ => composed,
    };
    // The fills of the Biology panel's health, energy, growth and age bars follow the selected bibite.
    let composed = match (
        context.app.and_then(|app| app.selection.as_ref()),
        context.app,
    ) {
        (Some(panel), Some(app)) if panel.internals.is_some() => {
            match crate::biology_view::bar_edit(
                &node.path,
                panel,
                crate::biology_view::selection_seed(app),
            ) {
                Some(crate::biology_view::BarEdit::Width(width)) => ComposedRect {
                    size: Vec2::new(width, composed.size.y),
                    ..composed
                },
                Some(crate::biology_view::BarEdit::MarkerX(x)) => ComposedRect {
                    pos: Vec2::new(x, composed.pos.y),
                    ..composed
                },
                None => composed,
            }
        }
        _ => composed,
    };
    // A dead bibite's Biology panel: the Dead Line takes 26.16 above the body section, the hidden Energy row gives 34 back to what is under it.
    let composed = match context.app.and_then(|app| app.selection.as_ref()) {
        Some(panel) if panel.internals.is_some() && panel.dead => {
            use crate::biology_popups::{DEAD_LINE_SHIFT, ENERGY_ROW_PITCH};
            let path = node.path.as_str();
            let rect = |x: f32, y: f32, w: f32, h: f32| ComposedRect {
                pos: Vec2::new(x, y),
                size: Vec2::new(w, h),
                scale: Vec2::new(1.0, 1.0),
            };
            if path.ends_with("/HealthSliderHolder/Title (Dead)") {
                rect(25.0, 144.3 + DEAD_LINE_SHIFT, 90.0, 22.4)
            } else if path.ends_with("/MainSection/Dead Line/Title (1)") {
                rect(25.0, 143.5 + 3.58 - 14.065, 137.65, 28.13)
            } else if path.ends_with("/MainSection/Dead Line/tag") {
                rect(25.0 + 147.65, 143.5 - 14.0, 82.94, 35.16)
            } else {
                let dy = if path.contains("/BodyInfoHolder/HealthSliderHolder") {
                    DEAD_LINE_SHIFT
                } else if path.contains("/BodyInfoHolder/EnergyRateSliderHolder")
                    || path.contains("/BodyInfoHolder/MaturitySliderHolder")
                    || path.contains("/BodyInfoHolder/AgeSliderHolder")
                    || path.contains("/MainSection/InternalInfoHolder")
                {
                    DEAD_LINE_SHIFT - ENERGY_ROW_PITCH
                } else if path.ends_with("/Panels/BibitePanels/BiologyPanel") {
                    // The panel's background gets shorter by what the Energy row gave back less the Dead Line.
                    DEAD_LINE_SHIFT - ENERGY_ROW_PITCH
                } else {
                    0.0
                };
                if path.ends_with("/Panels/BibitePanels/BiologyPanel") {
                    ComposedRect {
                        size: Vec2::new(composed.size.x, composed.size.y + dy),
                        ..composed
                    }
                } else {
                    ComposedRect {
                        pos: Vec2::new(composed.pos.x, composed.pos.y + dy),
                        ..composed
                    }
                }
            }
        }
        _ => composed,
    };
    // `ChallengeManager.objectsToHide` leaves the groups of the hidden buttons to lay themselves out again.
    let composed = match challenge_group_shift(context, node) {
        Some(dx) => ComposedRect {
            pos: Vec2::new(composed.pos.x + dx, composed.pos.y),
            ..composed
        },
        None => composed,
    };
    // The status bars hang at the centre of the screen, as big as the target and the zoom say.
    let composed = match status_bar_placement(context, node) {
        Some(placement) => placement.apply(composed),
        None => composed,
    };
    // The Stats panel's nodes move with the state of its target (a native capture's bounding boxes shift by the layout's change).
    let composed = match context.stats.as_ref().and_then(|stats| {
        crate::stats_states::StatsLayout::rel_of(&node.path).and_then(|rel| stats.shift(rel))
    }) {
        Some([dx, dy, dw, dh]) => ComposedRect {
            pos: Vec2::new(composed.pos.x + dx, composed.pos.y + dy),
            size: Vec2::new(composed.size.x + dw, composed.size.y + dh),
            scale: composed.scale,
        },
        None => composed,
    };
    // The Brain button moves left into the place of the hidden Biology button (a native capture positions it by its box).
    let composed = if node.native_rect.is_some()
        && node.path.contains("/BibiteButtons/BrainButton")
        && context.app.is_some_and(|app| app.selected_egg.is_some())
    {
        ComposedRect {
            pos: Vec2::new(composed.pos.x - BIBITE_BUTTON_STEP, composed.pos.y),
            ..composed
        }
    } else {
        composed
    };
    // The Brain panel grows with the holder of the target's diagram.
    let composed = match context
        .brain
        .as_ref()
        .filter(|_| node.native_rect.is_some())
        .and_then(|brain| {
            node.path
                .split("/BibitePanels/")
                .nth(1)
                .and_then(|rel| brain.shift(rel))
        }) {
        Some([dx, dy, dw, dh]) => ComposedRect {
            pos: Vec2::new(composed.pos.x + dx, composed.pos.y + dy),
            size: Vec2::new(composed.size.x + dw, composed.size.y + dh),
            scale: composed.scale,
        },
        None => composed,
    };
    // What is under the description moves with the lines the description really has.
    let composed = if context.menu.is_some()
        && context.details_shift != 0.0
        && node.native_rect.is_some()
        && (node.path.contains("/Details/StarsDescriptions")
            || node.path.contains("/Details/prevHighscoreSection"))
    {
        ComposedRect {
            pos: Vec2::new(composed.pos.x, composed.pos.y + context.details_shift),
            ..composed
        }
    } else {
        composed
    };
    // The Load list's scrollbar takes 17 from the viewport (`AutoHideAndExpandViewport`): the "Include autosaves" line above the rows loses them
    // on its right (its label is the flexible one, the checkbox and the folder button keep their widths and move left).
    let composed = if let Some(menu) = context.menu
        && menu.view() == crate::menu::MenuView::LoadGame
        && node.native_rect.is_some()
        && menu.list_bar().is_some()
    {
        if node.path.contains("/SettingToggle/Toggle")
            || node.path.contains("/SettingToggle/Button")
        {
            ComposedRect {
                pos: Vec2::new(composed.pos.x - 17.0, composed.pos.y),
                ..composed
            }
        } else if node.path.ends_with("/SettingToggle/Name") {
            ComposedRect {
                size: Vec2::new(composed.size.x - 17.0, composed.size.y),
                ..composed
            }
        } else {
            composed
        }
    } else {
        composed
    };
    if let Some(menu) = context.menu {
        match menu_node_rule(menu, node) {
            MenuRule::Show => {}
            MenuRule::Hide => return,
            MenuRule::ReplaceList => {
                if menu.view() == crate::menu::MenuView::LoadGame {
                    emit_save_list(context, menu);
                } else if menu.view() == crate::menu::MenuView::Library {
                    emit_template_list(context, menu);
                } else {
                    emit_menu_list(context, menu);
                }
                return;
            }
            MenuRule::Preview => {
                emit_menu_preview(context, menu, composed);
                return;
            }
            MenuRule::ListBar => {
                emit_list_bar(context, menu);
                return;
            }
            MenuRule::ChampionSection => {
                let drawer = crate::species_panel::Drawer::new(
                    context.scale,
                    context.ui,
                    context.metrics,
                    menu.cursor(),
                );
                crate::challenge_menu::emit(
                    context.frame,
                    &drawer,
                    menu,
                    [composed.pos.x, composed.pos.y],
                    [composed.size.x, composed.size.y],
                    &mut context.next_hit,
                );
                return;
            }
        }
    }
    // Settings-screen rows: bind to the user settings.
    let saved_row = (context.setting_row, context.toggle_on);
    if let Some(menu) = context.menu
        && menu.view() == crate::menu::MenuView::Settings
        && let Some(label) =
            settings_row_label(node).or_else(|| super::sub_settings::group_label(node))
    {
        context.setting_row = crate::user_settings::index_of(&label);
        if let Some(index) = context.setting_row
            && let crate::user_settings::Value::Bool(flag) = menu.user_settings().get(index)
        {
            context.toggle_on = Some(flag);
        }
    }
    if node.path.ends_with("/SliderPanel/Slider") && node.path.contains("/SettingSlider") {
        context.slider_track = Some((composed.pos.x, composed.size.x));
    }
    let composed = settings_slider_geometry(context, node, composed);
    let composed = speed_slider_geometry(context, node, composed);
    // The number of the time-speed slider is being typed: the slider (`NormalSecton`) is hidden and its field takes its place.
    if node
        .path
        .ends_with("/Controls/TopCenter/sliderHolder/BasicSlider/NormalSecton")
        && !crate::dyn_panel::is_generated(&context.session)
        && let Some(edit) = context
            .app
            .and_then(|app| app.value_edit.as_ref())
            .filter(|edit| edit.field == crate::dyn_panel::FieldRef::TimeSpeed)
    {
        emit_time_speed_edit_field(context, composed, edit);
        return;
    }
    let (composed, in_view) = panel_scroll(context, node, composed);
    if in_view != InView::Out
        && context
            .only
            .is_none_or(|only| only.contains(node.path.as_str()))
    {
        // What a mask would cut is drawn only when all of it is in the view (and answers the pointer only there).
        if in_view == InView::Whole {
            emit_images(context, node, composed);
            // The Library's preview: the selected template's bibite over its dark box (`BibitePreview`).
            if let Some(menu) = context.menu
                && menu.view() == crate::menu::MenuView::Library
                && node
                    .path
                    .ends_with("/BibitePreview/Top/BodyPreview/BackGround")
                && let Some(texture) = menu.library_picture()
            {
                context.frame.draws.push(UiDraw::Pixels {
                    texture,
                    pos: composed.pos * context.scale,
                    size: composed.size * context.scale,
                });
                context.emitted += 1;
            }
        }
        emit_texts(context, node, composed);
        if in_view == InView::Whole {
            emit_hit(context, node, composed);
            emit_tip(context, node, composed);
        }
    }

    // The Brain tab's diagram holder is replaced by the target's live brain (`inspector_brain`).
    if node.path.ends_with("/BrainPanel/Body/Holder")
        && context.only.is_none()
        && context.session == "default_world_brain"
        && let Some(app) = context.app
        && crate::inspector_brain::draw(
            context.frame,
            app,
            context.ui,
            context.metrics,
            context.scale,
        )
    {
        return;
    }

    // Dynamic-settings toggle rows: the checkmark follows the live scenario flag.
    let saved_toggle = (context.toggle_on, context.toggle_meta);
    if node.name.starts_with("SettingToggle")
        && !crate::dyn_panel::is_generated(&context.session)
        && let Some(app) = context.app
    {
        let (meta, flag) = live_scenario_flag(app, &active_control_label(node)).unzip();
        context.toggle_on = flag;
        context.toggle_meta = meta;
    }
    if node.name == "Toggle"
        && let Some(index) = context.toggle_meta
        && context.only.is_some()
        && !crate::dyn_panel::is_generated(&context.session)
    {
        let id = context.next_hit;
        context.next_hit += 1;
        let pos = composed.pos * context.scale;
        let size = composed.size * context.scale;
        context
            .frame
            .hit(id, pos, size, UiAction::ToggleScenarioSetting(index as u16));
    }

    let parent_size = composed.size;
    let parent_pivot = Vec2::new(node.rect.pivot.x, node.rect.pivot.y);
    let mut children: Vec<&Node> = node.children.iter().collect();
    children.sort_by_key(|child| child.sibling_index);
    // The in-game settings panel's scroll viewport carries a `Mask`: what lies partly outside it (the rows the layout emits whole) is cut at its edge.
    let cuts = node.name == "Viewport"
        && node.path.contains("/DynamicSettingsPanel/")
        && crate::dyn_panel::is_generated(&context.session);
    if cuts {
        let scale = context.scale;
        context.frame.draws.push(UiDraw::Clip(Some([
            composed.pos.x * scale,
            composed.pos.y * scale,
            composed.size.x * scale,
            composed.size.y * scale,
        ])));
    }
    for child in children {
        if !node_shows(context, child) {
            continue;
        }
        // The Stats panel's rectangles move with the state of its target.
        let moved = context.stats.as_ref().and_then(|stats| {
            crate::stats_states::StatsLayout::rel_of(&child.path)
                .and_then(|rel| stats.rect_of(rel, &child.rect))
        });
        let mut child_rect = moved.unwrap_or(child.rect);
        // The egg section's bars: the fill is as wide as the value says (`ValueSliderHandle.OnValueChange`).
        if let Some(width) = egg_fill_width(context, child, parent_size) {
            child_rect.size_delta.x = width;
        }
        let (size, topdown) = compose_child(&child_rect, parent_size, parent_pivot, semantics);
        let composed_child = ComposedRect {
            pos: Vec2::new(
                composed.pos.x + composed.scale.x * topdown.x,
                composed.pos.y + composed.scale.y * topdown.y,
            ),
            size: Vec2::new(size.x * composed.scale.x, size.y * composed.scale.y),
            scale: Vec2::new(
                composed.scale.x * child.rect.local_scale.x,
                composed.scale.y * child.rect.local_scale.y,
            ),
        };
        emit_node(context, child, composed_child, semantics);
    }
    if cuts {
        context.frame.draws.push(UiDraw::Clip(None));
    }
    // Its number is the edit button (`SettingSlider.OpenEditPanel`): a click turns it into a field to type a speed in.
    if context.app.is_some()
        && !crate::dyn_panel::is_generated(&context.session)
        && node
            .path
            .ends_with("/Controls/TopCenter/sliderHolder/BasicSlider/FloatInfoText")
    {
        let id = context.next_hit;
        context.next_hit += 1;
        context.frame.hit(
            id,
            composed.pos * context.scale,
            composed.size * context.scale,
            UiAction::DynEditValue(crate::dyn_panel::FieldRef::TimeSpeed),
        );
    }
    // The time-speed slider's panel is a draggable control (added last so it is on top).
    if context.app.is_some()
        && !crate::dyn_panel::is_generated(&context.session)
        && node
            .path
            .ends_with("/Controls/TopCenter/sliderHolder/BasicSlider/NormalSecton/SliderPanel")
    {
        let id = context.next_hit;
        context.next_hit += 1;
        let (x0, x1) = speed_track(context);
        let to_px = |x: f32| x.round().clamp(0.0, f32::from(u16::MAX)) as u16;
        context.frame.hit(
            id,
            composed.pos * context.scale,
            composed.size * context.scale,
            UiAction::SpeedSlide(to_px(x0), to_px(x1)),
        );
    }
    (context.toggle_on, context.toggle_meta) = saved_toggle;
    (context.setting_row, context.toggle_on) = saved_row;
}

/// Where the status bars are now relative to the capture (`StatusBarsReference.UpdatePlacement`): the object hangs at the centre of the
/// screen (the camera follows the target) with its bottom middle `25 x scale` above it, and `scale = targetScale x 200 / camSize`.
pub(super) struct StatusBarPlacement {
    /// The scale now over the captured one.
    pub(super) k: f32,
    /// The pivot (the object's bottom middle) in the capture (reference px, y down).
    pub(super) from: Vec2,
    /// The pivot now.
    pub(super) to: Vec2,
}

impl StatusBarPlacement {
    /// A captured rectangle where the bars are now.
    pub(super) fn apply(&self, rect: ComposedRect) -> ComposedRect {
        ComposedRect {
            pos: self.to + (rect.pos - self.from) * self.k,
            size: rect.size * self.k,
            scale: rect.scale,
        }
    }
}

/// The scale the bars had in the capture (`localScale`; `localPosition.y` was 25 times it).
pub(super) const STATUS_BARS_CAPTURED_SCALE: f32 = 0.624_463_26;
/// `StatusBarsReference.offset`.
pub(super) const STATUS_BARS_OFFSET: f32 = 25.0;

/// The placement for a node of the status bars while a bibite or egg is selected; `None` for any other node.
pub(super) fn status_bar_placement(
    context: &FrameContext<'_>,
    node: &Node,
) -> Option<StatusBarPlacement> {
    if node.native_rect.is_none() || !node.path.contains("/Layer0/statusbars") {
        return None;
    }
    let app = context.app?;
    app.selection.as_ref()?;
    let screen = app.camera.screen;
    let cam_size = crate::render::zoom_to_ortho(app.camera.zoom, screen.y.max(1.0));
    let scale = app.status_bar_scale * 200.0 / cam_size;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    // The capture's pivot: the screen centre, `25 x 0.6245` above it.
    let centre = context.reference * 0.5;
    let from = Vec2::new(
        centre.x,
        centre.y - STATUS_BARS_OFFSET * STATUS_BARS_CAPTURED_SCALE,
    );
    // Project the selected bibite's or egg's actual world position to screen space so the status
    // bars stay pinned to the target when panning the camera with arrow keys or dragging.
    let target_screen = app
        .selected
        .and_then(|id| app.world.bibites.motion(id).map(|motion| motion.pos))
        .or_else(|| {
            app.selected_egg
                .and_then(|id| app.world.eggs.get(id).map(|egg| egg.pos))
        })
        .map(|pos| app.camera.world_to_screen(pos))
        .unwrap_or(screen * 0.5);
    let anchor = target_screen / context.scale.max(1e-3);
    Some(StatusBarPlacement {
        k: scale / STATUS_BARS_CAPTURED_SCALE,
        from,
        to: Vec2::new(anchor.x, anchor.y - STATUS_BARS_OFFSET * scale),
    })
}

/// How full a status bar's `imgFilled` is (`Image.fillAmount`, horizontal): `None` for any other image.
pub(super) fn status_bar_fill(context: &FrameContext<'_>, node: &Node) -> Option<f32> {
    let panel = context.app?.selection.as_ref()?;
    let (health, energy) = crate::stats_values::status_bar_ratios(panel);
    if node.path.ends_with("/statusbars/HealthBar/imgFilled") {
        Some(health)
    } else if node.path.ends_with("/statusbars/EnergyBar/imgFilled") {
        Some(energy)
    } else {
        None
    }
}

/// The width of the `Fill` of one of the egg section's two bars inside its `ValueSlider` of `slider` canvas units
/// (`InfoSliderHandle.ScaledX`); `None` for every other node.
pub(super) fn egg_fill_width(context: &FrameContext<'_>, node: &Node, slider: Vec2) -> Option<f32> {
    let panel = context.app?.selection.as_ref()?;
    let rest = node.path.split("/BibitePanels/").nth(1)?;
    let (value, scale) = crate::stats_values::egg_slider(panel, rest)?;
    Some(crate::stats_values::slider_fill_width(value, scale, slider))
}

/// A `Selectable` that is not interactable shows its `ColorBlock.disabledColor` (the scenes' buttons
/// keep Unity's default, (0.784, 0.784, 0.784, 0.502)) on its target graphic.
pub(super) fn disabled_button_tint(tint: Rgba) -> Rgba {
    let scaled = |value: u8, factor: f32| (f32::from(value) * factor).round() as u8;
    [
        scaled(tint[0], 0.784),
        scaled(tint[1], 0.784),
        scaled(tint[2], 0.784),
        scaled(tint[3], 0.502),
    ]
}

pub(super) fn emit_images(context: &mut FrameContext<'_>, node: &Node, composed: ComposedRect) {
    // The top-centre playback slider's rounded panel background is not visible
    // in the game HUD (verified against the committed save-state HUD overlay);
    // the captured node still carries the semi-transparent Background sprite.
    if node.path.contains("/Controls/TopCenter/") && node.path.ends_with("/SliderPanel") {
        return;
    }
    if node.path.ends_with("/Checkmark") && context.toggle_on == Some(false) {
        return;
    }
    // The challenge list's `ScenariosButton` takes the place of `Challenges Buttons` (`showWithChallenges` / `showWithScenarios`): the same
    // 70 x 70 slot with the `simulation_icon` over the whole button instead of the grey star (which is inset 7.5 on each side).
    if let Some(menu) = context.menu
        && menu.view() == crate::menu::MenuView::NewGame
        && menu.showing_challenges()
        && node
            .path
            .ends_with("/Button holder/Challenges Buttons/icon")
    {
        if let Some(texture) = context.ui.texture_of_alias("simulation_icon") {
            let inset = Vec2::splat(7.5);
            context.frame.draws.push(UiDraw::Image {
                texture,
                pos: (composed.pos - inset) * context.scale,
                size: (composed.size + inset * 2.0) * context.scale,
                tint: [255, 255, 255, 255],
            });
            context.emitted += 1;
        }
        return;
    }
    // View-panel checkmarks follow the live overlay switches (the capture drew
    // every checkmark regardless of the toggle state).
    if node.path.ends_with("/Background/Checkmark")
        && let Some(app) = context.app
        && let Some(rest) = node.path.split("/VisibilityPanel/").nth(1)
    {
        let on = match rest.split('/').next().unwrap_or_default() {
            "Fertility" => app.scene_options.zones,
            "Pheromones" => app.scene_options.pheromones,
            "Ruler" => app.show_ruler,
            "Grid" => app.scene_options.grid,
            "Status bars" => app.show_status_bars,
            "BibiteFOW" => app.scene_options.fov,
            "BibiteTargets" => app.show_targets,
            _ => true,
        };
        if !on {
            return;
        }
    }
    // The Biology panel's organ preview is drawn by the `internals_preview`
    // shader (silhouette + organ portions), which is not available; draw the
    // silhouette sprite and skip the organ sprites that
    // the shader would have composited into it.
    if node.path.contains("/internals preview/") {
        return;
    }
    if node.path.ends_with("/internals preview") {
        // The game's `UI/InternalsPreview` shader, run for the selected bibite's genes (`internals.rs`).
        let params = context
            .app
            .and_then(|app| app.selection.as_ref())
            .and_then(|panel| panel.internals);
        if let Some(params) = params {
            context.frame.draws.push(UiDraw::Pixels {
                texture: crate::internals::preview_cached(&params),
                pos: composed.pos * context.scale,
                size: composed.size * context.scale,
            });
            context.emitted += 1;
            // The food in the stomach and the acid over it (`StomachContainer`, `StomachAcid`).
            if let Some(stomach) = context
                .app
                .and_then(|app| app.selection.as_ref())
                .and_then(|panel| panel.stomach_info.as_ref())
            {
                let seed = context.app.map_or(0, crate::biology_view::selection_seed);
                let running = context.app.is_some_and(|app| !app.paused);
                crate::biology_view::draw_overlays(
                    context.frame,
                    context.ui,
                    composed.pos * context.scale,
                    composed.size * context.scale,
                    &params,
                    stomach,
                    seed,
                    running,
                );
                if let Some(organs) = context
                    .app
                    .and_then(|app| app.selection.as_ref())
                    .and_then(|panel| panel.organs.as_ref())
                {
                    crate::biology_view::draw_eggs(
                        context.frame,
                        composed.pos * context.scale,
                        composed.size * context.scale,
                        &params,
                        organs,
                        seed,
                    );
                }
            }
        }
        return;
    }
    // Achievements screen: each icon follows the player's unlock state.
    if let Some(menu) = context.menu
        && menu.view() == crate::menu::MenuView::Achievements
        && node.path.ends_with("/Body/AchievementPrefab(Clone)")
        && rect_visible(composed, context.reference)
        && let Some(alias) = achievement_icon_alias(
            bibites_io::prefs::GamePrefs::global(),
            node.sibling_index - 1,
        )
        && let Some(texture) = context.ui.texture_of_alias(&alias)
    {
        context.frame.draws.push(UiDraw::Image {
            texture,
            pos: composed.pos * context.scale,
            size: composed.size * context.scale,
            tint: [255, 255, 255, 255],
        });
        context.emitted += 1;
        return;
    }
    for image in &node.images {
        if image.disabled || !rect_visible(composed, context.reference) {
            continue;
        }
        // A scroll viewport's `UIMask` (white at 5 % alpha) is its `Mask`'s graphic, which the game does not show (a live dump of the dynamic panel has
        // its fill at (38, 38, 38), the `gray_panel`'s, not 11 levels lighter).
        if image
            .sprite
            .as_ref()
            .is_some_and(|sprite| sprite.name == "UIMask")
        {
            continue;
        }
        // A sprite-less `Image` is a flat coloured quad in Unity (the slider's default-value
        // ticks, the zone preview's background); the scroll viewports' images are mask
        // graphics that stay hidden.
        // The target marker of a `ProgressSliderHandle` (the Biology panel's growth bar has it at maturity 1.0, the age bar at the ageing threshold) is a
        // sprite-less (38, 38, 38) image in every session.
        let progress_marker = node.name == "Indicator" && node.path.contains("/ProgressSlider/");
        if image.sprite.is_none()
            && (crate::dyn_panel::is_generated(&context.session) || progress_marker)
            && !matches!(node.name.as_str(), "Viewport" | "Scroll View")
        {
            // A sprite-less `Image` is a flat coloured quad in Unity.
            let tint = image.color.map_or([255, 255, 255, 255], color_to_rgba);
            if tint[3] > 0 {
                context.frame.rect(
                    composed.pos * context.scale,
                    composed.size * context.scale,
                    tint,
                );
                context.emitted += 1;
            }
            continue;
        }
        let Some(texture) = resolve_texture(context.ui, image) else {
            continue;
        };
        let mut tint = image.color.map_or([255, 255, 255, 255], color_to_rgba);
        // Settings colour pickers tint their inner swatch (`ColorDisplay/colorImage`), leaving the outer button frame (`ColorDisplay`) white.
        if node.name == "colorImage"
            && let (Some(menu), Some(index)) = (context.menu, context.setting_row)
            && let crate::user_settings::Value::Color(color) = menu.user_settings().get(index)
        {
            tint = color;
        }
        // `deleteTemplateButton.interactable = false` (an official bibite is selected): the button's
        // `ColorBlock.disabledColor`, (0.784, 0.784, 0.784, 0.502), tints its own image.
        if node.name == "Delete Button"
            && let Some(menu) = context.menu
            && menu.view() == crate::menu::MenuView::Library
            && !menu.library_can_delete()
        {
            tint = disabled_button_tint(tint);
        }
        if tint[3] == 0 {
            continue;
        }
        let pos = Vec2::new(
            composed.pos.x * context.scale,
            composed.pos.y * context.scale,
        );
        let size = Vec2::new(
            (composed.size.x * context.scale).max(1.0),
            (composed.size.y * context.scale).max(1.0),
        );
        // A filled image shows the left `fillAmount` of its sprite (the status bars follow the target's health and energy).
        if let Some(fill) = status_bar_fill(context, node) {
            if let Some(picture) = context.ui.texture(texture)
                && fill > 0.0
            {
                context.frame.draws.push(UiDraw::ImageRegion {
                    texture,
                    region: [0.0, 0.0, picture.width as f32 * fill, picture.height as f32],
                    pos,
                    size: Vec2::new(size.x * fill, size.y),
                    tint,
                });
                context.emitted += 1;
            }
            continue;
        }
        let border = image_border(image);
        let sliced =
            image.image_type.eq_ignore_ascii_case("Sliced") && border.iter().any(|b| *b > 0.0);
        if sliced {
            context.frame.draws.push(UiDraw::NineSlice {
                texture,
                border,
                // Sliced borders are drawn at `border * referencePPU / spritePPU` divided by
                // the Image's `pixelsPerUnitMultiplier` (the canvas reference
                // pixels-per-unit is 100). The multiplier is not in the captures; it comes
                // from the game's assets (`image_multipliers.json`) and falls back to the
                // measured per-sprite factor.
                dest_scale: image_multiplier(&node.path).map_or_else(
                    || {
                        image
                            .sprite
                            .as_ref()
                            .map_or(1.0, |sprite| crate::ui::nine_slice_dest_scale(&sprite.name))
                    },
                    |multiplier| 1.0 / multiplier,
                ) * image
                    .sprite_ppu
                    .filter(|ppu| *ppu > 0.0)
                    .map_or(1.0, |ppu| 100.0 / ppu),
                pos,
                size,
                tint,
            });
        } else if let Some(turns) = quarter_turns(node) {
            context.frame.draws.push(UiDraw::ImageTurned {
                texture,
                turns,
                pos,
                size,
                tint,
            });
        } else {
            context.frame.draws.push(UiDraw::Image {
                texture,
                pos,
                size,
                tint,
            });
        }
        context.emitted += 1;
    }
}

/// How many quarter turns counter-clockwise a node's transform turns it about z, when that is a multiple of 90 degrees (`localRotation` of the
/// capture; a spinner's arbitrary angle is not one).
pub(super) fn quarter_turns(node: &Node) -> Option<u8> {
    let q = node.rect.local_rotation;
    if q.x.abs() > 0.05 || q.y.abs() > 0.05 {
        return None;
    }
    let degrees = (2.0 * q.z.atan2(q.w)).to_degrees().rem_euclid(360.0);
    [(90.0, 1), (180.0, 2), (270.0, 3)]
        .into_iter()
        .find(|(angle, _)| (degrees - angle).abs() < 3.0)
        .map(|(_, turns)| turns)
}

/// Icon sprite of the n-th achievement slot (`AchievementManager.achievements`
/// order, then the four challenges' three stars) for its stored unlock state.
pub(super) fn achievement_icon_alias(
    prefs: &bibites_io::prefs::GamePrefs,
    slot: i32,
) -> Option<String> {
    const BASE: [&str; 8] = [
        "ACH_BIBITE_EDITOR",
        "ACH_BIBITE_EDITOR_100",
        "ACH_BIBITE_EINSTEIN",
        "ACH_SIM_7DAYS",
        "ACH_SIM_1FPS",
        "ACH_BIBITE_1DAY",
        "ACH_BIBITE_100CHILDREN",
        "ACH_USER_SNAP",
    ];
    const CHALLENGES: [&str; 4] = [
        "APOCALYPSE",
        "LIKERABBITS",
        "DOWNWITHTHEBASICS",
        "THEULTIMATEDUEL",
    ];
    let slot = usize::try_from(slot).ok()?;
    if let Some(id) = BASE.get(slot) {
        let achieved = prefs.flag(id).unwrap_or(false) || crate::achievements::shared_unlocked(id);
        return Some(if slot == 0 {
            format!("ACH_BIBITE_EDITOR_{}", u8::from(achieved))
        } else if achieved {
            "rockstar_placeholder_colored".to_owned()
        } else {
            "rockstar_placeholder_grayscale".to_owned()
        });
    }
    let index = slot - BASE.len();
    let challenge = CHALLENGES.get(index / 3)?;
    let star = index % 3 + 1;
    let key = format!("ACH_{challenge}_{star}STAR");
    let achieved = prefs.flag(&key).unwrap_or(false) || crate::achievements::shared_unlocked(&key);
    Some(format!("ACH_{challenge}_{star}STAR_{}", u8::from(achieved)))
}

pub(super) fn resolve_texture(ui: &UiAssets, image: &ImageComponent) -> Option<u16> {
    let sprite = image.sprite.as_ref()?;
    // Explicit native sprite overrides (toolbar button-theme PNGs) win over the
    // joined atlas aliases, which are sometimes wrong for icon textures.
    if !sprite.name.is_empty()
        && let Some(texture) = ui.texture_of_alias(&sprite.name)
    {
        return Some(texture);
    }
    // The joined `logical`/`file` fields are sometimes the wrong alias (e.g.
    // `base_circle_icon` joined to Checkmark); the sprite's manifest entry is
    // the authoritative PNG path.
    if let Some(manifest) = &sprite.manifest {
        if !manifest.file.is_empty() {
            if let Some(texture) = ui.texture_of_file(&manifest.file) {
                return Some(texture);
            }
        }
    }
    if let Some(file) = &sprite.file {
        if let Some(texture) = ui.texture_of_file(file) {
            return Some(texture);
        }
    }
    if let Some(logical) = sprite.logical.as_deref() {
        if let Some(texture) = ui.texture_of(logical) {
            return Some(texture);
        }
    }
    if let Some(record) = ui.pick(&[
        sprite.name.as_str(),
        sprite.logical.as_deref().unwrap_or(""),
    ]) {
        return ui.texture_of(&record.logical);
    }
    None
}

/// `Image.pixelsPerUnitMultiplier` of the Image at a captured node path, when it is not 1
/// (`tools/unity/export_image_multipliers.py`): scene objects by their full path, prefab
/// instances (`Name(Clone)`) by `Name/relative/path`.
pub(super) fn image_multiplier(path: &str) -> Option<f32> {
    use std::collections::HashMap;
    type Tables = (HashMap<String, f32>, HashMap<String, f32>);
    static TABLES: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    let (scene, prefab) = TABLES.get_or_init(|| {
        let candidates = [
            PathBuf::from("assets/game/reference/functional_ui_native/image_multipliers.json"),
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/game/reference/functional_ui_native/image_multipliers.json"),
        ];
        let value = candidates
            .iter()
            .find_map(|candidate| std::fs::read_to_string(candidate).ok())
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
        let table = |key: &str| -> HashMap<String, f32> {
            value
                .as_ref()
                .and_then(|value| value.get(key))
                .and_then(serde_json::Value::as_object)
                .map(|map| {
                    map.iter()
                        .filter_map(|(path, multiplier)| {
                            Some((path.clone(), multiplier.as_f64()? as f32))
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        (table("scene"), table("prefab"))
    });
    // The Calibration and Simulation buttons of the Settings screens' column are copies of the Hotkeys button, with that button's multiplier.
    if let Some(prefix) = path
        .strip_suffix(crate::settings_pages::CALIBRATION_BUTTON)
        .or_else(|| path.strip_suffix(crate::settings_pages::SIMULATION_BUTTON))
        && prefix.ends_with("/SelectorPanel/List/")
    {
        return image_multiplier(&format!("{prefix}Controls Button"));
    }
    if let Some(multiplier) = scene.get(path) {
        return Some(*multiplier);
    }
    // The innermost prefab instance owns the node.
    let segments: Vec<&str> = path.split('/').collect();
    let clone = segments
        .iter()
        .rposition(|segment| segment.ends_with("(Clone)"))?;
    let root = segments[clone].trim_end_matches("(Clone)");
    let mut key = root.to_owned();
    for segment in &segments[clone + 1..] {
        key.push('/');
        key.push_str(segment);
    }
    prefab.get(&key).copied()
}

pub(super) fn image_border(image: &ImageComponent) -> [f32; 4] {
    if let Some(border) = image.runtime_sprite_border {
        return [
            border.x.max(0.0),
            border.y.max(0.0),
            border.z.max(0.0),
            border.w.max(0.0),
        ];
    }
    if let Some(border) = &image.border {
        if border.len() >= 4 {
            return [border[0], border[1], border[2], border[3]];
        }
    }
    if let Some(sprite) = &image.sprite {
        if let Some(border) = &sprite.border {
            if border.len() >= 4 {
                return [border[0], border[1], border[2], border[3]];
            }
        }
    }
    [0.0; 4]
}

/// TMP SmallCaps runs: capitals keep the font size, lowercase letters are
/// drawn as uppercase glyphs at `capsMultiplier` (native title measures ~0.79 of
/// cap height; TMP's default is 0.8).
pub(super) fn small_caps_runs(line: &str, px: f32) -> Vec<(String, f32)> {
    let small_px = px * 0.8;
    let mut runs: Vec<(String, f32)> = Vec::new();
    let mut current = String::new();
    let mut current_px = px;
    for character in line.chars() {
        if character.is_whitespace() {
            if !current.is_empty() {
                runs.push((std::mem::take(&mut current), current_px));
            }
            runs.push((" ".to_owned(), 0.0));
            continue;
        }
        let target_px = if character.is_lowercase() {
            small_px
        } else {
            px
        };
        if !current.is_empty() && (target_px - current_px).abs() > 0.01 {
            runs.push((std::mem::take(&mut current), current_px));
        }
        current_px = target_px;
        for upper in character.to_uppercase() {
            current.push(upper);
        }
    }
    if !current.is_empty() {
        runs.push((current, current_px));
    }
    runs
}

pub(super) fn emit_texts(context: &mut FrameContext<'_>, node: &Node, composed: ComposedRect) {
    if node.path.ends_with("/geneName") {
        // A new gene row starts: forget the previous row's gene so a row whose
        // name is clipped can never show the previous gene's value.
        context.last_gene = None;
    }
    if node.path.ends_with("/Ruler/FloatInfoText") {
        // Ruler text is procedural (see emit_ruler); the dump's value is stale.
        return;
    }
    for text in &node.texts {
        if !rect_visible(composed, context.reference) {
            continue;
        }
        let content = if let Some(menu) = context.menu {
            settings_live_text(menu, context.setting_row, node, &text.text)
                .unwrap_or_else(|| menu_live_text(menu, node, &text.text))
        } else {
            context.app.map_or_else(
                || text.text.clone(),
                |app| live_text(app, node, text, &mut context.last_gene),
            )
        };
        if content.is_empty() {
            continue;
        }
        let content = if text.rich_text {
            strip_rich_text(&content)
        } else {
            content
        };
        let style = format!("{} {}", text.font_style, text.text_style).to_ascii_lowercase();
        let small_caps = style.contains("smallcaps");
        let content = if !small_caps && style.contains("uppercase") {
            content.to_uppercase()
        } else {
            content
        };
        let outline_material_label = text
            .font
            .as_ref()
            .is_some_and(|font| font.name.eq_ignore_ascii_case("LiberationSans SDF"))
            && text
                .color
                .is_some_and(|c| c.r > 0.9 && c.g > 0.9 && c.b > 0.9)
            && (node.path.contains("/BibitePanels/")
                || node.path.contains("/SelectionPanel/")
                || node.path.contains("/Popuholder/"));
        // TMP "LiberationSans SDF" with the Bold style: the asset has no bold face, so TMP widens the glyphs of the regular atlas and
        // advances every character 0.07 em more (`TMP_FontAsset.boldSpacing`): drawn here by the same atlas with the same two changes
        // (the Roboto Bold stand-in of the first replay was 12-15 % too narrow). The material's face colour is black.
        let liberation = text
            .font
            .as_ref()
            .is_some_and(|font| font.name.eq_ignore_ascii_case("LiberationSans SDF"));
        let heavy_label = outline_material_label || (style.contains("bold") && liberation);
        let role = if heavy_label {
            FontRole::Bold
        } else {
            font_role(text)
        };
        let tmp_bold_name = (heavy_label && liberation).then(|| {
            if style.contains("bold") {
                format!("LiberationSans SDF{}", crate::text_sdf::BOLD_SUFFIX)
            } else {
                "LiberationSans SDF".to_owned()
            }
        });
        // The Brain panel's species name (`SpeciesHolder/SpeciesText`): `Roboto-Regular SDF`, bold style (TMP widens the regular atlas), black.
        // (The Stats panel's "Tag:" and its tag are the same: `Roboto-Regular SDF`, Bold, black.)
        let species_text = node.path.ends_with("/SpeciesHolder/SpeciesText")
            || node.path.contains("/StatsPanel/MainSection/TagHolder/");
        let tmp_bold_name = if species_text {
            Some(format!(
                "Roboto-Regular SDF{}",
                crate::text_sdf::BOLD_SUFFIX
            ))
        } else {
            tmp_bold_name
        };
        // A character spacing (only the inspector's gene lines have one: -5 hundredths of an em, on the value in the Bold style, which TMP draws with the
        // regular atlas widened and 0.07 em more per advance): it goes into the font name, so that the placement and the drawing advance alike.
        let spaced = text.character_spacing != 0.0 && !heavy_label && !species_text;
        let tmp_bold_name = if spaced {
            let base = text.font.as_ref().map_or("", |font| font.name.as_str());
            let bold = if style.contains("bold") && !liberation {
                crate::text_sdf::BOLD_SUFFIX
            } else {
                ""
            };
            Some(format!(
                "{base}{bold}{}{}",
                crate::text_sdf::SPACING_MARK,
                (text.character_spacing * 10.0).round() as i32
            ))
        } else {
            tmp_bold_name
        };
        // Any other TMP text in the Bold style (`FontStyles.Bold`) on an asset that has no bold typeface of its own - the game's assets have none -
        // is drawn by the same synthetic bold: the regular atlas widened and 0.07 em more per advance. The version label of the title screen
        // (Boston Black, 28, Bold) was 14 % narrower than the game's without it.
        let tmp_bold_name = if tmp_bold_name.is_none() && style.contains("bold") {
            text.font
                .as_ref()
                .map(|font| format!("{}{}", font.name, crate::text_sdf::BOLD_SUFFIX))
        } else {
            tmp_bold_name
        };
        let shrunk = super::live_boxes::of(context, node).map_or(1.0, |live| live.font);
        let px = (text.font_size.max(1.0) * context.scale * context.local_scale * shrunk).max(6.0);
        // The game draws the time block dark on the light time panel even
        // though the captured TMP colour is white (its outline material).
        let color = if node.name == "colorvalue"
            && let (Some(menu), Some(index)) = (context.menu, context.setting_row)
            && let crate::user_settings::Value::Color(swatch) = menu.user_settings().get(index)
        {
            crate::user_settings::color_text_contrast(swatch)
        } else if node.path.ends_with("/timeText") || outline_material_label {
            // The "LiberationSans SDF - Outline" material renders these white TMP
            // labels dark on the light inspector panels (native reference: pure black).
            [0, 0, 0, 255]
        } else {
            text.color.map_or([236, 236, 240, 255], color_to_rgba)
        };
        // The `LiberationSans SDF` material's face colour is black and the shader multiplies it by the vertex colour: the text is black
        // whatever colour the label carries (only its alpha counts).
        let color = if liberation || species_text {
            [0, 0, 0, color[3]]
        } else {
            color
        };
        if color[3] == 0 {
            continue;
        }
        // TMP margins apply to every text. The capture only keeps the horizontal alignment
        // (`Left`/`Center`/`Right`), so the vertical one is inferred: the generated panels'
        // labels are middle-aligned, and so is a label in a box that is at most about three
        // lines tall; a taller box is a paragraph that starts at the top.
        let generated = crate::dyn_panel::is_generated(&context.session);
        let margin = text.margin.map_or([0.0; 4], |m| [m.x, m.y, m.z, m.w]);
        let left = (composed.pos.x + margin[0]) * context.scale;
        let top = (composed.pos.y + margin[1]) * context.scale;
        let width = ((composed.size.x - margin[0] - margin[2]) * context.scale).max(0.0);
        let height = ((composed.size.y - margin[1] - margin[3]) * context.scale).max(0.0);
        let alignment = text.alignment.to_ascii_lowercase();
        let line_height = context.metrics.map_or(px * 1.25, |metrics| {
            metrics.line_height_named(
                tmp_bold_name
                    .as_deref()
                    .or_else(|| text.font.as_ref().map(|font| font.name.as_str())),
                role,
                px,
            )
        }) + text.line_spacing * px / 100.0;
        // Menu panels wrap long descriptions inside their text box (`TMP wordWrap`).
        let wrapped;
        // The paragraphs of the Additional Tools and Credits tabs (`desc`, and the `title` of a section that is a sentence) and the text beside the title
        // scene's Patreon button wrap at their box, as it is (the others lose 20 more); the section titles' boxes are as wide as their text.
        let in_tab = (node.path.contains("/Tools Tab/Viewport/Content/")
            || node.path.contains("/CreditsTab/Viewport/Content/"))
            && (node.name == "desc" || node.name == "title");
        // (The title menu itself is replayed without a menu state: the Patreon note wraps there too.)
        let patreon_note = node.path.ends_with("/Patreon Holder/Button/Text (TMP)");
        let saver_desc = node
            .path
            .ends_with("/DescriptionItem/Description/Text Area/Text");
        let tab_paragraph = in_tab || patreon_note;
        let content_ref: &str = if (saver_desc
            || (text.word_wrap
                && (patreon_note
                    || (context.menu.is_some()
                        && (node.path.ends_with("/Details/Description")
                            || node.path.ends_with("/BibitePreview/Desc")
                            || node.path.contains("/ParametersPanel/Content/Options/")
                            || in_tab)))))
            && width > 0.0
        {
            let measure = |line: &str| -> f32 {
                context
                    .metrics
                    .map_or(line.chars().count() as f32 * px * 0.52, |metrics| {
                        metrics.measure_named(
                            tmp_bold_name
                                .as_deref()
                                .or_else(|| text.font.as_ref().map(|font| font.name.as_str())),
                            role,
                            line,
                            px,
                        )
                    })
            };
            let slack = if tab_paragraph || saver_desc {
                0.0
            } else {
                20.0
            };
            let limit = (width - slack * context.scale).max(1.0);
            let mut made = wrap_words(&content, limit, &measure);
            if tab_paragraph && line_height > 0.0 {
                // The capture's box is as high as the lines the game made of the text: where our measure of it is a hair wider than the game's, the
                // line it adds is the measure's (the sentence of the Credits' Patreon section ends with a "<3" that fits by a pixel).
                let game_lines = (composed.size.y * context.scale / line_height)
                    .round()
                    .max(1.0) as usize;
                for step in 1..=3 {
                    if made.split('\n').count() <= game_lines {
                        break;
                    }
                    made = wrap_words(&content, limit * (1.0 + 0.005 * step as f32), &measure);
                }
            }
            wrapped = made;
            &wrapped
        } else {
            &content
        };
        let lines: Vec<&str> = content_ref.split('\n').collect();
        // The `Details` of the New Game screen is laid out again for the description it shows: the lines it has beyond (or short of)
        // the captured text's move what is under it (`StarsDescriptions`, `prevHighscoreSection`).
        if context.menu.is_some()
            && node.path.ends_with("/Details/Description")
            && node.native_rect.is_some()
            && line_height > 0.0
        {
            let captured = (composed.size.y * context.scale / line_height)
                .round()
                .max(1.0);
            context.details_shift = (lines.len() as f32 - captured) * line_height / context.scale;
        }
        let total_height = line_height * lines.len() as f32;
        // TMP centres a line on its glyphs' ascent-to-descent extent, which is the line height less the font's line gap: the labels drawn
        // with the Liberation atlas sit that much lower than a box centred on the line height would put them.
        let centring_gap = tmp_bold_name
            .as_deref()
            .and_then(|name| {
                context
                    .metrics
                    .map(|metrics| metrics.line_gap_named(Some(name), role, px))
            })
            .unwrap_or(0.0);
        let mut y = top;
        // Generated panels centre their labels, but a paragraph box (a description field) stays
        // top-aligned.
        // (The New Game screen's modifier names are middle aligned in boxes up to 123 high, as the game draws them beside their dropdowns.)
        let option_name =
            node.path.contains("/ParametersPanel/Content/Options/") && node.name == "Name";
        let alignment = if (height <= if generated { 6.0 } else { 3.0 } * line_height
            || option_name)
            && !alignment.contains("top")
            && !alignment.contains("bottom")
        {
            format!("middle {alignment}")
        } else {
            alignment
        };
        if alignment.contains("middle") {
            // A single line taller than its box is centred on it all the same (TMP overflows both ways); a paragraph starts at the top.
            let offset = (height - total_height + centring_gap) * 0.5;
            y += if lines.len() == 1 {
                offset
            } else {
                offset.max(0.0)
            };
        } else if alignment.contains("bottom") {
            y += (height - total_height).max(0.0);
        }
        // The software text path draws one line per `UiDraw::Text` (it ignores
        // embedded newlines), so split TMP's multi-line labels explicitly.
        for (index, line) in lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let measure_run = |run: &str, run_px: f32| -> f32 {
                context
                    .metrics
                    .map_or(run.chars().count() as f32 * run_px * 0.52, |metrics| {
                        metrics.measure_named(
                            tmp_bold_name
                                .as_deref()
                                .or_else(|| text.font.as_ref().map(|font| font.name.as_str())),
                            role,
                            run,
                            run_px,
                        )
                    })
            };
            let estimated = if small_caps {
                // The runs drawn below: capitals at the size, lowercase letters as capitals at 0.8 of it, a space 0.32 of the size.
                small_caps_runs(line, px)
                    .iter()
                    .map(|(run, run_px)| {
                        if run == " " {
                            px * 0.32
                        } else {
                            measure_run(run, *run_px)
                        }
                    })
                    .sum::<f32>()
            } else {
                measure_run(line, px)
            } + if spaced {
                0.0
            } else {
                text.character_spacing * line.chars().count() as f32 * px / 100.0
            };
            let mut x = left;
            // TMP leaves a line's trailing spaces out of its width when it centres or right-aligns it (a button's "Sort " is centred as "Sort").
            let aligned = if small_caps || !line.ends_with(' ') {
                estimated
            } else {
                estimated - (measure_run(line, px) - measure_run(line.trim_end_matches(' '), px))
            };
            if alignment.contains("center") {
                x += (width - aligned) * 0.5;
            } else if alignment.contains("right") {
                x += width - aligned;
            }
            let line_pos = Vec2::new(x, y + line_height * index as f32);
            // A scrolling panel's mask cuts the text: only the lines inside its view are there.
            if let Some([view_top, view_bottom]) = context.scroll_clip
                && (line_pos.y < view_top * context.scale - 0.5
                    || line_pos.y + line_height > view_bottom * context.scale + 0.5)
            {
                continue;
            }
            let font_name = if heavy_label || species_text || spaced || tmp_bold_name.is_some() {
                Some(
                    tmp_bold_name
                        .clone()
                        .unwrap_or_else(|| "Roboto-Bold SDF NoOutline".to_owned()),
                )
            } else {
                text.font.as_ref().map(|font| font.name.clone())
            };
            if small_caps {
                let mut run_x = line_pos.x;
                for (run, run_px) in small_caps_runs(line, px) {
                    if run == " " {
                        run_x += px * 0.32;
                        continue;
                    }
                    let run_width = measure_run(&run, run_px);
                    context.frame.draws.push(UiDraw::Text {
                        text: run,
                        // Keep the Common baseline: smaller caps sit lower.
                        pos: Vec2::new(run_x, line_pos.y + (px - run_px) * 0.95),
                        px: run_px,
                        color,
                        role,
                        font: font_name.clone(),
                    });
                    run_x += run_width;
                    context.emitted += 1;
                }
            } else {
                context.frame.draws.push(UiDraw::Text {
                    text: (*line).to_owned(),
                    pos: line_pos,
                    px,
                    color,
                    role,
                    font: font_name,
                });
                context.emitted += 1;
            }
        }
    }
}

/// Removes TMP rich-text tags (`<b>`, `<color=…>`, …); the viewer draws plain
/// glyphs, so literal tag text would leak into the HUD. What is not a tag stays as it is, as in TMP ("I truly can't thank you enough <3").
pub(super) fn strip_rich_text(text: &str) -> String {
    let mut stripped = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        stripped.push_str(&rest[..start]);
        let tag = &rest[start + 1..];
        // A tag starts with a letter, `/` or `#` and ends at the next `>`.
        let is_tag = tag
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '/' || first == '#');
        match tag.find('>').filter(|_| is_tag) {
            Some(end) => rest = &tag[end + 1..],
            None => {
                stripped.push('<');
                rest = tag;
            }
        }
    }
    stripped.push_str(rest);
    stripped
}

/// Live values for the captured native inspector sessions. The node paths and
/// the value formats (`15.61 u`, `124.79 u2`, `3.15 g`, `0.0HP`, `%.3f` genes)
/// come from the game capture; the numbers come from the selected bibite.
pub(super) fn live_inspector_text(
    app: &App,
    path: &str,
    text: &TextComponent,
    last_gene: &mut Option<usize>,
) -> Option<String> {
    let panel = app.selection.as_ref()?;
    // Status bars above the world (`StatusBarsReference`): a bibite's health and energy, an egg's progress and free energy.
    if path.ends_with("/statusbars/HealthBar/Text (TMP)") {
        return Some(crate::stats_values::status_bar_texts(panel).0);
    }
    if path.ends_with("/statusbars/EnergyBar/Text (TMP)") {
        return Some(crate::stats_values::status_bar_texts(panel).1);
    }
    let rest = path.split("/BibitePanels/").nth(1)?;
    // The numbers of the Stats panel's rows, in the format of their `FloatValueTextHandle`s.
    if let Some(value) = crate::stats_values::text(panel, rest) {
        return Some(value);
    }
    let value = match rest {
        // `BibiteStatsPanel.FillPanel`: "None" without a species.
        "StatsPanel/MainSection/SpeciesHolder/SpeciesText" if panel.species_id.is_none() => {
            "None".to_owned()
        }
        "StatsPanel/MainSection/SpeciesHolder/SpeciesText"
        | "GenesPanel/SpeciesHolder/SpeciesText"
        | "BrainPanel/Top Section/First Row/SpeciesHolder/SpeciesText" => {
            panel.species_name.clone()
        }
        // While typing, the field shows the draft with a caret.
        "StatsPanel/MainSection/TagHolder/Label Holder/TagLabel" if app.tag_edit.is_some() => {
            crate::text_field::with_caret(app.tag_edit.as_deref().unwrap_or_default())
        }
        "StatsPanel/MainSection/TagHolder/Label Holder/TagLabel" => panel
            .species_tag
            .clone()
            .unwrap_or_else(|| "None".to_owned()),
        // Biology panel.
        r if r.ends_with("/HealthSliderHolder/ValueSlider/ValueHolder/HealthValue") => {
            format!("{:.1}", panel.health)
        }
        r if r.ends_with("/HealthSliderHolder/ValueSlider/ValueHolder/MaxHealthValue") => {
            format!("{:.1}HP", panel.max_health)
        }
        r if r.ends_with("/EnergySliderHolder/ValueSlider/ValueHolder/EnergyValue") => {
            format!("{:.1}", panel.energy)
        }
        r if r.ends_with("/EnergySliderHolder/ValueSlider/ValueHolder/MaxEnergyValue") => {
            format!("{:.1}E", panel.max_energy)
        }
        // Species distance (`FloatValueFormat` percentage with a forced sign).
        "GenesPanel/SpeciesHolder/Distance Group/FloatInfoText" => {
            format!("{:+.0}%", panel.gene_distance? * 100.0)
        }
        "BrainPanel/Top Section/First Row/SpeciesHolder/Distance Group/FloatInfoText" => {
            format!("{:+.0}%", panel.brain_distance? * 100.0)
        }
        // Brain panel header.
        // `FillBrainPanel`: the nodes the diagram draws (`usedIndexes.Count`) and every connection.
        "BrainPanel/Top Section/Info Row/Nodes/FloatInfoText" => app
            .inspector_brain_counts()
            .map_or(panel.brain_nodes as usize, |(nodes, _)| nodes)
            .to_string(),
        "BrainPanel/Top Section/Info Row/Connections/FloatInfoText" => app
            .inspector_brain_counts()
            .map_or(panel.brain_synapses as usize, |(_, synapses)| synapses)
            .to_string(),
        // Genes panel: `geneName` identifies the row, `value` is `%.3f`, and the
        // species-difference column is cleared (the viewer has no species diff).
        r if r.starts_with("GenesPanel/Body/GenesHolder/GeneLine(Clone)/") => {
            let field = r.rsplit('/').next().unwrap_or("");
            match field {
                "geneName" => {
                    let name = text.text.trim().trim_end_matches(':').trim();
                    *last_gene = bibites_core::genome::GENE_DISPLAY_NAMES
                        .iter()
                        .position(|candidate| *candidate == name);
                    return None;
                }
                "value" => format!("{:.3}", panel.genes[(*last_gene)?]),
                // `GeneLineInfo.SetGene`: empty when equal to the species gene,
                // otherwise the signed flat difference as "(+0.017)".
                "difference" => match (*last_gene, panel.species_genes) {
                    (Some(index), Some(species)) => {
                        let delta = panel.genes[index] - species[index];
                        let scale = panel.genes[index].abs().max(species[index].abs()).max(1.0);
                        if delta.abs() <= 1e-6 * scale {
                            String::new()
                        } else {
                            format!("({delta:+.3})")
                        }
                    }
                    _ => String::new(),
                },
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(value)
}

/// Replaces volatile captured text for nodes whose live value the viewer knows.
pub(super) fn live_text(
    app: &App,
    node: &Node,
    text: &TextComponent,
    last_gene: &mut Option<usize>,
) -> String {
    let path = node.path.as_str();
    if let Some(live) = live_inspector_text(app, path, text, last_gene) {
        return live;
    }
    if crate::biology_view::flow_part(path).is_some()
        && let Some(panel) = app.selection.as_ref()
        && panel.internals.is_some()
    {
        return crate::biology_view::flow_text(panel.energy_flow);
    }
    if path.ends_with("/timeText") {
        // `GUIManager.UpdateTime`: the numbers are the `TimeKeeper`'s measurements (the ticks and frames that really ran
        // in the last half second), which stay as they were while the game is paused.
        return crate::time_keeper::time_panel_text(app.simulated_time(), &app.time_keeper);
    }
    if path.contains("sliderHolder/BasicSlider/FloatInfoText") {
        // While the number is being typed, the text shows what the field means (`SettingSlider.UpdateValueDuringEdit`).
        if let Some(edit) = app
            .value_edit
            .as_ref()
            .filter(|edit| edit.field == crate::dyn_panel::FieldRef::TimeSpeed)
            && let Some((rules, _)) = app.typed_rules(edit.field)
            && let Some(value) = rules.preview(&edit.text)
        {
            return format!("X {value:.2}");
        }
        // The captured label is already the game's paused value ("X 0.00").
        return if app.paused {
            text.text.clone()
        } else {
            format!("X {:.2}", app.speed)
        };
    }
    text.text.clone()
}

pub(super) fn font_role(text: &TextComponent) -> FontRole {
    if let Some(font) = &text.font {
        let hint = format!(
            "{} {} {}",
            font.role.as_deref().unwrap_or(""),
            font.name,
            text.font_style
        )
        .to_ascii_lowercase();
        if hint.contains("mono") || hint.contains("inconsolata") {
            return FontRole::Mono;
        }
        if hint.contains("bold") {
            return FontRole::Bold;
        }
    }
    FontRole::Body
}

pub(super) fn rect_visible(rect: ComposedRect, reference: Vec2) -> bool {
    let margin = 64.0;
    rect.pos.x + rect.size.x >= -margin
        && rect.pos.y + rect.size.y >= -margin
        && rect.pos.x <= reference.x + margin
        && rect.pos.y <= reference.y + margin
}

/// A captured control with a `TooltipTrigger` gets a hover rectangle: the pointer resting on it
/// shows its tooltip (`crate::tooltip`).
pub(super) fn emit_tip(context: &mut FrameContext<'_>, node: &Node, composed: ComposedRect) {
    // The name label of a Settings-screen row shows the setting's name and help text
    // (`UpdateText(Name, HelperText)`; the scene holds no trigger for these generated rows).
    if node.name == "Name"
        && context.menu.is_some()
        && let Some(index) = context.setting_row
        && let Some(tip) = crate::tooltip::of_user_setting(crate::user_settings::DEFS[index].label)
    {
        context.frame.tips.push(crate::tooltip::TipRect {
            pos: composed.pos * context.scale,
            size: composed.size * context.scale,
            tip,
        });
        return;
    }
    // In the challenge list the two buttons beside it are `ScenariosButton` and `New Challenge Button`: their tooltips are the ones shown.
    let swapped;
    let challenge_list = context.menu.is_some_and(|menu| {
        menu.view() == crate::menu::MenuView::NewGame && menu.showing_challenges()
    });
    let path = if challenge_list
        && (node.path.ends_with("/Button holder/Challenges Buttons")
            || node.path.ends_with("/Button holder/New Scenario Button"))
    {
        swapped = node
            .path
            .replace("/Challenges Buttons", "/ScenariosButton")
            .replace("/New Scenario Button", "/New Challenge Button");
        swapped.as_str()
    } else {
        node.path.as_str()
    };
    let Some(tip) = crate::tooltip::find(path) else {
        return;
    };
    context.frame.tips.push(crate::tooltip::TipRect {
        pos: composed.pos * context.scale,
        size: composed.size * context.scale,
        tip,
    });
}

pub(super) fn emit_hit(context: &mut FrameContext<'_>, node: &Node, composed: ComposedRect) {
    if let Some(menu) = context.menu {
        // Native menu panels: only the commands the menu knows are interactive.
        let row_action = context.setting_row.and_then(|index| {
            let name = node.name.as_str();
            let x0 = (composed.pos.x * context.scale).round().max(0.0) as u16;
            let x1 = ((composed.pos.x + composed.size.x) * context.scale)
                .round()
                .max(0.0) as u16;
            // A dropdown row opens its list under the control.
            if name == "Dropdown" {
                return Some(UiAction::DropdownOpen(crate::ui::DropdownTarget::Setting(
                    index as u16,
                )));
            }
            // A check box answers on its box (`Toggle/Background`, 40 x 40), not on the `Toggle` container round it: that one is 350 wide and has no graphic
            // of its own, so a click beside the box is no click in the game. Its rectangle covered the gear of "Show Grid" and "Show Experimental
            // Background" (the box and the gear both toggled it).
            let command = match name {
                // The gear of a sub-panel's master row, and the buttons of the open panel's header.
                "Background" if node.path.ends_with("/GroupEdit/Background") => {
                    crate::ui::MenuCommand::SettingSub(index as u16)
                }
                "CloseButton" if node.path.contains("/SubPanel/SubSettingsHeader/") => {
                    crate::ui::MenuCommand::SettingSub(index as u16)
                }
                "ResetButton" if node.path.contains("/SubPanel/SubSettingsHeader/") => {
                    crate::ui::MenuCommand::SettingSubReset(index as u16)
                }
                "Background" if node.path.ends_with("/Toggle/Background") => {
                    crate::ui::MenuCommand::SettingToggle(index as u16)
                }
                "ResetButton" => crate::ui::MenuCommand::SettingReset(index as u16),
                "Slider" => crate::ui::MenuCommand::SettingSlide(index as u16, x0, x1),
                "ColorDisplay" => crate::ui::MenuCommand::SettingColorOpen(index as u16),
                _ => return None,
            };
            Some(UiAction::Menu(command))
        });
        let Some(action) = row_action.or_else(|| menu_hit_action(menu, node)) else {
            return;
        };
        let id = context.next_hit;
        context.next_hit += 1;
        let pos = composed.pos * context.scale;
        let size = Vec2::new(
            (composed.size.x * context.scale).max(1.0),
            (composed.size.y * context.scale).max(1.0),
        );
        context.frame.hit(id, pos, size, action);
        return;
    }
    let synthetic_dropdown = node.name == "Dropdown"
        && known_dropdown_options(&node.path, &active_control_label(node)).is_some();
    if !node.controls.iter().any(is_interactable_control) && !synthetic_dropdown {
        return;
    }
    // Known controls keep their existing action; every other active
    // interactable control emits a stable id so the framework can bind it
    // without another dump/name allow-list. `App` currently logs
    // `ActivateControl` as a no-op until the panel/action registry is filled.
    let action = control_action(&context.session, node).unwrap_or(UiAction::ActivateControl(
        control_id(&context.session, &node.path),
    ));
    let id = context.next_hit;
    context.next_hit += 1;
    let pos = Vec2::new(
        composed.pos.x * context.scale,
        composed.pos.y * context.scale,
    );
    let size = Vec2::new(
        (composed.size.x * context.scale).max(1.0),
        (composed.size.y * context.scale).max(1.0),
    );
    context.frame.hit(id, pos, size, action);
}

pub(super) fn functional_action(session: &str, node: &Node, label: &str) -> Option<UiAction> {
    let _ = session;
    let path = node.path.to_ascii_lowercase();
    let label_lower = label.to_ascii_lowercase();
    let name = node.name.as_str();

    // Welcome/title menu rows, also active inside functional subviews.
    if path.contains("/buttonspanel/") {
        return match name {
            "Continue" => Some(UiAction::Invoke(ControlCommand::QuickLoad)),
            "NewSim" => Some(UiAction::Invoke(ControlCommand::OpenScenarioPicker)),
            "LoadSim" => Some(UiAction::Invoke(ControlCommand::OpenLoadPanel)),
            "Editor" => Some(UiAction::OpenPanel(PanelKind::Library)),
            "Settings" => Some(UiAction::OpenPanel(PanelKind::Settings)),
            "Achievements" => Some(UiAction::OpenPanel(PanelKind::Achievements)),
            "More" => Some(UiAction::OpenPanel(PanelKind::Tools)),
            "Credits" => Some(UiAction::OpenPanel(PanelKind::Credits)),
            "Quit" => Some(UiAction::Quit),
            _ => None,
        };
    }

    // Settings pages/selectors.
    if path.contains("/settingspanel/") {
        return match name {
            "CloseButton" => Some(UiAction::ClosePanel),
            "GraphicsButton" | "Gameplay Button" | "Controls Button" | "Calibration Button" => {
                Some(UiAction::Invoke(ControlCommand::OpenSettings))
            }
            "Reset Warnings" => Some(UiAction::Invoke(ControlCommand::ResetWarnings)),
            "ResetButton" => Some(UiAction::Invoke(ControlCommand::ResetSettings)),
            _ => None,
        };
    }

    // Load-game panel.
    if path.contains("/loadgamepanel/") {
        return match name {
            "CloseButton" => Some(UiAction::ClosePanel),
            "LoadButton" => Some(UiAction::Invoke(ControlCommand::LoadSelectedSave)),
            _ => None,
        };
    }

    // New-game scenario picker / creation options.
    if path.contains("/newgamescenarios/") {
        if name == "Return" || label_lower.contains("return to menu") {
            return Some(UiAction::ClosePanel);
        }
        if label_lower.contains("launch simulation")
            || label_lower.contains("try a challenge")
            || label_lower.contains("engineer a bibite")
            || name == "New Scenario Button"
        {
            return Some(UiAction::OpenPanel(PanelKind::ScenarioPicker));
        }
        if name == "StartButton" || label_lower.contains("start simulation") {
            return Some(UiAction::Invoke(ControlCommand::OpenScenarioPicker));
        }
        return None;
    }

    // Functional welcome sub-panels.
    if name == "BackButton" && path.contains("achievementspanel") {
        return Some(UiAction::ClosePanel);
    }
    if name == "CloseButton" {
        return Some(UiAction::ClosePanel);
    }
    if label_lower.contains("bibliothèque") || label_lower.contains("library") || name == "Editor"
    {
        return Some(UiAction::OpenPanel(PanelKind::Library));
    }
    if name == "Tools Tab" || label_lower.contains("additional tools") {
        return Some(UiAction::OpenPanel(PanelKind::Tools));
    }
    if label_lower.contains("achievements") {
        return Some(UiAction::OpenPanel(PanelKind::Achievements));
    }
    if label_lower.contains("credits") || path.contains("/creditspanel/") {
        return Some(UiAction::OpenPanel(PanelKind::Credits));
    }

    // In-world toolbar/tool panels and view toggles.
    match name {
        // Gear = the user settings (Graphics / Game / Hotkeys); pen = the dynamic
        // (scenario) parameters panel.
        "SettingsButton" => return Some(UiAction::OpenPanel(PanelKind::Settings)),
        "DynamicParametersButton" => return Some(UiAction::OpenPanel(PanelKind::WorldDynamics)),
        "AncestralLineageButton" => return Some(UiAction::OpenPanel(PanelKind::Lineage)),
        "OpenGenes" => return Some(UiAction::SetTab(InspectorTab::Genes)),
        "ExitButton" => return Some(UiAction::ClosePanel),
        "PlacePellets" => {
            return Some(UiAction::Invoke(ControlCommand::SelectTool(
                ToolKind::Pellet,
            )));
        }
        // The three placer buttons make three different things (`WorldObjectsSpawner`).
        "PheroTower" => {
            return Some(UiAction::Invoke(ControlCommand::SelectTool(
                ToolKind::PheroTower,
            )));
        }
        "RadTower" => {
            return Some(UiAction::Invoke(ControlCommand::SelectTool(
                ToolKind::Tower,
            )));
        }
        "ColorSelector" => {
            return Some(UiAction::Invoke(ControlCommand::SelectTool(
                ToolKind::Killer,
            )));
        }
        // `BibitePlacer.ButtonFromTemplatePressed`.
        "LoadBibite" => return Some(UiAction::Invoke(ControlCommand::LoadBibite)),
        "KillHalf" => return Some(UiAction::Invoke(ControlCommand::RequestKillHalf)),
        "RemovePellets" => {
            return Some(UiAction::Invoke(ControlCommand::RequestRemoveHalfPellets));
        }
        "GridToggle" => return Some(UiAction::ToggleOverlay(OverlayKind::Grid)),
        "RulerToggle" => return Some(UiAction::ToggleOverlay(OverlayKind::Ruler)),
        "bars toggle" => return Some(UiAction::ToggleOverlay(OverlayKind::StatusBars)),
        "FOW toggle" => return Some(UiAction::ToggleOverlay(OverlayKind::FieldOfView)),
        "Targets toggle" => return Some(UiAction::ToggleOverlay(OverlayKind::Targets)),
        _ => {}
    }
    if path.contains("/visibilitypanel/pheromones/toggle") {
        return Some(UiAction::ToggleOverlay(OverlayKind::Pheromones));
    }
    if path.contains("/visibilitypanel/fertility/toggle") {
        return Some(UiAction::ToggleOverlay(OverlayKind::Zones));
    }
    if path.contains("/placerbutton/placers/placepellets") {
        return Some(UiAction::Invoke(ControlCommand::SelectTool(
            ToolKind::Pellet,
        )));
    }
    if path.contains("/placerbutton/placers/pherotower") {
        return Some(UiAction::Invoke(ControlCommand::SelectTool(
            ToolKind::PheroTower,
        )));
    }
    None
}

pub(super) fn control_action(session: &str, node: &Node) -> Option<UiAction> {
    hit_action(node).or_else(|| {
        let label = active_control_label(node);
        functional_action(session, node, &label)
    })
}

pub(super) fn is_interactable_control(control: &ControlComponent) -> bool {
    matches!(
        control.r#type.as_str(),
        "UnityEngine.UI.Button"
            | "UnityEngine.UI.Selectable"
            | "UnityEngine.UI.Toggle"
            | "UnityEngine.UI.Slider"
            | "UnityEngine.UI.Scrollbar"
            | "UnityEngine.UI.ScrollRect"
    )
}

pub(super) fn control_kind(node: &Node) -> Option<ControlKind> {
    let types: Vec<&str> = node
        .controls
        .iter()
        .filter(|control| is_interactable_control(control))
        .map(|control| control.r#type.as_str())
        .collect();
    if types
        .iter()
        .any(|kind| *kind == "UnityEngine.UI.Button" || *kind == "UnityEngine.UI.Selectable")
    {
        Some(ControlKind::Button)
    } else if types.contains(&"UnityEngine.UI.Toggle") {
        Some(ControlKind::Toggle)
    } else if types.contains(&"UnityEngine.UI.Slider") {
        Some(ControlKind::Slider)
    } else if types.contains(&"UnityEngine.UI.Scrollbar") {
        Some(ControlKind::Scrollbar)
    } else if types.contains(&"UnityEngine.UI.ScrollRect") {
        Some(ControlKind::ScrollRect)
    } else {
        None
    }
}

pub(super) fn control_id(session: &str, path: &str) -> ControlId {
    // FNV-1a 64 over session/path; stable across UI sessions and rebuilds.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in session.bytes().chain(*b"/").chain(path.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Stable id for a Workshop list row (`SelectWorkshopRow`): pass the captured
/// Scroll View path (`.../SubscribedList/body/Scroll View` or Shared list).
#[must_use]
#[allow(dead_code)] // view-dev SelectWorkshopRow wiring
pub fn workshop_row_id(session: &str, scroll_view_path: &str, row: usize) -> ControlId {
    dynamic_row_id(session, scroll_view_path, row)
}

/// Stable id for a dynamic row/widget that is not present in the capture
/// (e.g. save-browser rows): FNV-1a 64 of `session + '/' + path + '#row:' + n`.
#[must_use]
#[allow(dead_code)] // dynamic save-browser rows are bound by view-dev
pub fn dynamic_row_id(session: &str, path: &str, row: usize) -> ControlId {
    control_id(session, &format!("{path}#row:{row}"))
}

pub(super) fn menu_binding(session: &str, path: &str) -> Option<&'static str> {
    if session != "main_menu_title" {
        return None;
    }
    for (suffix, binding) in [
        ("/Continue", "menu:Continue"),
        ("/NewSim", "menu:New"),
        ("/LoadSim", "menu:Load"),
        ("/Editor", "menu:BibiteLibrary"),
        ("/Settings", "menu:Settings"),
        ("/Achievements", "menu:Achievements"),
        ("/More", "menu:AdditionalTools"),
        ("/Credits", "menu:Credits"),
        ("/Quit", "menu:Quit"),
    ] {
        if path.ends_with(suffix) {
            return Some(binding);
        }
    }
    None
}

pub(super) fn active_control_label(node: &Node) -> String {
    fn collect(node: &Node, out: &mut Vec<String>) {
        if !node.active_in_hierarchy {
            return;
        }
        for text in &node.texts {
            let value = text.text.trim();
            if !value.is_empty() && !out.iter().any(|existing| existing == value) {
                out.push(value.to_owned());
            }
        }
        for child in &node.children {
            collect(child, out);
        }
    }
    let mut texts = Vec::new();
    collect(node, &mut texts);
    if texts.is_empty() {
        node.name.clone()
    } else {
        texts.join(" / ")
    }
}

pub(super) fn known_dropdown_options(path: &str, label: &str) -> Option<Vec<String>> {
    let path_lower = path.to_ascii_lowercase();
    let options: Vec<&str> = if path_lower.contains("newgamescenarios") {
        // Exact New Game option lists captured by parity (54d4b50).
        if path_lower.contains("basicdropdown (4)") {
            vec!["Fifty", "One Hundred", "Two Hundred", "Five Hundred", "No"]
        } else if path_lower.contains("basicdropdown (3)") {
            vec!["None", "Lower", "Low", "Normal", "Severe", "Extreme"]
        } else if path_lower.contains("basicdropdown (2)") {
            vec![
                "Sterile",
                "Arid",
                "Low",
                "Normal",
                "High",
                "Lush",
                "Overgrown",
            ]
        } else if path_lower.contains("basicdropdown (1)") {
            vec![
                "Barren", "Sparser", "Sparse", "Low", "Normal", "High", "Dense", "Denser", "Packed",
            ]
        } else if path_lower.contains("basicdropdown") {
            vec![
                "Smallest", "Small", "Normal", "Bigger", "Large", "Larger", "Enormous", "Gigantic",
            ]
        } else {
            return None;
        }
    } else {
        match label {
            "Genetic" => vec!["Genetic", "Maturity", "Both"],
            "Normal (1.0)" => vec![
                "Smaller (0.5)",
                "Small (0.75)",
                "Normal (1.0)",
                "Large (1.15)",
                "Larger (1.25)",
            ],
            "Plant" => vec!["Plant", "Meat"],
            "1080p" => vec!["720p", "768p", "900p", "1080p", "1440p", "4K"],
            "One Minute" => vec![
                "One Minute",
                "Five Minutes",
                "Ten Minutes",
                "Thirty Minutes",
                "One Hour",
                "Five Hours",
                "Ten Hours",
            ],
            _ => return None,
        }
    };
    Some(options.into_iter().map(str::to_owned).collect())
}

pub(super) fn control_value_meta(node: &Node, label: &str) -> Option<ControlValueMeta> {
    let mut meta = ControlValueMeta::default();
    for control in &node.controls {
        match control.r#type.as_str() {
            "UnityEngine.UI.Toggle" => meta.is_on = control.is_on,
            "UnityEngine.UI.Slider" => {
                meta.value = control.value;
                meta.min_value = control.min_value;
                meta.max_value = control.max_value;
                meta.whole_numbers = control.whole_numbers;
            }
            "UnityEngine.UI.Dropdown" => {
                let mut options = Vec::new();
                fn collect(node: &Node, out: &mut Vec<String>) {
                    if !node.active_in_hierarchy {
                        return;
                    }
                    for text in &node.texts {
                        let value = text.text.trim();
                        if !value.is_empty() && !out.iter().any(|existing| existing == value) {
                            out.push(value.to_owned());
                        }
                    }
                    for child in &node.children {
                        collect(child, out);
                    }
                }
                collect(node, &mut options);
                meta.options = options;
            }
            _ => {}
        }
    }
    #[allow(clippy::collapsible_if)]
    if meta == ControlValueMeta::default()
        && node.name == "Dropdown"
        && let Some(options) = known_dropdown_options(&node.path, label)
    {
        let selected = options.iter().position(|option| option == label);
        meta.options = options;
        meta.selected_index = selected.map(|index| index as u32);
    }
    if meta == ControlValueMeta::default() {
        None
    } else {
        Some(meta)
    }
}

pub(super) fn collect_session_controls(
    session_name: &str,
    session: &RuntimeSession,
    width: f32,
    height: f32,
    out: &mut Vec<RuntimeControl>,
) {
    let scale = UiFrame::scaler(width, height);
    let reference = canvas_reference(session);
    for root in active_canvas_roots(session) {
        if !is_canvas(root) {
            continue;
        }
        let composed = compose_root(root, reference, RectSemantics::Local);
        if composed.size.x > reference.x * 4.0 || composed.size.y > reference.y * 4.0 {
            // Keep registry and frame composition aligned: world-space/full-world
            // wrappers are skipped by build_session_frame and are not screen UI.
            continue;
        }
        collect_control_node(session_name, root, composed, scale, out);
    }
}

pub(super) fn collect_control_node(
    session_name: &str,
    node: &Node,
    composed: ComposedRect,
    scale: f32,
    out: &mut Vec<RuntimeControl>,
) {
    if !node.active_in_hierarchy {
        return;
    }
    // Native v2 nodes carry authoritative composed 1920 screen rects. Use the
    // same override in the hit/control registry as the frame composer so visual
    // rects and hit rects cannot drift.
    let composed = if let Some([x0, y0, x1, y1]) = node.native_rect {
        ComposedRect {
            pos: Vec2::new(x0, y0),
            size: Vec2::new((x1 - x0).max(0.0), (y1 - y0).max(0.0)),
            scale: Vec2::new(1.0, 1.0),
        }
    } else {
        composed
    };
    let synthetic_dropdown = node.name == "Dropdown";
    if let Some(kind) =
        control_kind(node).or_else(|| synthetic_dropdown.then_some(ControlKind::Dropdown))
        && !node.path.is_empty()
    {
        let rect = [
            composed.pos.x * scale,
            composed.pos.y * scale,
            (composed.size.x * scale).max(0.0),
            (composed.size.y * scale).max(0.0),
        ];
        let label = active_control_label(node);
        let mut value = control_value_meta(node, &label);
        if kind == ControlKind::Dropdown
            && let Some(meta) = value.as_mut()
        {
            meta.option_rects = meta
                .options
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    [
                        rect[0],
                        rect[1] + rect[3] * (index as f32 + 1.0),
                        rect[2],
                        rect[3].max(18.0),
                    ]
                })
                .collect();
        }
        out.push(RuntimeControl {
            id: control_id(session_name, &node.path),
            session: session_name.to_owned(),
            path: node.path.clone(),
            name: node.name.clone(),
            label,
            kind,
            rect,
            value,
            action: control_action(session_name, node),
            binding: menu_binding(session_name, &node.path),
        });
    }
    let parent_pivot = Vec2::new(node.rect.pivot.x, node.rect.pivot.y);
    let mut children: Vec<&Node> = node.children.iter().collect();
    children.sort_by_key(|child| child.sibling_index);
    for child in children {
        if !child.active_in_hierarchy {
            continue;
        }
        let (size, topdown) = compose_child(
            &child.rect,
            composed.size,
            parent_pivot,
            RectSemantics::Local,
        );
        let child_rect = ComposedRect {
            pos: Vec2::new(
                composed.pos.x + composed.scale.x * topdown.x,
                composed.pos.y + composed.scale.y * topdown.y,
            ),
            size: Vec2::new(size.x * composed.scale.x, size.y * composed.scale.y),
            scale: Vec2::new(
                composed.scale.x * child.rect.local_scale.x,
                composed.scale.y * child.rect.local_scale.y,
            ),
        };
        collect_control_node(session_name, child, child_rect, scale, out);
    }
}

pub(super) fn log_unmapped_control(control: &RuntimeControl) {
    static LOGGED: OnceLock<Mutex<HashSet<ControlId>>> = OnceLock::new();
    if std::env::var_os("RUSTIBITES_LOG_UNMAPPED_UI").is_none() {
        return;
    }
    let logged = LOGGED.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut logged) = logged.lock()
        && logged.insert(control.id)
    {
        eprintln!(
            "ui: unmapped control {:016x} session={} path={} label={} rect=({:.0},{:.0} {:.0}x{:.0})",
            control.id,
            control.session,
            control.path,
            control.label,
            control.rect[0],
            control.rect[1],
            control.rect[2],
            control.rect[3],
        );
    }
}

pub(super) fn hit_action(node: &Node) -> Option<UiAction> {
    if !node.controls.iter().any(is_interactable_control) {
        return None;
    }
    match node.name.as_str() {
        "PauseButton" => Some(UiAction::TogglePause),
        // The play button sets the speed slider to 0 (a log slider: 5^0 = x1) and the target
        // time scale then forces play (`TimeController.SetTarget` / `ForcePlay`).
        "PlayButton" => Some(UiAction::SetSpeedSlider(1.0)),
        "StepButton" | "Step" => Some(UiAction::Step),
        "Button" if node.path.contains("/Popuholder/DialogPopup") => Some(UiAction::DismissPopup),
        "Toggle" if node.path.contains("/VisibilityPanel/Fertility/") => {
            Some(UiAction::ToggleOverlay(OverlayKind::Zones))
        }
        "Toggle" if node.path.contains("/VisibilityPanel/Pheromones/") => {
            Some(UiAction::ToggleOverlay(OverlayKind::Pheromones))
        }
        "RulerToggle" => Some(UiAction::ToggleOverlay(OverlayKind::Ruler)),
        "PlacerButton" => Some(UiAction::ShowToolbar(0)),
        "UserActions" => Some(UiAction::ShowToolbar(1)),
        "ViewButton" => Some(UiAction::ShowToolbar(2)),
        "StatsButton" => Some(UiAction::SetTab(InspectorTab::Stats)),
        // The right-hand "Info" button opens the `InformationPanel` (QuickStatsHolder).
        "OpenQuickStats" => Some(UiAction::Invoke(ControlCommand::OpenInformation)),
        "GeneButton" => Some(UiAction::SetTab(InspectorTab::Genes)),
        "BiologyButton" => Some(UiAction::SetTab(InspectorTab::Biology)),
        "BrainButton" => Some(UiAction::SetTab(InspectorTab::Brain)),
        "CloseButton" => Some(UiAction::ClosePanel),
        // The gear opens the pause menu (`EscapePanel.OpenPanel`); the other buttons of that
        // name belong to the lineage / expanded-brain panels.
        "SettingsButton" if node.path.contains("/UI Buttons/TopRight/") => {
            Some(UiAction::Invoke(ControlCommand::OpenEscapeMenu))
        }
        // The top-right bar-chart button opens the full-screen "Stats and Analysis"
        // (graphs) panel; the "Info +" quick-stats button opens the counts panel.
        "InformationPanelButton" => Some(UiAction::Invoke(ControlCommand::OpenGraphs)),
        "KillBibiteButton" => Some(UiAction::Invoke(ControlCommand::KillSelected)),
        "ReviveCorpseButton" => Some(UiAction::Invoke(ControlCommand::ReviveSelected)),
        "parent1Button" if node.path.contains("/StatsPanel/MainSection/Parents Line/") => {
            Some(UiAction::Invoke(ControlCommand::SelectParent(true)))
        }
        "parent2Button" if node.path.contains("/StatsPanel/MainSection/Parents Line/") => {
            Some(UiAction::Invoke(ControlCommand::SelectParent(false)))
        }
        "LayBibiteEggButton" => Some(UiAction::Invoke(ControlCommand::LayEggs)),
        "BrainHelpButton" => Some(UiAction::Invoke(ControlCommand::OpenBrainHelp)),
        // The Brain panel's Expanded View button: `GUIManager.OpenBibitePanel(ExpendedBrainPanel)`.
        "ExpandedViewerButton" if node.path.contains("/BibitePanels/BrainPanel/") => {
            Some(UiAction::Invoke(ControlCommand::OpenExpandedBrain))
        }
        // `BrainPanelCommon`: Sort is `SortN()`; the toggle is `UserSettings.showBrainDifferences` (shared with the species panel's).
        "SortButton" if node.path.contains("/BibitePanels/BrainPanel/") => {
            Some(UiAction::InspectorBrainSort)
        }
        "BrainDiffToggle" if node.path.contains("/BibitePanels/BrainPanel/") => {
            Some(UiAction::BrainToggleDifferences)
        }
        "SpeciesHolder"
            if node.path.contains("/GenesPanel/") || node.path.contains("/BrainPanel/") =>
        {
            Some(UiAction::Invoke(ControlCommand::OpenLineageOfSelected))
        }
        "Edit" if node.path.contains("/StatsPanel/ButtonHolder/") => {
            Some(UiAction::Invoke(ControlCommand::EditSelected))
        }
        "Label Holder"
            if node
                .path
                .ends_with("/StatsPanel/MainSection/TagHolder/Label Holder") =>
        {
            Some(UiAction::Invoke(ControlCommand::EditSpeciesTag))
        }
        name if name.trim() == "Button" && node.path.contains("/Alive Children/") => {
            Some(UiAction::Invoke(ControlCommand::SelectRandomChild))
        }
        // `BibiteStatsPanel.SaveCurrentBibite` saves the bibite (not the world).
        "Save" if node.path.contains("/StatsPanel/ButtonHolder/") => {
            Some(UiAction::Invoke(ControlCommand::SaveSelected))
        }
        "OpenGenes" => Some(UiAction::SetTab(InspectorTab::Genes)),
        name if name.contains("GridToggle") => Some(UiAction::ToggleOverlay(OverlayKind::Grid)),
        name if name.contains("ZoneToggle") => Some(UiAction::ToggleOverlay(OverlayKind::Zones)),
        name if name.contains("PelletToggle") => {
            Some(UiAction::ToggleOverlay(OverlayKind::Pellets))
        }
        name if name.contains("PheromoneToggle") => {
            Some(UiAction::ToggleOverlay(OverlayKind::Pheromones))
        }
        name if name.contains("HudToggle") => Some(UiAction::ToggleOverlay(OverlayKind::Hud)),
        // Save/tools/lineage/library and settings-value controls stay exposed as
        // ActivateControl ids until their panel bindings land.
        _ => None,
    }
}

pub(super) fn color_to_rgba(color: Color) -> Rgba {
    [
        (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Reads the gzip dump into the plain-JSON cache (best effort) and returns the
/// JSON text. Cache key: source file (size, mtime).
/// Parses one native session file (`<name>.json.gz`, a single session object).
pub(super) fn load_session_file(path: &Path) -> Result<RuntimeSession, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let mut json = String::new();
    flate2::read::GzDecoder::new(std::io::BufReader::new(file))
        .read_to_string(&mut json)
        .map_err(|error| format!("could not decompress {}: {error}", path.display()))?;
    #[derive(Deserialize)]
    struct StreamedSession {
        #[serde(default)]
        screen: ScreenSize,
        #[serde(default, deserialize_with = "null_vec")]
        canvases: Vec<StreamedNode>,
        #[serde(default, deserialize_with = "null_vec")]
        core_panel_paths: Vec<String>,
        #[serde(default)]
        core_panel_count: usize,
        #[serde(default)]
        node_count: usize,
    }
    let parsed: StreamedSession = serde_json::from_str(&json)
        .map_err(|error| format!("invalid native session {}: {error}", path.display()))?;
    drop(json);
    let mut session = RuntimeSession {
        screen: parsed.screen,
        canvases: parsed
            .canvases
            .into_iter()
            .map(|canvas| canvas.finish(true))
            .collect(),
        core_panel_paths: parsed.core_panel_paths,
        core_panel_count: parsed.core_panel_count,
        node_count: parsed.node_count,
    };
    // The Settings pages get the Calibration button.
    if path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("main_menu_settings"))
    {
        crate::settings_pages::add_page_buttons(&mut session);
    }
    Ok(session)
}

pub(super) fn read_cached_json(path: &Path) -> Result<String, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("could not stat {}: {error}", path.display()))?;
    let cache = cache_path(path, &metadata);
    if let Some(cache) = &cache {
        if let Ok(text) = std::fs::read_to_string(cache) {
            return Ok(text);
        }
    }
    let file = std::fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let decoder = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
    let mut decoder = decoder;
    let mut json = String::new();
    decoder
        .read_to_string(&mut json)
        .map_err(|error| format!("could not decompress {}: {error}", path.display()))?;
    if let Some(cache) = cache {
        if let Some(parent) = cache.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&cache, &json);
    }
    Ok(json)
}

pub(super) fn workspace_target() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
}

pub(super) fn cache_path(source: &Path, metadata: &std::fs::Metadata) -> Option<PathBuf> {
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_secs());
    let stem = source.file_stem()?.to_string_lossy();
    Some(
        workspace_target()
            .join("ui_runtime_cache")
            .join(format!("{stem}-{}-{modified}.json", metadata.len())),
    )
}

/// Reads the measured HUD ruler value from the committed save-state capture
/// metadata (`ui_save_capture.json` -> `ruler.value`, e.g. "200u").
pub(super) fn read_ruler_value(source: &Path) -> Option<f32> {
    // tools/ui/ui_runtime_atlas.json.gz -> repo root
    let root = source.parent()?.parent()?.parent()?;
    let metadata = root.join("assets/game/reference/default_save/ui_save_capture.json");
    let text = std::fs::read_to_string(metadata).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let raw = value.get("ruler")?.get("value")?.as_str()?;
    let number: String = raw
        .chars()
        .filter(|character| character.is_ascii_digit() || *character == '.')
        .collect();
    number.parse().ok()
}

/// Composes a node's screen rect inside one session (reference space).
pub(super) fn compose_path(session: &RuntimeSession, target: &str) -> Option<ComposedRect> {
    for root in active_canvas_roots(session) {
        if !is_canvas(root) {
            continue;
        }
        let reference = canvas_reference(session);
        let composed = compose_root(root, reference, RectSemantics::Local);
        if let Some(found) = find_composed(root, composed, RectSemantics::Local, target) {
            return Some(found);
        }
    }
    None
}

pub(super) fn find_composed(
    node: &Node,
    composed: ComposedRect,
    semantics: RectSemantics,
    target: &str,
) -> Option<ComposedRect> {
    if node.path == target {
        return Some(composed);
    }
    let parent_pivot = Vec2::new(node.rect.pivot.x, node.rect.pivot.y);
    let mut children: Vec<&Node> = node.children.iter().collect();
    children.sort_by_key(|child| child.sibling_index);
    for child in children {
        if !child.active_in_hierarchy {
            continue;
        }
        let (size, topdown) = compose_child(&child.rect, composed.size, parent_pivot, semantics);
        let child_rect = ComposedRect {
            pos: Vec2::new(
                composed.pos.x + composed.scale.x * topdown.x,
                composed.pos.y + composed.scale.y * topdown.y,
            ),
            size: Vec2::new(size.x * composed.scale.x, size.y * composed.scale.y),
            scale: Vec2::new(
                composed.scale.x * child.rect.local_scale.x,
                composed.scale.y * child.rect.local_scale.y,
            ),
        };
        if let Some(found) = find_composed(child, child_rect, semantics, target) {
            return Some(found);
        }
    }
    None
}

/// Draws the HUD ruler bracket + measurement text procedurally.
///
/// The game's `RulerHandle` draws the bracket as a script/mesh (no UI Image
/// sprites), so the runtime dump only carries the container/child rects and a
/// stale placeholder text. Reconstruct from those rects plus the measured
/// value recorded in `ui_save_capture.json` and the live camera scale.
pub(super) fn emit_ruler(
    context: &mut FrameContext<'_>,
    runtime: &RuntimeUi,
    session: &RuntimeSession,
) {
    let Some(ruler) = compose_path(session, "UICanvas/MainUI/Layer0/Ruler") else {
        return;
    };
    let Some(app) = context.app else {
        return;
    };
    // `UserSettings.ShowRuler` (Visibility panel toggle).
    if !app.show_ruler {
        return;
    }
    // A pinned value (headless reference renders) wins; the live viewer follows
    // the game's stepping rule (`RulerHandle.UpdateSize`).
    let value = runtime.ruler_value.or(Some(app.ruler_target));
    let Some(value) = value.filter(|value| *value > 0.0) else {
        return;
    };
    let zoom = app.camera.zoom;
    if zoom <= 0.0 || !zoom.is_finite() {
        return;
    }
    let reference_zoom = zoom / context.scale.max(1e-6);
    let length = value * reference_zoom;
    if length < 2.0 {
        return;
    }
    let right = ruler.pos.x + ruler.size.x;
    let bottom = ruler.pos.y + ruler.size.y;
    let tick = compose_path(session, "UICanvas/MainUI/Layer0/Ruler/Ruler (1)")
        .map_or(Vec2::new(5.0, 15.0), |rect| rect.size);
    // The game bracket antialiases one extra pixel above the 15 px tick rects.
    let tick_size = Vec2::new(tick.x.max(1.0), (tick.y + 1.0).max(2.0));
    let line_height = ruler.size.y.max(2.0);
    let white = [255, 255, 255, 255];
    let scale = context.scale;
    let mut rect = |x: f32, y: f32, width: f32, height: f32, color: [u8; 4]| {
        context.frame.draws.push(UiDraw::Rect {
            pos: Vec2::new(x * scale, y * scale),
            size: Vec2::new((width * scale).max(1.0), (height * scale).max(1.0)),
            color,
        });
    };
    // Bracket: right-aligned at the Ruler container's right/bottom edge.
    rect(
        right - length,
        bottom - tick_size.y,
        tick_size.x,
        tick_size.y,
        white,
    );
    rect(
        right - tick_size.x,
        bottom - tick_size.y,
        tick_size.x,
        tick_size.y,
        white,
    );
    rect(
        right - length,
        bottom - line_height,
        length,
        line_height,
        white,
    );
    // Measurement text ("200") centred above the bracket, plus the unit label
    // inside the bracket (matching the game HUD). The game text uses an SDF
    // outline; emulate the extra ~1 px coverage with offset copies so the HUD
    // A/B alpha masks line up (plain fontdue glyphs).
    let centre = right - length * 0.5;
    let long_measurement = length > 100.0;
    let text = if long_measurement {
        // The zoomed-in inspector HUD shows the unit in the label ("200u")
        // above the bracket instead of the inside-bracket bars.
        format!("{value:.0}u")
    } else {
        format!("{value:.0}")
    };
    let text_top = if long_measurement {
        // Long measurements (zoomed-in inspector capture) put the label
        // directly above the bracket instead of leaving the fixed gap.
        bottom - tick_size.y - 18.0
    } else {
        bottom - 48.0
    };
    push_ruler_text(context, &text, centre - 1.5, text_top, 24.0, 1.0, white);
    if !long_measurement {
        // Unit label: the game's bracket shows the "u" as two vertical strokes
        // sitting on the horizontal line (not a separate TMP glyph), so draw
        // them as two 5 px bars matching the overlay mask.
        let bar_width = tick_size.x.max(2.0);
        let bar_top = bottom - tick_size.y;
        let bar_height = (bottom - line_height - bar_top).max(1.0);
        for x in [centre - 6.0, centre] {
            context.frame.draws.push(UiDraw::Rect {
                pos: Vec2::new(x * scale, bar_top * scale),
                size: Vec2::new((bar_width * scale).max(1.0), (bar_height * scale).max(1.0)),
                color: white,
            });
        }
    }
    context.emitted += 12;
}

pub(super) fn push_ruler_text(
    context: &mut FrameContext<'_>,
    text: &str,
    centre: f32,
    top: f32,
    px_ref: f32,
    _outline: f32,
    color: [u8; 4],
) {
    let scale = context.scale;
    let px = px_ref * scale;
    let estimated = text.chars().count() as f32 * px * 0.52;
    let left = centre * scale - estimated * 0.5;
    // The text rasteriser now applies the TMP-like offset outline to every
    // UiDraw::Text, so the ruler must emit only the main text run.
    context.frame.draws.push(UiDraw::Text {
        text: text.to_owned(),
        // Compensate the shared TMP baseline nudge in the rasteriser: the ruler
        // position was A/B-matched before the global text metrics change.
        pos: Vec2::new(left, top * scale - px * 0.20),
        px,
        color,
        role: FontRole::Bold,
        font: None,
    });
}

#[allow(dead_code)] // kept for tooling/tests that read captured nodes
pub(super) fn find_node_by_path<'a>(session: &'a RuntimeSession, target: &str) -> Option<&'a Node> {
    fn walk<'a>(node: &'a Node, target: &str) -> Option<&'a Node> {
        if node.path == target {
            return Some(node);
        }
        for child in &node.children {
            if let Some(found) = walk(child, target) {
                return Some(found);
            }
        }
        None
    }
    session
        .canvases
        .iter()
        .find_map(|canvas| walk(canvas, target))
}

impl RuntimeUi {
    #[cfg(test)]
    pub(super) fn reference(&self) -> Vec2 {
        Vec2::new(self.session.screen.width, self.session.screen.height)
    }
}
