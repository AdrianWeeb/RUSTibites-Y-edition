use super::*;

/// Current value of the boolean scenario setting whose game label is `label`
/// (`None` when no boolean setting matches).
pub(super) fn live_scenario_flag(app: &App, label: &str) -> Option<(usize, bool)> {
    use bibites_core::settings::{ScenarioSettings, SettingValue};
    let wanted = label.trim().to_ascii_lowercase();
    let (index, meta) = ScenarioSettings::SETTINGS
        .iter()
        .enumerate()
        .find(|(_, meta)| meta.label.to_ascii_lowercase() == wanted)?;
    match app.world.settings.scenario.get_by_key(meta.key)? {
        SettingValue::Bool(flag) => Some((index, flag)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Native title-menu panels (New Game / Load Game)
// ---------------------------------------------------------------------------

/// Visible-row height of the scenario / save lists (reference px).
pub(super) const MENU_LIST_ROW: f32 = 70.0;

/// How the live menu treats one captured node.
pub(super) enum MenuRule {
    /// Draw normally.
    Show,
    /// Skip the node and its subtree.
    Hide,
    /// The node is replaced by the live list; its subtree is skipped.
    ReplaceList,
    /// The preview image placeholder: draw the scenario image.
    Preview,
    /// The challenge list's champion section takes the place of the scenario modifiers' panel (`showWithScenarios` / `showWithChallenges`).
    ChampionSection,
    /// The page's captured scrollbar (a still picture of the capture's state) is replaced by the live one (`emit_list_bar`).
    ListBar,
}

pub(super) fn menu_option_group(path: &str) -> Option<u8> {
    let rest = path.split("basicDropdown").nth(1)?;
    if let Some(inner) = rest.strip_prefix(" (") {
        let digits: String = inner.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    } else {
        Some(0)
    }
}

pub(super) fn menu_node_rule(menu: &crate::menu::MenuState, node: &Node) -> MenuRule {
    use crate::menu::MenuView;
    let path = node.path.as_str();
    match menu.view() {
        MenuView::NewGame => {
            let selected = menu.selected_scenario();
            let challenge = selected.is_some_and(|entry| entry.is_challenge);
            if path.ends_with("/ScenarioList/Scroll View/Viewport/Content") {
                return MenuRule::ReplaceList;
            }
            // The challenge list has no scenario modifiers: the champion section is in their place.
            if menu.showing_challenges() && path.ends_with("/RightGroup/ParametersPanel") {
                return MenuRule::ChampionSection;
            }
            if path.ends_with("/ScenarioInfo/preview/Image") {
                return MenuRule::Preview;
            }
            if path.ends_with("/ScenarioInfo/preview/No Preview")
                && selected.is_some_and(|entry| entry.preview_png.is_some())
            {
                return MenuRule::Hide;
            }
            if (path.ends_with("/Details/StarsDescriptions") || path.ends_with("/RightPanels/top"))
                && !challenge
            {
                return MenuRule::Hide;
            }
            if path.ends_with("/Details/prevHighscoreSection")
                && !menu
                    .challenge_best()
                    .is_some_and(|(_, stars, _)| *stars > 0)
            {
                return MenuRule::Hide;
            }
            if path.ends_with("/ParametersPanel/Warner") {
                return MenuRule::Hide;
            }
            MenuRule::Show
        }
        MenuView::Loading => {
            if path.contains("/Fill Area/Fill") {
                return MenuRule::Hide;
            }
            MenuRule::Show
        }
        MenuView::Library => {
            if path.ends_with("/TemplateTab/Scroll View/Viewport/Content/List") {
                return MenuRule::ReplaceList;
            }
            MenuRule::Show
        }
        MenuView::Settings | MenuView::Credits | MenuView::Tools => {
            if path.ends_with("/Scrollbar Vertical") {
                return MenuRule::ListBar;
            }
            MenuRule::Show
        }
        MenuView::LoadGame => {
            if path.ends_with("/LoadList/Scroll View/Viewport/Content/List") {
                return MenuRule::ReplaceList;
            }
            if path.ends_with("/Preview Holder/preview/Image") {
                return MenuRule::Preview;
            }
            if path.ends_with("/SelectedPanel/SaveInfo") && menu.save_card().is_none() {
                return MenuRule::Hide;
            }
            if path.ends_with("/Version/IncompatibleIndicator") {
                return MenuRule::Hide;
            }
            if path.ends_with("/SettingToggle/Toggle/Background/Checkmark")
                && !menu.include_autosaves()
            {
                return MenuRule::Hide;
            }
            MenuRule::Show
        }
        _ => MenuRule::Show,
    }
}

pub(super) fn menu_live_text(menu: &crate::menu::MenuState, node: &Node, original: &str) -> String {
    use crate::menu::MenuView;
    let path = node.path.as_str();
    if menu.view() == MenuView::Settings {
        return original.to_owned();
    }
    if menu.view() == MenuView::Loading {
        return if path.ends_with("/ProgressText") {
            "0.00%".to_owned()
        } else {
            original.to_owned()
        };
    }
    if menu.view() == MenuView::Library {
        let entry = menu
            .library_selected()
            .and_then(|index| menu.templates().get(index));
        // `OpenWithCallBacks(..., submitText: "Select Bibite")`; a Library opened to edit (`OpenWithoutGoals`,
        // `OpenForBibiteEditor`) says "Edit Bibite".
        if path.contains("/BibitePreview/Bottom/Button") && !original.is_empty() {
            return if menu.pick().is_some() {
                "Select Bibite"
            } else {
                "Edit Bibite"
            }
            .to_owned();
        }
        // The two tabs share one list area here; the Saved tab's list has its own title.
        if path.ends_with("/TemplateTab/Scroll View/Viewport/Content/Title") {
            return if menu.library_tab() == 1 {
                "Saved Bibites".to_owned()
            } else {
                original.to_owned()
            };
        }
        if path.ends_with("/BibitePreview/Name") {
            return entry.map_or_else(|| original.to_owned(), |entry| entry.name.clone());
        }
        if path.ends_with("/BibitePreview/Desc") {
            return entry.map_or_else(|| original.to_owned(), |entry| entry.description.clone());
        }
        // `BibiteTemplateGenePreviewer.UpdateTemplate`: hidden nodes / synapses.
        if path.ends_with("/Brain line/nodes/FloatInfoText") {
            return entry.map_or_else(
                || original.to_owned(),
                |entry| entry.n_hidden_nodes.to_string(),
            );
        }
        if path.ends_with("/Brain line/synapses/FloatInfoText (1)") {
            return entry.map_or_else(|| original.to_owned(), |entry| entry.n_synapses.to_string());
        }
        return original.to_owned();
    }
    if menu.view() == MenuView::LoadGame {
        let Some(card) = menu.save_card() else {
            return original.to_owned();
        };
        // Only the selected row: this runs for every text of the screen, and a list can hold 1,500 saves.
        let selected_row = menu.selected_save_row();
        if path.ends_with("/Save Name") {
            return selected_row.map_or_else(String::new, |(name, _)| name);
        }
        if path.ends_with("/LastEdit/datetime") {
            return selected_row.map_or_else(String::new, |(_, date)| date);
        }
        if path.ends_with("/Version/version") {
            return card.version.clone().unwrap_or_default();
        }
        if path.ends_with("/Time/time") {
            let total = card.sim_time.max(0.0) as u64;
            return format!(
                "{:02}:{:02}:{:02}",
                total / 3_600,
                (total % 3_600) / 60,
                total % 60
            );
        }
        if path.ends_with("/Size/FloatInfoText") {
            return bibites_core::format::FloatValueFormat {
                units: "u",
                precision: 3,
                ..bibites_core::format::FloatValueFormat::default()
            }
            .format(card.sim_size);
        }
        if path.ends_with("/Bibites/bibites") {
            return card
                .n_bibites
                .map_or_else(|| "?".to_owned(), |count| count.to_string());
        }
        if path.ends_with("/Pellets/pellets") {
            return card.n_pellets.to_string();
        }
        return original.to_owned();
    }
    if menu.view() != MenuView::NewGame {
        return original.to_owned();
    }
    let selected = menu.selected_scenario();
    if path.ends_with("/Top/Screen Title") {
        return if menu.showing_challenges() {
            "Challenges"
        } else {
            "Scenarios"
        }
        .to_owned();
    }
    if path.ends_with("/Details/Name Line/Name") {
        return selected.map_or_else(String::new, |entry| entry.name.clone());
    }
    if path.ends_with("/Details/Description") {
        return selected.map_or_else(String::new, |entry| entry.description.clone());
    }
    for (index, marker) in ["1starLine", "2starLine", "3starLine"].iter().enumerate() {
        if path.contains(marker) && path.ends_with("/Text (TMP)") {
            return selected.map_or_else(String::new, |entry| entry.stars[index].clone());
        }
    }
    if path.ends_with("/prevHighScore") {
        return menu
            .challenge_best()
            .map_or_else(String::new, |(score, _, _)| format!("{score:.0}"));
    }
    if path.ends_with("/OldChampionName") {
        return menu
            .challenge_best()
            .map_or_else(String::new, |(_, _, champion)| champion.clone());
    }
    if path.ends_with("/Dropdown/Label")
        && let Some(group) = menu_option_group(path)
    {
        return menu
            .modifier_labels()
            .get(usize::from(group))
            .map_or_else(String::new, |label| (*label).to_owned());
    }
    original.to_owned()
}

pub(super) fn menu_hit_action(menu: &crate::menu::MenuState, node: &Node) -> Option<UiAction> {
    use crate::menu::MenuView;
    use crate::ui::MenuCommand;
    let path = node.path.as_str();
    let name = node.name.as_str();
    match menu.view() {
        MenuView::NewGame => {
            if !path.contains("/NewGameScenarios/") {
                return None;
            }
            let command = if path.ends_with("/Top/Return") {
                MenuCommand::Back
            } else if name == "Challenges Buttons" {
                MenuCommand::ToggleChallenges
            } else if name == "New Scenario Button" {
                MenuCommand::NewScenario
            } else if name == "Open Folder Button" {
                MenuCommand::OpenFolder
            } else if name == "EditChallengeButton" || name == "Edit Button" {
                MenuCommand::EditScenario
            } else if name.trim() == "Performance" {
                MenuCommand::TpsSettings
            } else if name == "StartButton" {
                MenuCommand::StartSimulation
            } else if name == "Dropdown" {
                // The modifier's list hangs under the control (`TMP_Dropdown.Show`).
                return Some(UiAction::DropdownOpen(crate::ui::DropdownTarget::Modifier(
                    menu_option_group(path)?,
                )));
            } else {
                return None;
            };
            Some(UiAction::Menu(command))
        }
        MenuView::Achievements
        | MenuView::Tools
        | MenuView::Credits
        | MenuView::Library
        | MenuView::Settings => {
            let command = if path.contains("/ButtonsPanel/") {
                match name {
                    "Continue" => MenuCommand::MainButton(0),
                    "NewSim" => MenuCommand::MainButton(1),
                    "LoadSim" => MenuCommand::MainButton(2),
                    "Editor" => MenuCommand::MainButton(3),
                    "Settings" => MenuCommand::MainButton(4),
                    "Achievements" => MenuCommand::MainButton(5),
                    "More" => MenuCommand::MainButton(6),
                    "Credits" => MenuCommand::MainButton(7),
                    "Quit" => MenuCommand::MainButton(8),
                    _ => return None,
                }
            } else if name == "CloseButton" || name == "BackButton" {
                MenuCommand::Back
            } else if menu.view() == MenuView::Library {
                match name {
                    "Button" if path.contains("/BibitePreview/Bottom/") => {
                        MenuCommand::StartTemplate
                    }
                    // `OpenEditorForNewBibite` / `EditSelectedBibite`.
                    "CreateNew" => MenuCommand::NewTemplate,
                    "Edit Button" => MenuCommand::EditTemplate,
                    // `BibiteTemplateSelectorPanel`: tabs, `FillLists`, `OpenSaveFolder`.
                    "Templates" => MenuCommand::LibraryTab(0),
                    "Saved" => MenuCommand::LibraryTab(1),
                    "Reload " => MenuCommand::LibraryReload,
                    "OpenFolder" => MenuCommand::LibraryOpenFolder,
                    // `deleteTemplateButton.interactable`: not for the official bibites.
                    "Delete Button" if menu.library_can_delete() => MenuCommand::LibraryDelete,
                    "Delete Button" => return None,
                    _ => return None,
                }
            } else if path.contains("/ToolsPanel/")
                // The `Link` of a section is the `Button` (its `OnClick`); what answers the pointer is what it holds that is a graphic: the icon and the title.
                && (name == "Button" || (name == "Text (TMP)" && path.ends_with("/Link/Text (TMP)")))
            {
                if path.contains("/Wiki Section/") {
                    // `URLManager.OpenWiki`.
                    MenuCommand::OpenUrl(0)
                } else if path.contains("/Research Conglomerate/") {
                    // `URLManager.OpenResearchDiscord`.
                    MenuCommand::OpenUrl(1)
                } else if path.contains("/Patreon/") {
                    // `GameManager.OpenPatreonSimulation`: another scene.
                    MenuCommand::Unavailable(7)
                } else {
                    // `GameManager.OpenSpriteGenerator`: another scene.
                    MenuCommand::Unavailable(5)
                }
            } else if path.contains("/CreditsPanel/") && path.contains("/Socials Buttons/") {
                // The social buttons are `URLManager`'s `OpenReddit`, `OpenTwitter`, `OpenPatreon`, `OpenBlueSky` and `OpenYoutube`, in the order the
                // buttons are named (the layout puts them in another).
                match name {
                    "Button" => MenuCommand::OpenUrl(3),
                    "Button (1)" => MenuCommand::OpenUrl(4),
                    "Button (2)" => MenuCommand::OpenUrl(2),
                    "Button (3)" => MenuCommand::OpenUrl(5),
                    "Button (4)" => MenuCommand::OpenUrl(6),
                    _ => return None,
                }
            } else if path.contains("/CreditsPanel/")
                && path.ends_with("/Patreon Simulation Link/Button")
            {
                // `GameManager.OpenPatreonSimulation`: another scene.
                MenuCommand::Unavailable(7)
            } else if menu.view() == MenuView::Settings {
                match name {
                    "GraphicsButton" => MenuCommand::SettingsTab(0),
                    "Gameplay Button" => MenuCommand::SettingsTab(1),
                    "Controls Button" => MenuCommand::SettingsTab(2),
                    // The Calibration page.
                    "Calibration Button" => {
                        MenuCommand::SettingsTab(crate::settings_pages::CALIBRATION_TAB)
                    }
                    // The Simulation page (SPEC-035).
                    "Simulation Button" => {
                        MenuCommand::SettingsTab(crate::settings_pages::SIMULATION_TAB)
                    }
                    "CalibrationRun" => MenuCommand::CalibrationRun,
                    "Reset Warnings" => MenuCommand::ResetWarnings,
                    _ => return None,
                }
            } else {
                return None;
            };
            Some(UiAction::Menu(command))
        }
        MenuView::LoadGame => {
            if !path.contains("/LoadGamePanel/") {
                return None;
            }
            let command = if name == "LoadButton" {
                MenuCommand::LoadSelected
            } else if name == "CloseButton" {
                MenuCommand::Back
            } else if name == "DeleteButton" {
                MenuCommand::DeleteSave
            } else if name == "Background" && path.ends_with("/SettingToggle/Toggle/Background") {
                MenuCommand::ToggleAutosaves
            } else if name == "Button" && path.contains("/SettingToggle/") {
                // `LoadGamePanel.OpenSaveFolder` (the button beside "Include autosaves").
                MenuCommand::OpenSavesFolder
            } else {
                return None;
            };
            Some(UiAction::Menu(command))
        }
        _ => None,
    }
}

/// The path end of the scroll view the menu's current screen scrolls (the one `MenuState::list_bar` is the bar of).
pub(super) fn menu_scroll_view_suffix(menu: &crate::menu::MenuState) -> Option<&'static str> {
    use crate::menu::MenuView;
    Some(match menu.view() {
        MenuView::LoadGame => "/LoadGamePanel/LoadList/Scroll View",
        MenuView::NewGame => "/ScenarioList/Scroll View",
        MenuView::Library => "/TemplateTab/Scroll View",
        MenuView::Credits => "/CreditsPanel/CreditsTab",
        MenuView::Tools => "/ToolsPanel/Tools Tab",
        MenuView::Settings => match menu.settings_tab() {
            1 => "/PagesPanels/Game/Scroll View",
            2 => "/PagesPanels/Hotkeys/Scroll View",
            _ => "/PagesPanels/Graphics/Scroll View",
        },
        _ => return None,
    })
}

/// How the node whose path ends with `suffix` differs in this canvas from the capture: `[dx, dy, dw, dh]` of its left edge, top edge, width and height
/// (reference px, y down); `None` when this session does not hold it.
pub(super) fn node_delta(
    session: &RuntimeSession,
    suffix: &str,
    relaid: &crate::ui_layout::Relaid,
    reference: Vec2,
) -> Option<[f32; 4]> {
    fn find<'a>(node: &'a Node, suffix: &str) -> Option<&'a Node> {
        if node.native_rect.is_some() && node.path.ends_with(suffix) {
            return Some(node);
        }
        node.children.iter().find_map(|child| find(child, suffix))
    }
    let view = active_canvas_roots(session)
        .into_iter()
        .find_map(|root| find(root, suffix))?;
    let ([nx0, ny0, nx1, ny1], [ox0, oy0, ox1, oy1]) = (relaid.rect_of(view)?, view.native_rect?);
    let (new_top, old_top) = (reference.y - ny1, REFERENCE_HEIGHT - oy1);
    Some([
        nx0 - ox0,
        new_top - old_top,
        (nx1 - nx0) - (ox1 - ox0),
        (ny1 - ny0) - (oy1 - oy0),
    ])
}

/// Draws the live save list into the (empty) captured list viewport: the prefab's `SaveItem` rows (`save_panel::draw_row`), 805 wide at x 90 and
/// 50 high, 5 apart, from y 140 (under the "Include autosaves" line) to the end of the view at 1005. Every button has Unity's default colours: no
/// highlight but the 245 grey of a hovered or clicked one.
pub(super) fn emit_save_list(context: &mut FrameContext<'_>, menu: &crate::menu::MenuState) {
    let s = context.scale;
    let [dx, dy, dw, dh] = menu.list_delta();
    let drawer = crate::species_panel::Drawer::new(s, context.ui, context.metrics, menu.cursor());
    let bar = menu.list_bar();
    // The viewport gives up the scrollbar's 17 when it is there (`AutoHideAndExpandViewport`).
    let (x, top, width, height) = (
        90.0_f32 + dx,
        140.0_f32 + dy,
        if bar.is_some() { 788.0_f32 } else { 805.0_f32 } + dw,
        865.0_f32 + dh,
    );
    let (row_h, pitch) = (50.0_f32, 55.0_f32);
    let selected = menu.selected_save();
    let at = menu.cursor() / s;
    for row in 0..menu.save_count() {
        let y = top + row as f32 * pitch - menu.list_scroll();
        if y < top - 0.5 || y + row_h > top + height + 0.5 {
            continue;
        }
        let Some((name, date)) = menu.save_row(row) else {
            continue;
        };
        let (name, date) = (&name, &date);
        let hovered = at.x >= x && at.x < x + width && at.y >= y && at.y < y + row_h;
        let tint = crate::save_panel::button_tint(true, false, hovered || selected == Some(row));
        crate::save_panel::draw_row(
            context.frame,
            &drawer,
            [x, y, width, row_h],
            name,
            date,
            tint,
        );
        let id = context.next_hit;
        context.next_hit += 1;
        context.frame.hit(
            id,
            Vec2::new(x * s, y * s),
            Vec2::new(width * s, row_h * s),
            UiAction::Menu(crate::ui::MenuCommand::SelectSave(row as u16)),
        );
    }
    emit_list_bar(context, menu);
}

/// The scrollbar of the list on screen (`MenuState::list_bar`): drawn over the list's right edge, its handle takes the press (a drag, followed by the
/// window loop while the button is held), the track above and under it a page each way.
pub(super) fn emit_list_bar(context: &mut FrameContext<'_>, menu: &crate::menu::MenuState) {
    let Some(bar) = menu.list_bar() else {
        return;
    };
    let s = context.scale;
    let drawer = crate::species_panel::Drawer::new(s, context.ui, context.metrics, menu.cursor());
    let at = menu.cursor() / s;
    let handle = bar.handle();
    let hovered = at.x >= handle[0]
        && at.x < handle[0] + handle[2]
        && at.y >= handle[1]
        && at.y < handle[1] + handle[3];
    bar.draw(
        context.frame,
        &drawer,
        crate::save_panel::button_tint(true, menu.bar_dragging(), hovered),
    );
    let rects = [
        (
            [
                bar.track[0],
                bar.track[1],
                bar.track[2],
                handle[1] - bar.track[1],
            ],
            UiAction::Menu(crate::ui::MenuCommand::ListBarPage(-1)),
        ),
        (
            handle,
            UiAction::Menu(crate::ui::MenuCommand::ListBarHandle),
        ),
        (
            [
                bar.track[0],
                handle[1] + handle[3],
                bar.track[2],
                bar.track[1] + bar.track[3] - handle[1] - handle[3],
            ],
            UiAction::Menu(crate::ui::MenuCommand::ListBarPage(1)),
        ),
    ];
    for (rect, action) in rects {
        if rect[3] <= 0.0 {
            continue;
        }
        let id = context.next_hit;
        context.next_hit += 1;
        context.frame.hit(
            id,
            Vec2::new(rect[0] * s, rect[1] * s),
            Vec2::new(rect[2] * s, rect[3] * s),
            action,
        );
    }
}

/// Draws the live scenario list into the (empty) captured list viewport.
pub(super) fn emit_menu_list(context: &mut FrameContext<'_>, menu: &crate::menu::MenuState) {
    let s = context.scale;
    let rows = menu.visible_entries();
    // Viewport (reference px, y down): x 26..749, y 108..1054; it gives up the scrollbar's 16 when the bar is there. Another canvas moves and sizes it.
    let [dx, dy, dw, dh] = menu.list_delta();
    let (x, top, height) = (26.0_f32 + dx, 108.0_f32 + dy, 946.0_f32 + dh);
    let width = 723.0_f32 + dw - menu.list_bar().map_or(0.0, |bar| bar.track[2]);
    let selected = menu.selected_entry_index();
    for (row, entry_index) in rows.iter().enumerate() {
        let y = top + row as f32 * MENU_LIST_ROW - menu.list_scroll();
        if y < top - 1.0 || y + MENU_LIST_ROW - 8.0 > top + height {
            continue;
        }
        let Some(entry) = menu.scenario_entries().get(*entry_index) else {
            continue;
        };
        let is_selected = selected == Some(*entry_index);
        let pos = Vec2::new(x * s, y * s);
        let size = Vec2::new(width * s, (MENU_LIST_ROW - 8.0) * s);
        if let Some(record) = context.ui.pick(&["base_icon"]) {
            let tint: Rgba = if is_selected {
                [150, 190, 255, 255]
            } else {
                [226, 226, 226, 255]
            };
            context
                .frame
                .nine_slice_tinted(context.ui, record, pos, size, tint);
        } else {
            context.frame.rect(
                pos,
                size,
                if is_selected {
                    [150, 190, 255, 255]
                } else {
                    [226, 226, 226, 255]
                },
            );
        }
        context.frame.bold(
            entry.name.as_str(),
            Vec2::new((x + 18.0) * s, (y + 12.0) * s),
            28.0 * s,
            [20, 20, 20, 255],
        );
        context.frame.text(
            entry.version.as_str(),
            Vec2::new((x + width - 90.0) * s, (y + 20.0) * s),
            18.0 * s,
            [70, 70, 70, 255],
        );
        if entry.is_official {
            context.frame.text(
                "official",
                Vec2::new((x + width - 190.0) * s, (y + 20.0) * s),
                18.0 * s,
                [60, 110, 60, 255],
            );
        }
        let id = context.next_hit;
        context.next_hit += 1;
        let clip_top = top.max(y);
        let clip_bottom = (y + MENU_LIST_ROW - 8.0).min(top + height);
        context.frame.hit(
            id,
            Vec2::new(x * s, clip_top * s),
            Vec2::new(width * s, (clip_bottom - clip_top).max(1.0) * s),
            UiAction::Menu(crate::ui::MenuCommand::SelectScenario(row as u16)),
        );
    }
    emit_list_bar(context, menu);
}

/// Draws the selected scenario's preview image over the placeholder.
pub(super) fn emit_menu_preview(
    context: &mut FrameContext<'_>,
    menu: &crate::menu::MenuState,
    composed: ComposedRect,
) {
    let preview = if menu.view() == crate::menu::MenuView::LoadGame {
        menu.save_preview()
    } else {
        menu.selected_preview()
    };
    if let Some(texture) = preview {
        context.frame.draws.push(UiDraw::Pixels {
            texture,
            pos: composed.pos * context.scale,
            size: composed.size * context.scale,
        });
    }
}

impl RuntimeUi {
    /// The game's loading panel (title text, spinner, progress bar) over the title
    /// background, shown while a world opens.
    #[must_use]
    pub fn build_menu_loading_frame(
        &self,
        menu: &crate::menu::MenuState,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
    ) -> Option<UiFrame> {
        let mut session = self.menu_title.as_ref()?.clone();
        session
            .canvases
            .retain(|canvas| canvas.path == "LoadingPanel");
        let frame = self.build_session_frame_filtered(
            "main_menu_title",
            &session,
            None,
            metrics,
            ui,
            width,
            height,
            None,
            100,
            Some(menu),
        );
        let mut frame = frame;
        if !menu.video_background() {
            let background = ui.texture_of_alias("menu_background").map_or(
                UiDraw::Rect {
                    pos: Vec2::ZERO,
                    size: Vec2::new(width, height),
                    color: [18, 20, 22, 255],
                },
                |texture| UiDraw::Image {
                    texture,
                    pos: Vec2::ZERO,
                    size: Vec2::new(width, height),
                    tint: [255, 255, 255, 255],
                },
            );
            frame.draws.insert(0, background);
        }
        Some(frame)
    }

    /// The named session with the menu-only pruning applied, cached (the session tree has
    /// thousands of nodes; cloning it per frame was the dominant cost of menu clicks).
    pub(super) fn filtered_menu_session(
        &self,
        name: &str,
    ) -> Option<std::sync::Arc<RuntimeSession>> {
        let mut cache = self.filtered_menu.lock().ok()?;
        if let Some(found) = cache.get(name) {
            return Some(std::sync::Arc::clone(found));
        }
        let filtered = std::sync::Arc::new(filter_menu_session(self.session_by_name(name)?));
        cache.insert(name.to_owned(), std::sync::Arc::clone(&filtered));
        Some(filtered)
    }

    /// Builds a native title-menu panel (New Game / Load Game) from its captured
    /// session with the menu's live data. `None` when the session is missing.
    #[must_use]
    pub fn build_menu_view_frame(
        &self,
        menu: &crate::menu::MenuState,
        ui: &UiAssets,
        width: f32,
        height: f32,
        metrics: Option<&crate::text_sdf::SdfFonts>,
    ) -> Option<UiFrame> {
        use crate::menu::MenuView;
        if menu.view() == MenuView::ScenarioEditor {
            return self.build_scenario_editor_frame(menu, ui, width, height, metrics);
        }
        let name = match menu.view() {
            MenuView::NewGame => "main_menu_new_game",
            MenuView::LoadGame => "main_menu_load_game",
            MenuView::Achievements => "main_menu_achievements",
            MenuView::Tools => "main_menu_additional_tools",
            MenuView::Credits => "main_menu_credits",
            MenuView::Library => "main_menu_bibite_library",
            MenuView::Settings => match menu.settings_tab() {
                1 => "main_menu_settings_gameplay",
                2 => "main_menu_settings_hotkeys",
                crate::settings_pages::CALIBRATION_TAB => {
                    crate::settings_pages::CALIBRATION_SESSION
                }
                crate::settings_pages::SIMULATION_TAB => crate::settings_pages::SIMULATION_SESSION,
                _ => "main_menu_settings_graphics",
            },
            MenuView::Main | MenuView::Loading | MenuView::ScenarioEditor => return None,
        };
        let session = self.filtered_menu_session(name)?;
        // The Graphics page with the gears' sub-panels open (the capture holds them closed).
        let session = if menu.view() == MenuView::Settings
            && menu.settings_tab() == 0
            && !menu.sub_open().is_empty()
        {
            std::sync::Arc::new(super::sub_settings::expand(&session, menu.sub_open()))
        } else {
            session
        };
        let mut frame = self.build_session_frame_filtered(
            name,
            &session,
            None,
            metrics,
            ui,
            width,
            height,
            None,
            100,
            Some(menu),
        );
        let s = UiFrame::scaler(width, height);
        let side_panel = !matches!(menu.view(), MenuView::NewGame | MenuView::LoadGame);
        // `BibiteSelector` (a plain Image, colour (0, 0, 0.106, 1)) and `SettingsPanel` (Image `Background`, (0, 0, 0.122, 1)) fill the
        // whole screen with an opaque navy, in the title scene and in the world alike: no title video and no (dimmed) world or HUD
        // shows through their margins. (The other side panels, Credits and Additional Tools, only cover their own column.)
        let opaque_root = match menu.view() {
            MenuView::Library => Some([0, 0, 27, 255]),
            MenuView::Settings => Some([0, 0, 31, 255]),
            _ => None,
        };
        if let Some(color) = opaque_root {
            frame.draws.insert(
                0,
                UiDraw::Rect {
                    pos: Vec2::ZERO,
                    size: Vec2::new(width, height),
                    color,
                },
            );
        } else if side_panel {
            // The title screen stays visible behind the side panels (in-game: the paused
            // world, dimmed).
            let overlay = menu.overlay();
            let background = ui
                .texture_of_alias("menu_background")
                .filter(|_| !overlay)
                .map_or(
                    UiDraw::Rect {
                        pos: Vec2::ZERO,
                        size: Vec2::new(width, height),
                        color: if overlay {
                            [0, 0, 0, 170]
                        } else {
                            [18, 20, 22, 255]
                        },
                    },
                    |texture| UiDraw::Image {
                        texture,
                        pos: Vec2::ZERO,
                        size: Vec2::new(width, height),
                        tint: [255, 255, 255, 255],
                    },
                );
            if !menu.video_background() {
                frame.draws.insert(0, background);
            }
            if matches!(menu.view(), MenuView::Achievements | MenuView::Credits) {
                // These panels have no close button in the capture: top-right corner.
                frame.hit(
                    42_000,
                    Vec2::new(width - 110.0 * s, 0.0),
                    Vec2::new(110.0 * s, 110.0 * s),
                    UiAction::Menu(crate::ui::MenuCommand::Back),
                );
            }
        } else if menu.overlay() {
            // In-game Load Game panel: the paused world stays visible, dimmed.
            frame.draws.insert(
                0,
                UiDraw::Rect {
                    pos: Vec2::ZERO,
                    size: Vec2::new(width, height),
                    color: [0, 0, 0, 170],
                },
            );
        }
        if menu.view() == MenuView::NewGame && menu.tps_open() {
            emit_tps_panel(&mut frame, ui, metrics, menu, s);
        }
        if let Some((source, text)) = menu.error_popup() {
            crate::error_popup::emit(
                &mut frame,
                ui,
                metrics,
                width,
                height,
                source,
                text,
                1.0,
                UiAction::Menu(crate::ui::MenuCommand::DismissError),
                41_500,
            );
        }
        if menu.confirm_library_delete() {
            // `ActionWarnings.deleteBibiteFileActionWarning`.
            let warning = crate::warnings::ActionWarning::DeleteBibiteFile;
            crate::warning_popup::emit(
                &mut frame,
                ui,
                metrics,
                width,
                height,
                &crate::warning_popup::Spec {
                    title: warning.shown_title(),
                    text: warning.text(),
                    proceed: warning.proceed_label(),
                    checked: menu.confirm_checked(),
                    scale: 1.0,
                },
                crate::warning_popup::Actions {
                    cancel: UiAction::Menu(crate::ui::MenuCommand::ConfirmLibraryDelete(false)),
                    proceed: UiAction::Menu(crate::ui::MenuCommand::ConfirmLibraryDelete(true)),
                    toggle: UiAction::Menu(crate::ui::MenuCommand::ToggleDoNotShowAgain),
                },
                41_100,
            );
        }
        if menu.confirm_delete() {
            // `ActionWarnings.deleteSaveFileActionWarning`: the warning popup (the title menu's
            // `Popuholder` is not scaled).
            let warning = crate::warnings::ActionWarning::DeleteSaveFile;
            crate::warning_popup::emit(
                &mut frame,
                ui,
                metrics,
                width,
                height,
                &crate::warning_popup::Spec {
                    title: warning.shown_title(),
                    text: warning.text(),
                    proceed: warning.proceed_label(),
                    checked: menu.confirm_checked(),
                    scale: 1.0,
                },
                crate::warning_popup::Actions {
                    cancel: UiAction::Menu(crate::ui::MenuCommand::ConfirmDelete(false)),
                    proceed: UiAction::Menu(crate::ui::MenuCommand::ConfirmDelete(true)),
                    toggle: UiAction::Menu(crate::ui::MenuCommand::ToggleDoNotShowAgain),
                },
                41_000,
            );
        }
        if let Some(picker) = menu.color_picker() {
            emit_color_picker_modal(&mut frame, picker, width, height, s);
        }
        if !menu.status().is_empty() {
            frame.text(
                menu.status(),
                Vec2::new(24.0 * s, (height / s - 34.0) * s),
                20.0 * s,
                [255, 225, 140, 255],
            );
        }
        Some(frame)
    }
}

/// Renders the interactive `SettingsColorPicker` modal (SV square, vertical Hue bar,
/// conditional Alpha bar, live preview swatch, hex input and Cancel/Submit buttons).
fn emit_color_picker_modal(
    frame: &mut UiFrame,
    picker: &crate::menu::ColorPickerState,
    width: f32,
    height: f32,
    s: f32,
) {
    use crate::ui::{MenuCommand, UiAction, UiDraw};
    use std::sync::Arc;

    // Modal backdrop blocks clicks from reaching the Settings rows beneath.
    frame.rect(Vec2::ZERO, Vec2::new(width, height), [0, 0, 0, 140]);
    frame.hit(
        42_000,
        Vec2::ZERO,
        Vec2::new(width, height),
        UiAction::Menu(MenuCommand::ColorPickerBlocker),
    );

    let panel_w = 420.0 * s;
    let panel_h = if picker.allow_alpha { 468.0 } else { 424.0 } * s;
    let px = ((width - panel_w) * 0.5).max(8.0);
    let py = ((height - panel_h) * 0.5).max(8.0);

    // Outer frame and interior panel matching the game's dark/light Settings aesthetic.
    frame.rect(
        Vec2::new(px - 3.0 * s, py - 3.0 * s),
        Vec2::new(panel_w + 6.0 * s, panel_h + 6.0 * s),
        [34, 34, 42, 255],
    );
    frame.rect(
        Vec2::new(px, py),
        Vec2::new(panel_w, panel_h),
        [224, 224, 228, 255],
    );

    let title = crate::user_settings::DEFS
        .get(picker.setting_index)
        .map_or("Color Picker", |def| def.label);
    frame.text(
        title,
        Vec2::new(px + 20.0 * s, py + 16.0 * s),
        22.0 * s,
        [24, 24, 28, 255],
    );

    // 1. 2D Saturation / Value square (260 x 260 reference px, 64 x 64 pixel buffer).
    let sv_x = px + 20.0 * s;
    let sv_y = py + 54.0 * s;
    let sv_w = 320.0 * s;
    let sv_h = 240.0 * s;
    const SV_RES: u32 = 64;
    let mut sv_rgba = Vec::with_capacity((SV_RES * SV_RES * 4) as usize);
    for y in 0..SV_RES {
        let v = 1.0 - (y as f32 / (SV_RES - 1) as f32);
        for x in 0..SV_RES {
            let sat = x as f32 / (SV_RES - 1) as f32;
            let [r, g, b] = crate::menu::hsv_to_rgb(picker.hue, sat, v);
            sv_rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    frame.rect(
        Vec2::new(sv_x - 2.0 * s, sv_y - 2.0 * s),
        Vec2::new(sv_w + 4.0 * s, sv_h + 4.0 * s),
        [40, 40, 48, 255],
    );
    frame.draws.push(UiDraw::Pixels {
        pos: Vec2::new(sv_x, sv_y),
        size: Vec2::new(sv_w, sv_h),
        texture: Arc::new(crate::ui::UiTexture {
            width: SV_RES,
            height: SV_RES,
            rgba: sv_rgba,
        }),
    });
    // Crosshair at (sat, 1 - val).
    let cur_x = sv_x + picker.sat.clamp(0.0, 1.0) * sv_w;
    let cur_y = sv_y + (1.0 - picker.val.clamp(0.0, 1.0)) * sv_h;
    frame.rect(
        Vec2::new(cur_x - 6.0 * s, cur_y - 6.0 * s),
        Vec2::new(12.0 * s, 12.0 * s),
        [0, 0, 0, 220],
    );
    frame.rect(
        Vec2::new(cur_x - 4.0 * s, cur_y - 4.0 * s),
        Vec2::new(8.0 * s, 8.0 * s),
        [255, 255, 255, 255],
    );
    frame.hit(
        42_001,
        Vec2::new(sv_x, sv_y),
        Vec2::new(sv_w, sv_h),
        UiAction::Menu(MenuCommand::ColorPickerSv(
            sv_x.round().max(0.0) as u16,
            sv_y.round().max(0.0) as u16,
            (sv_x + sv_w).round().max(0.0) as u16,
            (sv_y + sv_h).round().max(0.0) as u16,
        )),
    );

    // 2. Vertical Hue bar (44 x 240 reference px).
    let hue_x = sv_x + sv_w + 16.0 * s;
    let hue_y = sv_y;
    let hue_w = 44.0 * s;
    let hue_h = sv_h;
    const HUE_W: u32 = 4;
    const HUE_H: u32 = 64;
    let mut hue_rgba = Vec::with_capacity((HUE_W * HUE_H * 4) as usize);
    for y in 0..HUE_H {
        let h = (y as f32 / (HUE_H - 1) as f32) * 360.0;
        let [r, g, b] = crate::menu::hsv_to_rgb(h, 1.0, 1.0);
        for _ in 0..HUE_W {
            hue_rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    frame.rect(
        Vec2::new(hue_x - 2.0 * s, hue_y - 2.0 * s),
        Vec2::new(hue_w + 4.0 * s, hue_h + 4.0 * s),
        [40, 40, 48, 255],
    );
    frame.draws.push(UiDraw::Pixels {
        pos: Vec2::new(hue_x, hue_y),
        size: Vec2::new(hue_w, hue_h),
        texture: Arc::new(crate::ui::UiTexture {
            width: HUE_W,
            height: HUE_H,
            rgba: hue_rgba,
        }),
    });
    let hue_bar_y = hue_y + (picker.hue.rem_euclid(360.0) / 360.0) * hue_h;
    frame.rect(
        Vec2::new(hue_x - 3.0 * s, hue_bar_y - 3.0 * s),
        Vec2::new(hue_w + 6.0 * s, 6.0 * s),
        [20, 20, 24, 255],
    );
    frame.rect(
        Vec2::new(hue_x - 1.0 * s, hue_bar_y - 1.5 * s),
        Vec2::new(hue_w + 2.0 * s, 3.0 * s),
        [255, 255, 255, 255],
    );
    frame.hit(
        42_002,
        Vec2::new(hue_x, hue_y),
        Vec2::new(hue_w, hue_h),
        UiAction::Menu(MenuCommand::ColorPickerHue(
            hue_y.round().max(0.0) as u16,
            (hue_y + hue_h).round().max(0.0) as u16,
        )),
    );

    // 3. Optional Alpha bar (`ColorSetting.allowAlphaChange`).
    let mut row_y = sv_y + sv_h + 16.0 * s;
    let bar_w = sv_w + 16.0 * s + hue_w;
    if picker.allow_alpha {
        let a_h = 26.0 * s;
        const A_W: u32 = 64;
        const A_H: u32 = 8;
        let [cr, cg, cb] = crate::menu::hsv_to_rgb(picker.hue, picker.sat, picker.val);
        let mut a_rgba = Vec::with_capacity((A_W * A_H * 4) as usize);
        for y in 0..A_H {
            for x in 0..A_W {
                let checker: f32 = if ((x / 4) + (y / 4)) % 2 == 0 {
                    210.0
                } else {
                    140.0
                };
                let t = x as f32 / (A_W - 1) as f32;
                let mix = |fg: u8| ((f32::from(fg) * t + checker * (1.0 - t)).round()) as u8;
                a_rgba.extend_from_slice(&[mix(cr), mix(cg), mix(cb), 255]);
            }
        }
        frame.rect(
            Vec2::new(sv_x - 2.0 * s, row_y - 2.0 * s),
            Vec2::new(bar_w + 4.0 * s, a_h + 4.0 * s),
            [40, 40, 48, 255],
        );
        frame.draws.push(UiDraw::Pixels {
            pos: Vec2::new(sv_x, row_y),
            size: Vec2::new(bar_w, a_h),
            texture: Arc::new(crate::ui::UiTexture {
                width: A_W,
                height: A_H,
                rgba: a_rgba,
            }),
        });
        let a_cur_x = sv_x + (f32::from(picker.alpha) / 255.0) * bar_w;
        frame.rect(
            Vec2::new(a_cur_x - 3.0 * s, row_y - 3.0 * s),
            Vec2::new(6.0 * s, a_h + 6.0 * s),
            [20, 20, 24, 255],
        );
        frame.rect(
            Vec2::new(a_cur_x - 1.5 * s, row_y - 1.0 * s),
            Vec2::new(3.0 * s, a_h + 2.0 * s),
            [255, 255, 255, 255],
        );
        frame.hit(
            42_003,
            Vec2::new(sv_x, row_y),
            Vec2::new(bar_w, a_h),
            UiAction::Menu(MenuCommand::ColorPickerAlpha(
                sv_x.round().max(0.0) as u16,
                (sv_x + bar_w).round().max(0.0) as u16,
            )),
        );
        row_y += a_h + 18.0 * s;
    }

    // 4. Preview swatch + editable hex input box.
    let swatch_w = 110.0 * s;
    let swatch_h = 38.0 * s;
    let rgba = picker.current_rgba();
    frame.rect(
        Vec2::new(sv_x - 2.0 * s, row_y - 2.0 * s),
        Vec2::new(swatch_w + 4.0 * s, swatch_h + 4.0 * s),
        [40, 40, 48, 255],
    );
    frame.rect(
        Vec2::new(sv_x, row_y),
        Vec2::new(swatch_w, swatch_h),
        [200, 200, 204, 255],
    );
    frame.rect(Vec2::new(sv_x, row_y), Vec2::new(swatch_w, swatch_h), rgba);

    let hex_x = sv_x + swatch_w + 14.0 * s;
    let hex_w = bar_w - swatch_w - 14.0 * s;
    let hex_border = if picker.hex_focused {
        [52, 128, 224, 255]
    } else {
        [72, 72, 82, 255]
    };
    frame.rect(
        Vec2::new(hex_x - 2.0 * s, row_y - 2.0 * s),
        Vec2::new(hex_w + 4.0 * s, swatch_h + 4.0 * s),
        hex_border,
    );
    frame.rect(
        Vec2::new(hex_x, row_y),
        Vec2::new(hex_w, swatch_h),
        [255, 255, 255, 255],
    );
    let shown_hex = if picker.hex_focused {
        format!("{}|", picker.hex_input)
    } else {
        picker.hex_input.clone()
    };
    frame.text(
        &shown_hex,
        Vec2::new(hex_x + 12.0 * s, row_y + 9.0 * s),
        20.0 * s,
        [20, 20, 24, 255],
    );
    frame.hit(
        42_004,
        Vec2::new(hex_x, row_y),
        Vec2::new(hex_w, swatch_h),
        UiAction::Menu(MenuCommand::ColorPickerHexFocus),
    );

    // 5. Cancel and Submit buttons.
    let btn_y = row_y + swatch_h + 18.0 * s;
    let btn_h = 42.0 * s;
    let btn_w = (bar_w - 16.0 * s) * 0.5;

    let cancel_x = sv_x;
    frame.rect(
        Vec2::new(cancel_x - 2.0 * s, btn_y - 2.0 * s),
        Vec2::new(btn_w + 4.0 * s, btn_h + 4.0 * s),
        [48, 48, 56, 255],
    );
    frame.rect(
        Vec2::new(cancel_x, btn_y),
        Vec2::new(btn_w, btn_h),
        [205, 205, 212, 255],
    );
    frame.text(
        "Cancel",
        Vec2::new(cancel_x + btn_w * 0.5 - 32.0 * s, btn_y + 11.0 * s),
        20.0 * s,
        [24, 24, 28, 255],
    );
    frame.hit(
        42_005,
        Vec2::new(cancel_x, btn_y),
        Vec2::new(btn_w, btn_h),
        UiAction::Menu(MenuCommand::ColorPickerCancel),
    );

    let submit_x = sv_x + btn_w + 16.0 * s;
    frame.rect(
        Vec2::new(submit_x - 2.0 * s, btn_y - 2.0 * s),
        Vec2::new(btn_w + 4.0 * s, btn_h + 4.0 * s),
        [48, 48, 56, 255],
    );
    frame.rect(
        Vec2::new(submit_x, btn_y),
        Vec2::new(btn_w, btn_h),
        [195, 224, 198, 255],
    );
    frame.text(
        "Submit",
        Vec2::new(submit_x + btn_w * 0.5 - 34.0 * s, btn_y + 11.0 * s),
        20.0 * s,
        [20, 48, 24, 255],
    );
    frame.hit(
        42_006,
        Vec2::new(submit_x, btn_y),
        Vec2::new(btn_w, btn_h),
        UiAction::Menu(MenuCommand::ColorPickerSubmit),
    );
}

/// The zone shapes of the scenario editor's preview (`ZonePreview`): flat fills with the zone
/// shader's colour and opacity, clipped to the square.
pub(super) fn emit_editor_zone_preview(
    frame: &mut UiFrame,
    shapes: &[crate::scenario_editor::PreviewShape],
    base: Rgba,
    square: [f32; 4],
    scale: f32,
) {
    // The preview square (reference px): `ZonePreview` under `Preview Holder`, where the canvas puts it (`EditorReflow::preview_square`).
    emit_zone_preview(frame, shapes, base, square, scale);
}

/// The zone shapes of a `ZonePreview`: flat fills with the zone shader's colour and opacity on the
/// square `PARENT` (reference px, `x0, y0, x1, y1`), clipped to it.
pub(crate) fn emit_zone_preview(
    frame: &mut UiFrame,
    shapes: &[crate::scenario_editor::PreviewShape],
    base: Rgba,
    parent: [f32; 4],
    scale: f32,
) {
    use crate::scenario_editor::PreviewKind;
    let (parent_w, parent_h) = (parent[2] - parent[0], parent[3] - parent[1]);
    let (mid_x, mid_y) = (parent[0] + parent_w * 0.5, parent[1] + parent_h * 0.5);
    for shape in shapes {
        let cx = mid_x + shape.centre[0] * parent_w * 0.5;
        let cy = mid_y + shape.centre[1] * parent_h * 0.5;
        let (w, h) = (shape.size[0] * parent_w, shape.size[1] * parent_w);
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        let x0 = (cx - w * 0.5).max(parent[0]);
        let y0 = (cy - h * 0.5).max(parent[1]);
        let x1 = (cx + w * 0.5).min(parent[2]);
        let y1 = (cy + h * 0.5).min(parent[3]);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let tex_w = ((x1 - x0) * scale).ceil().max(1.0) as u32;
        let tex_h = ((y1 - y0) * scale).ceil().max(1.0) as u32;
        let colour = [
            (f32::from(base[0]) * shape.palette)
                .round()
                .clamp(0.0, 255.0) as u8,
            (f32::from(base[1]) * shape.palette)
                .round()
                .clamp(0.0, 255.0) as u8,
            (f32::from(base[2]) * shape.palette)
                .round()
                .clamp(0.0, 255.0) as u8,
        ];
        let alpha = (shape.opacity * 255.0).round().clamp(0.0, 255.0);
        let edge = (w.min(h) * 0.5 * scale).max(1.0);
        let mut rgba = vec![0_u8; (tex_w * tex_h * 4) as usize];
        for py in 0..tex_h {
            for px in 0..tex_w {
                let rx = x0 + (px as f32 + 0.5) / scale;
                let ry = y0 + (py as f32 + 0.5) / scale;
                let coverage = match shape.kind {
                    PreviewKind::Rect => 1.0,
                    PreviewKind::Disc | PreviewKind::Ring { .. } => {
                        let nx = (rx - cx) / (w * 0.5);
                        let ny = (ry - cy) / (h * 0.5);
                        let distance = (nx * nx + ny * ny).sqrt();
                        let mut coverage = ((1.0 - distance) * edge).clamp(0.0, 1.0);
                        if let PreviewKind::Ring { inside } = shape.kind {
                            coverage = coverage.min(((distance - inside) * edge).clamp(0.0, 1.0));
                        }
                        coverage
                    }
                };
                if coverage <= 0.0 {
                    continue;
                }
                let at = ((py * tex_w + px) * 4) as usize;
                rgba[at..at + 3].copy_from_slice(&colour);
                rgba[at + 3] = (alpha * coverage).round() as u8;
            }
        }
        frame.draws.push(UiDraw::Pixels {
            texture: std::sync::Arc::new(crate::ui::UiTexture {
                width: tex_w,
                height: tex_h,
                rgba,
            }),
            pos: Vec2::new(x0 * scale, y0 * scale),
            size: Vec2::new(tex_w as f32, tex_h as f32),
        });
    }
}

/// Greedy word wrap: breaks `text` so no line is wider than `max_width`.
pub(crate) fn wrap_words(text: &str, max_width: f32, measure: &dyn Fn(&str) -> f32) -> String {
    let mut out = String::new();
    for (index, paragraph) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && measure(&candidate) > max_width {
                out.push_str(&line);
                out.push('\n');
                line = word.to_owned();
            } else {
                line = candidate;
            }
        }
        out.push_str(&line);
    }
    out
}

/// Label of a Settings-screen row container (`SettingToggle(Clone)`, ...): the
/// text of its `Name` child.
pub(super) fn settings_row_label(node: &Node) -> Option<String> {
    let is_row = [
        "SettingToggle",
        "SubSettingMasterTogglePrefab",
        "SettingDropdown",
        "SettingSlider",
        "ColorPicker",
    ]
    .iter()
    .any(|prefix| node.name.starts_with(prefix));
    if !is_row {
        return None;
    }
    node.children
        .iter()
        .find(|child| child.name == "Name")
        .and_then(|child| child.texts.first())
        .map(|text| text.text.clone())
}

/// Live text of a Settings-screen value label (dropdown label, slider value,
/// colour code).
pub(super) fn settings_live_text(
    menu: &crate::menu::MenuState,
    row: Option<usize>,
    node: &Node,
    original: &str,
) -> Option<String> {
    if menu.view() != crate::menu::MenuView::Settings {
        return None;
    }
    // The Calibration page's button and lines of text.
    if let Some(text) = crate::machine_calibration::live_text(&node.name, &node.path) {
        return Some(text);
    }
    let index = row?;
    let path = node.path.as_str();
    if path.ends_with("/Dropdown/Label")
        || path.ends_with("/FloatInfoText")
        || path.contains("/ColorDisplay")
    {
        let text = menu.user_settings().display(index);
        return if text.is_empty() { None } else { Some(text) };
    }
    let _ = original;
    None
}

/// The time-speed slider's track in reference px on the canvas now: x 845..1075 in the 1920 x 1080 capture, moved with the panel's top-centre
/// anchor (`FrameContext::shift`: half of what the canvas has beyond 1920 px, so a wider window or a UI scale below 1 moves it right, a UI scale
/// above 1 moves it left). The handle, the fill and the press area all follow it: a track left at the capture's x read every click of a window that
/// is not 16:9 at the wrong speed and drew the handle beside the bar.
pub(super) fn speed_track(context: &FrameContext<'_>) -> (f32, f32) {
    let dx = context.shift[0].unwrap_or(0.0);
    (845.0 + dx, 1075.0 + dx)
}

/// The top-centre time-speed slider (`LogFloatSettingSlider(targetTimeScale, 5)`): the fill and
/// handle follow the live speed, and its panel is a draggable control.
pub(super) fn speed_slider_geometry(
    context: &mut FrameContext<'_>,
    node: &Node,
    composed: ComposedRect,
) -> ComposedRect {
    const BASE: &str = "/Controls/TopCenter/sliderHolder/BasicSlider/NormalSecton/SliderPanel";
    let Some(app) = context.app else {
        return composed;
    };
    if !node.path.contains(BASE) || crate::dyn_panel::is_generated(&context.session) {
        return composed;
    }
    let track = speed_track(context);
    let fraction = App::speed_fraction(app.speed);
    let centre = track.0 + fraction * (track.1 - track.0);
    let mut result = composed;
    if node.path.ends_with("/Slider/Fill Area/Fill") {
        result.size.x = (centre + 1.0 - composed.pos.x).max(0.0);
    } else if node.path.ends_with("/Handle Slide Area/Handle") {
        result.pos.x = centre - composed.size.x * 0.5;
    }
    result
}

/// Moves a slider's fill and handle to the setting's current value.
pub(super) fn settings_slider_geometry(
    context: &FrameContext<'_>,
    node: &Node,
    composed: ComposedRect,
) -> ComposedRect {
    let (Some(menu), Some(index)) = (context.menu, context.setting_row) else {
        return composed;
    };
    if menu.view() != crate::menu::MenuView::Settings || !node.path.contains("/SettingSlider") {
        return composed;
    }
    // The track of the row in this canvas (its `Slider` node; x 822.96 .. 1157.29 in the 1920 x 1080 capture). The handle's centre is the track's left edge
    // plus the value's fraction of its width (the capture's own handles: Minimum FPS at 0.125 is centred on 864.75, Reselection Delay at 0.5 on 990.13).
    // A track fixed at the capture's x left the handle beside the bar in every window that moved or stretched the row.
    const CAPTURED_TRACK: (f32, f32) = (822.96, 334.32);
    let (track_x, track_w) = context.slider_track.unwrap_or(CAPTURED_TRACK);
    let fraction = menu.user_settings().fraction(index);
    let mut result = composed;
    if node.path.ends_with("/Slider/Fill Area/Fill") {
        result.size.x = 5.0 + fraction * track_w;
    } else if node.path.ends_with("/Handle Slide Area/Handle") {
        result.pos.x = track_x + fraction * track_w - composed.size.x * 0.5;
    }
    result
}

/// Where a node of a scrolling panel is against the panel's view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InView {
    /// All of it (every node of a panel that does not scroll, too).
    Whole,
    /// A part of a text: the lines of it inside the view are drawn (`FrameContext::scroll_clip`), nothing else of the node.
    Part,
    /// None of it, or a part of something that cannot be cut.
    Out,
}

/// A title-menu panel whose content scrolls (a `ScrollRect` with a `Mask`): the nodes under its `Viewport/Content` were captured with the content
/// `captured` px scrolled, in a view whose rows are `top` to `bottom` (reference px, y down).
pub(super) struct ScrollView {
    pub(super) captured: f32,
    pub(super) top: f32,
    pub(super) bottom: f32,
    /// The texts are cut line by line, the way the mask cuts them (the Settings rows are single lines: they stay or go with their row).
    pub(super) by_lines: bool,
}

pub(super) fn scroll_view(view: crate::menu::MenuView) -> Option<ScrollView> {
    use crate::menu::MenuView;
    match view {
        MenuView::Settings => Some(ScrollView {
            captured: 0.0,
            top: 79.0,
            bottom: 1001.0,
            by_lines: false,
        }),
        // The Credits tab was captured as the game opens it: scrolled 622.96 (its prefab stores that), the Additional Tools tab at its top.
        MenuView::Credits => Some(ScrollView {
            captured: crate::menu::CREDITS_START_SCROLL,
            top: 99.0,
            bottom: 1056.0,
            by_lines: true,
        }),
        MenuView::Tools => Some(ScrollView {
            captured: 0.0,
            top: 99.0,
            bottom: 1056.0,
            by_lines: true,
        }),
        _ => None,
    }
}

/// Scrolls the panels of the title menu that have a `ScrollRect` (the Settings pages, the Credits and Additional Tools tabs): the content's nodes move by
/// the way the scroll differs from the captured one, and are left out where the view's mask would hide them.
pub(super) fn panel_scroll(
    context: &mut FrameContext<'_>,
    node: &Node,
    composed: ComposedRect,
) -> (ComposedRect, InView) {
    context.scroll_clip = None;
    let Some(menu) = context.menu else {
        return (composed, InView::Whole);
    };
    let Some(view) = scroll_view(menu.view()) else {
        return (composed, InView::Whole);
    };
    if !node.path.contains("/Viewport/Content/") {
        return (composed, InView::Whole);
    }
    let mut shifted = composed;
    shifted.pos.y += view.captured - menu.list_scroll();
    let (top, bottom) = (shifted.pos.y, shifted.pos.y + shifted.size.y);
    // The mask is the scroll view: another canvas moves and sizes it (`MenuState::list_delta`).
    let [_, dy, _, dh] = menu.list_delta();
    let (view_top, view_bottom) = (view.top + dy, view.bottom + dy + dh);
    let whole = top >= view_top && bottom <= view_bottom;
    let in_view = if whole {
        InView::Whole
    } else if view.by_lines && !node.texts.is_empty() && bottom > view_top && top < view_bottom {
        context.scroll_clip = Some([view_top, view_bottom]);
        InView::Part
    } else {
        InView::Out
    };
    if whole && view.by_lines && !node.texts.is_empty() {
        context.scroll_clip = Some([view_top, view_bottom]);
    }
    (shifted, in_view)
}

/// The New Game screen's "TPS Settings" popup (`ScenarioSelectorPanel.tpsSettings`): five
/// log sliders (`LogIntSettingSlider`, base 2) over the parameters panel. The capture only
/// has the inactive hierarchy (texts, no geometry), so the layout follows the `SettingSlider`
/// row anatomy captured in the Settings screens.
pub(super) fn emit_tps_panel(
    frame: &mut UiFrame,
    ui: &UiAssets,
    metrics: Option<&crate::text_sdf::SdfFonts>,
    menu: &crate::menu::MenuState,
    s: f32,
) {
    use crate::menu::{MenuState, TPS_SLIDERS};
    // Parameters panel (reference px, y down), where this canvas puts it.
    let [dx, dy, dw, dh] = menu.tps_delta();
    let (px0, py0, pw, ph) = (
        777.0_f32 + dx,
        587.0_f32 + dy,
        1133.0_f32 + dw,
        483.0_f32 + dh,
    );
    let at = |x: f32, y: f32| Vec2::new(x * s, y * s);
    let dim = |w: f32, h: f32| Vec2::new(w * s, h * s);
    let white: Rgba = [245, 245, 245, 255];
    // Blocks clicks on the controls underneath.
    frame.hit(42_100, at(px0, py0), dim(pw, ph), UiAction::Consume);
    frame.rect(at(px0, py0), dim(pw, ph), [236, 236, 236, 255]);
    frame.rect(
        at(px0 + 3.0, py0 + 3.0),
        dim(pw - 6.0, ph - 6.0),
        [38, 38, 38, 255],
    );
    // Title line.
    frame.bold(
        "Simulation Performance Settings",
        at(px0 + 25.0, py0 + 14.0),
        36.0 * s,
        white,
    );
    let button = |frame: &mut UiFrame, x: f32, y: f32, w: f32, h: f32| {
        frame.rect(at(x, y), dim(w, h), [20, 20, 20, 255]);
        frame.rect(
            at(x + 2.0, y + 2.0),
            dim(w - 4.0, h - 4.0),
            [236, 236, 236, 255],
        );
    };
    let icon = |frame: &mut UiFrame, names: &[&str], pos: Vec2, size: Vec2| -> bool {
        for name in names {
            if let Some(texture) = ui.texture_of_alias(name) {
                frame.draws.push(UiDraw::Image {
                    texture,
                    pos,
                    size,
                    tint: [255, 255, 255, 255],
                });
                return true;
            }
        }
        false
    };
    // "Save as Default" and the close button.
    let (save_x, save_y, save_w, save_h) = (px0 + pw - 380.0, py0 + 14.0, 260.0, 46.0);
    button(frame, save_x, save_y, save_w, save_h);
    frame.bold(
        "Save as Default",
        at(save_x + 22.0, save_y + 8.0),
        26.0 * s,
        [30, 30, 30, 255],
    );
    frame.hit(
        42_101,
        at(save_x, save_y),
        dim(save_w, save_h),
        UiAction::Menu(crate::ui::MenuCommand::TpsSaveDefault),
    );
    let (quit_x, quit_y) = (px0 + pw - 64.0, py0 + 12.0);
    button(frame, quit_x, quit_y, 50.0, 50.0);
    icon(
        frame,
        &["exit_icon"],
        at(quit_x + 5.0, quit_y + 5.0),
        dim(40.0, 40.0),
    );
    frame.hit(
        42_102,
        at(quit_x, quit_y),
        dim(50.0, 50.0),
        UiAction::Menu(crate::ui::MenuCommand::TpsSettings),
    );
    // Description (`TPS Settings/Desc`).
    let desc = "The simulation runs on a tick-based system and is independant from rendering (fps)\n\
Everything from the physics, to the different simulated systems, to other processes, are updated every tick, at the frequency specified here. \n\
Some systems, like vision, or the bibites brain updates, can be specified at a mutliple of tick to improve performances.";
    let desc_px = 20.0 * s;
    let measure = |line: &str| -> f32 {
        metrics.map_or(line.chars().count() as f32 * desc_px * 0.52, |metrics| {
            metrics.measure_named(None, FontRole::Body, line, desc_px)
        })
    };
    let wrapped = wrap_words(desc, (pw - 50.0) * s, &measure);
    for (index, line) in wrapped.lines().enumerate() {
        frame.text(
            line,
            at(px0 + 25.0, py0 + 72.0 + index as f32 * 24.0),
            desc_px,
            [215, 215, 215, 255],
        );
    }
    // Slider rows.
    let values = menu.tps_values();
    let defaults = menu.tps_defaults();
    let row_x = px0 + 25.0;
    let handle_half = 15.0_f32;
    for (index, (label, units, _, _)) in TPS_SLIDERS.iter().enumerate() {
        let ry = py0 + 208.0 + index as f32 * 54.0;
        frame.text(*label, at(row_x, ry + 7.0), 25.0 * s, white);
        frame.text(
            format!("{}{units}", values[index]),
            at(row_x + 415.0, ry + 7.0),
            25.0 * s,
            white,
        );
        // Slider panel + track (`NormalSecton/SliderPanel/Slider`).
        let (panel_x, panel_w) = (row_x + 615.0, 355.0_f32);
        if let Some(record) = ui.pick(&["Background"]) {
            frame.nine_slice_tinted(
                ui,
                record,
                at(panel_x, ry),
                dim(panel_w, 40.0),
                [255, 255, 255, 100],
            );
            frame.nine_slice_tinted(
                ui,
                record,
                at(panel_x + 10.0, ry + 10.0),
                dim(panel_w - 20.0, 20.0),
                [255, 255, 255, 64],
            );
        } else {
            frame.rect(
                at(panel_x + 10.0, ry + 10.0),
                dim(panel_w - 20.0, 20.0),
                [120, 120, 120, 255],
            );
        }
        let (track_x0, track_x1) = (
            panel_x + 10.0 + handle_half,
            panel_x + panel_w - 10.0 - handle_half,
        );
        let fraction = MenuState::tps_fraction_of(index, values[index]);
        let handle_x = track_x0 + fraction * (track_x1 - track_x0);
        // Fill (`Fill Area/Fill`) up to the handle.
        let fill_w = (handle_x - (panel_x + 10.0)).max(4.0);
        if let Some(record) = ui.pick(&["UISprite"]) {
            frame.nine_slice_tinted(
                ui,
                record,
                at(panel_x + 10.0, ry + 10.0),
                dim(fill_w, 20.0),
                [255, 255, 255, 255],
            );
        } else {
            frame.rect(
                at(panel_x + 10.0, ry + 10.0),
                dim(fill_w, 20.0),
                [255, 255, 255, 255],
            );
        }
        // Default-value pointer (`defaultvaluepointer`).
        let default_x =
            track_x0 + MenuState::tps_fraction_of(index, defaults[index]) * (track_x1 - track_x0);
        frame.rect(
            at(default_x - 2.0, ry + 10.0),
            dim(4.0, 20.0),
            [245, 245, 245, 255],
        );
        frame.rect(
            at(default_x - 2.0, ry + 30.0),
            dim(4.0, 10.0),
            [245, 245, 245, 255],
        );
        frame.rect(
            at(default_x - 2.0, ry),
            dim(4.0, 10.0),
            [245, 245, 245, 255],
        );
        // Handle.
        if !icon(
            frame,
            &["base_circle_icon"],
            at(handle_x - 15.0, ry + 5.0),
            dim(30.0, 30.0),
        ) {
            frame.rect(
                at(handle_x - 15.0, ry + 5.0),
                dim(30.0, 30.0),
                [255, 255, 255, 255],
            );
        }
        frame.hit(
            42_110 + index as UiId,
            at(panel_x, ry),
            dim(panel_w, 40.0),
            UiAction::Menu(crate::ui::MenuCommand::TpsSlide(
                index as u8,
                (track_x0 * s).round() as u16,
                (track_x1 * s).round() as u16,
            )),
        );
        // Reset button (`NormalSecton/ResetButton`).
        let reset_x = row_x + 1043.0;
        button(frame, reset_x, ry, 40.0, 40.0);
        icon(
            frame,
            &["Reset settings icon-1.png", "reset_icon"],
            at(reset_x - 2.0, ry - 2.0),
            dim(44.0, 44.0),
        );
        frame.hit(
            42_120 + index as UiId,
            at(reset_x, ry),
            dim(40.0, 40.0),
            UiAction::Menu(crate::ui::MenuCommand::TpsReset(index as u8)),
        );
    }
}

/// Draws the Bibite Library template list into the captured list area.
pub(super) fn emit_template_list(context: &mut FrameContext<'_>, menu: &crate::menu::MenuState) {
    let s = context.scale;
    // List area (reference px, y down): x 41..1111, y 173..1054; it gives up the scrollbar's 12 when the bar is there. Another canvas moves and sizes it.
    let [dx, dy, dw, dh] = menu.list_delta();
    let (x, top, height) = (41.0_f32 + dx, 173.0_f32 + dy, 880.0_f32 + dh);
    let width = 1070.0_f32 + dw - menu.list_bar().map_or(0.0, |bar| bar.track[2]);
    let selected = menu.library_selected();
    // The open tab's files; a row selects its entry of the whole list.
    for (position, row) in menu.library_rows().into_iter().enumerate() {
        let Some(entry) = menu.templates().get(row) else {
            continue;
        };
        let y = top + position as f32 * 56.0 - menu.list_scroll();
        if y < top - 1.0 || y + 50.0 > top + height {
            continue;
        }
        let is_selected = selected == Some(row);
        let pos = Vec2::new(x * s, y * s);
        let size = Vec2::new(width * s, 50.0 * s);
        let tint: Rgba = if is_selected {
            [150, 190, 255, 255]
        } else {
            [226, 226, 226, 255]
        };
        if let Some(record) = context.ui.pick(&["base_icon"]) {
            context
                .frame
                .nine_slice_tinted(context.ui, record, pos, size, tint);
        } else {
            context.frame.rect(pos, size, tint);
        }
        context.frame.bold(
            entry.name.as_str(),
            Vec2::new((x + 16.0) * s, (y + 9.0) * s),
            26.0 * s,
            [20, 20, 20, 255],
        );
        // `BibiteItem`: the file's version on the right.
        context.frame.text(
            entry.version.as_str(),
            Vec2::new((x + width - 110.0) * s, (y + 17.0) * s),
            18.0 * s,
            [70, 70, 70, 255],
        );
        let id = context.next_hit;
        context.next_hit += 1;
        context.frame.hit(
            id,
            pos,
            size,
            UiAction::Menu(crate::ui::MenuCommand::SelectTemplate(row as u16)),
        );
    }
    emit_list_bar(context, menu);
}
