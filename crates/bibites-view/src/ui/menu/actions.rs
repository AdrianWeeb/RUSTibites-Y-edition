use super::*;

impl MenuState {
    /// Points the menu at the data roots (game data folder, local user data, ...):
    /// scenarios come from `<root>/Scenarios`, saves from `<root>/Savefiles`.
    pub fn set_data_roots(&mut self, roots: Vec<PathBuf>) {
        self.data_roots = roots;
        self.reload_scenarios();
        self.reload_saves();
    }

    /// Opens a view directly (deterministic screenshots / tests).
    pub fn open_view_for_capture(&mut self, view: MenuView) {
        self.open_view(view);
    }

    /// Applies a click at `point` (menu-texture pixels) on a native panel view.
    /// Returns the resulting action; main-menu rows are handled by the caller.
    pub fn click_native(
        &mut self,
        ui: &UiAssets,
        fonts: &mut FontSet,
        width: f32,
        height: f32,
        runtime: Option<&RuntimeUi>,
        point: Vec2,
    ) -> Option<MenuAction> {
        if matches!(self.view, MenuView::Main | MenuView::Loading) {
            return None;
        }
        let frame = self.build_frame(ui, fonts, width, height, runtime);
        let actions = frame.interact(point, true, true, &mut crate::ui::UiInteraction::default());
        // The control under the pointer (reference px): where a clicked dropdown hangs its list.
        let under = frame
            .widget_at(point)
            .and_then(|id| frame.hits.iter().find(|hit| hit.0 == id))
            .map(|(_, pos, size)| {
                let scale = frame.scale.max(f32::EPSILON);
                [pos.x / scale, pos.y / scale, size.x / scale, size.y / scale]
            });
        let mut result = MenuAction::None;
        let mut handled = false;
        // The scenario editor's graph and its Ctrl-clicks need where and how the press happened.
        let (ctrl, shift, scale) = (
            self.ctrl_down,
            self.shift_down,
            frame.scale.max(f32::EPSILON),
        );
        if let Some(editor) = self.editor.as_deref_mut() {
            editor.pointer = crate::scenario_editor::Pointer {
                ctrl,
                cursor: [point.x, point.y],
                rect: under,
                shift,
                scale,
            };
            // A press anywhere but on the open text field closes it without applying (`ExitEditField`).
            let inside = actions.iter().any(|action| {
                matches!(
                    action,
                    crate::ui::UiAction::ZoneNameEdit(_)
                        | crate::ui::UiAction::BibiteTagEdit(_)
                        | crate::ui::UiAction::DynEditValue(_)
                        | crate::ui::UiAction::ValueEditInside
                )
            });
            if !inside {
                editor.cancel_edit();
            }
        }
        for action in actions {
            // Dropdown controls open their list; the list's rows pick, its blocker closes it.
            match action {
                crate::ui::UiAction::DropdownOpen(target) => {
                    handled = true;
                    let anchor = under.unwrap_or(self.click_rect);
                    self.open_dropdown_list(target, anchor);
                    continue;
                }
                crate::ui::UiAction::DropdownPick(index) => {
                    handled = true;
                    self.pick_dropdown_list(usize::from(index));
                    continue;
                }
                crate::ui::UiAction::DropdownClose => {
                    handled = true;
                    self.dropdown = None;
                    continue;
                }
                _ => {}
            }
            if self.view == MenuView::ScenarioEditor && self.editor_action(action) {
                self.editor_hold_slider(point.x, scale);
                handled = true;
                continue;
            }
            if let crate::ui::UiAction::Menu(command) = action {
                handled = true;
                if let crate::ui::MenuCommand::SettingSlide(index, x0, x1) = command {
                    let span = f32::from(x1) - f32::from(x0);
                    if span > 0.0 {
                        // `Slider.OnPointerDown`: a press on the handle keeps the handle's place under the pointer (the value does not
                        // move until the pointer does), one on the track moves the handle there.
                        let handle =
                            f32::from(x0) + self.user_settings.fraction(usize::from(index)) * span;
                        let grab = slider_grab(handle, point.x, scale);
                        self.user_settings.set_fraction(
                            usize::from(index),
                            (point.x - grab - f32::from(x0)) / span,
                        );
                        // The press holds the slider: the pointer moves it from here (`slider_drag_move`).
                        self.slider_drag = Some(HeldSlider::Setting(index, x0, x1, grab));
                    }
                }
                if command == crate::ui::MenuCommand::ListBarHandle
                    && let Some(bar) = self.list_bar()
                {
                    let scale = frame.scale.max(f32::EPSILON);
                    self.bar_grab = Some(point.y / scale - bar.handle()[1]);
                }
                if let crate::ui::MenuCommand::TpsSlide(index, x0, x1) = command {
                    let span = f32::from(x1) - f32::from(x0);
                    if span > 0.0 {
                        let slot = usize::from(index).min(4);
                        let handle = f32::from(x0)
                            + Self::tps_fraction_of(slot, self.tps_values[slot]) * span;
                        let grab = slider_grab(handle, point.x, scale);
                        self.tps_set_fraction(slot, (point.x - grab - f32::from(x0)) / span);
                        self.slider_drag = Some(HeldSlider::Tps(index, x0, x1, grab));
                    }
                }
                if let crate::ui::MenuCommand::ColorPickerSv(x0, y0, x1, y1) = command {
                    let w = f32::from(x1) - f32::from(x0);
                    let h = f32::from(y1) - f32::from(y0);
                    if w > 0.0
                        && h > 0.0
                        && let Some(picker) = self.color_picker.as_mut()
                    {
                        let s = (point.x - f32::from(x0)) / w;
                        let v = 1.0 - (point.y - f32::from(y0)) / h;
                        picker.set_sv(s, v);
                        self.slider_drag = Some(HeldSlider::ColorSv(x0, y0, x1, y1));
                    }
                }
                if let crate::ui::MenuCommand::ColorPickerHue(y0, y1) = command {
                    let h = f32::from(y1) - f32::from(y0);
                    if h > 0.0
                        && let Some(picker) = self.color_picker.as_mut()
                    {
                        picker.set_hue_fraction((point.y - f32::from(y0)) / h);
                        self.slider_drag = Some(HeldSlider::ColorHue(y0, y1));
                    }
                }
                if let crate::ui::MenuCommand::ColorPickerAlpha(x0, x1) = command {
                    let w = f32::from(x1) - f32::from(x0);
                    if w > 0.0
                        && let Some(picker) = self.color_picker.as_mut()
                    {
                        picker.set_alpha_fraction((point.x - f32::from(x0)) / w);
                        self.slider_drag = Some(HeldSlider::ColorAlpha(x0, x1));
                    }
                }
                let outcome = self.menu_command(command);
                if outcome != MenuAction::None {
                    result = outcome;
                }
            }
        }
        if !handled && self.dropdown.is_some() {
            // Clicking elsewhere closes an open dropdown.
            self.dropdown = None;
        }
        Some(result)
    }

    /// Whether the current view is one of the native panels (not the title buttons).
    #[must_use]
    pub fn is_native_view(&self) -> bool {
        !matches!(self.view, MenuView::Main | MenuView::Loading)
    }

    /// Up/Down in a native panel: moves the selection of its list.
    pub fn native_move(&mut self, delta: isize) {
        let step = |current: Option<usize>, len: usize| -> Option<usize> {
            if len == 0 {
                return None;
            }
            let base = current.map_or(if delta > 0 { -1 } else { len as isize }, |i| i as isize);
            Some((base + delta).clamp(0, len as isize - 1) as usize)
        };
        match self.view {
            MenuView::NewGame => {
                let visible = self.visible_entries();
                let position = self
                    .selected_entry
                    .and_then(|entry| visible.iter().position(|v| *v == entry));
                if let Some(next) = step(position, visible.len()) {
                    self.select_entry(Some(visible[next]));
                }
            }
            MenuView::LoadGame => {
                if let Some(next) = step(self.selected_save, self.saves.len()) {
                    self.select_save(Some(next));
                }
            }
            MenuView::Library => {
                // Up / Down walk the rows of the open tab.
                let rows = self.library_rows();
                let position = self
                    .library_selected
                    .and_then(|selected| rows.iter().position(|row| *row == selected));
                if let Some(next) = step(position, rows.len()) {
                    self.library_selected = Some(rows[next]);
                }
            }
            _ => {}
        }
    }

    /// Enter in a native panel: start / load / select, or go back for static panels.
    pub fn native_enter(&mut self) -> MenuAction {
        use crate::ui::MenuCommand;
        if self.color_picker.is_some() {
            self.color_picker_submit();
            return MenuAction::None;
        }
        match self.view {
            MenuView::NewGame => self.menu_command(MenuCommand::StartSimulation),
            MenuView::LoadGame => self.menu_command(MenuCommand::LoadSelected),
            MenuView::Library => self.menu_command(MenuCommand::StartTemplate),
            MenuView::ScenarioEditor => {
                self.editor_enter();
                MenuAction::None
            }
            _ => {
                self.back_to_main();
                MenuAction::None
            }
        }
    }

    /// Re-reads the scenario folders.
    pub fn reload_scenarios(&mut self) {
        let mut paths: Vec<PathBuf> = Vec::new();
        for root in &self.data_roots {
            paths.extend(scan_scenarios(&root.join("Scenarios")));
        }
        if paths.is_empty() {
            paths.extend(self.scenarios.iter().cloned());
        }
        self.scenario_entries = load_scenario_entries(&paths);
        self.scenarios = self
            .scenario_entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        self.selected_entry = None;
        // `ScenarioSelectorPanel.ReloadList` ends with `tpsSettings.ResetValue()`.
        self.tps_values = self.user_settings.tps_defaults();
        self.tps_open = false;
        self.select_first_visible();
    }

    /// Tells the menu that the animated title video plays behind it (or stopped).
    pub fn set_video_background(&mut self, on: bool) {
        self.video_background = on;
    }

    /// Whether the animated title video plays behind this menu.
    #[must_use]
    pub fn video_background(&self) -> bool {
        self.video_background
    }

    /// Whether the current screen shows the title background (so the video must be drawn behind
    /// it): the title buttons, the loading screen and the side panels (Achievements, Tools, Credits),
    /// not the full-screen New Game / Load Game / Library / Settings / editor screens (their roots are
    /// opaque) and not the in-game overlays.
    #[must_use]
    pub fn shows_video(&self) -> bool {
        self.video_background
            && !self.overlay
            && matches!(
                self.view,
                MenuView::Main
                    | MenuView::Loading
                    | MenuView::Achievements
                    | MenuView::Tools
                    | MenuView::Credits
            )
    }

    /// Marks this menu as an in-game panel overlay.
    pub fn set_overlay(&mut self, on: bool) {
        self.overlay = on;
    }

    /// Whether this menu is an in-game panel overlay.
    #[must_use]
    pub fn overlay(&self) -> bool {
        self.overlay
    }

    /// Whether the TPS settings popup is showing.
    #[must_use]
    pub fn tps_open(&self) -> bool {
        self.tps_open
    }

    /// Current TPS slider values.
    #[must_use]
    pub fn tps_values(&self) -> [i32; 5] {
        self.tps_values
    }

    /// The TPS defaults (default pointers / reset targets).
    #[must_use]
    pub fn tps_defaults(&self) -> [i32; 5] {
        self.user_settings.tps_defaults()
    }

    /// Slider position `0..=1` of TPS value `index` (log scale, `LogSettingSlider`).
    #[must_use]
    pub fn tps_fraction_of(index: usize, value: i32) -> f32 {
        let (_, _, min, max) = TPS_SLIDERS[index];
        let (min, max) = (min as f32, max as f32);
        ((value.max(1) as f32 / min).ln() / (max / min).ln()).clamp(0.0, 1.0)
    }

    /// Sets TPS value `index` from a slider fraction (`LogSettingSlider.ToLinear`).
    pub fn tps_set_fraction(&mut self, index: usize, fraction: f32) {
        let (_, _, min, max) = TPS_SLIDERS[index];
        let (min, max) = (min as f32, max as f32);
        let value = min * (max / min).powf(fraction.clamp(0.0, 1.0));
        self.tps_values[index] = (value.round() as i32).clamp(min as i32, max as i32);
    }

    /// The folder "Open Saves Folder" shows (`SaveController.SavePath`, SPEC-066 D2): the selected save's, else the `Savefiles` of the folder that
    /// receives the saves (the first data folder), else the folder the list falls back to (`--saves-dir`, the test saves). `None` when there is none.
    pub(crate) fn saves_folder(&self) -> Option<PathBuf> {
        self.selected_save_path()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| self.data_folder_in_use("Savefiles"))
            .or_else(|| Some(self.saves_dir.clone()).filter(|path| path.is_dir()))
    }

    /// `name` in the folder that receives the saves, created when it is not there yet (SPEC-066 D2). A folder that cannot be created is returned
    /// all the same, so that opening it says why.
    fn data_folder_in_use(&self, name: &str) -> Option<PathBuf> {
        let folder = self.data_roots.first()?.join(name);
        let _ = std::fs::create_dir_all(&folder);
        Some(folder)
    }

    /// Opens `folder` in the file manager, or says why not in the status line (SPEC-043 D2).
    fn open_folder(&mut self, folder: Option<PathBuf>, missing: &str) {
        self.status = match folder {
            Some(folder) => match crate::app::open_folder_in_os(&folder) {
                Ok(opened) => format!("Opened {}", opened.display()),
                Err(message) => message,
            },
            None => missing.to_owned(),
        };
    }

    /// Re-reads the save folders (`Savefiles`, plus `Autosaves` when included).
    pub fn reload_saves(&mut self) {
        let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        let mut dirs: Vec<PathBuf> = Vec::new();
        for root in &self.data_roots {
            dirs.push(root.join("Savefiles"));
            if self.include_autosaves {
                dirs.push(root.join("Savefiles").join("Autosaves"));
            }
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
            // One `canonicalize` for the folder, not one that opens each of its 1,500 files; the times come with the listing.
            let folder = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
            for (modified, path) in scan_saves_with_times(&dir) {
                if !seen.insert(folder.join(path.file_name().unwrap_or_default())) {
                    continue;
                }
                found.push((modified, path));
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        self.save_dates = found
            .iter()
            .map(|(modified, _)| format_save_date(*modified))
            .collect();
        self.saves = found.into_iter().map(|(_, path)| path).collect();
        self.confirm_delete = false;
        self.select_save((!self.saves.is_empty()).then_some(0));
    }

    /// Refreshes the menus after a file was imported into the active content folder.
    pub fn refresh_after_import(&mut self, root: &Path, message: impl Into<String>) {
        if !self.data_roots.iter().any(|candidate| candidate == root) {
            self.data_roots.insert(0, root.to_path_buf());
        }
        self.reload_saves();
        self.reload_scenarios();
        self.reload_library();
        self.status = message.into();
    }

    /// Reports an import result without rescanning the libraries.
    pub fn report_import(&mut self, message: &str) {
        self.status = message.to_owned();
    }

    /// The title menu's "Load": the list of saves is read from the folders, and the saves are checked beside the window
    /// ([`MenuState::report_corrupted_saves`]); the click that does this must return at once.
    pub fn open_load_game(&mut self) {
        self.view = MenuView::LoadGame;
        self.selected = 0;
        self.status.clear();
        self.scrolls[scroll_index(MenuView::LoadGame)] = 0.0;
        self.reload_saves();
        self.report_corrupted_saves();
    }

    /// The unreadable saves found so far, whose popups wait (diagnosis and tests).
    #[must_use]
    pub fn pending_error_count(&self) -> usize {
        self.errors.len()
    }

    /// `LoadGamePanel.FillList`: a save that cannot be read raises the "Corrupted Save" error popup (one for each, in the list's order).
    ///
    /// The saves are read on a thread of their own: a list of 1,500 autosaves (4.9 GB) took the window many seconds, long enough for Windows to call
    /// it "not responding", before it could even repaint after the click on Load. The popups come up as the thread finds the unreadable ones
    /// ([`MenuState::poll_background`], once a frame), still in the list's order; opening the list again while a check runs stops that one.
    pub(super) fn report_corrupted_saves(&mut self) {
        // Dropping the check that may still be running stops its thread.
        self.save_check.0 = None;
        if self.saves.is_empty() {
            return;
        }
        let paths = self.saves.clone();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (sender, found) = std::sync::mpsc::channel();
        let stop = std::sync::Arc::clone(&cancel);
        let thread_paths = paths.clone();
        let spawned = std::thread::Builder::new()
            .name("save-check".to_owned())
            .spawn(move || {
                for path in thread_paths {
                    if stop.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    if let Some(reason) = checked_save_problem(&path)
                        && sender.send((path, reason)).is_err()
                    {
                        break;
                    }
                }
            });
        if spawned.is_ok() {
            self.save_check.0 = Some(SaveCheck { cancel, found });
        } else {
            // No thread to be had: the old way, on this one.
            for path in &paths {
                if let Some(reason) = checked_save_problem(path) {
                    self.errors.push((
                        "Corrupted Save".to_owned(),
                        crate::error_popup::corrupted_text(path, &reason),
                    ));
                }
            }
        }
    }

    /// Takes in what the background check of the saves has found since the last call (the window loop calls it every frame the menu is up).
    /// `true` when a popup came up, so the screen needs repainting.
    pub fn poll_background(&mut self) -> bool {
        let Some(check) = self.save_check.0.take() else {
            return false;
        };
        if self.view == MenuView::Loading {
            // A world is being read: the rest of the saves would only compete with it for the disk (dropping the check stops its thread).
            return false;
        }
        let mut raised = false;
        loop {
            match check.found.try_recv() {
                Ok((path, reason)) => {
                    self.errors.push((
                        "Corrupted Save".to_owned(),
                        crate::error_popup::corrupted_text(&path, &reason),
                    ));
                    raised = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    // The thread is still reading.
                    self.save_check.0 = Some(check);
                    break;
                }
                // The thread has read them all.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            }
        }
        raised
    }

    /// Whether the check of the saves is still running.
    #[must_use]
    pub fn save_check_running(&self) -> bool {
        self.save_check.0.is_some()
    }

    /// Waits for the check of the saves to finish and takes in what it found (tests, which have no window loop to do it).
    #[cfg(test)]
    pub(super) fn finish_save_check(&mut self) {
        for _ in 0..4_000 {
            self.poll_background();
            if self.save_check.0.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the check of the saves did not finish in 20 s");
    }

    /// The error popup that shows now, if any: (source, text).
    #[must_use]
    pub fn error_popup(&self) -> Option<(&str, &str)> {
        self.errors
            .first()
            .map(|(source, text)| (source.as_str(), text.as_str()))
    }

    /// `LoadGamePanel.SelectSaveItem`: loads the details of one save.
    pub fn select_save(&mut self, index: Option<usize>) {
        self.selected_save = index;
        self.save_card = None;
        self.save_preview = None;
        self.confirm_delete = false;
        if let Some(path) = index.and_then(|i| self.saves.get(i)) {
            let card = bibites_io::storage::read_save_card(path);
            self.save_preview = card
                .preview_png
                .as_ref()
                .and_then(|bytes| crate::ui::decode_png_bytes(bytes).ok())
                .map(std::sync::Arc::new);
            self.save_card = Some(card);
        }
    }

    /// How many saves the Load list holds.
    #[must_use]
    pub fn save_count(&self) -> usize {
        self.saves.len()
    }

    /// One row of the Load list: `(name, last edit)`. The frame asks for the sixteen on screen, not for all of a list of 1,500.
    #[must_use]
    pub fn save_row(&self, index: usize) -> Option<(String, String)> {
        let path = self.saves.get(index)?;
        Some((
            path.file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("save")
                .to_owned(),
            self.save_dates.get(index).cloned().unwrap_or_default(),
        ))
    }

    /// Where row `index` of the Load list is, when it is not in the folder the game saves to (SPEC-066 D3).
    #[must_use]
    pub fn save_place(&self, index: usize) -> Option<String> {
        crate::save_panel::other_folder_place(self.saves.get(index)?, self.data_roots.get(1..)?)
    }

    /// The file of row `index` of the Load list.
    #[must_use]
    pub fn save_path(&self, index: usize) -> Option<PathBuf> {
        self.saves.get(index).cloned()
    }

    /// The row of the selected save.
    #[must_use]
    pub fn selected_save_row(&self) -> Option<(String, String)> {
        self.selected_save.and_then(|index| self.save_row(index))
    }

    /// Details of the selected save.
    #[must_use]
    pub fn save_card(&self) -> Option<&bibites_io::storage::SaveCard> {
        self.save_card.as_ref()
    }

    /// Preview image of the selected save.
    #[must_use]
    pub fn save_preview(&self) -> Option<std::sync::Arc<crate::ui::UiTexture>> {
        self.save_preview.clone()
    }

    /// Selected template row of the library.
    #[must_use]
    pub fn library_selected(&self) -> Option<usize> {
        self.library_selected
    }

    /// Makes the Library's picture (`BibiteTemplateGenePreviewer.UpdateTemplate`): the bibite of the selected
    /// template's genes, or the one a previewer with no template shows, at the size of its box
    /// (`pixels_per_unit` screen pixels to a canvas unit). The genes are read from the file once.
    pub fn refresh_library_picture(
        &mut self,
        assets: Option<&crate::assets::GameAssets>,
        previews: &crate::preview::PreviewCache,
        pixels_per_unit: f32,
    ) {
        // The New Game screen's champion (`ChampionPreview/BibitePreview`) is made the same way, once per champion.
        if self.view == MenuView::NewGame {
            self.refresh_champion_picture(assets, previews, pixels_per_unit);
            return;
        }
        if self.view != MenuView::Library {
            return;
        }
        let entry = self
            .library_selected
            .and_then(|index| self.templates.get(index))
            .map(|entry| (entry.path.clone(), entry.kind));
        let genome = match entry {
            Some((path, kind)) => self
                .library_genomes
                .entry(path.clone())
                .or_insert_with(|| {
                    let loaded = match kind {
                        bibites_io::storage::TemplateKind::Template => {
                            bibites_io::load_template(&path)
                        }
                        bibites_io::storage::TemplateKind::Genome => bibites_io::load_genome(&path),
                    };
                    loaded.ok().map(|loaded| loaded.genome)
                })
                .clone(),
            None => None,
        };
        // A file that does not read shows what no template does.
        let (genome, size) = match genome {
            Some(genome) => (genome, None),
            None => (crate::preview::no_template(), Some(1.0)),
        };
        let request = crate::preview::PreviewRequest {
            genome: &genome,
            size,
            style: crate::preview::SELECTOR,
            procedural: crate::preview::ProceduralSize::Both,
            picture: [LIBRARY_PICTURE.0, LIBRARY_PICTURE.1],
            pixels_per_unit,
        };
        self.library_picture = assets.and_then(|assets| previews.get(assets, &request));
    }

    /// The pointer, in menu pixels (the last `set_cursor`).
    #[must_use]
    pub fn cursor(&self) -> Vec2 {
        self.cursor
    }

    /// The Library's picture of the selected template's bibite, if it has been made.
    #[must_use]
    pub fn library_picture(&self) -> Option<std::sync::Arc<crate::ui::UiTexture>> {
        self.library_picture.clone()
    }

    /// The champion's bibite for the challenge panel (`BibiteGenePreviewer.UpdateTemplate` on the picked template).
    pub(super) fn refresh_champion_picture(
        &mut self,
        assets: Option<&crate::assets::GameAssets>,
        previews: &crate::preview::PreviewCache,
        pixels_per_unit: f32,
    ) {
        let wanted = self
            .champion
            .as_ref()
            .map(|champion| (champion.path.clone(), (pixels_per_unit * 100.0) as i64));
        if self.champion_picture_for == wanted {
            return;
        }
        self.champion_picture_for = wanted.clone();
        self.champion_picture = None;
        let Some((path, _)) = wanted else {
            return;
        };
        let is_template = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("bb8template"));
        let loaded = if is_template {
            bibites_io::load_template(&path)
        } else {
            bibites_io::load_genome(&path)
        };
        let Ok(loaded) = loaded else {
            return;
        };
        let request = crate::preview::PreviewRequest {
            genome: &loaded.genome,
            size: None,
            style: crate::preview::CHAMPION,
            procedural: crate::preview::ProceduralSize::Both,
            picture: [110.0, 110.0],
            pixels_per_unit,
        };
        self.champion_picture = assets.and_then(|assets| previews.get(assets, &request));
    }

    /// The champion's picture for the challenge panel, if it has been made.
    #[must_use]
    pub fn champion_picture(&self) -> Option<std::sync::Arc<crate::ui::UiTexture>> {
        self.champion_picture.clone()
    }

    /// The game's user settings (Settings screens).
    #[must_use]
    pub fn user_settings(&self) -> &crate::user_settings::UserSettings {
        &self.user_settings
    }

    /// The masters (setting indices) of the open sub-panels of the Graphics page, in the order they were opened.
    #[must_use]
    pub fn sub_open(&self) -> &[u16] {
        &self.sub_open
    }

    /// Height the open sub-panels add to the Graphics page (reference px).
    fn sub_open_height(&self) -> f32 {
        self.sub_open
            .iter()
            .filter_map(|&master| crate::user_settings::sub_group_rows(usize::from(master)))
            .map(|rows| crate::user_settings::sub_panel_height(rows.len()))
            .sum()
    }

    /// Selected settings tab (0 graphics, 1 gameplay, 2 hotkeys).
    #[must_use]
    pub fn settings_tab(&self) -> u8 {
        self.settings_tab
    }

    /// Whether the delete confirmation is showing.
    #[must_use]
    pub fn confirm_delete(&self) -> bool {
        self.confirm_delete
    }

    /// Whether the "do not show again" checkbox of the warning popup that is up is ticked.
    #[must_use]
    pub fn confirm_checked(&self) -> bool {
        self.confirm_checked
    }

    /// Gives the menu a settings file of its own with every action warning stored as shown (which
    /// also hides the installed game's own flags), so a test never depends on the player's flags
    /// nor writes their file.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_private_settings(mut self, path: &Path) -> Self {
        self.user_settings = crate::user_settings::UserSettings::load(Some(path.to_path_buf()));
        // Every warning shown (`reset_warnings` leaves the file and workshop ones alone), whatever
        // the installed game remembers.
        for warning in crate::warnings::ALL {
            self.user_settings.set_warning_off(warning, false);
        }
        self
    }

    /// Points the Library at a data folder of a test (`Bibites/Templates`, `Bibites`) and reads it.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_library_root(mut self, root: &Path) -> Self {
        self.library_root = Some(root.to_path_buf());
        self.library_extra.clear();
        self.reload_library();
        self
    }

    /// [`Self::with_library_root`] with other folders listed after it.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_library_roots(mut self, root: &Path, extra: &[PathBuf]) -> Self {
        self.library_root = Some(root.to_path_buf());
        self.library_extra = extra.to_vec();
        self.reload_library();
        self
    }

    /// What the Library lists: the entries of its folder, then of the other folders.
    pub(super) fn read_library(&self) -> Vec<bibites_io::storage::LibraryEntry> {
        list_library_roots(self.library_root.as_deref(), &self.library_extra)
    }

    /// The scenario editor's "launching the simulation" warning is up
    /// (`ActionWarnings.startScenarioAfterEdit`).
    #[must_use]
    pub fn start_warning_up(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| {
            matches!(
                editor.popup,
                Some(crate::scenario_editor::EditorPopup::StartWarning)
            )
        })
    }

    /// Whether the player switched the action warning off with its "do not show again" checkbox.
    #[must_use]
    pub fn warning_off(&self, warning: crate::warnings::ActionWarning) -> bool {
        self.user_settings.warning_off(warning)
    }

    /// The Library's tab: 0 Templates, 1 Saved.
    #[must_use]
    pub fn library_tab(&self) -> u8 {
        self.library_tab
    }

    /// The Library's delete warning is up.
    #[must_use]
    pub fn confirm_library_delete(&self) -> bool {
        self.confirm_library_delete
    }

    /// Indices (into [`Self::templates`]) of the entries the open tab lists: the `.bb8template`
    /// files under Templates, the `.bb8` files under Saved.
    #[must_use]
    pub fn library_rows(&self) -> Vec<usize> {
        let wanted = if self.library_tab == 0 {
            bibites_io::storage::TemplateKind::Template
        } else {
            bibites_io::storage::TemplateKind::Genome
        };
        self.templates
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.kind == wanted)
            .map(|(index, _)| index)
            .collect()
    }

    /// The Delete button is enabled while a bibite that is not an official one is selected
    /// (`ItemClicked`: `!isOfficial && !isExternal`; there is no workshop here).
    #[must_use]
    pub fn library_can_delete(&self) -> bool {
        self.library_selected
            .and_then(|index| self.templates.get(index))
            .is_some_and(|entry| !entry.is_official)
    }

    /// `FillLists`: the folders are read again and the first bibite is selected.
    pub(super) fn reload_library(&mut self) {
        self.templates = self.read_library();
        // The genes the picture was made from were read once per file: a template saved again under its name (the Bibite Editor, the Save dialog) has others now.
        self.library_genomes.clear();
        self.library_selected = (!self.templates.is_empty()).then_some(0);
        self.confirm_library_delete = false;
        self.scrolls[scroll_index(MenuView::Library)] = 0.0;
    }

    /// `EditSelectedBibite`: the Bibite Editor on the selected template or saved bibite (a new one when nothing is selected).
    pub(super) fn edit_selected_template(&self) -> MenuAction {
        MenuAction::EditTemplate {
            path: self
                .library_selected
                .and_then(|index| self.templates.get(index))
                .map(|entry| entry.path.clone()),
            submit: true,
        }
    }

    /// The Library after its editor closed: `AfterEditorSubmit` (`saved` is the name of the template that was saved and submitted)
    /// fills the lists again and selects the template of that name; `AfterEditorClose` (`saved` is `None`) fills them again and clicks
    /// the item that was selected.
    pub fn refill_library(&mut self, saved: Option<&str>) {
        let before = self
            .library_selected
            .and_then(|index| self.templates.get(index))
            .map(|entry| entry.path.clone());
        let first = self.library_selected.is_some();
        self.templates = self.read_library();
        // (See `reload_library`: the editor that just closed may have saved the template that is selected.)
        self.library_genomes.clear();
        self.confirm_library_delete = false;
        self.library_selected = match saved {
            // `activeItems.FirstOrDefault(t => t.template.name == template.name)` of the Templates list: none selects nothing.
            Some(name) => self.templates.iter().position(|entry| {
                entry.kind == bibites_io::storage::TemplateKind::Template && entry.name == name
            }),
            None => before
                .and_then(|path| self.templates.iter().position(|entry| entry.path == path))
                .or_else(|| (first && !self.templates.is_empty()).then_some(0)),
        };
    }

    /// `DeleteSelected`: the file goes, and the first bibite of the same list is selected. A file
    /// that cannot be deleted says so (the game shows its error popup).
    pub(super) fn delete_library_entry(&mut self) {
        let Some(index) = self.library_selected else {
            return;
        };
        let Some(entry) = self.templates.get(index).cloned() else {
            return;
        };
        if entry.is_official {
            return;
        }
        match std::fs::remove_file(&entry.path) {
            Ok(()) => {
                self.templates.remove(index);
                self.library_selected = self
                    .templates
                    .iter()
                    .position(|other| other.kind == entry.kind);
                self.scrolls[scroll_index(MenuView::Library)] = 0.0;
            }
            Err(error) => self.status = format!("Couldn't delete template: {error}"),
        }
    }

    /// Deletes the selected save file and refreshes the list (`LoadGamePanel.DeleteSelectedSave`).
    pub(super) fn delete_selected_save_file(&mut self) {
        let Some(path) = self.selected_save_path().map(Path::to_path_buf) else {
            return;
        };
        match std::fs::remove_file(&path) {
            Ok(()) => {
                let keep = self.selected_save;
                self.reload_saves();
                let last = self.saves.len().checked_sub(1);
                self.select_save(keep.and_then(|i| last.map(|l| i.min(l))));
            }
            Err(error) => self.status = format!("Could not delete save: {error}"),
        }
    }

    /// Path of the selected save.
    #[must_use]
    pub fn selected_save_path(&self) -> Option<&Path> {
        self.selected_save
            .and_then(|index| self.saves.get(index))
            .map(PathBuf::as_path)
    }

    /// Entries shown by the current list (scenarios or challenges).
    #[must_use]
    pub fn visible_entries(&self) -> Vec<usize> {
        self.scenario_entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.is_challenge == self.showing_challenges)
            .map(|(index, _)| index)
            .collect()
    }

    /// All scenario cards.
    #[must_use]
    pub fn scenario_entries(&self) -> &[ScenarioEntry] {
        &self.scenario_entries
    }

    /// Whether the challenge list is showing.
    #[must_use]
    pub fn showing_challenges(&self) -> bool {
        self.showing_challenges
    }

    /// Currently selected scenario card.
    #[must_use]
    pub fn selected_scenario(&self) -> Option<&ScenarioEntry> {
        self.selected_entry
            .and_then(|index| self.scenario_entries.get(index))
    }

    /// Selected card index (into [`MenuState::scenario_entries`]).
    #[must_use]
    pub fn selected_entry_index(&self) -> Option<usize> {
        self.selected_entry
    }

    /// Decoded preview image of the selected scenario.
    #[must_use]
    pub fn selected_preview(&self) -> Option<std::sync::Arc<crate::ui::UiTexture>> {
        self.selected_preview.clone()
    }

    /// Scroll offset of the list or tab on screen (reference px).
    #[must_use]
    pub fn list_scroll(&self) -> f32 {
        self.scrolls[scroll_index(self.view)]
    }

    /// The scroll offset [`MenuState::list_scroll`] reads, to change.
    pub(super) fn scroll_slot(&mut self) -> &mut f32 {
        &mut self.scrolls[scroll_index(self.view)]
    }

    /// How the scroll view of the current screen differs from its place in the capture (see the `list_delta` field).
    #[must_use]
    pub fn list_delta(&self) -> [f32; 4] {
        self.list_delta.get()
    }

    /// Tells the menu where the scroll view of its screen is in the canvas it is drawn in (`ui_layout`): the lists, their bars and what they scroll
    /// follow the view.
    pub fn set_list_delta(&self, delta: [f32; 4]) {
        self.list_delta.set(delta);
    }

    /// How the New Game screen's parameters panel (the TPS settings popup is drawn over it) differs from its place in the capture.
    #[must_use]
    pub fn tps_delta(&self) -> [f32; 4] {
        self.tps_delta.get()
    }

    /// Tells the menu where the parameters panel is in the canvas it is drawn in.
    pub fn set_tps_delta(&self, delta: [f32; 4]) {
        self.tps_delta.set(delta);
    }

    /// The scrollbar of the list the current screen shows (`Scrollbar Vertical` of its `ScrollRect`, at the view's right edge), there only when the rows
    /// do not fit: the Load Game list's (20 wide, 17 short of the view: the content is 15 + the "Include autosaves" line (50) + the rows, 55 each less
    /// the last spacing, + 50 = 110 + 55 a row, in a view 930 high), the scenario list's (16 wide at (733.2, 108), 946 high, rows 70 apart), the
    /// Library's (12 wide at (1114.8, 91), 963 high; the rows 56 apart start 82 under the view's top), the Settings pages' and the Credits and Additional
    /// Tools tabs' (20 wide at (1875, 100), 955 high: their views are as high as that).
    #[must_use]
    pub fn list_bar(&self) -> Option<crate::scrollbar::VBar> {
        use crate::scrollbar::{Style, VBar};
        let scroll = self.list_scroll();
        let [dx, dy, dw, dh] = self.list_delta();
        let mut bar = match self.view {
            MenuView::LoadGame => VBar::new(
                [890.0, 75.0, 20.0, 913.0],
                110.0 + 55.0 * self.saves.len() as f32,
                930.0,
                scroll,
                Style::SAVES,
            ),
            MenuView::NewGame => VBar::new(
                [733.2, 108.0, 16.0, 946.0],
                self.visible_entries().len() as f32 * 70.0,
                946.0,
                scroll,
                Style::SCENARIOS,
            ),
            MenuView::Library => VBar::new(
                [1114.8, 91.0, 12.0, 963.0],
                self.library_rows().len() as f32 * 56.0 + 83.0,
                963.0,
                scroll,
                Style::LIBRARY,
            ),
            MenuView::Credits => VBar::new(
                [1875.0, 100.0, 20.0, TAB_VIEW],
                CREDITS_CONTENT,
                TAB_VIEW,
                scroll,
                Style::TABS,
            ),
            MenuView::Tools => VBar::new(
                [1875.0, 100.0, 20.0, TAB_VIEW],
                TOOLS_CONTENT,
                TAB_VIEW,
                scroll,
                Style::TABS,
            ),
            // The Settings pages (`PagesPanels/<page>/Scroll View`: a view 920 high, the bar 20 wide, 17 short): the content is what the captures
            // measured for the Graphics (1035), Game (1415) and Hotkeys (1384.8) pages.
            MenuView::Settings => VBar::new(
                [1254.3, 80.0, 20.0, 903.0],
                match self.settings_tab {
                    0 => 1035.0 + self.sub_open_height(),
                    1 => 1415.0,
                    // The Calibration and Simulation pages fit their view.
                    crate::settings_pages::CALIBRATION_TAB
                    | crate::settings_pages::SIMULATION_TAB => 920.0,
                    _ => 1384.8,
                },
                920.0,
                scroll,
                Style::SAVES,
            ),
            _ => return None,
        };
        // The view of another canvas: the bar stays on its right edge and as long as the view's change says (the content is what it was).
        bar.track = [
            bar.track[0] + dx + dw,
            bar.track[1] + dy,
            bar.track[2],
            bar.track[3] + dh,
        ];
        bar.view += dh;
        bar.visible().then_some(bar)
    }

    /// Whether the scrollbar's handle is held.
    #[must_use]
    pub fn bar_dragging(&self) -> bool {
        self.bar_grab.is_some()
    }

    /// The held button moves the handle (`point` in the window's pixels, `width` x `height` its size): true when the list scrolled.
    pub fn bar_drag_move(&mut self, point: Vec2, width: f32, height: f32) -> bool {
        let (Some(grab), Some(bar)) = (self.bar_grab, self.list_bar()) else {
            return false;
        };
        let scale = crate::ui::UiFrame::scaler(width, height).max(f32::EPSILON);
        let scroll = bar.scroll_for_handle_top(point.y / scale - grab);
        let moved = (scroll - self.list_scroll()).abs() > f32::EPSILON;
        *self.scroll_slot() = scroll;
        moved
    }

    /// A press on a screen that scrolls waits for its release (a drag moves the content, a still press is the click): true when it was held back.
    pub fn press_hold(&mut self, point: Vec2, width: f32, height: f32) -> bool {
        if self.dropdown.is_some() || self.editor.is_some() {
            return false;
        }
        let Some(bar) = self.list_bar() else {
            return false;
        };
        let scale = crate::ui::UiFrame::scaler(width, height).max(f32::EPSILON);
        let track = bar.track;
        let (x, y) = (point.x / scale, point.y / scale);
        if x >= track[0] - 4.0
            && x <= track[0] + track[2] + 4.0
            && y >= track[1]
            && y <= track[1] + track[3]
        {
            return false;
        }
        self.inertia = 0.0;
        self.content_drag = Some((Vec2::new(x, y), self.list_scroll(), false));
        true
    }

    /// The held button moves the content once it has gone past the drag threshold (rubber band past the ends); true when the list moved.
    pub fn content_drag_move(&mut self, point: Vec2, width: f32, height: f32, dt: f32) -> bool {
        let Some((start, start_scroll, moved)) = self.content_drag else {
            return false;
        };
        let scale = crate::ui::UiFrame::scaler(width, height).max(f32::EPSILON);
        let dy = point.y / scale - start.y;
        let moved = moved || dy.abs() > 10.0;
        self.content_drag = Some((start, start_scroll, moved));
        if !moved {
            return false;
        }
        let max = self.scroll_max();
        let wanted = start_scroll - dy;
        let over = if wanted < 0.0 {
            wanted
        } else if wanted > max {
            wanted - max
        } else {
            0.0
        };
        let view = 946.0 + self.list_delta()[3];
        let place = wanted.clamp(0.0, max)
            + if over == 0.0 {
                0.0
            } else {
                (1.0 - 1.0 / (over.abs() * 0.55 / view + 1.0)) * view * over.signum()
            };
        let before = self.list_scroll();
        *self.scroll_slot() = place;
        self.inertia = self.inertia * 0.5 + (place - before) / dt.max(1e-4) * 0.5;
        (place - before).abs() > f32::EPSILON
    }

    /// Whether a press is being held back (it may still become a drag or a click).
    #[must_use]
    pub fn content_dragging(&self) -> bool {
        self.content_drag.is_some()
    }

    /// The button was let go: the press point when it was a click (nothing moved), `None` after a drag (the content keeps moving).
    pub fn content_release(&mut self, width: f32, height: f32) -> Option<Vec2> {
        let (start, _, moved) = self.content_drag.take()?;
        if moved {
            return None;
        }
        self.inertia = 0.0;
        let scale = crate::ui::UiFrame::scaler(width, height).max(f32::EPSILON);
        Some(start * scale)
    }

    /// The button was let go: the handle is not held any more.
    pub fn bar_release(&mut self) {
        self.bar_grab = None;
    }

    /// Whether a press at `point` (menu pixels) lands on a slider of the current screen (a Settings row's or a TPS one). The slider takes
    /// such a press at once and holds it (`Slider.OnPointerDown`, then `OnDrag` until the button is let go), where a press elsewhere on a
    /// scrolling page waits for its release (a drag of the page, or a click).
    #[must_use]
    pub fn slider_under(
        &self,
        ui: &UiAssets,
        fonts: &mut FontSet,
        width: f32,
        height: f32,
        runtime: Option<&RuntimeUi>,
        point: Vec2,
    ) -> bool {
        if matches!(self.view, MenuView::Main | MenuView::Loading)
            || self.dropdown.is_some()
            || self.editor.is_some()
        {
            return false;
        }
        let frame = self.build_frame(ui, fonts, width, height, runtime);
        matches!(
            frame.action_at(point),
            Some(crate::ui::UiAction::Menu(
                crate::ui::MenuCommand::SettingSlide(..)
                    | crate::ui::MenuCommand::TpsSlide(..)
                    | crate::ui::MenuCommand::ColorPickerSv(..)
                    | crate::ui::MenuCommand::ColorPickerHue(..)
                    | crate::ui::MenuCommand::ColorPickerAlpha(..)
            ))
        )
    }

    /// Whether a slider is held.
    #[must_use]
    pub fn slider_dragging(&self) -> bool {
        self.slider_drag.is_some()
    }

    /// The held slider follows the pointer (`point` in menu pixels, like a click): true when its value changed, so the screen has to be
    /// drawn again. The pointer may leave the slider and its row, the value stays at the track's ends (`Slider.UpdateDrag` clamps).
    pub fn slider_drag_move(&mut self, point: Vec2) -> bool {
        let Some(slider) = self.slider_drag else {
            return false;
        };
        match slider {
            HeldSlider::Setting(index, x0, x1, grab) => {
                let span = f32::from(x1) - f32::from(x0);
                span > 0.0
                    && self
                        .user_settings
                        .set_fraction(usize::from(index), (point.x - grab - f32::from(x0)) / span)
            }
            HeldSlider::Tps(index, x0, x1, grab) => {
                let span = f32::from(x1) - f32::from(x0);
                if span <= 0.0 {
                    return false;
                }
                let index = usize::from(index).min(4);
                let before = self.tps_values[index];
                self.tps_set_fraction(index, (point.x - grab - f32::from(x0)) / span);
                self.tps_values[index] != before
            }
            HeldSlider::ColorSv(x0, y0, x1, y1) => {
                let w = f32::from(x1) - f32::from(x0);
                let h = f32::from(y1) - f32::from(y0);
                w > 0.0
                    && h > 0.0
                    && self.color_picker.as_mut().is_some_and(|picker| {
                        picker.set_sv(
                            (point.x - f32::from(x0)) / w,
                            1.0 - (point.y - f32::from(y0)) / h,
                        )
                    })
            }
            HeldSlider::ColorHue(y0, y1) => {
                let h = f32::from(y1) - f32::from(y0);
                h > 0.0
                    && self.color_picker.as_mut().is_some_and(|picker| {
                        picker.set_hue_fraction((point.y - f32::from(y0)) / h)
                    })
            }
            HeldSlider::ColorAlpha(x0, x1) => {
                let w = f32::from(x1) - f32::from(x0);
                w > 0.0
                    && self.color_picker.as_mut().is_some_and(|picker| {
                        picker.set_alpha_fraction((point.x - f32::from(x0)) / w)
                    })
            }
        }
    }

    /// The open colour picker modal, if any.
    #[must_use]
    pub fn color_picker(&self) -> Option<&ColorPickerState> {
        self.color_picker.as_ref()
    }

    /// Whether the colour picker modal is currently open.
    #[must_use]
    pub fn color_picker_open(&self) -> bool {
        self.color_picker.is_some()
    }

    /// Types a character into the colour picker's hex input box when focused.
    pub fn color_picker_type(&mut self, ch: char) -> bool {
        self.color_picker
            .as_mut()
            .is_some_and(|picker| picker.push_hex_char(ch))
    }

    /// Removes the last character from the colour picker's hex input box when focused.
    pub fn color_picker_backspace(&mut self) -> bool {
        self.color_picker
            .as_mut()
            .is_some_and(ColorPickerState::pop_hex_char)
    }

    /// Applies the colour picker's value to `UserSettings` and closes the modal (`SettingsColorPicker.Submit`).
    pub fn color_picker_submit(&mut self) -> bool {
        let Some(picker) = self.color_picker.take() else {
            return false;
        };
        self.slider_drag = None;
        self.user_settings.set(
            picker.setting_index,
            crate::user_settings::Value::Color(picker.current_rgba()),
        );
        true
    }

    /// Discards the colour picker edits, restoring the previous value and closing the modal (`SettingsColorPicker.Cancel`).
    pub fn color_picker_cancel(&mut self) -> bool {
        if self.color_picker.take().is_none() {
            return false;
        }
        self.slider_drag = None;
        true
    }

    /// The button was let go: no slider is held any more.
    pub fn slider_release(&mut self) {
        self.slider_drag = None;
    }

    /// A new press means the button was let go outside the window: the held sliders (settings and Scenario Editor) let go.
    pub fn release_stale_sliders(&mut self) {
        self.slider_release();
        self.editor_release();
    }

    /// What one wheel notch moves a list of the current screen: the `ScrollRect.scrollSensitivity` of its prefab (100 for the scenario,
    /// save and template lists and the settings pages, 35 for the Tools and Credits tabs).
    #[must_use]
    pub fn wheel_step(&self) -> f32 {
        match self.view {
            MenuView::Tools | MenuView::Credits => 35.0,
            _ => 100.0,
        }
    }

    /// Scrolls the scenario/save list by `delta` reference px.
    pub fn scroll_list(&mut self, delta: f32) {
        // An open dropdown list takes the wheel.
        if let Some(open) = self.dropdown.as_mut() {
            open.wheel(-delta / 70.0);
            return;
        }
        if let Some(editor) = self.editor.as_deref_mut()
            && self.view == MenuView::ScenarioEditor
        {
            editor.scroll_by(delta);
            return;
        }
        let max = self.scroll_max();
        // `ScrollRect` with the elastic movement type: the wheel may push the content past its ends (`OnScroll` does not clamp it) and
        // [`MenuState::spring`] pulls it back.
        let slot = self.scroll_slot();
        let overshoot = if max > 0.0 { ELASTIC_LIMIT } else { 0.0 };
        *slot = (*slot + delta).clamp(-overshoot, max + overshoot);
    }

    /// How far the list of the current screen scrolls.
    pub(super) fn scroll_max(&self) -> f32 {
        let rows = self.visible_entries().len().max(self.saves.len()) as f32;
        if let Some(bar) = self.list_bar() {
            // The scenario, Load Game and Library lists and the Settings pages scroll as far as their scrollbar says.
            bar.max_scroll()
        } else if matches!(
            self.view,
            MenuView::LoadGame | MenuView::NewGame | MenuView::Library | MenuView::Settings
        ) {
            0.0
        } else {
            (rows * 70.0 - 946.0 - self.list_delta()[3]).max(0.0)
        }
    }

    /// `ScrollRect.LateUpdate` for the elastic movement: a list past its end is pulled back by `SmoothDamp` with the prefab's `elasticity` (Unity's
    /// default 0.1) as its smooth time.
    pub fn spring(&mut self, dt: f32) {
        let max = self.scroll_max();
        if self.content_drag.is_some() {
            return;
        }
        if self.inertia.abs() > 1.0 {
            let place = *self.scroll_slot();
            if place >= 0.0 && place <= max {
                *self.scroll_slot() = place + self.inertia * dt;
                self.inertia *= 0.135_f32.powf(dt);
                let now = *self.scroll_slot();
                if now < 0.0 || now > max {
                    self.scroll_speed = self.inertia;
                    self.inertia = 0.0;
                }
                return;
            }
        }
        self.inertia = 0.0;
        let place = *self.scroll_slot();
        let target = place.clamp(0.0, max);
        if (place - target).abs() < 0.01 {
            *self.scroll_slot() = target;
            self.scroll_speed = 0.0;
            return;
        }
        let omega = 2.0 / ELASTICITY;
        let x = omega * dt;
        let exp = 1.0 / (1.0 + x + 0.48 * x * x + 0.235 * x * x * x);
        let change = place - target;
        let temp = (self.scroll_speed + omega * change) * dt;
        self.scroll_speed = (self.scroll_speed - omega * temp) * exp;
        *self.scroll_slot() = target + (change + temp) * exp;
    }

    /// Ends the elastic overshoot at once (the list rests at its end).
    #[allow(dead_code)]
    pub fn settle_scroll(&mut self) {
        let max = self.scroll_max();
        let slot = self.scroll_slot();
        *slot = slot.clamp(0.0, max);
        self.scroll_speed = 0.0;
    }

    /// Dropdown labels of the five scenario modifiers (size, biomass density,
    /// fertility, radioactivity, bibite limit).
    #[must_use]
    pub fn modifier_labels(&self) -> [&'static str; 5] {
        [
            NEWGAME_SIZE_OPTIONS[self.newgame_options[0]],
            NEWGAME_BIOMASS_OPTIONS[self.newgame_options[1]],
            NEWGAME_FERTILITY_OPTIONS[self.newgame_options[2]],
            NEWGAME_RADIO_OPTIONS[self.newgame_options[3]],
            NEWGAME_LIMIT_OPTIONS[self.newgame_options[4]],
        ]
    }

    /// Option lists of the five modifiers.
    #[must_use]
    pub fn modifier_options(index: usize) -> &'static [&'static str] {
        match index {
            0 => &NEWGAME_SIZE_OPTIONS,
            1 => &NEWGAME_BIOMASS_OPTIONS,
            2 => &NEWGAME_FERTILITY_OPTIONS,
            3 => &NEWGAME_RADIO_OPTIONS,
            _ => &NEWGAME_LIMIT_OPTIONS,
        }
    }

    /// The items of a New Game modifier's list. The first three are `FloatSettingDropdown`s over the
    /// scenario settings' landmarks: the item's tooltip is "Setting name: Landmark" over the value
    /// (the landmark's own text for "Sterile"). Radioactivity and the limit are `EnumDropdown`s:
    /// their items have no tooltip.
    #[must_use]
    pub fn modifier_choices(index: usize) -> Vec<crate::dropdown::Choice> {
        use crate::dropdown::Choice;
        // `ScenarioIndependentSettings`: the setting's `Name`, `precision`, `units` and landmarks.
        let (name, precision, units, values): (&str, i32, &str, &[f32]) = match index {
            0 => ("Size of the Simulation Area", 2, " u", &NEWGAME_SIZE_VALUES),
            1 => (
                "Global Biomass Density",
                1,
                " E/u²",
                &NEWGAME_BIOMASS_VALUES,
            ),
            2 => ("Global Fertility", 1, " E/u²s", &NEWGAME_FERTILITY_VALUES),
            _ => {
                return Self::modifier_options(index)
                    .iter()
                    .map(|label| Choice::plain(*label))
                    .collect();
            }
        };
        Self::modifier_options(index)
            .iter()
            .zip(values)
            .enumerate()
            .map(|(at, (label, value))| {
                let text =
                    (index == 2 && at == 0).then_some("No Growth at all (or very close to none)");
                Choice::of_landmark(name, *label, *value, precision, units, text)
            })
            .collect()
    }

    /// The open dropdown list, if any.
    #[must_use]
    #[cfg(test)]
    pub fn dropdown_list(&self) -> Option<&crate::dropdown::Open> {
        self.dropdown.as_ref()
    }

    /// Tells the menu where the pointer is (screen px), so the open list can light its row.
    /// Returns whether that changes what is drawn.
    pub fn set_cursor(&mut self, cursor: Vec2) -> bool {
        let moved = cursor != self.cursor;
        self.cursor = cursor;
        moved && self.dropdown.is_some()
    }

    /// The options, the current choice and the look of the list of dropdown `target`.
    #[must_use]
    pub fn dropdown_choices(
        &self,
        target: crate::ui::DropdownTarget,
    ) -> Option<(Vec<crate::dropdown::Choice>, usize, crate::dropdown::Style)> {
        use crate::dropdown::{Choice, ROBOTO_LARGE};
        use crate::ui::DropdownTarget;
        match target {
            DropdownTarget::Modifier(index) => {
                let slot = usize::from(index).min(4);
                Some((
                    Self::modifier_choices(slot),
                    self.newgame_options[slot],
                    ROBOTO_LARGE,
                ))
            }
            DropdownTarget::Setting(index) => {
                let index = usize::from(index);
                let labels = crate::user_settings::UserSettings::choice_labels(index)?;
                let landmarks = crate::user_settings::UserSettings::landmark_values(index);
                let name = crate::user_settings::DEFS[index].label;
                Some((
                    labels
                        .iter()
                        .enumerate()
                        .map(|(at, label)| match landmarks {
                            // `NumericSettingDropdown.OnItemHovered`.
                            Some((values, precision, units)) => Choice::of_landmark(
                                name, *label, values[at], precision, units, None,
                            ),
                            None => Choice::plain(*label),
                        })
                        .collect(),
                    self.user_settings.current_choice(index)?,
                    ROBOTO_LARGE,
                ))
            }
            DropdownTarget::Zone(..)
            | DropdownTarget::Bibite(..)
            | DropdownTarget::AnimatorPreset
            | DropdownTarget::AnimatorBase(_)
            | DropdownTarget::AnimatorInterpolation(_) => {
                self.editor.as_deref()?.dropdown_choices(target)
            }
            _ => None,
        }
    }

    /// `TMP_Dropdown.Show`: the list of `target` hangs under the dropdown at `anchor` (reference px);
    /// clicking the dropdown of the open list closes it.
    pub fn open_dropdown_list(&mut self, target: crate::ui::DropdownTarget, anchor: [f32; 4]) {
        if self
            .dropdown
            .as_ref()
            .is_some_and(|open| open.target == target)
        {
            self.dropdown = None;
            return;
        }
        self.dropdown = self
            .dropdown_choices(target)
            .map(|(choices, selected, style)| {
                crate::dropdown::Open::new(target, anchor, choices, selected, style)
            });
    }

    /// A pick in the open list: the control takes the option and the list closes.
    pub fn pick_dropdown_list(&mut self, index: usize) {
        use crate::ui::DropdownTarget;
        let Some(open) = self.dropdown.take() else {
            return;
        };
        if index >= open.choices.len() {
            return;
        }
        match open.target {
            DropdownTarget::Modifier(slot) => {
                let slot = usize::from(slot).min(4);
                self.newgame_options[slot] = index;
                self.newgame_dirty[slot] = true;
            }
            DropdownTarget::Setting(row) => {
                self.user_settings.pick_choice(usize::from(row), index);
            }
            DropdownTarget::Zone(..)
            | DropdownTarget::Bibite(..)
            | DropdownTarget::AnimatorPreset
            | DropdownTarget::AnimatorBase(_)
            | DropdownTarget::AnimatorInterpolation(_) => {
                if let Some(editor) = self.editor.as_deref_mut() {
                    editor.pick_dropdown(open.target, index);
                }
            }
            _ => {}
        }
    }

    /// Whether "include autosaves" is checked in the Load Game panel.
    #[must_use]
    pub fn include_autosaves(&self) -> bool {
        self.include_autosaves
    }

    /// Selected row of the Load Game list.
    #[must_use]
    pub fn selected_save(&self) -> Option<usize> {
        self.selected_save
    }

    /// Best stored result of the selected challenge (`score`, `stars`, champion).
    #[must_use]
    pub fn challenge_best(&self) -> Option<&(f32, u8, String)> {
        self.challenge_best.as_ref()
    }

    pub(super) fn select_first_visible(&mut self) {
        let first = self.visible_entries().first().copied();
        self.select_entry(first);
    }

    /// `ScenarioSelectorPanel.SelectScenarioItem`: selects a card and mirrors the
    /// scenario's settings into the modifier dropdowns.
    pub fn select_entry(&mut self, index: Option<usize>) {
        self.selected_entry = index;
        self.dropdown = None;
        self.challenge_best = None;
        // `DeserializeScenario` loads the settings the scenario file defines over the
        // panel's values (official 0.6 scenarios define none of the TPS settings).
        if let Some(entry) = index.and_then(|i| self.scenario_entries.get(i))
            && let Ok(defined) =
                bibites_io::bundle::scenario_defined_numbers(&entry.path, &TPS_SETTING_KEYS)
        {
            for (slot, value) in self.tps_values.iter_mut().zip(defined) {
                if let Some(value) = value {
                    *slot = value.round() as i32;
                }
            }
        }
        self.newgame_scenario = index;
        self.selected_preview = None;
        self.newgame_dirty = [false; 5];
        let Some(entry) = index.and_then(|i| self.scenario_entries.get(i)) else {
            return;
        };
        self.selected_preview = entry
            .preview_png
            .as_ref()
            .and_then(|bytes| crate::ui::decode_png_bytes(bytes).ok())
            .map(std::sync::Arc::new);
        if let Ok(bundle) = bibites_io::load_scenario_bundle(&entry.path) {
            let settings = bibites_io::world::scenario_effective_settings(&bundle, None);
            use bibites_core::settings::SettingValue;
            let float = |value: Option<SettingValue>| match value {
                Some(SettingValue::Float(value)) => Some(value),
                Some(SettingValue::Int(value)) => Some(value as f32),
                _ => None,
            };
            if let Some(size) = float(settings.independents.get_by_key("SimulationSize")) {
                self.newgame_options[0] = nearest_index(&NEWGAME_SIZE_VALUES, size);
            }
            if let Some(density) = float(settings.independents.get_by_key("biomassDensity")) {
                self.newgame_options[1] = nearest_index(&NEWGAME_BIOMASS_VALUES, density);
            }
            if let Some(fertility) = float(settings.independents.get_by_key("pelletGrowth")) {
                self.newgame_options[2] = nearest_index(&NEWGAME_FERTILITY_VALUES, fertility);
            }
            if let Some(chance) = float(settings.scenario.get_by_key("backgroundMutationChance")) {
                let chances: Vec<f32> = NEWGAME_RADIO_LEVELS.iter().map(|level| level.0).collect();
                self.newgame_options[3] = nearest_index(&chances, chance);
            }
            let limited = matches!(
                settings.independents.get_by_key("limitBibiteBirth"),
                Some(SettingValue::Bool(true))
            );
            self.newgame_options[4] = if limited {
                match float(settings.independents.get_by_key("bibiteLimit")) {
                    Some(limit) => nearest_index(&[50.0, 100.0, 200.0, 500.0], limit),
                    None => 4,
                }
            } else {
                4
            };
        }
        if entry.is_challenge {
            let name = entry.name.clone();
            // Results are recorded in the viewer's own storage (`App::storage`); the
            // installed game's stored bests count too.
            let paths = bibites_io::storage::StoragePaths::default_local();
            let high_is_better = bibites_io::load_scenario_bundle(&entry.path)
                .ok()
                .and_then(|bundle| bundle.settings_file.challenge)
                .is_none_or(|challenge| challenge.high_score_is_better);
            if let Ok(Some(best)) = bibites_io::storage::challenge_high_score_with_prefs(
                &paths,
                &name,
                bibites_io::prefs::GamePrefs::global(),
                high_is_better,
            ) {
                self.challenge_best = Some((
                    best.score.unwrap_or(f32::NAN),
                    best.stars,
                    best.champion_name,
                ));
            }
        }
    }

    /// Executes a command emitted by a native menu panel.
    pub fn menu_command(&mut self, command: crate::ui::MenuCommand) -> MenuAction {
        use crate::ui::MenuCommand;
        match command {
            MenuCommand::Back => {
                if self.pick.is_some() {
                    self.cancel_pick();
                } else {
                    self.back_to_main();
                }
                MenuAction::None
            }
            MenuCommand::ToggleChallenges => {
                self.showing_challenges = !self.showing_challenges;
                // `SwitchList(false)` forgets the champion (`selectedChampion = null`); `SwitchList(true)` leaves it.
                if self.showing_challenges {
                    self.champion = None;
                }
                self.select_first_visible();
                MenuAction::None
            }
            // The challenge list has no scenario modifiers (`ParametersPanel` is `showWithScenarios`): no "Start Simulation" there.
            MenuCommand::StartSimulation if self.showing_challenges => MenuAction::None,
            MenuCommand::SelectChampion if self.showing_challenges => {
                self.begin_pick(TemplatePick::Champion);
                MenuAction::None
            }
            MenuCommand::SelectChampion => MenuAction::None,
            MenuCommand::StartChallenge(as_challenge) => self.start_challenge(as_challenge),
            MenuCommand::SelectScenario(row) => {
                let entry = self.visible_entries().get(usize::from(row)).copied();
                self.select_entry(entry);
                MenuAction::None
            }
            MenuCommand::StartSimulation => {
                if self.selected_entry.is_none() {
                    self.status = "No scenario selected".to_owned();
                    return MenuAction::None;
                }
                self.generate_newgame()
            }
            MenuCommand::TpsSettings => {
                self.tps_open = !self.tps_open;
                self.dropdown = None;
                MenuAction::None
            }
            MenuCommand::TpsSlide(..) => MenuAction::None, // applied by `click_native`
            MenuCommand::TpsReset(index) => {
                let index = usize::from(index).min(4);
                self.tps_values[index] = self.user_settings.tps_defaults()[index];
                MenuAction::None
            }
            MenuCommand::TpsSaveDefault => {
                self.user_settings.set_tps_defaults(self.tps_values);
                MenuAction::None
            }
            // `ScenarioSelectorPanel.OpenSaveFolder`: the scenarios of the folder that receives the saves (the list reads them all).
            MenuCommand::OpenFolder => {
                let folder = self.data_folder_in_use("Scenarios");
                self.open_folder(folder, "Scenarios folder not found");
                MenuAction::None
            }
            MenuCommand::SelectSave(row) => {
                if usize::from(row) < self.saves.len() {
                    self.select_save(Some(usize::from(row)));
                }
                MenuAction::None
            }
            MenuCommand::ListBarHandle => MenuAction::None,
            MenuCommand::ListBarPage(direction) => {
                if let Some(bar) = self.list_bar() {
                    *self.scroll_slot() = bar.paged(f32::from(direction));
                }
                MenuAction::None
            }
            MenuCommand::LoadSelected => match self.selected_save {
                Some(index) => self.start_save(index),
                None => {
                    self.status = "Select a save first".to_owned();
                    MenuAction::None
                }
            },
            MenuCommand::ToggleAutosaves => {
                self.include_autosaves = !self.include_autosaves;
                // The checkbox is the user setting `IncludeAutoSavesInLoadPanel`.
                if let Some(index) = crate::user_settings::index_of("Include autosaves")
                    && self.user_settings.flag("Include autosaves") != self.include_autosaves
                {
                    self.user_settings.toggle(index);
                }
                self.reload_saves();
                self.report_corrupted_saves();
                MenuAction::None
            }
            MenuCommand::DeleteSave => {
                if self.selected_save.is_none() {
                    return MenuAction::None;
                }
                // `PopupManager.DisplayActionWarning`: once "do not show again" was ticked the
                // save goes at once.
                if self.warning_off(crate::warnings::ActionWarning::DeleteSaveFile) {
                    self.delete_selected_save_file();
                } else {
                    self.confirm_delete = true;
                    self.confirm_checked = false;
                }
                MenuAction::None
            }
            MenuCommand::ConfirmDelete(yes) => {
                let ticked = std::mem::take(&mut self.confirm_checked);
                self.confirm_delete = false;
                if yes {
                    // `WarningHandle.Dismiss`: a ticked box switches the warning off for good.
                    if ticked {
                        self.user_settings
                            .set_warning_off(crate::warnings::ActionWarning::DeleteSaveFile, true);
                    }
                    self.delete_selected_save_file();
                }
                MenuAction::None
            }
            MenuCommand::DismissError => {
                if !self.errors.is_empty() {
                    self.errors.remove(0);
                }
                MenuAction::None
            }
            MenuCommand::ToggleDoNotShowAgain => {
                if self.confirm_delete || self.confirm_library_delete || self.start_warning_up() {
                    self.confirm_checked = !self.confirm_checked;
                }
                MenuAction::None
            }
            // `BibiteTemplateSelectorPanel.OpenTab`: only the shown list changes, the selected
            // bibite stays.
            MenuCommand::LibraryTab(tab) => {
                self.library_tab = tab.min(1);
                self.scrolls[scroll_index(MenuView::Library)] = 0.0;
                MenuAction::None
            }
            MenuCommand::LibraryReload => {
                self.reload_library();
                MenuAction::None
            }
            // `OpenSaveFolder`: the `Bibites` folder in the explorer.
            MenuCommand::LibraryOpenFolder => {
                let folder = self
                    .library_root
                    .as_ref()
                    .map(|root| root.join("Bibites"))
                    .filter(|path| path.is_dir());
                self.open_folder(folder, "Bibites folder not found");
                MenuAction::None
            }
            // `DeleteSelectedAction`: the file-deletion warning asks first, unless it was
            // switched off.
            MenuCommand::LibraryDelete => {
                if !self.library_can_delete() {
                    return MenuAction::None;
                }
                if self.warning_off(crate::warnings::ActionWarning::DeleteBibiteFile) {
                    self.delete_library_entry();
                } else {
                    self.confirm_library_delete = true;
                    self.confirm_checked = false;
                }
                MenuAction::None
            }
            MenuCommand::ConfirmLibraryDelete(yes) => {
                let ticked = std::mem::take(&mut self.confirm_checked);
                self.confirm_library_delete = false;
                if yes {
                    // `WarningHandle.Dismiss`: a ticked box switches the warning off for good.
                    if ticked {
                        self.user_settings.set_warning_off(
                            crate::warnings::ActionWarning::DeleteBibiteFile,
                            true,
                        );
                    }
                    self.delete_library_entry();
                }
                MenuAction::None
            }
            // `UserSettingsManager.ResetAllWarnings`: nothing changes on screen.
            MenuCommand::ResetWarnings => {
                self.user_settings.reset_warnings();
                MenuAction::None
            }
            // The Calibration page's button: the test starts (its line says what it does, or why not), or stops.
            MenuCommand::CalibrationRun => {
                crate::machine_calibration::button_pressed();
                MenuAction::None
            }
            MenuCommand::OpenUrl(which) => {
                if let Some(url) = URLS.get(usize::from(which)) {
                    open_url(url);
                }
                MenuAction::None
            }
            MenuCommand::SelectTemplate(row) => {
                if usize::from(row) < self.templates.len() {
                    self.library_selected = Some(usize::from(row));
                }
                MenuAction::None
            }
            MenuCommand::StartTemplate if self.pick.is_some() => self.finish_pick(),
            // A Library opened without a goal (`OpenWithoutGoals`, `OpenForBibiteEditor`) has "Edit Bibite" as its submit button, which
            // is `EditSelectedBibite`, like the "Edit Button" beside it; "CreateNew" is `OpenEditorForNewBibite` (no submit button).
            MenuCommand::StartTemplate | MenuCommand::EditTemplate => self.edit_selected_template(),
            MenuCommand::NewTemplate => MenuAction::EditTemplate {
                path: None,
                submit: false,
            },
            MenuCommand::MainButton(_) if self.overlay => MenuAction::None,
            MenuCommand::SettingToggle(index) => {
                self.user_settings.toggle(usize::from(index));
                // Switching a master off closes its sub-panel (`SubSettingsGroupHandle.OnMasterToggled`).
                if !self
                    .user_settings
                    .flag(crate::user_settings::DEFS[usize::from(index)].label)
                {
                    self.sub_open.retain(|&master| master != index);
                }
                MenuAction::None
            }
            // The gear (`editSubSettingsButton`) and the panel's close button both flip the sub-panel.
            MenuCommand::SettingSub(master) => {
                if let Some(at) = self.sub_open.iter().position(|&open| open == master) {
                    self.sub_open.remove(at);
                } else if crate::user_settings::sub_group_rows(usize::from(master)).is_some() {
                    self.sub_open.push(master);
                }
                MenuAction::None
            }
            MenuCommand::SettingSubReset(master) => {
                self.user_settings.reset_group(usize::from(master));
                self.sub_open.retain(|&open| {
                    open != master
                        || self
                            .user_settings
                            .flag(crate::user_settings::DEFS[usize::from(master)].label)
                });
                MenuAction::None
            }
            MenuCommand::SettingReset(index) => {
                self.user_settings.reset(usize::from(index));
                MenuAction::None
            }
            MenuCommand::SettingSlide(index, x0, x1) => {
                // The pointer position is applied by `click_native` (it knows the click).
                let _ = (index, x0, x1);
                MenuAction::None
            }
            MenuCommand::SettingColorOpen(index) => {
                let idx = usize::from(index);
                if let (Some(allow_alpha), crate::user_settings::Value::Color(color)) = (
                    crate::user_settings::UserSettings::color_allows_alpha(idx),
                    self.user_settings.get(idx),
                ) {
                    self.dropdown = None;
                    self.slider_drag = None;
                    self.color_picker = Some(ColorPickerState::open(idx, color, allow_alpha));
                }
                MenuAction::None
            }
            MenuCommand::ColorPickerSv(..)
            | MenuCommand::ColorPickerHue(..)
            | MenuCommand::ColorPickerAlpha(..)
            | MenuCommand::ColorPickerBlocker => MenuAction::None,
            MenuCommand::ColorPickerHexFocus => {
                if let Some(picker) = self.color_picker.as_mut() {
                    picker.hex_focused = true;
                }
                MenuAction::None
            }
            MenuCommand::ColorPickerSubmit => {
                self.color_picker_submit();
                MenuAction::None
            }
            MenuCommand::ColorPickerCancel => {
                self.color_picker_cancel();
                MenuAction::None
            }
            MenuCommand::SettingsTab(tab) => {
                self.settings_tab = tab.min(crate::settings_pages::SIMULATION_TAB);
                self.scrolls[scroll_index(MenuView::Settings)] = 0.0;
                MenuAction::None
            }
            MenuCommand::MainButton(index) => {
                self.view = MenuView::Main;
                self.selected = usize::from(index);
                self.activate()
            }
            MenuCommand::NewScenario => {
                self.open_editor(true);
                MenuAction::None
            }
            MenuCommand::EditScenario => {
                self.open_editor(false);
                MenuAction::None
            }
            MenuCommand::EditorStart
            | MenuCommand::EditorBack
            | MenuCommand::EditorSave
            | MenuCommand::EditorAnswer(_)
            | MenuCommand::EditorFocus(_)
            | MenuCommand::EditorRefreshPreview
            | MenuCommand::EditorAdd(_)
            | MenuCommand::EditorChallenge(_)
            | MenuCommand::EditorDelete(..)
            | MenuCommand::EditorClear(_) => self.editor_command(command),
            MenuCommand::Unavailable(which) => {
                self.status = match which {
                    0 => "Creating scenarios needs the scenario editor (not available yet)",
                    1 => "Editing scenarios needs the scenario editor (not available yet)",
                    2 => "Challenges need a champion picker (not available yet)",
                    3 => "Importing saves is not available yet",
                    4 => "Changing this setting is not available yet",
                    5 => "The sprite editor is not available",
                    6 => "Warnings reset",
                    7 => "The Patreon simulation is not available",
                    _ => "Not available yet",
                }
                .to_owned();
                MenuAction::None
            }
            MenuCommand::OpenSavesFolder => {
                let folder = self.saves_folder();
                self.open_folder(folder, "Saves folder not found");
                MenuAction::None
            }
        }
    }
}

/// A throwaway game data folder for the Library tests: two templates (`mine` and the official
/// one) and one saved bibite. The caller removes it.
#[cfg(test)]
pub(crate) fn throwaway_library(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("rustibites-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let templates = root.join("Bibites").join("Templates");
    std::fs::create_dir_all(&templates).expect("temp dirs");
    let template = |official: bool| {
        format!(
            r#"{{"name":"x","description":"d","version":"0.6.3.1","isOfficial":{official},"nodes":[],"synapses":[]}}"#
        )
    };
    std::fs::write(templates.join("mine.bb8template"), template(false)).expect("mine");
    std::fs::write(templates.join("official.bb8template"), template(true)).expect("official");
    std::fs::write(
        root.join("Bibites").join("saved.bb8"),
        r#"{"desc":"s","version":"0.6.3.1","brain":{"Nodes":[],"Synapses":[]}}"#,
    )
    .expect("saved");
    root
}

/// The size of the Library's picture box (`BodyPreview/BackGround`: 695.2 x 400 less 12 on each side).
pub const LIBRARY_PICTURE: (f32, f32) = (671.2, 376.0);

/// `ScrollRect.elasticity` (Unity's default; the prefab's value was not read) and how far the wheel can push a list past its end.
pub(super) const ELASTICITY: f32 = 0.1;
pub(super) const ELASTIC_LIMIT: f32 = 150.0;

/// How many lists and tabs keep a scroll place of their own (`scroll_index`).
pub(super) const SCROLL_VIEWS: usize = 7;

/// The place of a view's scroll offset in `MenuState::scrolls`: the lists and tabs that scroll each have their own (the other screens share the last).
pub(super) fn scroll_index(view: MenuView) -> usize {
    match view {
        MenuView::NewGame => 0,
        MenuView::LoadGame => 1,
        MenuView::Library => 2,
        MenuView::Settings => 3,
        MenuView::Credits => 4,
        MenuView::Tools => 5,
        _ => 6,
    }
}

/// How far down the Credits tab opens: its prefab stores the `Content` 622.96 down (nearly the end of the 631.57 there are: the team, the thanks).
pub const CREDITS_START_SCROLL: f32 = 622.96;

/// The height of the Credits tab's content (`ContentSizeFitter`: the preferred height of its layout group).
pub const CREDITS_CONTENT: f32 = 1586.57;
/// The height of the Additional Tools tab's content (its Steam Workshop section is inactive, so it is not in the layout).
pub const TOOLS_CONTENT: f32 = 1028.32;
/// The height of the view of both tabs (`Viewport`: the tab less its title).
pub const TAB_VIEW: f32 = 955.0;

/// The links of `URLManager` (`Application.OpenURL`), by the index `MenuCommand::OpenUrl` carries: the wiki, the research Discord, the Patreon page, Reddit,
/// Twitter, BlueSky and YouTube.
pub const URLS: [&str; 7] = [
    "https://the-bibites.fandom.com/wiki/",
    "https://discord.gg/zTpMQrVER6",
    "https://www.patreon.com/leocaussan",
    "https://www.reddit.com/r/TheBibites/",
    "https://twitter.com/TBibites",
    "https://bsky.app/profile/leocaussan.bsky.social",
    "https://www.youtube.com/channel/UCjJEUMnBFHOP2zpBc7vCnsA",
];

/// `Application.OpenURL`: the page opens in the default browser (the tests open nothing).
pub(super) fn open_url(url: &str) {
    #[cfg(not(test))]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(test)]
    let _ = url;
}

pub(super) const NEWGAME_SIZE_OPTIONS: [&str; 8] = [
    "Smallest", "Small", "Normal", "Bigger", "Large", "Larger", "Enormous", "Gigantic",
];
pub(super) const NEWGAME_BIOMASS_OPTIONS: [&str; 9] = [
    "Barren", "Sparser", "Sparse", "Low", "Normal", "High", "Dense", "Denser", "Packed",
];
pub(super) const NEWGAME_FERTILITY_OPTIONS: [&str; 7] = [
    "Sterile",
    "Arid",
    "Low",
    "Normal",
    "High",
    "Lush",
    "Overgrown",
];
pub(super) const NEWGAME_RADIO_OPTIONS: [&str; 6] =
    ["None", "Lower", "Low", "Normal", "Severe", "Extreme"];
pub(super) const NEWGAME_LIMIT_OPTIONS: [&str; 5] =
    ["Fifty", "One Hundred", "Two Hundred", "Five Hundred", "No"];
pub(super) const NEWGAME_OPTION_COUNTS: [usize; 5] = [8, 9, 7, 6, 5];
// Absolute landmark values from `ScenarioIndependentSettings.cs:30-88`
// (`simulationSize`, `biomassDensity`, `pelletGrowth` landmarks).
pub(super) const NEWGAME_SIZE_VALUES: [f32; 8] = [
    1000.0, 1500.0, 2000.0, 3500.0, 5000.0, 7500.0, 10000.0, 15000.0,
];
pub(super) const NEWGAME_BIOMASS_VALUES: [f32; 9] = [
    0.00075, 0.001, 0.0025, 0.005, 0.0075, 0.0125, 0.025, 0.05, 0.1,
];
pub(super) const NEWGAME_FERTILITY_VALUES: [f32; 7] = [0.0, 1e-6, 3.5e-6, 1e-5, 2e-5, 5e-5, 1e-4];
/// (backgroundMutationChance, backgroundMutationVariance) per Radioactivity row.
pub(super) const NEWGAME_RADIO_LEVELS: [(f32, f32); 6] = [
    (0.0, 0.0),
    (0.15, 0.01),
    (0.5, 0.015),
    (1.0, 0.025),
    (2.0, 0.075),
    (4.0, 0.15),
];

pub(super) const ACHIEVEMENTS: [&str; 7] = [
    "Bibite 100 children",
    "Bibite 1 day old",
    "Bibite Editor 100",
    "Bibite Einstein",
    "Simulation 1 FPS",
    "Simulation 7 days",
    "User snapshot",
];

pub(super) const TOOLS: [&str; 6] = [
    "The Bibites Wikipedia",
    "Steam Workshop (not available)",
    "Bibite Research Conglomerate (Discord)",
    "The Bibites Patreon",
    "The Custom Sprite Editor",
    "Back to main menu (Esc)",
];

pub(super) const CREDITS: [&str; 6] = [
    "The Bibites: Digital Life",
    "Omnia Studios",
    "Creator & Crazy Scientist: Leo Caussan",
    "Art: Braxiations",
    "Collaborators: Alex Sawyer, PhatSauce, Aleo, Grimmethy",
    "Thanks to all patrons supporting the project",
];

pub(super) fn on_off(value: bool) -> &'static str {
    if value { "On" } else { "Off" }
}

pub(super) fn file_label(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("<world>")
        .to_owned()
}

/// Scans `dir` for scenario `*.zip` files (sorted by name).
#[must_use]
pub fn scan_scenarios(dir: &Path) -> Vec<PathBuf> {
    let mut scenarios: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
        })
        .collect();
    scenarios.sort();
    scenarios
}

/// The game's data folder (`Application.persistentDataPath`), whether or not it exists.
pub(super) fn game_data_root() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")?;
    Some(PathBuf::from(home).join("AppData/LocalLow/The Bibites/The Bibites"))
}

/// The Bibite Library list of a data folder (`FillLists`: templates, then saved bibites).
pub(super) fn list_library_in(root: &Path) -> Vec<bibites_io::storage::LibraryEntry> {
    bibites_io::storage::list_library_entries(&bibites_io::storage::StoragePaths::new(
        root.to_path_buf(),
    ))
}

/// The data folders the Bibite Library lists: the one this port saves to first (`StoragePaths::default_content`: the installed game's folder, or
/// `RUSTIBITES_DATA_DIR` / `./userdata`), then the installed game's own folder when that is another one. The alpha's `Play.bat` keeps what it saves in a
/// `userdata` folder of its own: its Library lists that and, after it, the player's own bibites.
pub(super) fn library_roots() -> Vec<PathBuf> {
    library_roots_of(
        bibites_io::storage::StoragePaths::default_content().root,
        game_data_root(),
    )
}

/// [`library_roots`] for a content folder and the game's folder.
pub(super) fn library_roots_of(content: PathBuf, game: Option<PathBuf>) -> Vec<PathBuf> {
    let mut roots = vec![content];
    if let Some(game) = game
        && !roots.contains(&game)
    {
        roots.push(game);
    }
    roots
}

/// The Library entries of `root` (if any), then of each of `extra`.
pub(super) fn list_library_roots(
    root: Option<&Path>,
    extra: &[PathBuf],
) -> Vec<bibites_io::storage::LibraryEntry> {
    root.into_iter()
        .chain(extra.iter().map(PathBuf::as_path))
        .flat_map(list_library_in)
        .collect()
}

/// The Bibite Library list (`FillLists`: templates, then saved bibites) of the folders the Library lists.
#[must_use]
pub fn list_template_entries() -> Vec<bibites_io::storage::LibraryEntry> {
    let roots = library_roots();
    list_library_roots(
        roots.first().map(PathBuf::as_path),
        roots.get(1..).unwrap_or_default(),
    )
}

/// Loads persisted menu settings (`key=value` lines); `None` if unreadable.
#[must_use]
pub fn load_settings(path: &Path) -> Option<MenuSettings> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut settings = MenuSettings::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let flag = matches!(value.trim(), "1" | "true" | "on");
        match key.trim() {
            "grid" => settings.grid = flag,
            "zones" => settings.zones = flag,
            "pellets" => settings.pellets = flag,
            "pheromones" => settings.pheromones = flag,
            "hud" => settings.hud = flag,
            "sim_tps" => {
                if let Ok(tps) = value.trim().parse::<u32>() {
                    settings.sim_tps = tps.clamp(1, 1000);
                }
            }
            _ => {}
        }
    }
    Some(settings)
}

/// Persists menu settings.
pub fn save_settings(path: &Path, settings: MenuSettings) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let text = format!(
        "grid={}
zones={}
pellets={}
pheromones={}
hud={}
sim_tps={}
",
        u8::from(settings.grid),
        u8::from(settings.zones),
        u8::from(settings.pellets),
        u8::from(settings.pheromones),
        u8::from(settings.hud),
        settings.sim_tps,
    );
    std::fs::write(path, text)
}

/// Scans `dir` for `*.zip` saves, newest first.
#[must_use]
pub fn scan_saves(dir: &Path) -> Vec<PathBuf> {
    scan_saves_with_times(dir)
        .into_iter()
        .map(|(_, path)| path)
        .collect()
}

/// [`scan_saves`] with the time each save was written, which the directory listing already holds.
pub(super) fn scan_saves_with_times(dir: &Path) -> Vec<(std::time::SystemTime, PathBuf)> {
    let mut saves: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let is_zip = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
            if !is_zip {
                return None;
            }
            let modified = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((modified, path))
        })
        .collect();
    saves.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    saves
}

/// The check of the Load list's saves that [`MenuState::report_corrupted_saves`] runs on a thread of its own: the signal to stop it and the
/// unreadable saves it has found so far (path, reason), in the list's order.
#[derive(Debug)]
pub(super) struct SaveCheck {
    pub(super) cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) found: std::sync::mpsc::Receiver<(PathBuf, String)>,
}

/// The check belongs to the menu that started it: a copy of a menu has none running.
#[derive(Debug, Default)]
pub(super) struct SaveCheckSlot(pub(super) Option<SaveCheck>);

impl Clone for SaveCheckSlot {
    fn clone(&self) -> Self {
        Self(None)
    }
}

impl Drop for SaveCheck {
    /// A check that is dropped (replaced by a newer one, or its menu gone because the world it was started for is open) stops its thread at the
    /// next save, instead of reading the rest of 1,500 files beside the game.
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// What a save looked like when it was last read: its size and its time of writing, and the problem found (none for a good one).
pub(super) type SaveVerdict = (u64, std::time::SystemTime, Option<String>);

/// [`bibites_io::storage::save_problem`] for the Load list, remembering the verdict of a save that has not changed (the same size and time of
/// writing) for as long as the program runs: the list of a player with 1,500 autosaves is looked at again and again, and a good file stays good.
pub(crate) fn checked_save_problem(path: &Path) -> Option<String> {
    static VERDICTS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<PathBuf, SaveVerdict>>,
    > = std::sync::OnceLock::new();
    let verdicts = VERDICTS.get_or_init(Default::default);
    let stamp = std::fs::metadata(path)
        .ok()
        .and_then(|metadata| Some((metadata.len(), metadata.modified().ok()?)));
    if let Some((len, modified)) = stamp
        && let Ok(known) = verdicts.lock()
        && let Some((known_len, known_modified, problem)) = known.get(path)
        && (*known_len, *known_modified) == (len, modified)
    {
        return problem.clone();
    }
    let problem = bibites_io::storage::save_problem(path);
    if let Some((len, modified)) = stamp
        && let Ok(mut known) = verdicts.lock()
    {
        known.insert(path.to_path_buf(), (len, modified, problem.clone()));
    }
    problem
}

/// The pointer (logical window pixels, `screen` big) in the menu picture's pixels (`picture` big): the menus are painted at the picture's
/// size and stretched over the whole window, so this is where the pointer is on what is drawn.
#[must_use]
pub fn picture_point(pointer: Vec2, screen: Vec2, picture: Vec2) -> Vec2 {
    Vec2::new(
        pointer.x * picture.x / screen.x,
        pointer.y * picture.y / screen.y,
    )
}

/// Converts the menu draw list into the shared UI-overlay form.
#[must_use]
pub fn menu_overlay<'a>(
    ui: &'a UiAssets,
    frame: &'a UiFrame,
    fonts: &'a mut FontSet,
) -> crate::render::UiOverlay<'a> {
    crate::render::UiOverlay {
        assets: ui,
        frame,
        fonts,
    }
}
